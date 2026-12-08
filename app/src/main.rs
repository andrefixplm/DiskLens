#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use chrono::{DateTime, Local};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod theme;
use theme::colors;

// ponytail: contador global (um scan por vez, botões ficam desabilitados durante o scan)
static SCAN_SEEN: AtomicU64 = AtomicU64::new(0);
use sysinfo::Disks;
use walkdir::WalkDir;

// ============================================================================
// Mechanics & Constants from Decompiled Binary (app/MECHANICS.md & mechanics.json)
// ============================================================================

/// Default volume cluster size in bytes (`0x1000`, function `0xc2a6b0` & `0xc2c220`)
pub const DEFAULT_CLUSTER_SIZE: u64 = 4096;
/// Volume metadata cache refresh TTL in milliseconds (`function 0xc2a6b0`)
pub const VOLUME_CACHE_TTL_MS: u64 = 2000;
/// Default worker threads on multi-core CPUs (`function 0x26d55e0` / `0xc1dc90`)
pub const MAXIMUM_THREADS: usize = 2;
/// Default scan thread priority level (`function 0x26d55e0`)
pub const THREAD_PRIORITY: u32 = 2;
/// Classic Windows MAX_PATH threshold (`0x104`, `function 0x26d55e0` & `0xc2aa90`)
pub const MAX_PATH_THRESHOLD: usize = 260;
/// Maximum recent paths stored in MRU list (`0x10`, `function 0x26d55e0`)
pub const MRU_MAXIMUM: usize = 16;
/// Base unit scaling constant (`1000000`, `function 0x26d55e0`)
pub const SCALE_BASE_UNITS: u64 = 1000000;
/// Default batch item limit per scan pass (`10000`, `function 0x25bca90`)
pub const SCAN_BATCH_LIMIT: usize = 10000;
/// Background update interval in milliseconds (`30000`, `function 0x25bca90`)
pub const UPDATE_INTERVAL_MS: u64 = 30000;
/// Default connection timeout in milliseconds (`function 0x25bca90`)
pub const SSH_TIMEOUT_MS: u64 = 60000;

/// Default size unit mode (`5` = Auto KB/MB/GB/TB, `function 0x25bca90`)
pub const SIZE_UNIT: u8 = 5;
/// Default decimal digits displayed for sizes (`1`, `function 0x25bca90`)
pub const DECIMALS: usize = 1;
/// Percentage threshold (`15%`) for bolding large folders (`0xf`, `function 0x25bca90`)
pub const BOLD_FACTOR: f64 = 15.0;
/// Main directory tree row height in pixels (`0x1b` = 27 px, `function 0x26d55e0` via `0x25c1a00`)
pub const LINE_HEIGHT: f32 = 27.0;
/// Base fallback row height (`0x16` = 22 px, `function 0x25bca90`)
pub const BASE_LINE_HEIGHT: f32 = 22.0;
/// Size indicator bar gradient end color (`0x00CCF4FF` BGR = `#FFF4CC`, `function 0x25bca90`)
#[allow(dead_code)]
pub const INDICATOR_BAR_COLOR_1: u32 = 13432063;
/// Size indicator bar gradient start color (`0x0000CCFF` BGR = `#FFCC00`, `function 0x25bca90`)
#[allow(dead_code)]
pub const INDICATOR_BAR_COLOR_2: u32 = 52479;
/// High-contrast indicator bar color 1 (`0x00FF2020` BGR = `16719904`, `function 0x25bdd20`)
#[allow(dead_code)]
pub const INDICATOR_COLOR_HIGH_1: u32 = 16719904;
/// High-contrast indicator bar color 2 (`0x00A00000` BGR = `10485760`, `function 0x25bdd20`)
#[allow(dead_code)]
pub const INDICATOR_COLOR_HIGH_2: u32 = 10485760;
/// Default report export header font size (`0x20` = 32 pt, `function 0x25bca90`)
pub const EXPORT_FONT_SIZE: u32 = 32;
/// Default sort column ID (`3` = Allocated Space descending, `function 0x24da900`)
pub const SORT_COLUMN_ID: u8 = 3;

/// Minimum 2D treemap cell dimension in pixels (`0x14` = 20 px, `function 0x25bca90`)
pub const TREEMAP_2D_MIN_SIZE: f32 = 20.0;
/// Inner cell padding in treemap (`3` px, `function 0x25bca90`)
pub const TREEMAP_CELL_PADDING: f32 = 3.0;
/// Border stroke width around treemap cells (`1` px, `function 0x25bca90`)
pub const TREEMAP_BORDER_WIDTH: f32 = 1.0;
/// Free space slice color in BGR (`0x00C000C0` = 12583104, `function 0x25bca90`)
#[allow(dead_code)]
pub const CHART_FREE_SPACE_COLOR: u32 = 12583104;

/// File age distribution thresholds in days (`function 0x188d410`)
pub const AGE_INTERVAL_DAYS_1: u64 = 1;
pub const AGE_INTERVAL_DAYS_2: u64 = 7;
pub const AGE_INTERVAL_DAYS_3: u64 = 30;
pub const AGE_INTERVAL_DAYS_4: u64 = 182;
pub const AGE_INTERVAL_DAYS_5: u64 = 365;
pub const AGE_INTERVAL_DAYS_6: u64 = 730;

/// Main window layout metrics (expanded for Orbital Sidebar + Telemetry Workspace)
pub const CLIENT_WIDTH: f32 = 1180.0;
pub const CLIENT_HEIGHT: f32 = 800.0;
pub const MIN_WIDTH: f32 = 400.0;
pub const MIN_HEIGHT: f32 = 300.0;
pub const TREEMAP_PANEL_HEIGHT: f32 = 247.0;

/// Default column widths in pixels (`TColumns` `0x24da900` & `GlobalOptions.xml`)
pub const COL_NAME_WIDTH: f32 = 335.0;
pub const COL_SIZE_WIDTH: f32 = 100.0;
pub const COL_ALLOCATED_WIDTH: f32 = 100.0;
pub const COL_FILES_WIDTH: f32 = 80.0;
pub const COL_FOLDERS_WIDTH: f32 = 80.0;
pub const COL_PERCENT_PARENT_WIDTH: f32 = 85.0;
pub const COL_LAST_MODIFIED_WIDTH: f32 = 100.0;

/// Helper to convert Delphi BGR u32 (`0x00BBGGRR`) to `egui::Color32`
#[allow(dead_code)]
pub const fn bgr_to_color32(bgr: u32) -> Color32 {
    let r = (bgr & 0xFF) as u8;
    let g = ((bgr >> 8) & 0xFF) as u8;
    let b = ((bgr >> 16) & 0xFF) as u8;
    Color32::from_rgb(r, g, b)
}

/// Calculates allocated disk space using the cluster rounding formula from `function 0xc2b1e0` & `0xc2c220`.
pub fn calculate_allocated_size(logical_size: u64, cluster_size: u64) -> u64 {
    if logical_size == 0 {
        0
    } else {
        let cs = cluster_size.max(512);
        ((logical_size + cs - 1) / cs) * cs
    }
}

/// Dark-calibrated luminous spectral palette for treemap, extensions, and age histograms.
pub const CHART_PALETTE: [Color32; 13] = colors::SPECTRAL_PALETTE;

/// Community support links (Buy Me a Coffee & Pix)
pub const BUY_ME_A_COFFEE_URL: &str = "https://buymeacoffee.com/andrefixplm";
pub const PIX_KEY_EMAIL: &str = "andre.fixplm@gmail.com";

// ============================================================================
// Data Models
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SizeUnitMode {
    Bytes = 0,
    KB = 1,
    MB = 2,
    GB = 3,
    TB = 4,
    Auto = 5,
}

impl SizeUnitMode {
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Bytes,
            1 => Self::KB,
            2 => Self::MB,
            3 => Self::GB,
            4 => Self::TB,
            _ => Self::Auto,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Bytes => "Bytes",
            Self::KB => "KB",
            Self::MB => "MB",
            Self::GB => "GB",
            Self::TB => "TB",
            Self::Auto => "Auto (Dinâmico)",
        }
    }

    pub fn format(&self, bytes: u64, decimals: usize) -> String {
        const KB: f64 = 1024.0;
        const MB: f64 = 1024.0 * 1024.0;
        const GB: f64 = 1024.0 * 1024.0 * 1024.0;
        const TB: f64 = 1024.0 * 1024.0 * 1024.0 * 1024.0;
        let b = bytes as f64;

        match self {
            Self::Bytes => format!("{} B", bytes),
            Self::KB => format!("{:.prec$} KB", b / KB, prec = decimals),
            Self::MB => format!("{:.prec$} MB", b / MB, prec = decimals),
            Self::GB => format!("{:.prec$} GB", b / GB, prec = decimals),
            Self::TB => format!("{:.prec$} TB", b / TB, prec = decimals),
            Self::Auto => {
                if b >= TB {
                    format!("{:.prec$} TB", b / TB, prec = decimals)
                } else if b >= GB {
                    format!("{:.prec$} GB", b / GB, prec = decimals)
                } else if b >= MB {
                    format!("{:.prec$} MB", b / MB, prec = decimals)
                } else if b >= KB {
                    format!("{:.prec$} KB", b / KB, prec = decimals)
                } else {
                    format!("{} B", bytes)
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortColumn {
    Name = 0,
    Size = 2,
    Allocated = 3,
    PercentParent = 4,
    Files = 7,
    Folders = 8,
    LastModified = 9,
}

impl SortColumn {
    pub fn from_id(id: u8) -> Self {
        match id {
            0 => Self::Name,
            2 => Self::Size,
            3 => Self::Allocated,
            4 => Self::PercentParent,
            7 => Self::Files,
            8 => Self::Folders,
            9 => Self::LastModified,
            _ => Self::Allocated,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DashboardTab {
    OverviewDashboard,
    Treemap2D,
    ExtensionsChart,
    FileAgeChart,
    LargestFiles,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub extension: String,
    pub logical_size: u64,
    pub allocated_size: u64,
    pub modified_epoch_secs: u64,
    pub age_days: u64,
    pub exceeds_max_path: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DirNode {
    pub name: String,
    pub path: String,
    pub logical_size: u64,
    pub allocated_size: u64,
    pub file_count: u64,
    pub folder_count: u64,
    pub modified_epoch_secs: u64,
    pub expanded: bool,
    pub depth: usize,
    pub children: Vec<DirNode>,
    pub direct_files: Vec<FileEntry>,
}

impl DirNode {
    pub fn modified_string(&self) -> String {
        if self.modified_epoch_secs == 0 {
            return "-".to_string();
        }
        let dt =
            DateTime::<Local>::from(UNIX_EPOCH + Duration::from_secs(self.modified_epoch_secs));
        dt.format("%Y-%m-%d %H:%M").to_string()
    }

    pub fn sort_recursive(&mut self, col: SortColumn, descending: bool) {
        let parent_alloc = self.allocated_size.max(1);
        self.children.sort_by(|a, b| {
            let ord = match col {
                SortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortColumn::Size => a.logical_size.cmp(&b.logical_size),
                SortColumn::Allocated => a.allocated_size.cmp(&b.allocated_size),
                SortColumn::PercentParent => {
                    let pa = (a.allocated_size as f64) / (parent_alloc as f64);
                    let pb = (b.allocated_size as f64) / (parent_alloc as f64);
                    pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal)
                }
                SortColumn::Files => a.file_count.cmp(&b.file_count),
                SortColumn::Folders => a.folder_count.cmp(&b.folder_count),
                SortColumn::LastModified => a.modified_epoch_secs.cmp(&b.modified_epoch_secs),
            };
            if descending {
                ord.reverse()
            } else {
                ord
            }
        });
        for child in &mut self.children {
            child.sort_recursive(col, descending);
        }
    }

    pub fn set_expanded_to_depth(&mut self, max_depth: usize) {
        self.expanded = self.depth < max_depth;
        for child in &mut self.children {
            child.set_expanded_to_depth(max_depth);
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExtensionStat {
    pub category: String,
    pub extensions_summary: String,
    pub logical_size: u64,
    pub allocated_size: u64,
    pub count: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AgeBucketStat {
    pub label: String,
    pub min_days: u64,
    pub max_days: Option<u64>,
    pub logical_size: u64,
    pub allocated_size: u64,
    pub file_count: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScanReport {
    pub root_path: String,
    pub scan_duration_ms: u64,
    pub cluster_size: u64,
    pub worker_threads: usize,
    pub thread_priority: u32,
    pub ssh_timeout_ms: u64,
    pub long_paths_count: usize,
    pub root_node: Option<DirNode>,
    pub extension_stats: Vec<ExtensionStat>,
    pub age_buckets: Vec<AgeBucketStat>,
    pub top_files: Vec<FileEntry>,
}

#[derive(Clone, Debug)]
pub struct VolumeCardInfo {
    pub mount_point: String,
    pub name: String,
    pub file_system: String,
    pub total_space: u64,
    pub available_space: u64,
    pub cluster_size: u64,
}

// ============================================================================
// Multi-Threaded Disk Scanner (using mechanics constants)
// ============================================================================

fn categorize_extension(ext: &str) -> &'static str {
    match ext {
        "exe" | "dll" | "sys" | "msi" | "bat" | "cmd" | "com" | "rlib" | "rmeta" | "pdb" | "o"
        | "obj" | "lib" => "Executáveis & Binários (.exe, .dll, .rlib)",
        "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" | "crate" | "cab" => {
            "Compactados (.zip, .7z, .crate)"
        }
        "rs" | "c" | "cpp" | "h" | "py" | "js" | "ts" | "json" | "xml" | "toml" | "yaml"
        | "yml" | "html" | "css" | "sql" | "pas" | "dfm" => {
            "Código & Config (.xml, .json, .rs)"
        }
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "rtf" | "csv"
        | "chm" => "Documentos & Textos (.pdf, .md, .chm)",
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "ico" | "bmp" | "webp" | "mp4" | "mp3" | "wav"
        | "avi" | "mkv" => "Mídia & Imagens (.png, .ico, .mp4)",
        "log" | "tmp" | "bak" | "cache" | "dat" | "db" | "sqlite" | "jsonl" => {
            "Dados, Logs & Cache (.db, .log, .jsonl)"
        }
        _ => "Outros Tipos de Arquivo",
    }
}

pub fn scan_directory_sync(root_path: &Path, cluster_size: u64) -> ScanReport {
    let start = std::time::Instant::now();
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let mut top_entries = Vec::new();
    let mut root_files = Vec::new();
    let mut root_modified = 0u64;
    let mut long_paths_count = 0usize;

    if let Ok(read_dir) = fs::read_dir(root_path) {
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.to_string_lossy().len() >= MAX_PATH_THRESHOLD {
                long_paths_count += 1;
            }
            if let Ok(meta) = entry.metadata() {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                root_modified = root_modified.max(mtime);
                if meta.is_dir() {
                    top_entries.push(path);
                } else if meta.is_file() {
                    let logical = meta.len();
                    let allocated = calculate_allocated_size(logical, cluster_size);
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let age_days = now_secs.saturating_sub(mtime) / 86400;
                    root_files.push(FileEntry {
                        name: path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                            .to_string(),
                        path: path.to_string_lossy().to_string(),
                        extension: ext,
                        logical_size: logical,
                        allocated_size: allocated,
                        modified_epoch_secs: mtime,
                        age_days,
                        exceeds_max_path: path.to_string_lossy().len() >= MAX_PATH_THRESHOLD,
                    });
                }
            }
        }
    }

    let worker_count = MAXIMUM_THREADS.max(1);
    let mut chunks: Vec<Vec<PathBuf>> = (0..worker_count).map(|_| Vec::new()).collect();
    for (idx, p) in top_entries.into_iter().enumerate() {
        chunks[idx % worker_count].push(p);
    }

    let mut handles = Vec::new();
    for chunk in chunks {
        handles.push(thread::spawn(move || {
            let mut sub_nodes = Vec::new();
            let mut all_files = Vec::new();
            let mut long_cnt = 0usize;
            for dir_path in chunk {
                let (node, files, l_cnt) =
                    build_dir_tree(&dir_path, 1, cluster_size, now_secs, 4, 25_000);
                sub_nodes.push(node);
                all_files.extend(files);
                long_cnt += l_cnt;
            }
            (sub_nodes, all_files, long_cnt)
        }));
    }

    let mut children = Vec::new();
    let mut all_files = root_files.clone();
    for h in handles {
        if let Ok((sub_nodes, files, l_cnt)) = h.join() {
            children.extend(sub_nodes);
            all_files.extend(files);
            long_paths_count += l_cnt;
        }
    }

    let mut root_logical: u64 = root_files.iter().map(|f| f.logical_size).sum();
    let mut root_allocated: u64 = root_files.iter().map(|f| f.allocated_size).sum();
    let mut root_file_count: u64 = root_files.len() as u64;
    let mut root_folder_count: u64 = children.len() as u64;

    for ch in &children {
        root_logical += ch.logical_size;
        root_allocated += ch.allocated_size;
        root_file_count += ch.file_count;
        root_folder_count += ch.folder_count;
        root_modified = root_modified.max(ch.modified_epoch_secs);
    }

    let root_name = root_path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root_path.to_str().unwrap_or("Disco Local"))
        .to_string();

    let mut root_node = DirNode {
        name: root_name,
        path: root_path.to_string_lossy().to_string(),
        logical_size: root_logical,
        allocated_size: root_allocated,
        file_count: root_file_count,
        folder_count: root_folder_count,
        modified_epoch_secs: root_modified,
        expanded: true,
        depth: 0,
        children,
        direct_files: root_files,
    };

    root_node.sort_recursive(SortColumn::from_id(SORT_COLUMN_ID), true);

    let mut cat_map: HashMap<&'static str, (u64, u64, u64, HashMap<String, u64>)> = HashMap::new();
    for f in &all_files {
        let cat = categorize_extension(&f.extension);
        let entry = cat_map
            .entry(cat)
            .or_insert_with(|| (0, 0, 0, HashMap::new()));
        entry.0 += f.logical_size;
        entry.1 += f.allocated_size;
        entry.2 += 1;
        let ext_label = if f.extension.is_empty() {
            "(sem ext)".to_string()
        } else {
            format!(".{}", f.extension)
        };
        *entry.3.entry(ext_label).or_insert(0) += f.allocated_size;
    }

    let mut extension_stats: Vec<ExtensionStat> = cat_map
        .into_iter()
        .map(|(cat, (log_sz, alloc_sz, count, ext_counts))| {
            let mut top_exts: Vec<(String, u64)> = ext_counts.into_iter().collect();
            top_exts.sort_by(|a, b| b.1.cmp(&a.1));
            let summary = top_exts
                .into_iter()
                .take(4)
                .map(|(e, _)| e)
                .collect::<Vec<_>>()
                .join(", ");
            ExtensionStat {
                category: cat.to_string(),
                extensions_summary: summary,
                logical_size: log_sz,
                allocated_size: alloc_sz,
                count,
            }
        })
        .collect();
    extension_stats.sort_by(|a, b| b.allocated_size.cmp(&a.allocated_size));

    // Exact decompiled file age intervals: 1, 7, 30, 182, 365, 730 days (`0x188d410`)
    let bucket_defs: [(&str, u64, Option<u64>); 7] = [
        ("< 24h (Hoje)", 0, Some(AGE_INTERVAL_DAYS_1)),
        (
            "1 a 7 dias",
            AGE_INTERVAL_DAYS_1,
            Some(AGE_INTERVAL_DAYS_2),
        ),
        (
            "7 a 30 dias",
            AGE_INTERVAL_DAYS_2,
            Some(AGE_INTERVAL_DAYS_3),
        ),
        (
            "1 a 6 meses (182d)",
            AGE_INTERVAL_DAYS_3,
            Some(AGE_INTERVAL_DAYS_4),
        ),
        (
            "6 a 12 meses (365d)",
            AGE_INTERVAL_DAYS_4,
            Some(AGE_INTERVAL_DAYS_5),
        ),
        (
            "1 a 2 anos (730d)",
            AGE_INTERVAL_DAYS_5,
            Some(AGE_INTERVAL_DAYS_6),
        ),
        ("> 2 anos (> 730d)", AGE_INTERVAL_DAYS_6, None),
    ];

    let mut age_buckets: Vec<AgeBucketStat> = bucket_defs
        .iter()
        .map(|(label, min_d, max_d)| AgeBucketStat {
            label: (*label).to_string(),
            min_days: *min_d,
            max_days: *max_d,
            logical_size: 0,
            allocated_size: 0,
            file_count: 0,
        })
        .collect();

    for f in &all_files {
        let d = f.age_days;
        let idx = if d < AGE_INTERVAL_DAYS_1 {
            0
        } else if d < AGE_INTERVAL_DAYS_2 {
            1
        } else if d < AGE_INTERVAL_DAYS_3 {
            2
        } else if d < AGE_INTERVAL_DAYS_4 {
            3
        } else if d < AGE_INTERVAL_DAYS_5 {
            4
        } else if d < AGE_INTERVAL_DAYS_6 {
            5
        } else {
            6
        };
        age_buckets[idx].logical_size += f.logical_size;
        age_buckets[idx].allocated_size += f.allocated_size;
        age_buckets[idx].file_count += 1;
    }

    all_files.sort_by(|a, b| b.allocated_size.cmp(&a.allocated_size));
    let top_files = all_files.into_iter().take(50).collect();

    ScanReport {
        root_path: root_path.to_string_lossy().to_string(),
        scan_duration_ms: start.elapsed().as_millis() as u64,
        cluster_size,
        worker_threads: MAXIMUM_THREADS,
        thread_priority: THREAD_PRIORITY,
        ssh_timeout_ms: SSH_TIMEOUT_MS,
        long_paths_count,
        root_node: Some(root_node),
        extension_stats,
        age_buckets,
        top_files,
    }
}

fn build_dir_tree(
    dir_path: &Path,
    depth: usize,
    cluster_size: u64,
    now_secs: u64,
    max_tree_depth: usize,
    max_entries: usize,
) -> (DirNode, Vec<FileEntry>, usize) {
    let name = dir_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("folder")
        .to_string();

    if depth >= max_tree_depth {
        let mut log_sz = 0u64;
        let mut alloc_sz = 0u64;
        let mut f_cnt = 0u64;
        let mut d_cnt = 0u64;
        let mut max_mtime = 0u64;
        let mut files = Vec::new();
        let mut long_cnt = 0usize;

        for (i, entry) in WalkDir::new(dir_path)
            .follow_links(false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            if i > max_entries {
                break;
            }
            SCAN_SEEN.fetch_add(1, Ordering::Relaxed);
            let p = entry.path();
            let is_long = p.to_string_lossy().len() >= MAX_PATH_THRESHOLD;
            if is_long {
                long_cnt += 1;
            }
            if let Ok(meta) = entry.metadata() {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                max_mtime = max_mtime.max(mtime);
                if meta.is_file() {
                    let l = meta.len();
                    let a = calculate_allocated_size(l, cluster_size);
                    log_sz += l;
                    alloc_sz += a;
                    f_cnt += 1;
                    let ext = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    files.push(FileEntry {
                        name: p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                            .to_string(),
                        path: p.to_string_lossy().to_string(),
                        extension: ext,
                        logical_size: l,
                        allocated_size: a,
                        modified_epoch_secs: mtime,
                        age_days: now_secs.saturating_sub(mtime) / 86400,
                        exceeds_max_path: is_long,
                    });
                } else if meta.is_dir() && p != dir_path {
                    d_cnt += 1;
                }
            }
        }

        return (
            DirNode {
                name,
                path: dir_path.to_string_lossy().to_string(),
                logical_size: log_sz,
                allocated_size: alloc_sz,
                file_count: f_cnt,
                folder_count: d_cnt,
                modified_epoch_secs: max_mtime,
                expanded: false,
                depth,
                children: Vec::new(),
                direct_files: Vec::new(),
            },
            files,
            long_cnt,
        );
    }

    let mut children = Vec::new();
    let mut direct_files = Vec::new();
    let mut collected_files = Vec::new();
    let mut log_sz = 0u64;
    let mut alloc_sz = 0u64;
    let mut f_cnt = 0u64;
    let mut d_cnt = 0u64;
    let mut max_mtime = 0u64;
    let mut long_cnt = 0usize;

    if let Ok(rd) = fs::read_dir(dir_path) {
        for entry in rd.flatten().take(400) {
            SCAN_SEEN.fetch_add(1, Ordering::Relaxed);
            let p = entry.path();
            let is_long = p.to_string_lossy().len() >= MAX_PATH_THRESHOLD;
            if is_long {
                long_cnt += 1;
            }
            if let Ok(meta) = entry.metadata() {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                max_mtime = max_mtime.max(mtime);
                if meta.is_dir() {
                    let (ch_node, ch_files, ch_long) = build_dir_tree(
                        &p,
                        depth + 1,
                        cluster_size,
                        now_secs,
                        max_tree_depth,
                        max_entries / 2,
                    );
                    log_sz += ch_node.logical_size;
                    alloc_sz += ch_node.allocated_size;
                    f_cnt += ch_node.file_count;
                    d_cnt += 1 + ch_node.folder_count;
                    max_mtime = max_mtime.max(ch_node.modified_epoch_secs);
                    long_cnt += ch_long;
                    children.push(ch_node);
                    collected_files.extend(ch_files);
                } else if meta.is_file() {
                    let l = meta.len();
                    let a = calculate_allocated_size(l, cluster_size);
                    log_sz += l;
                    alloc_sz += a;
                    f_cnt += 1;
                    let ext = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let fe = FileEntry {
                        name: p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                            .to_string(),
                        path: p.to_string_lossy().to_string(),
                        extension: ext,
                        logical_size: l,
                        allocated_size: a,
                        modified_epoch_secs: mtime,
                        age_days: now_secs.saturating_sub(mtime) / 86400,
                        exceeds_max_path: is_long,
                    };
                    direct_files.push(fe.clone());
                    collected_files.push(fe);
                }
            }
        }
    }

    (
        DirNode {
            name,
            path: dir_path.to_string_lossy().to_string(),
            logical_size: log_sz,
            allocated_size: alloc_sz,
            file_count: f_cnt,
            folder_count: d_cnt,
            modified_epoch_secs: max_mtime,
            expanded: depth < 2,
            depth,
            children,
            direct_files,
        },
        collected_files,
        long_cnt,
    )
}

// ============================================================================
// 2D Squarified Treemap Layout Algorithm (using TREEMAP_2D_MIN_SIZE, etc.)
// ============================================================================

#[derive(Clone, Debug)]
pub struct TreemapCell {
    pub rect: Rect,
    pub name: String,
    pub path: String,
    pub allocated_size: u64,
    pub logical_size: u64,
    pub file_count: u64,
    pub percent_of_root: f64,
    pub color: Color32,
    pub is_group: bool,
}

pub fn compute_treemap_cells(
    root: &DirNode,
    bounds: Rect,
    root_total_alloc: u64,
) -> Vec<TreemapCell> {
    let mut cells = Vec::new();
    let inner = bounds.shrink(TREEMAP_CELL_PADDING);
    if inner.width() < TREEMAP_2D_MIN_SIZE || inner.height() < TREEMAP_2D_MIN_SIZE {
        return cells;
    }

    let mut items: Vec<(String, String, u64, u64, u64, bool, Vec<DirNode>)> = Vec::new();
    for ch in &root.children {
        if ch.allocated_size > 0 {
            items.push((
                ch.name.clone(),
                ch.path.clone(),
                ch.allocated_size,
                ch.logical_size,
                ch.file_count,
                true,
                ch.children.clone(),
            ));
        }
    }

    let direct_alloc: u64 = root.direct_files.iter().map(|f| f.allocated_size).sum();
    let direct_log: u64 = root.direct_files.iter().map(|f| f.logical_size).sum();
    if direct_alloc > 0 {
        items.push((
            format!("[{} arquivos na raiz]", root.direct_files.len()),
            root.path.clone(),
            direct_alloc,
            direct_log,
            root.direct_files.len() as u64,
            false,
            Vec::new(),
        ));
    }

    items.sort_by(|a, b| b.2.cmp(&a.2));
    layout_slice_and_dice(&items, inner, root_total_alloc.max(1), 0, &mut cells);
    cells
}

fn layout_slice_and_dice(
    items: &[(String, String, u64, u64, u64, bool, Vec<DirNode>)],
    rect: Rect,
    root_total: u64,
    color_offset: usize,
    out: &mut Vec<TreemapCell>,
) {
    let total: u64 = items.iter().map(|i| i.2).sum();
    if total == 0 || items.is_empty() {
        return;
    }
    if rect.width() < TREEMAP_2D_MIN_SIZE || rect.height() < TREEMAP_2D_MIN_SIZE {
        return;
    }

    if items.len() == 1 {
        let item = &items[0];
        let color = CHART_PALETTE[color_offset % CHART_PALETTE.len()];
        let pct = (item.2 as f64 / root_total as f64) * 100.0;
        out.push(TreemapCell {
            rect,
            name: item.0.clone(),
            path: item.1.clone(),
            allocated_size: item.2,
            logical_size: item.3,
            file_count: item.4,
            percent_of_root: pct,
            color,
            is_group: item.5 && !item.6.is_empty(),
        });

        if item.5 && !item.6.is_empty() && rect.width() > 90.0 && rect.height() > 64.0 {
            let sub_rect = Rect::from_min_max(
                Pos2::new(rect.min.x + TREEMAP_CELL_PADDING, rect.min.y + 20.0),
                Pos2::new(
                    rect.max.x - TREEMAP_CELL_PADDING,
                    rect.max.y - TREEMAP_CELL_PADDING,
                ),
            );
            if sub_rect.width() >= TREEMAP_2D_MIN_SIZE && sub_rect.height() >= TREEMAP_2D_MIN_SIZE
            {
                let mut sub_items: Vec<(String, String, u64, u64, u64, bool, Vec<DirNode>)> = item
                    .6
                    .iter()
                    .filter(|c| c.allocated_size > 0)
                    .take(8)
                    .map(|c| {
                        (
                            c.name.clone(),
                            c.path.clone(),
                            c.allocated_size,
                            c.logical_size,
                            c.file_count,
                            false,
                            Vec::new(),
                        )
                    })
                    .collect();
                sub_items.sort_by(|a, b| b.2.cmp(&a.2));
                layout_sub_cells(&sub_items, sub_rect, root_total, color, out);
            }
        }
        return;
    }

    let half = total / 2;
    let mut acc = 0u64;
    let mut split_idx = 1;
    for (idx, item) in items.iter().enumerate() {
        acc += item.2;
        if acc >= half {
            split_idx = (idx + 1).min(items.len() - 1).max(1);
            break;
        }
    }

    let left_sum: u64 = items[..split_idx].iter().map(|i| i.2).sum();
    let ratio = (left_sum as f32 / total as f32).clamp(0.12, 0.88);

    let (r1, r2) = if rect.width() >= rect.height() {
        let split_x = rect.min.x + rect.width() * ratio;
        (
            Rect::from_min_max(
                rect.min,
                Pos2::new((split_x - 1.5).max(rect.min.x), rect.max.y),
            ),
            Rect::from_min_max(
                Pos2::new((split_x + 1.5).min(rect.max.x), rect.min.y),
                rect.max,
            ),
        )
    } else {
        let split_y = rect.min.y + rect.height() * ratio;
        (
            Rect::from_min_max(
                rect.min,
                Pos2::new(rect.max.x, (split_y - 1.5).max(rect.min.y)),
            ),
            Rect::from_min_max(
                Pos2::new(rect.min.x, (split_y + 1.5).min(rect.max.y)),
                rect.max,
            ),
        )
    };

    layout_slice_and_dice(&items[..split_idx], r1, root_total, color_offset, out);
    layout_slice_and_dice(
        &items[split_idx..],
        r2,
        root_total,
        color_offset + split_idx,
        out,
    );
}

fn layout_sub_cells(
    items: &[(String, String, u64, u64, u64, bool, Vec<DirNode>)],
    rect: Rect,
    root_total: u64,
    base_color: Color32,
    out: &mut Vec<TreemapCell>,
) {
    let total: u64 = items.iter().map(|i| i.2).sum();
    if total == 0 || items.is_empty() {
        return;
    }
    if rect.width() < TREEMAP_2D_MIN_SIZE || rect.height() < TREEMAP_2D_MIN_SIZE {
        return;
    }
    if items.len() == 1 {
        let item = &items[0];
        let [r, g, b, _] = base_color.to_array();
        let lighter = Color32::from_rgb(
            r.saturating_add(24),
            g.saturating_add(24),
            b.saturating_add(24),
        );
        out.push(TreemapCell {
            rect,
            name: item.0.clone(),
            path: item.1.clone(),
            allocated_size: item.2,
            logical_size: item.3,
            file_count: item.4,
            percent_of_root: (item.2 as f64 / root_total as f64) * 100.0,
            color: lighter,
            is_group: false,
        });
        return;
    }

    let half = total / 2;
    let mut acc = 0u64;
    let mut split_idx = 1;
    for (idx, item) in items.iter().enumerate() {
        acc += item.2;
        if acc >= half {
            split_idx = (idx + 1).min(items.len() - 1).max(1);
            break;
        }
    }
    let left_sum: u64 = items[..split_idx].iter().map(|i| i.2).sum();
    let ratio = (left_sum as f32 / total as f32).clamp(0.15, 0.85);

    let (r1, r2) = if rect.width() >= rect.height() {
        let sx = rect.min.x + rect.width() * ratio;
        (
            Rect::from_min_max(rect.min, Pos2::new((sx - 1.0).max(rect.min.x), rect.max.y)),
            Rect::from_min_max(Pos2::new((sx + 1.0).min(rect.max.x), rect.min.y), rect.max),
        )
    } else {
        let sy = rect.min.y + rect.height() * ratio;
        (
            Rect::from_min_max(rect.min, Pos2::new(rect.max.x, (sy - 1.0).max(rect.min.y))),
            Rect::from_min_max(Pos2::new(rect.min.x, (sy + 1.0).min(rect.max.y)), rect.max),
        )
    };

    layout_sub_cells(&items[..split_idx], r1, root_total, base_color, out);
    layout_sub_cells(&items[split_idx..], r2, root_total, base_color, out);
}

// ============================================================================
// Main Application State
// ============================================================================

pub struct DiskAnalyzerApp {
    pub volumes: Vec<VolumeCardInfo>,
    pub current_path_input: String,
    pub recent_paths: VecDeque<String>,
    pub report: ScanReport,
    pub selected_node_path: Option<String>,
    pub unit_mode: SizeUnitMode,
    pub decimals: usize,
    pub sort_col: SortColumn,
    pub sort_descending: bool,
    pub search_filter: String,
    pub active_tab: DashboardTab,
    pub sidebar_open: bool,
    pub support_modal_open: bool,
    pub pix_copied_at: Option<Instant>,
    pub status_message: String,
    pub is_scanning: bool,
    pub scan_rx: Option<Receiver<ScanReport>>,
    pub scan_started: Option<Instant>,
    pub screenshot_target: Option<PathBuf>,
    pub frame_count: u32,
    pub screenshot_requested: bool,
}

impl DiskAnalyzerApp {
    pub fn new(screenshot_target: Option<PathBuf>, initial_scan_path: Option<PathBuf>) -> Self {
        let disks = Disks::new_with_refreshed_list();
        let mut volumes = Vec::new();
        for d in disks.list() {
            volumes.push(VolumeCardInfo {
                mount_point: d.mount_point().to_string_lossy().to_string(),
                name: if d.name().is_empty() {
                    "Disco Local".to_string()
                } else {
                    d.name().to_string_lossy().to_string()
                },
                file_system: d.file_system().to_string_lossy().to_string(),
                total_space: d.total_space(),
                available_space: d.available_space(),
                cluster_size: DEFAULT_CLUSTER_SIZE,
            });
        }
        if volumes.is_empty() {
            volumes.push(VolumeCardInfo {
                mount_point: "C:\\".to_string(),
                name: "Sistema (C:)".to_string(),
                file_system: "NTFS".to_string(),
                total_space: 512 * 1024 * 1024 * 1024,
                available_space: 184 * 1024 * 1024 * 1024,
                cluster_size: DEFAULT_CLUSTER_SIZE,
            });
        }

        let initial_dir = std::env::current_dir()
            .ok()
            .and_then(|d| {
                if d.ends_with("app") {
                    d.parent().map(|p| p.to_path_buf())
                } else {
                    Some(d)
                }
            })
            .unwrap_or_else(|| PathBuf::from("."));

        // Abre na hora; só o modo --screenshot escaneia de forma síncrona (para ter conteúdo na imagem).
        let (report, status_message) = if screenshot_target.is_some() {
            (
                scan_directory_sync(&initial_dir, DEFAULT_CLUSTER_SIZE),
                "Telemetria pronta".to_string(),
            )
        } else {
            (
                ScanReport::default(),
                "Selecione um volume ou pasta para iniciar a telemetria.".to_string(),
            )
        };
        let root_path_str = report.root_path.clone();

        let mut recent_paths = VecDeque::with_capacity(MRU_MAXIMUM);
        if !root_path_str.is_empty() {
            recent_paths.push_front(root_path_str.clone());
        }

        let selected_node_path = if root_path_str.is_empty() {
            None
        } else {
            Some(root_path_str.clone())
        };

        let is_screenshot = screenshot_target.is_some();
        let mut app = Self {
            volumes,
            current_path_input: root_path_str,
            recent_paths,
            report,
            selected_node_path,
            scan_started: None,
            unit_mode: SizeUnitMode::from_code(SIZE_UNIT),
            decimals: DECIMALS,
            sort_col: SortColumn::from_id(SORT_COLUMN_ID),
            sort_descending: true,
            search_filter: String::new(),
            active_tab: DashboardTab::OverviewDashboard,
            sidebar_open: true,
            support_modal_open: false,
            pix_copied_at: None,
            status_message,
            is_scanning: false,
            scan_rx: None,
            screenshot_target,
            frame_count: 0,
            screenshot_requested: false,
        };

        if !is_screenshot {
            if let Some(target_dir) = initial_scan_path {
                app.trigger_scan(target_dir.to_string_lossy().to_string());
            }
        }

        app
    }

    pub fn trigger_scan(&mut self, path_str: String) {
        if self.is_scanning {
            return;
        }
        let p = PathBuf::from(path_str.trim());
        let path_str = p.to_string_lossy().to_string();
        if !p.is_dir() {
            self.status_message = format!("Pasta não encontrada: {}", path_str);
            return;
        }
        self.current_path_input = path_str.clone();
        if !self.recent_paths.contains(&path_str) {
            if self.recent_paths.len() >= MRU_MAXIMUM {
                self.recent_paths.pop_back();
            }
            self.recent_paths.push_front(path_str.clone());
        }

        self.is_scanning = true;
        self.scan_started = Some(Instant::now());
        SCAN_SEEN.store(0, Ordering::Relaxed);
        self.status_message = format!("Analisando {}", path_str);

        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        thread::spawn(move || {
            let rep = scan_directory_sync(&p, DEFAULT_CLUSTER_SIZE);
            let _ = tx.send(rep);
        });
    }

    pub fn export_json_report(&mut self) {
        let out_path = PathBuf::from("scan_export_report.json");
        if let Ok(json) = serde_json::to_string_pretty(&self.report) {
            if fs::write(&out_path, json).is_ok() {
                self.status_message = format!(
                    "Relatório exportado com sucesso (cabeçalho {} pt): {}",
                    EXPORT_FONT_SIZE,
                    out_path.display()
                );
            }
        }
    }
}

// ============================================================================
// UI Rendering (Orbital Telemetry Design System)
// ============================================================================

impl eframe::App for DiskAnalyzerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.is_scanning {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        let polled = self.scan_rx.as_ref().map(|rx| rx.try_recv());
        if matches!(polled, Some(Err(mpsc::TryRecvError::Disconnected))) {
            self.is_scanning = false;
            self.scan_rx = None;
            self.status_message = "A análise falhou inesperadamente.".to_string();
        }
        if let Some(Ok(mut new_report)) = polled {
            if let Some(root) = &mut new_report.root_node {
                root.sort_recursive(self.sort_col, self.sort_descending);
            }
            self.status_message = format!(
                "Análise concluída em {} ms — {} arquivos em {}",
                new_report.scan_duration_ms,
                new_report
                    .root_node
                    .as_ref()
                    .map(|r| r.file_count)
                    .unwrap_or(0),
                new_report.root_path
            );
            self.selected_node_path = Some(new_report.root_path.clone());
            self.report = new_report;
            self.is_scanning = false;
            self.scan_rx = None;
        }

        // 1. Bottom Status Bar (pinned to bottom edge)
        egui::TopBottomPanel::bottom("bottom_status_bar")
            .exact_height(BASE_LINE_HEIGHT + 6.0)
            .frame(
                egui::Frame::NONE
                    .fill(colors::BG_RAIL)
                    .inner_margin(egui::Margin::symmetric(14, 4))
                    .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                self.render_status_bar(ui);
            });

        // 2. Left Orbital Sidebar (collapsible, hides automatically on narrow viewports)
        let viewport_w = ctx.input(|i| i.screen_rect.width());
        if self.sidebar_open && viewport_w >= 700.0 {
            egui::SidePanel::left("orbital_sidebar")
                .exact_width(228.0)
                .resizable(false)
                .frame(
                    egui::Frame::NONE
                        .fill(colors::BG_RAIL)
                        .inner_margin(egui::Margin::symmetric(12, 12))
                        .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE)),
                )
                .show(ctx, |ui| {
                    self.render_orbital_sidebar(ui);
                });
        }

        // 3. Top Command Bar
        egui::TopBottomPanel::top("top_command_bar")
            .frame(
                egui::Frame::NONE
                    .fill(colors::BG_SURFACE)
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                self.render_command_bar(ui);
            });

        // 4. Resizable Bottom Analytics Dock
        egui::TopBottomPanel::bottom("bottom_visual_dock")
            .resizable(true)
            .default_height(TREEMAP_PANEL_HEIGHT + 34.0)
            .min_height(185.0)
            .frame(
                egui::Frame::NONE
                    .fill(colors::BG_SURFACE)
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                self.render_dashboard_and_charts_dock(ui);
            });

        // 5. Central Workspace (Empty State OR Telemetry Strip + Directory Tree Table)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(colors::BG_VOID)
                    .inner_margin(egui::Margin::symmetric(14, 12)),
            )
            .show(ctx, |ui| {
                if self.report.root_node.is_none() {
                    self.render_empty_state(ui);
                    return;
                }
                self.render_telemetry_strip(ui);
                ui.add_space(10.0);
                self.render_directory_tree_table(ui);
            });

        if self.support_modal_open {
            self.render_support_dialog(ctx);
        }

        // Handle `--screenshot <file.png>` option (~120 frames then save PNG and exit)
        if let Some(target_path) = self.screenshot_target.clone() {
            self.frame_count += 1;
            ctx.request_repaint();

            let mut saved = false;
            ctx.input(|i| {
                for event in &i.raw.events {
                    if let egui::Event::Screenshot { image, .. } = event {
                        if let Some(parent) = target_path.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        let w = image.width() as u32;
                        let h = image.height() as u32;
                        let rgba: Vec<u8> = image
                            .pixels
                            .iter()
                            .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
                            .collect();
                        if let Some(buf) = image::RgbaImage::from_raw(w, h, rgba) {
                            let _ = buf.save(&target_path);
                            saved = true;
                        }
                    }
                }
            });

            if saved {
                std::process::exit(0);
            }

            if self.frame_count == 120 && !self.screenshot_requested {
                self.screenshot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                    egui::UserData::default(),
                ));
            } else if self.frame_count >= 126 {
                if !target_path.exists() {
                    if let Some(parent) = target_path.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let img = render_fallback_png(CLIENT_WIDTH as u32, CLIENT_HEIGHT as u32);
                    let _ = img.save(&target_path);
                }
                std::process::exit(0);
            }
        }
    }
}

impl DiskAnalyzerApp {
    fn render_status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            if self.is_scanning {
                ui.add(
                    egui::Spinner::new()
                        .size(13.0)
                        .color(colors::CYAN),
                );
                let secs = self.scan_started.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                ui.label(
                    RichText::new(format!(
                        "{} · {} itens · {}s",
                        self.status_message,
                        SCAN_SEEN.load(Ordering::Relaxed),
                        secs
                    ))
                    .font(theme::font_mono(11.0))
                    .color(colors::CYAN_BRIGHT),
                );
                ui.add(
                    egui::ProgressBar::new(0.0)
                        .animate(true)
                        .desired_width(150.0)
                        .desired_height(6.0)
                        .fill(colors::CYAN),
                );
            } else {
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(
                    dot_rect.center(),
                    5.0,
                    Color32::from_rgba_unmultiplied(16, 229, 160, 48),
                );
                ui.painter()
                    .circle_filled(dot_rect.center(), 2.8, colors::EMERALD);
                ui.label(
                    RichText::new(&self.status_message)
                        .font(theme::font_ui(11.5))
                        .color(colors::INK_SECONDARY),
                );
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "Duplo clique abre no Explorer  ·  Cluster {} B",
                        self.report.cluster_size
                    ))
                    .font(theme::font_mono(10.5))
                    .color(colors::INK_MUTED),
                );
            });
        });
    }

    fn render_orbital_sidebar(&mut self, ui: &mut egui::Ui) {
        let mut pending_scan: Option<String> = None;
        let mut trigger_export = false;
        let active_root = self.report.root_path.clone();
        let volumes = self.volumes.clone();
        let recents: Vec<String> = self.recent_paths.iter().take(5).cloned().collect();

        // Brand Identity Header
        ui.horizontal(|ui| {
            let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
            theme::paint_orbital_logo(ui.painter(), logo_rect);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    RichText::new("DiskLens")
                        .font(theme::font_semibold(15.5))
                        .color(colors::INK_PRIMARY),
                );
                ui.label(
                    RichText::new("Telemetria de Disco")
                        .font(theme::font_ui(10.5))
                        .color(colors::INK_MUTED),
                );
            });
        });

        ui.add_space(10.0);
        let sep_w = ui.available_width();
        let (sep_r, _) = ui.allocate_exact_size(Vec2::new(sep_w, 1.0), Sense::hover());
        ui.painter()
            .rect_filled(sep_r, CornerRadius::ZERO, colors::BORDER_SUBTLE);
        ui.add_space(10.0);

        // Footer reserved height so volume list scrolls cleanly above it
        let footer_h = 116.0;
        let scroll_h = (ui.available_height() - footer_h).max(60.0);

        egui::ScrollArea::vertical()
            .id_salt("sidebar_scroll")
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Volumes Montados")
                        .font(theme::font_semibold(11.5))
                        .color(colors::INK_SECONDARY),
                );
                ui.add_space(6.0);

                for (idx, vol) in volumes.iter().enumerate() {
                    let used = vol.total_space.saturating_sub(vol.available_space);
                    let frac = if vol.total_space > 0 {
                        (used as f32 / vol.total_space as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let pct = frac * 100.0;
                    let accent = theme::capacity_color(pct);
                    let is_active = !active_root.is_empty()
                        && active_root.eq_ignore_ascii_case(&vol.mount_point);

                    let card_w = ui.available_width();
                    let (card_rect, card_resp) =
                        ui.allocate_exact_size(Vec2::new(card_w, 60.0), Sense::click());
                    let card_resp = card_resp
                        .on_hover_cursor(if self.is_scanning {
                            CursorIcon::Default
                        } else {
                            CursorIcon::PointingHand
                        })
                        .on_hover_text(format!(
                            "Analisar {} ({})\nLivre: {} de {}\nSistema de arquivos: {}",
                            vol.mount_point,
                            vol.name,
                            SizeUnitMode::Auto.format(vol.available_space, 1),
                            SizeUnitMode::Auto.format(vol.total_space, 1),
                            vol.file_system
                        ));

                    let fill = if is_active {
                        colors::BG_ELEVATED
                    } else if card_resp.hovered() && !self.is_scanning {
                        colors::BG_ELEVATED
                    } else {
                        colors::BG_SURFACE
                    };
                    let border = if is_active || (card_resp.hovered() && !self.is_scanning) {
                        colors::BORDER_SPECULAR
                    } else {
                        colors::BORDER_SUBTLE
                    };

                    let painter = ui.painter();
                    painter.rect_filled(card_rect, CornerRadius::same(8), fill);
                    painter.rect_stroke(
                        card_rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0_f32, border),
                        StrokeKind::Inside,
                    );

                    // Left orbital arc gauge
                    let gauge_center = Pos2::new(card_rect.min.x + 28.0, card_rect.center().y + 1.0);
                    theme::paint_orbital_gauge(painter, gauge_center, 18.0, 3.2, frac, accent);
                    painter.text(
                        gauge_center,
                        egui::Align2::CENTER_CENTER,
                        format!("{:.0}%", pct),
                        theme::font_mono(9.5),
                        colors::INK_PRIMARY,
                    );

                    // Volume labels
                    let text_x = card_rect.min.x + 56.0;
                    let title = format!("{} · {}", vol.mount_point, vol.name);
                    let text_clip = Rect::from_min_max(
                        Pos2::new(text_x, card_rect.min.y + 6.0),
                        Pos2::new(card_rect.max.x - 8.0, card_rect.max.y - 6.0),
                    );
                    let clipped = painter.with_clip_rect(text_clip);
                    clipped.text(
                        Pos2::new(text_x, card_rect.min.y + 16.0),
                        egui::Align2::LEFT_CENTER,
                        title,
                        theme::font_semibold(11.5),
                        colors::INK_PRIMARY,
                    );
                    clipped.text(
                        Pos2::new(text_x, card_rect.min.y + 32.0),
                        egui::Align2::LEFT_CENTER,
                        format!(
                            "{} livres",
                            SizeUnitMode::Auto.format(vol.available_space, 1)
                        ),
                        theme::font_mono(10.5),
                        accent,
                    );
                    clipped.text(
                        Pos2::new(text_x, card_rect.min.y + 46.0),
                        egui::Align2::LEFT_CENTER,
                        format!(
                            "{} · {}",
                            SizeUnitMode::Auto.format(vol.total_space, 0),
                            vol.file_system
                        ),
                        theme::font_ui(9.5),
                        colors::INK_MUTED,
                    );

                    if card_resp.clicked() && !self.is_scanning {
                        pending_scan = Some(vol.mount_point.clone());
                    }
                    if idx + 1 < volumes.len() {
                        ui.add_space(6.0);
                    }
                }

                if !recents.is_empty() {
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new("Análises Recentes")
                            .font(theme::font_semibold(11.5))
                            .color(colors::INK_SECONDARY),
                    );
                    ui.add_space(4.0);

                    for path in recents {
                        let short_name = Path::new(&path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&path);
                        let is_current = active_root.eq_ignore_ascii_case(&path);

                        let (r_rect, r_resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 24.0),
                            Sense::click(),
                        );
                        let r_resp = r_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(&path);

                        if is_current {
                            ui.painter().rect_filled(
                                r_rect,
                                CornerRadius::same(6),
                                colors::BG_SELECTED,
                            );
                        } else if r_resp.hovered() {
                            ui.painter().rect_filled(
                                r_rect,
                                CornerRadius::same(6),
                                colors::BG_ELEVATED,
                            );
                        }

                        ui.painter().circle_filled(
                            Pos2::new(r_rect.min.x + 10.0, r_rect.center().y),
                            2.2,
                            if is_current {
                                colors::CYAN
                            } else {
                                colors::INK_MUTED
                            },
                        );

                        let clip = Rect::from_min_max(
                            Pos2::new(r_rect.min.x + 18.0, r_rect.min.y),
                            Pos2::new(r_rect.max.x - 6.0, r_rect.max.y),
                        );
                        ui.painter().with_clip_rect(clip).text(
                            Pos2::new(r_rect.min.x + 18.0, r_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            short_name,
                            theme::font_ui(11.0),
                            if is_current {
                                colors::CYAN_BRIGHT
                            } else {
                                colors::INK_SECONDARY
                            },
                        );

                        if r_resp.clicked() && !self.is_scanning {
                            pending_scan = Some(path.clone());
                        }
                    }
                }
            });

        // Pinned Sidebar Footer (Units, JSON Export & Support)
        let mut open_support = false;
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let btn_w = ui.available_width();

            let (sup_rect, sup_resp) =
                ui.allocate_exact_size(Vec2::new(btn_w, 28.0), Sense::click());
            let sup_resp = sup_resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Apoiar o DiskLens via Buy Me a Coffee ou Pix");
            let sup_fill = if sup_resp.hovered() {
                colors::AMBER_DIM
            } else {
                colors::BG_SURFACE
            };
            let sup_border = if sup_resp.hovered() {
                colors::AMBER
            } else {
                colors::BORDER_SUBTLE
            };
            ui.painter()
                .rect_filled(sup_rect, CornerRadius::same(7), sup_fill);
            ui.painter().rect_stroke(
                sup_rect,
                CornerRadius::same(7),
                Stroke::new(1.0_f32, sup_border),
                StrokeKind::Inside,
            );
            theme::paint_coffee_icon(
                ui.painter(),
                Pos2::new(sup_rect.min.x + 22.0, sup_rect.center().y),
                colors::AMBER,
            );
            ui.painter().text(
                Pos2::new(sup_rect.min.x + 38.0, sup_rect.center().y),
                egui::Align2::LEFT_CENTER,
                "Apoiar (Café / Pix)",
                theme::font_semibold(11.5),
                if sup_resp.hovered() {
                    colors::INK_PRIMARY
                } else {
                    colors::INK_SECONDARY
                },
            );
            if sup_resp.clicked() {
                open_support = true;
            }

            ui.add_space(4.0);

            if ui
                .add_sized(
                    [btn_w, 28.0],
                    egui::Button::new(
                        RichText::new("Exportar JSON")
                            .font(theme::font_semibold(11.5))
                            .color(colors::INK_PRIMARY),
                    )
                    .fill(colors::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, colors::BORDER_STRONG))
                    .corner_radius(CornerRadius::same(7)),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Salvar relatório completo em scan_export_report.json")
                .clicked()
            {
                trigger_export = true;
            }

            ui.add_space(4.0);

            egui::ComboBox::from_id_salt("unit_mode_combo")
                .selected_text(format!("Unidade: {}", self.unit_mode.label()))
                .width((btn_w - 4.0).max(120.0))
                .show_ui(ui, |ui| {
                    for mode in [
                        SizeUnitMode::Auto,
                        SizeUnitMode::GB,
                        SizeUnitMode::MB,
                        SizeUnitMode::KB,
                        SizeUnitMode::Bytes,
                    ] {
                        ui.selectable_value(&mut self.unit_mode, mode, mode.label());
                    }
                });
        });

        if open_support {
            self.support_modal_open = true;
        }
        if let Some(path) = pending_scan {
            self.trigger_scan(path);
        }
        if trigger_export {
            self.export_json_report();
        }
    }

    fn render_support_dialog(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.support_modal_open = false;
            return;
        }

        let screen = ctx.input(|i| i.screen_rect);
        egui::Area::new(egui::Id::new("support_modal_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let resp = ui.allocate_response(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    screen,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(4, 8, 16, 170),
                );
                if resp.clicked() {
                    self.support_modal_open = false;
                }
            });

        let copied_recently = self
            .pix_copied_at
            .map(|t| t.elapsed() < Duration::from_millis(2500))
            .unwrap_or(false);
        if copied_recently {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        let mut close_requested = false;

        egui::Window::new("support_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .min_width(372.0)
            .max_width(372.0)
            .frame(
                egui::Frame::NONE
                    .fill(colors::BG_SURFACE)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::symmetric(18, 16))
                    .stroke(Stroke::new(1.0_f32, colors::BORDER_SPECULAR)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    theme::paint_coffee_icon(ui.painter(), icon_r.center(), colors::AMBER);
                    ui.label(
                        RichText::new("Apoiar o DiskLens")
                            .font(theme::font_semibold(15.0))
                            .color(colors::INK_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (x_rect, x_resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        let x_resp = x_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Fechar (Esc)");
                        theme::paint_clear_x(
                            ui.painter(),
                            x_rect.center(),
                            4.0,
                            if x_resp.hovered() {
                                colors::INK_PRIMARY
                            } else {
                                colors::INK_MUTED
                            },
                        );
                        if x_resp.clicked() {
                            close_requested = true;
                        }
                    });
                });

                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "O DiskLens é gratuito e open source. Se ele ajudou a liberar espaço no seu disco, você pode pagar um café:",
                    )
                    .font(theme::font_ui(12.0))
                    .color(colors::INK_SECONDARY),
                );

                ui.add_space(12.0);
                let avail_w = ui.available_width();
                if ui
                    .add_sized(
                        [avail_w, 34.0],
                        egui::Button::new(
                            RichText::new("Buy Me a Coffee  ·  buymeacoffee.com/andrefixplm")
                                .font(theme::font_semibold(12.0))
                                .color(colors::INK_ON_CYAN),
                        )
                        .fill(colors::AMBER)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    ctx.open_url(egui::OpenUrl::new_tab(BUY_ME_A_COFFEE_URL));
                }

                ui.add_space(10.0);

                egui::Frame::NONE
                    .fill(colors::BG_VOID)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Pix (Chave E-mail)")
                                .font(theme::font_ui(10.5))
                                .color(colors::INK_MUTED),
                        );
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(PIX_KEY_EMAIL)
                                    .font(theme::font_mono(11.5))
                                    .color(colors::CYAN_BRIGHT),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let (btn_text, btn_col) = if copied_recently {
                                    ("Copiado!", colors::EMERALD)
                                } else {
                                    ("Copiar Pix", colors::INK_PRIMARY)
                                };
                                if ui
                                    .add_sized(
                                        [88.0, 26.0],
                                        egui::Button::new(
                                            RichText::new(btn_text)
                                                .font(theme::font_semibold(11.0))
                                                .color(btn_col),
                                        )
                                        .fill(colors::BG_ELEVATED)
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            if copied_recently {
                                                colors::EMERALD
                                            } else {
                                                colors::BORDER_STRONG
                                            },
                                        ))
                                        .corner_radius(CornerRadius::same(6)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    ctx.copy_text(PIX_KEY_EMAIL.to_owned());
                                    self.pix_copied_at = Some(Instant::now());
                                    self.status_message = format!(
                                        "Chave Pix copiada: {}",
                                        PIX_KEY_EMAIL
                                    );
                                }
                            });
                        });
                    });
            });

        if close_requested {
            self.support_modal_open = false;
        }
    }

    fn render_command_bar(&mut self, ui: &mut egui::Ui) {
        let mut pending_scan: Option<String> = None;
        let has_report = self.report.root_node.is_some();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;

            // Sidebar toggle button
            let (tog_rect, tog_resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
            let tog_resp = tog_resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Alternar barra lateral de volumes");
            ui.painter().rect_filled(
                tog_rect,
                CornerRadius::same(7),
                if tog_resp.hovered() {
                    colors::BG_ELEVATED
                } else {
                    colors::BG_RAIL
                },
            );
            ui.painter().rect_stroke(
                tog_rect,
                CornerRadius::same(7),
                Stroke::new(
                    1.0_f32,
                    if self.sidebar_open {
                        colors::BORDER_SPECULAR
                    } else {
                        colors::BORDER_SUBTLE
                    },
                ),
                StrokeKind::Inside,
            );
            theme::paint_sidebar_toggle_icon(
                ui.painter(),
                tog_rect,
                if self.sidebar_open {
                    colors::CYAN
                } else {
                    colors::INK_SECONDARY
                },
            );
            if tog_resp.clicked() {
                self.sidebar_open = !self.sidebar_open;
            }

            // Primary Scan CTA
            ui.add_enabled_ui(!self.is_scanning, |ui| {
                if ui
                    .add_sized(
                        [124.0, 28.0],
                        egui::Button::new(
                            RichText::new("Procurar Pasta…")
                                .font(theme::font_semibold(12.0))
                                .color(colors::INK_ON_CYAN),
                        )
                        .fill(colors::CYAN)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(7)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Escolher uma pasta para análise de disco")
                    .clicked()
                {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        pending_scan = Some(dir.to_string_lossy().to_string());
                    }
                }

                // Dynamic width for the path bar so right-side controls never overlap
                let reserved_right = if has_report { 476.0 } else { 304.0 };
                let path_w = (ui.available_width() - reserved_right).clamp(110.0, 520.0);

                let resp = ui.add_sized(
                    [path_w, 28.0],
                    egui::TextEdit::singleline(&mut self.current_path_input)
                        .font(theme::font_mono(11.5))
                        .hint_text("Cole um caminho local e pressione Enter…"),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    pending_scan = Some(self.current_path_input.clone());
                }

                if ui
                    .add_sized(
                        [74.0, 28.0],
                        egui::Button::new(
                            RichText::new("Analisar")
                                .font(theme::font_semibold(11.5))
                                .color(colors::INK_PRIMARY),
                        )
                        .fill(colors::BG_ELEVATED)
                        .stroke(Stroke::new(1.0_f32, colors::BORDER_STRONG))
                        .corner_radius(CornerRadius::same(7)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    pending_scan = Some(self.current_path_input.clone());
                }
            });

            if has_report {
                if ui
                    .add_sized(
                        [70.0, 28.0],
                        egui::Button::new(
                            RichText::new("Expandir")
                                .font(theme::font_ui(11.0))
                                .color(colors::INK_SECONDARY),
                        )
                        .fill(colors::BG_RAIL)
                        .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(7)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    if let Some(root) = &mut self.report.root_node {
                        root.set_expanded_to_depth(10);
                    }
                }

                if ui
                    .add_sized(
                        [70.0, 28.0],
                        egui::Button::new(
                            RichText::new("Recolher")
                                .font(theme::font_ui(11.0))
                                .color(colors::INK_SECONDARY),
                        )
                        .fill(colors::BG_RAIL)
                        .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(7)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    if let Some(root) = &mut self.report.root_node {
                        root.set_expanded_to_depth(1);
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.search_filter.is_empty() {
                    let (clr_rect, clr_resp) =
                        ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                    let clr_resp = clr_resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Limpar filtro");
                    theme::paint_clear_x(
                        ui.painter(),
                        clr_rect.center(),
                        3.5,
                        if clr_resp.hovered() {
                            colors::CYAN_BRIGHT
                        } else {
                            colors::INK_MUTED
                        },
                    );
                    if clr_resp.clicked() {
                        self.search_filter.clear();
                    }
                }

                let filter_w = if self.search_filter.is_empty() {
                    168.0
                } else {
                    138.0
                };
                ui.add_sized(
                    [filter_w, 28.0],
                    egui::TextEdit::singleline(&mut self.search_filter)
                        .font(theme::font_ui(11.5))
                        .hint_text("Filtrar pastas…"),
                );
            });
        });

        if let Some(path) = pending_scan {
            self.trigger_scan(path);
        }
    }

    fn render_empty_state(&mut self, ui: &mut egui::Ui) {
        let mut pending_scan: Option<String> = None;
        let time_secs = ui.ctx().input(|i| i.time);
        if self.is_scanning {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }

        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.20).max(24.0));

            let (emblem_rect, _) = ui.allocate_exact_size(Vec2::splat(112.0), Sense::hover());
            theme::paint_empty_orbital_emblem(
                ui.painter(),
                emblem_rect.center(),
                time_secs,
                self.is_scanning,
            );

            ui.add_space(12.0);
            let (title, sub) = if self.is_scanning {
                (
                    "Mapeando estrutura de armazenamento…",
                    "Lendo clusters, extensões e idades dos arquivos em paralelo.",
                )
            } else {
                (
                    "Nenhum diretório carregado",
                    "Escolha uma pasta ou selecione um volume na barra lateral para inspecionar o uso de disco.",
                )
            };

            ui.label(
                RichText::new(title)
                    .font(theme::font_semibold(20.0))
                    .color(colors::INK_PRIMARY),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(sub)
                    .font(theme::font_ui(12.5))
                    .color(colors::INK_SECONDARY),
            );

            if !self.is_scanning {
                ui.add_space(18.0);
                if ui
                    .add_sized(
                        [172.0, 34.0],
                        egui::Button::new(
                            RichText::new("Procurar Pasta…")
                                .font(theme::font_semibold(12.5))
                                .color(colors::INK_ON_CYAN),
                        )
                        .fill(colors::CYAN)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        pending_scan = Some(dir.to_string_lossy().to_string());
                    }
                }
            }
        });

        if let Some(path) = pending_scan {
            self.trigger_scan(path);
        }
    }

    fn render_telemetry_strip(&self, ui: &mut egui::Ui) {
        let Some(root) = &self.report.root_node else {
            return;
        };

        let slack_bytes = root.allocated_size.saturating_sub(root.logical_size);
        let slack_pct = if root.allocated_size > 0 {
            (slack_bytes as f64 / root.allocated_size as f64) * 100.0
        } else {
            0.0
        };
        let root_alloc_f = root.allocated_size.max(1) as f64;
        let largest_child = root
            .children
            .iter()
            .max_by_key(|c| c.allocated_size)
            .map(|c| {
                let pct = (c.allocated_size as f64 / root_alloc_f) * 100.0;
                (
                    c.name.clone(),
                    self.unit_mode.format(c.allocated_size, self.decimals),
                    format!("{:.1}% da raiz · Destaque >= {:.0}%", pct, BOLD_FACTOR),
                )
            })
            .unwrap_or_else(|| {
                (
                    root.name.clone(),
                    self.unit_mode.format(root.allocated_size, self.decimals),
                    "Diretório raiz".to_string(),
                )
            });

        let long_paths = self.report.long_paths_count;
        let long_path_color = if long_paths > 0 {
            colors::CORAL
        } else {
            colors::INK_MUTED
        };

        egui::Frame::NONE
            .fill(colors::BG_SURFACE)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(14, 10))
            .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE))
            .show(ui, |ui| {
                let mut dividers: [(f32, f32, f32); 3] = [(0.0, 0.0, 0.0); 3];
                ui.columns(4, |cols| {
                    // Metric 1: Allocated Space
                    cols[0].vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new("Alocado em Disco")
                                .font(theme::font_ui(11.0))
                                .color(colors::INK_SECONDARY),
                        );
                        ui.label(
                            RichText::new(self.unit_mode.format(root.allocated_size, self.decimals))
                                .font(theme::font_mono(17.5))
                                .strong()
                                .color(colors::CYAN_BRIGHT),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} clusters · {} B",
                                root.allocated_size / self.report.cluster_size.max(1),
                                self.report.cluster_size
                            ))
                            .font(theme::font_mono(10.0))
                            .color(colors::INK_MUTED),
                        );
                    });

                    // Metric 2: Logical Size & Cluster Efficiency
                    cols[1].vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new("Tamanho Lógico")
                                .font(theme::font_ui(11.0))
                                .color(colors::INK_SECONDARY),
                        );
                        ui.label(
                            RichText::new(self.unit_mode.format(root.logical_size, self.decimals))
                                .font(theme::font_mono(17.5))
                                .strong()
                                .color(colors::EMERALD),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Sobras: {} ({:.1}%)",
                                self.unit_mode.format(slack_bytes, self.decimals),
                                slack_pct
                            ))
                            .font(theme::font_mono(10.0))
                            .color(colors::INK_MUTED),
                        );
                    });

                    // Metric 3: Files, Folders & MAX_PATH
                    cols[2].vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new("Arquivos & Pastas")
                                .font(theme::font_ui(11.0))
                                .color(colors::INK_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} arqs · {} pastas",
                                root.file_count, root.folder_count
                            ))
                            .font(theme::font_mono(15.0))
                            .strong()
                            .color(colors::INK_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Caminhos > {} chars: {}",
                                MAX_PATH_THRESHOLD, long_paths
                            ))
                            .font(theme::font_mono(10.0))
                            .color(long_path_color),
                        );
                    });

                    // Metric 4: Largest Hotspot
                    cols[3].vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new("Maior Subdiretório")
                                .font(theme::font_ui(11.0))
                                .color(colors::INK_SECONDARY),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{} ({})", largest_child.0, largest_child.1))
                                    .font(theme::font_mono(14.5))
                                    .strong()
                                    .color(colors::AMBER),
                            )
                            .truncate(),
                        );
                        ui.label(
                            RichText::new(largest_child.2)
                                .font(theme::font_mono(10.0))
                                .color(colors::INK_MUTED),
                        );
                    });

                    for c_idx in 0..3 {
                        let left_r = cols[c_idx].min_rect();
                        let right_r = cols[c_idx + 1].min_rect();
                        let x = (left_r.max.x + right_r.min.x) * 0.5;
                        let top = left_r.min.y.min(right_r.min.y) + 2.0;
                        let bot = left_r.max.y.max(right_r.max.y) - 2.0;
                        dividers[c_idx] = (x, top, bot);
                    }
                });

                for (x, top, bot) in dividers {
                    if bot > top {
                        ui.painter().line_segment(
                            [Pos2::new(x, top), Pos2::new(x, bot)],
                            Stroke::new(1.0_f32, colors::BORDER_SUBTLE),
                        );
                    }
                }
            });
    }

    fn render_directory_tree_table(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .fill(colors::BG_SURFACE)
            .corner_radius(CornerRadius::same(10))
            .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE))
            .show(ui, |ui| {
                let total_base_w = COL_NAME_WIDTH
                    + COL_SIZE_WIDTH
                    + COL_ALLOCATED_WIDTH
                    + COL_FILES_WIDTH
                    + COL_FOLDERS_WIDTH
                    + COL_PERCENT_PARENT_WIDTH
                    + COL_LAST_MODIFIED_WIDTH;
                let avail_row_w = (ui.available_width() - 16.0).max(400.0);
                let scale = (avail_row_w / total_base_w).clamp(0.70, 1.80);

                // Table Column Header Row
                egui::Frame::NONE
                    .fill(colors::BG_RAIL)
                    .corner_radius(CornerRadius {
                        nw: 10,
                        ne: 10,
                        sw: 0,
                        se: 0,
                    })
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.horizontal(|ui| {
                            let headers = [
                                ("Nome da Pasta", COL_NAME_WIDTH * scale, SortColumn::Name, false),
                                ("Tamanho", COL_SIZE_WIDTH * scale, SortColumn::Size, true),
                                ("Alocado", COL_ALLOCATED_WIDTH * scale, SortColumn::Allocated, true),
                                ("Arquivos", COL_FILES_WIDTH * scale, SortColumn::Files, true),
                                ("Pastas", COL_FOLDERS_WIDTH * scale, SortColumn::Folders, true),
                                (
                                    "% do Pai",
                                    COL_PERCENT_PARENT_WIDTH * scale,
                                    SortColumn::PercentParent,
                                    true,
                                ),
                                (
                                    "Modificado",
                                    COL_LAST_MODIFIED_WIDTH * scale,
                                    SortColumn::LastModified,
                                    false,
                                ),
                            ];

                            let mut resort_needed = false;
                            for (title, width, col_enum, right_align) in headers {
                                let is_sorted = self.sort_col == col_enum;
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click());
                                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                let text_col = if is_sorted {
                                    colors::CYAN_BRIGHT
                                } else if resp.hovered() {
                                    colors::INK_PRIMARY
                                } else {
                                    colors::INK_SECONDARY
                                };

                                let font = theme::font_semibold(11.0);
                                if right_align {
                                    let right_pad = if is_sorted { 18.0 } else { 6.0 };
                                    ui.painter().text(
                                        Pos2::new(rect.max.x - right_pad, rect.center().y),
                                        egui::Align2::RIGHT_CENTER,
                                        title,
                                        font,
                                        text_col,
                                    );
                                    if is_sorted {
                                        theme::paint_sort_triangle(
                                            ui.painter(),
                                            Pos2::new(rect.max.x - 8.0, rect.center().y),
                                            self.sort_descending,
                                            colors::CYAN,
                                        );
                                    }
                                } else {
                                    let left_pad = if col_enum == SortColumn::LastModified {
                                        12.0
                                    } else {
                                        4.0
                                    };
                                    let galley = ui.painter().layout_no_wrap(
                                        title.to_string(),
                                        font,
                                        text_col,
                                    );
                                    let text_w = galley.size().x;
                                    ui.painter().galley(
                                        Pos2::new(
                                            rect.min.x + left_pad,
                                            rect.center().y - galley.size().y * 0.5,
                                        ),
                                        galley,
                                        text_col,
                                    );
                                    if is_sorted {
                                        theme::paint_sort_triangle(
                                            ui.painter(),
                                            Pos2::new(
                                                rect.min.x + left_pad + text_w + 9.0,
                                                rect.center().y,
                                            ),
                                            self.sort_descending,
                                            colors::CYAN,
                                        );
                                    }
                                }

                                if resp.clicked() {
                                    if self.sort_col == col_enum {
                                        self.sort_descending = !self.sort_descending;
                                    } else {
                                        self.sort_col = col_enum;
                                        self.sort_descending = true;
                                    }
                                    resort_needed = true;
                                }
                            }
                            if resort_needed {
                                if let Some(root) = &mut self.report.root_node {
                                    root.sort_recursive(self.sort_col, self.sort_descending);
                                }
                            }
                        });
                    });

                // Header bottom hairline
                let sep_w = ui.available_width();
                let (sep_r, _) = ui.allocate_exact_size(Vec2::new(sep_w, 1.0), Sense::hover());
                ui.painter()
                    .rect_filled(sep_r, CornerRadius::ZERO, colors::BORDER_SUBTLE);

                let filter_lower = self.search_filter.trim().to_lowercase();
                let unit_mode = self.unit_mode;
                let decimals = self.decimals;
                let mut clicked_select: Option<String> = None;

                egui::ScrollArea::vertical()
                    .id_salt("directory_tree_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if let Some(root) = &mut self.report.root_node {
                            let root_alloc = root.allocated_size.max(1);
                            let mut row_index = 0usize;
                            render_tree_node_row(
                                ui,
                                root,
                                root_alloc,
                                unit_mode,
                                decimals,
                                scale,
                                &filter_lower,
                                &self.selected_node_path,
                                &mut clicked_select,
                                &mut row_index,
                            );
                        }
                    });

                if let Some(sel) = clicked_select {
                    self.selected_node_path = Some(sel);
                }
            });
    }

    fn render_dashboard_and_charts_dock(&mut self, ui: &mut egui::Ui) {
        // Segmented underline tab bar (no eyebrow label)
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let tabs = [
                (DashboardTab::OverviewDashboard, "Visão Geral"),
                (DashboardTab::Treemap2D, "Mapa de Árvore 2D"),
                (DashboardTab::ExtensionsChart, "Tipos & Extensões"),
                (DashboardTab::FileAgeChart, "Idade dos Arquivos"),
                (DashboardTab::LargestFiles, "Top 50 Maiores"),
            ];

            for (tab, label) in tabs {
                let selected = self.active_tab == tab;
                let font = if selected {
                    theme::font_semibold(12.0)
                } else {
                    theme::font_ui(12.0)
                };
                let text_w = ui
                    .painter()
                    .layout_no_wrap(label.to_string(), font.clone(), colors::INK_PRIMARY)
                    .size()
                    .x;
                let tab_w = text_w + 20.0;
                let (tab_rect, resp) = ui.allocate_exact_size(Vec2::new(tab_w, 28.0), Sense::click());
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

                if selected {
                    ui.painter().rect_filled(
                        tab_rect,
                        CornerRadius::same(6),
                        colors::BG_ELEVATED,
                    );
                    ui.painter().line_segment(
                        [
                            Pos2::new(tab_rect.min.x + 8.0, tab_rect.max.y - 1.5),
                            Pos2::new(tab_rect.max.x - 8.0, tab_rect.max.y - 1.5),
                        ],
                        Stroke::new(2.0_f32, colors::CYAN),
                    );
                } else if resp.hovered() {
                    ui.painter().rect_filled(
                        tab_rect,
                        CornerRadius::same(6),
                        Color32::from_rgba_unmultiplied(20, 32, 56, 140),
                    );
                }

                let text_col = if selected || resp.hovered() {
                    colors::INK_PRIMARY
                } else {
                    colors::INK_MUTED
                };
                ui.painter().text(
                    Pos2::new(tab_rect.center().x, tab_rect.center().y - 1.0),
                    egui::Align2::CENTER_CENTER,
                    label,
                    font,
                    text_col,
                );

                if resp.clicked() {
                    self.active_tab = tab;
                }
            }
        });

        ui.add_space(6.0);

        match self.active_tab {
            DashboardTab::OverviewDashboard => {
                ui.columns(3, |cols| {
                    self.render_treemap_panel(&mut cols[0]);
                    self.render_extensions_mini_chart(&mut cols[1]);
                    self.render_age_mini_chart(&mut cols[2]);
                });
            }
            DashboardTab::Treemap2D => {
                self.render_treemap_panel(ui);
            }
            DashboardTab::ExtensionsChart => {
                self.render_extensions_full_dashboard(ui);
            }
            DashboardTab::FileAgeChart => {
                self.render_age_full_dashboard(ui);
            }
            DashboardTab::LargestFiles => {
                self.render_largest_files_table(ui);
            }
        }
    }

    fn render_treemap_panel(&mut self, ui: &mut egui::Ui) {
        let Some(root) = &self.report.root_node else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("Execute uma análise para visualizar o Mapa 2D.")
                        .font(theme::font_ui(11.5))
                        .color(colors::INK_MUTED),
                );
            });
            return;
        };

        let mut clicked_path: Option<String> = None;

        egui::Frame::NONE
            .fill(colors::BG_RAIL)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(8, 7))
            .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Mapa de Árvore 2D")
                            .font(theme::font_semibold(11.5))
                            .color(colors::INK_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new("Clique seleciona · Duplo clique abre")
                                .font(theme::font_ui(9.5))
                                .color(colors::INK_MUTED),
                        );
                    });
                });
                ui.add_space(5.0);

                let avail = ui.available_size();
                let canvas_size = Vec2::new(avail.x.max(100.0), (avail.y - 2.0).max(116.0));
                let (rect, response) = ui.allocate_exact_size(canvas_size, Sense::click());

                ui.painter()
                    .rect_filled(rect, CornerRadius::same(6), colors::BG_VOID);

                let cells = compute_treemap_cells(root, rect, root.allocated_size.max(1));
                let pointer_pos = response.hover_pos();
                let mut hovered_cell: Option<&TreemapCell> = None;

                for cell in &cells {
                    let [r, g, b, _] = cell.color.to_array();
                    let is_selected = self.selected_node_path.as_deref() == Some(cell.path.as_str());
                    let is_hovered = pointer_pos.map_or(false, |p| cell.rect.contains(p));
                    if is_hovered {
                        hovered_cell = Some(cell);
                    }

                    let alpha = if cell.is_group {
                        120
                    } else if is_hovered || is_selected {
                        220
                    } else {
                        178
                    };
                    let fill_col = Color32::from_rgba_unmultiplied(r, g, b, alpha);
                    let border_col = if is_selected {
                        colors::CYAN_BRIGHT
                    } else if is_hovered {
                        colors::INK_PRIMARY
                    } else {
                        Color32::from_rgba_unmultiplied(r, g, b, 235)
                    };
                    let border_w = if is_selected || is_hovered {
                        1.8
                    } else {
                        TREEMAP_BORDER_WIDTH
                    };

                    ui.painter()
                        .rect_filled(cell.rect, CornerRadius::same(3), fill_col);
                    ui.painter().rect_stroke(
                        cell.rect,
                        CornerRadius::same(3),
                        Stroke::new(border_w, border_col),
                        StrokeKind::Inside,
                    );

                    if cell.rect.height() > 16.0 {
                        let header_h = if cell.is_group { 18.0 } else { 3.0 };
                        let shine = Rect::from_min_max(
                            cell.rect.min,
                            Pos2::new(
                                cell.rect.max.x,
                                (cell.rect.min.y + header_h).min(cell.rect.max.y),
                            ),
                        );
                        ui.painter().rect_filled(
                            shine,
                            CornerRadius::same(2),
                            Color32::from_rgba_unmultiplied(
                                6,
                                10,
                                19,
                                if cell.is_group { 115 } else { 40 },
                            ),
                        );
                    }

                    if cell.rect.width() >= 48.0 && cell.rect.height() >= TREEMAP_2D_MIN_SIZE {
                        let clipped = ui.painter().with_clip_rect(cell.rect.shrink(3.0));
                        let label_text = if cell.rect.height() >= 36.0 && !cell.is_group {
                            format!(
                                "{}\n{} ({:.1}%)",
                                cell.name,
                                self.unit_mode.format(cell.allocated_size, 1),
                                cell.percent_of_root
                            )
                        } else {
                            format!("{} ({:.0}%)", cell.name, cell.percent_of_root)
                        };
                        clipped.text(
                            Pos2::new(cell.rect.min.x + 5.0, cell.rect.min.y + 3.0),
                            egui::Align2::LEFT_TOP,
                            label_text,
                            theme::font_semibold(10.0),
                            colors::INK_PRIMARY,
                        );
                    }
                }

                if let Some(hc) = hovered_cell {
                    let hc_path = hc.path.clone();
                    let hc_name = hc.name.clone();
                    let hc_alloc = hc.allocated_size;
                    let hc_pct = hc.percent_of_root;
                    let hc_logical = hc.logical_size;
                    let hc_files = hc.file_count;

                    if response.double_clicked() {
                        open_in_explorer(&hc_path);
                    } else if response.clicked() {
                        clicked_path = Some(hc_path);
                    }

                    response
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_ui_at_pointer(|ui| {
                            ui.label(
                                RichText::new(&hc_name)
                                    .font(theme::font_semibold(12.0))
                                    .color(colors::CYAN_BRIGHT),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Alocado: {} ({:.1}%)",
                                    self.unit_mode.format(hc_alloc, self.decimals),
                                    hc_pct
                                ))
                                .font(theme::font_mono(11.0))
                                .color(colors::INK_PRIMARY),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Lógico: {} · {} arquivos",
                                    self.unit_mode.format(hc_logical, self.decimals),
                                    hc_files
                                ))
                                .font(theme::font_mono(10.5))
                                .color(colors::INK_SECONDARY),
                            );
                        });
                }
            });

        if let Some(p) = clicked_path {
            self.selected_node_path = Some(p);
        }
    }

    fn render_extensions_mini_chart(&self, ui: &mut egui::Ui) {
        let total_alloc: u64 = self
            .report
            .extension_stats
            .iter()
            .map(|e| e.allocated_size)
            .sum::<u64>()
            .max(1);

        egui::Frame::NONE
            .fill(colors::BG_RAIL)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(10, 7))
            .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Tipos de Arquivo")
                        .font(theme::font_semibold(11.5))
                        .color(colors::INK_PRIMARY),
                );
                ui.add_space(5.0);

                if self.report.extension_stats.is_empty() {
                    ui.label(
                        RichText::new("Sem dados de extensões")
                            .font(theme::font_ui(11.0))
                            .color(colors::INK_MUTED),
                    );
                    return;
                }

                let bar_w = ui.available_width().max(80.0);
                let (stack_rect, _) =
                    ui.allocate_exact_size(Vec2::new(bar_w, 12.0), Sense::hover());
                ui.painter()
                    .rect_filled(stack_rect, CornerRadius::same(4), colors::BG_ELEVATED);
                let mut cur_x = stack_rect.min.x;
                for (idx, stat) in self.report.extension_stats.iter().enumerate() {
                    let frac = (stat.allocated_size as f32) / (total_alloc as f32);
                    let seg_w = (bar_w * frac).max(if stat.allocated_size > 0 { 2.0 } else { 0.0 });
                    if cur_x + seg_w <= stack_rect.max.x + 1.0 {
                        let seg_rect = Rect::from_min_max(
                            Pos2::new(cur_x, stack_rect.min.y),
                            Pos2::new((cur_x + seg_w).min(stack_rect.max.x), stack_rect.max.y),
                        );
                        ui.painter().rect_filled(
                            seg_rect,
                            CornerRadius::same(2),
                            CHART_PALETTE[idx % CHART_PALETTE.len()],
                        );
                        cur_x += seg_w;
                    }
                }

                ui.add_space(7.0);

                for (idx, stat) in self.report.extension_stats.iter().take(6).enumerate() {
                    let pct = (stat.allocated_size as f64 / total_alloc as f64) * 100.0;
                    let col = CHART_PALETTE[idx % CHART_PALETTE.len()];
                    ui.horizontal(|ui| {
                        let (dot_r, _) =
                            ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                        ui.painter()
                            .rect_filled(dot_r, CornerRadius::same(2), col);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&stat.category)
                                    .font(theme::font_ui(10.5))
                                    .color(colors::INK_SECONDARY),
                            )
                            .truncate(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} ({:.1}%)",
                                    self.unit_mode.format(stat.allocated_size, 1),
                                    pct
                                ))
                                .font(theme::font_mono(10.0))
                                .color(colors::INK_PRIMARY),
                            );
                        });
                    });
                }
            });
    }

    fn render_age_mini_chart(&self, ui: &mut egui::Ui) {
        let max_bucket_alloc = self
            .report
            .age_buckets
            .iter()
            .map(|b| b.allocated_size)
            .max()
            .unwrap_or(1)
            .max(1);

        egui::Frame::NONE
            .fill(colors::BG_RAIL)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(10, 7))
            .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Idade dos Arquivos (1d–730d)")
                        .font(theme::font_semibold(11.5))
                        .color(colors::INK_PRIMARY),
                );
                ui.add_space(5.0);

                if self.report.age_buckets.is_empty() {
                    ui.label(
                        RichText::new("Sem dados de idade")
                            .font(theme::font_ui(11.0))
                            .color(colors::INK_MUTED),
                    );
                    return;
                }

                for (idx, bucket) in self.report.age_buckets.iter().enumerate() {
                    let ratio = (bucket.allocated_size as f32) / (max_bucket_alloc as f32);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [102.0, 15.0],
                            egui::Label::new(
                                RichText::new(&bucket.label)
                                    .font(theme::font_ui(10.0))
                                    .color(colors::INK_SECONDARY),
                            ),
                        );

                        let avail_w = (ui.available_width() - 92.0).max(24.0);
                        let (bar_bg, _) =
                            ui.allocate_exact_size(Vec2::new(avail_w, 8.0), Sense::hover());
                        ui.painter()
                            .rect_filled(bar_bg, CornerRadius::same(3), colors::BG_ELEVATED);
                        let fill_w = (avail_w * ratio).max(if bucket.allocated_size > 0 {
                            3.0
                        } else {
                            0.0
                        });
                        if fill_w > 0.0 {
                            let fill_r = Rect::from_min_max(
                                bar_bg.min,
                                Pos2::new(bar_bg.min.x + fill_w, bar_bg.max.y),
                            );
                            ui.painter().rect_filled(
                                fill_r,
                                CornerRadius::same(3),
                                CHART_PALETTE[(idx + 2) % CHART_PALETTE.len()],
                            );
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} ({})",
                                    self.unit_mode.format(bucket.allocated_size, 1),
                                    bucket.file_count
                                ))
                                .font(theme::font_mono(9.8))
                                .color(colors::INK_PRIMARY),
                            );
                        });
                    });
                }
            });
    }

    fn render_extensions_full_dashboard(&self, ui: &mut egui::Ui) {
        let total_alloc: u64 = self
            .report
            .extension_stats
            .iter()
            .map(|e| e.allocated_size)
            .sum::<u64>()
            .max(1);

        egui::ScrollArea::vertical()
            .id_salt("ext_full_scroll")
            .show(ui, |ui| {
                for (idx, stat) in self.report.extension_stats.iter().enumerate() {
                    let pct = (stat.allocated_size as f64 / total_alloc as f64) * 100.0;
                    let col = CHART_PALETTE[idx % CHART_PALETTE.len()];
                    egui::Frame::NONE
                        .fill(colors::BG_RAIL)
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(egui::Margin::symmetric(12, 7))
                        .stroke(Stroke::new(1.0_f32, colors::BORDER_SUBTLE))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                                ui.painter().rect_filled(r, CornerRadius::same(3), col);
                                ui.add_sized(
                                    [260.0, 18.0],
                                    egui::Label::new(
                                        RichText::new(&stat.category)
                                            .font(theme::font_semibold(12.0))
                                            .color(colors::INK_PRIMARY),
                                    ),
                                );
                                ui.add_sized(
                                    [200.0, 18.0],
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "Principais: {}",
                                            stat.extensions_summary
                                        ))
                                        .font(theme::font_mono(10.5))
                                        .color(colors::INK_MUTED),
                                    ),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} ({:.1}%) · {} arqs",
                                                self.unit_mode
                                                    .format(stat.allocated_size, self.decimals),
                                                pct,
                                                stat.count
                                            ))
                                            .font(theme::font_mono(11.5))
                                            .color(colors::CYAN_BRIGHT),
                                        );
                                    },
                                );
                            });
                        });
                    ui.add_space(4.0);
                }
            });
    }

    fn render_age_full_dashboard(&self, ui: &mut egui::Ui) {
        let total_alloc: u64 = self
            .report
            .age_buckets
            .iter()
            .map(|b| b.allocated_size)
            .sum::<u64>()
            .max(1);

        egui::ScrollArea::vertical()
            .id_salt("age_full_scroll")
            .show(ui, |ui| {
                for (idx, b) in self.report.age_buckets.iter().enumerate() {
                    let pct = (b.allocated_size as f64 / total_alloc as f64) * 100.0;
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [190.0, 20.0],
                            egui::Label::new(
                                RichText::new(&b.label)
                                    .font(theme::font_semibold(11.5))
                                    .color(colors::INK_PRIMARY),
                            ),
                        );
                        let bar_w = (ui.available_width() - 220.0).max(80.0);
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(bar_w, 12.0), Sense::hover());
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(4), colors::BG_ELEVATED);
                        let fill_w = (bar_w * (pct as f32 / 100.0)).max(if b.allocated_size > 0 {
                            4.0
                        } else {
                            0.0
                        });
                        if fill_w > 0.0 {
                            ui.painter().rect_filled(
                                Rect::from_min_max(
                                    rect.min,
                                    Pos2::new(rect.min.x + fill_w, rect.max.y),
                                ),
                                CornerRadius::same(4),
                                CHART_PALETTE[idx % CHART_PALETTE.len()],
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} ({:.1}%) · {} arqs",
                                    self.unit_mode.format(b.allocated_size, self.decimals),
                                    pct,
                                    b.file_count
                                ))
                                .font(theme::font_mono(11.0))
                                .color(colors::INK_SECONDARY),
                            );
                        });
                    });
                    ui.add_space(5.0);
                }
            });
    }

    fn render_largest_files_table(&self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("largest_files_scroll")
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (idx, f) in self.report.top_files.iter().enumerate() {
                    let row_w = ui.available_width();
                    let (row_rect, resp) =
                        ui.allocate_exact_size(Vec2::new(row_w, 24.0), Sense::click());
                    let resp = resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("{}\nDuplo clique: mostrar no Explorer", f.path));

                    let bg = if resp.hovered() {
                        colors::BG_ELEVATED
                    } else if idx % 2 == 1 {
                        colors::BG_ROW_ALT
                    } else {
                        colors::BG_RAIL
                    };
                    ui.painter()
                        .rect_filled(row_rect, CornerRadius::same(5), bg);

                    let p = ui.painter();
                    let cy = row_rect.center().y;
                    p.text(
                        Pos2::new(row_rect.min.x + 10.0, cy),
                        egui::Align2::LEFT_CENTER,
                        format!("#{:02}", idx + 1),
                        theme::font_mono(10.5),
                        colors::INK_MUTED,
                    );

                    let name_start = row_rect.min.x + 44.0;
                    let name_end = name_start + (row_w * 0.28).clamp(140.0, 240.0);
                    let name_clip = Rect::from_min_max(
                        Pos2::new(name_start, row_rect.min.y),
                        Pos2::new(name_end, row_rect.max.y),
                    );
                    p.with_clip_rect(name_clip).text(
                        Pos2::new(name_start, cy),
                        egui::Align2::LEFT_CENTER,
                        &f.name,
                        theme::font_semibold(11.5),
                        colors::INK_PRIMARY,
                    );

                    let size_x = name_end + 86.0;
                    p.text(
                        Pos2::new(size_x, cy),
                        egui::Align2::RIGHT_CENTER,
                        self.unit_mode.format(f.allocated_size, self.decimals),
                        theme::font_mono(11.5),
                        colors::CYAN_BRIGHT,
                    );

                    let age_x = size_x + 18.0;
                    p.text(
                        Pos2::new(age_x, cy),
                        egui::Align2::LEFT_CENTER,
                        format!("{}d", f.age_days),
                        theme::font_mono(10.5),
                        colors::INK_MUTED,
                    );

                    let path_x = age_x + 48.0;
                    let path_clip = Rect::from_min_max(
                        Pos2::new(path_x, row_rect.min.y),
                        Pos2::new(row_rect.max.x - 10.0, row_rect.max.y),
                    );
                    if path_clip.width() > 20.0 {
                        p.with_clip_rect(path_clip).text(
                            Pos2::new(path_x, cy),
                            egui::Align2::LEFT_CENTER,
                            &f.path,
                            theme::font_mono(10.0),
                            colors::INK_MUTED,
                        );
                    }

                    if resp.double_clicked() {
                        select_in_explorer(&f.path);
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Mostrar no Explorer").clicked() {
                            select_in_explorer(&f.path);
                            ui.close();
                        }
                    });
                }
            });
    }
}

fn select_in_explorer(path: &str) {
    use std::os::windows::process::CommandExt;
    // ponytail: raw_arg evita o quoting do std, que o explorer não entende em "/select,".
    let _ = std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path))
        .spawn();
}

fn open_in_explorer(path: &str) {
    // ponytail: explorer.exe é Windows-only (o app já é); retorna exit 1 mesmo com sucesso, ignorado.
    let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
}

#[allow(clippy::too_many_arguments)]
fn render_tree_node_row(
    ui: &mut egui::Ui,
    node: &mut DirNode,
    parent_alloc: u64,
    unit_mode: SizeUnitMode,
    decimals: usize,
    scale: f32,
    filter_lower: &str,
    selected_path: &Option<String>,
    clicked_select: &mut Option<String>,
    row_index: &mut usize,
) {
    let matches_filter =
        filter_lower.is_empty() || node.name.to_lowercase().contains(filter_lower);

    if matches_filter || node.depth == 0 {
        let pct_of_parent = if node.depth == 0 {
            100.0
        } else if parent_alloc > 0 {
            ((node.allocated_size as f64) / (parent_alloc as f64) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };

        let is_hotspot = pct_of_parent >= BOLD_FACTOR;
        let is_selected = selected_path.as_deref() == Some(node.path.as_str());

        let (row_rect, row_resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), LINE_HEIGHT), Sense::click());
        let row_resp = row_resp.on_hover_cursor(CursorIcon::PointingHand);

        let bg_fill = if is_selected {
            colors::BG_SELECTED
        } else if row_resp.hovered() {
            colors::BG_ELEVATED
        } else if *row_index % 2 == 1 {
            colors::BG_ROW_ALT
        } else {
            colors::BG_SURFACE
        };
        *row_index += 1;

        ui.painter().rect_filled(row_rect, CornerRadius::ZERO, bg_fill);

        // Selected left luminous indicator
        if is_selected {
            ui.painter().rect_filled(
                Rect::from_min_max(
                    row_rect.min,
                    Pos2::new(row_rect.min.x + 2.5, row_rect.max.y),
                ),
                CornerRadius::ZERO,
                colors::CYAN,
            );
        }

        // Subtle hierarchy guide hairlines
        for d in 1..=node.depth {
            let gx = row_rect.min.x + 8.0 + ((d - 1) as f32) * 16.0 + 4.5;
            ui.painter().line_segment(
                [Pos2::new(gx, row_rect.min.y), Pos2::new(gx, row_rect.max.y)],
                Stroke::new(1.0_f32, colors::BORDER_SUBTLE),
            );
        }

        let name_col_w = COL_NAME_WIDTH * scale;
        let bar_max_w = (name_col_w - 28.0).max(40.0);
        let bar_w = (bar_max_w * (pct_of_parent as f32 / 100.0)).max(if node.allocated_size > 0 {
            4.0
        } else {
            0.0
        });
        if bar_w > 0.0 {
            let indent = (node.depth as f32) * 16.0 + 8.0;
            let bar_start_x = (row_rect.min.x + indent).min(row_rect.min.x + name_col_w - 10.0);
            let bar_end_x = (bar_start_x + bar_w).min(row_rect.min.x + name_col_w - 6.0);
            if bar_end_x > bar_start_x {
                let ind_rect = Rect::from_min_max(
                    Pos2::new(bar_start_x, row_rect.min.y + 4.0),
                    Pos2::new(bar_end_x, row_rect.max.y - 4.0),
                );
                let (fill_col, edge_col) = if is_hotspot {
                    (
                        Color32::from_rgba_unmultiplied(245, 158, 11, 28),
                        colors::AMBER,
                    )
                } else {
                    (
                        Color32::from_rgba_unmultiplied(34, 211, 238, 22),
                        colors::CYAN,
                    )
                };
                ui.painter()
                    .rect_filled(ind_rect, CornerRadius::same(3), fill_col);
                // Crisp 1.5px bottom bioluminescent edge
                ui.painter().line_segment(
                    [
                        Pos2::new(ind_rect.min.x + 1.0, ind_rect.max.y),
                        Pos2::new(ind_rect.max.x - 1.0, ind_rect.max.y),
                    ],
                    Stroke::new(1.5_f32, edge_col),
                );
            }
        }

        // Row bottom hairline
        ui.painter().line_segment(
            [
                Pos2::new(row_rect.min.x, row_rect.max.y),
                Pos2::new(row_rect.max.x, row_rect.max.y),
            ],
            Stroke::new(0.5_f32, colors::BORDER_SUBTLE),
        );

        let text_color = if is_selected {
            colors::INK_PRIMARY
        } else if is_hotspot {
            colors::INK_PRIMARY
        } else {
            colors::INK_SECONDARY
        };
        let name_font = if is_hotspot {
            theme::font_semibold(12.0)
        } else {
            theme::font_ui(11.5)
        };

        let indent_x = row_rect.min.x + 8.0 + (node.depth as f32) * 16.0;
        let center_y = row_rect.center().y;

        let has_children = !node.children.is_empty();
        if has_children {
            theme::paint_chevron(
                ui.painter(),
                Pos2::new(indent_x + 4.5, center_y),
                node.expanded,
                if is_selected {
                    colors::CYAN
                } else {
                    colors::INK_MUTED
                },
            );
        }

        theme::paint_folder_icon(
            ui.painter(),
            Pos2::new(indent_x + 18.0, center_y),
            is_hotspot && node.depth > 0,
            is_selected,
        );

        let name_clip = Rect::from_min_max(
            Pos2::new(indent_x + 29.0, row_rect.min.y),
            Pos2::new(row_rect.min.x + name_col_w - 6.0, row_rect.max.y),
        );
        ui.painter().with_clip_rect(name_clip).text(
            Pos2::new(indent_x + 29.0, center_y),
            egui::Align2::LEFT_CENTER,
            &node.name,
            name_font,
            text_color,
        );

        let mut col_x = row_rect.min.x + 8.0 + name_col_w;
        let col_values = [
            (
                unit_mode.format(node.logical_size, decimals),
                COL_SIZE_WIDTH * scale,
                text_color,
                true,
            ),
            (
                unit_mode.format(node.allocated_size, decimals),
                COL_ALLOCATED_WIDTH * scale,
                colors::CYAN_BRIGHT,
                true,
            ),
            (
                format!("{}", node.file_count),
                COL_FILES_WIDTH * scale,
                text_color,
                true,
            ),
            (
                format!("{}", node.folder_count),
                COL_FOLDERS_WIDTH * scale,
                text_color,
                true,
            ),
            (
                format!("{:.1}%", pct_of_parent),
                COL_PERCENT_PARENT_WIDTH * scale,
                if is_hotspot {
                    colors::AMBER
                } else {
                    colors::INK_SECONDARY
                },
                true,
            ),
            (
                node.modified_string(),
                COL_LAST_MODIFIED_WIDTH * scale,
                colors::INK_MUTED,
                false,
            ),
        ];

        for (val_str, col_w, col_color, right_align) in col_values {
            if right_align {
                ui.painter().text(
                    Pos2::new(col_x + col_w - 6.0, center_y),
                    egui::Align2::RIGHT_CENTER,
                    val_str,
                    theme::font_mono(11.0),
                    col_color,
                );
            } else {
                ui.painter().text(
                    Pos2::new(col_x + 12.0, center_y),
                    egui::Align2::LEFT_CENTER,
                    val_str,
                    theme::font_mono(10.5),
                    col_color,
                );
            }
            col_x += col_w;
        }

        if row_resp.double_clicked() {
            open_in_explorer(&node.path);
        } else if row_resp.clicked() {
            if has_children {
                node.expanded = !node.expanded;
            }
            *clicked_select = Some(node.path.clone());
        }
        row_resp
            .on_hover_text("Duplo clique: abrir no Explorer")
            .context_menu(|ui| {
                if ui.button("Abrir no Explorer").clicked() {
                    open_in_explorer(&node.path);
                    ui.close();
                }
            });
    }

    if node.expanded {
        let my_alloc = node.allocated_size.max(1);
        for child in &mut node.children {
            render_tree_node_row(
                ui,
                child,
                my_alloc,
                unit_mode,
                decimals,
                scale,
                filter_lower,
                selected_path,
                clicked_select,
                row_index,
            );
        }
    }
}

fn render_fallback_png(w: u32, h: u32) -> image::RgbaImage {
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([6, 10, 19, 255]));
    for y in 0..48.min(h) {
        for x in 0..w {
            img.put_pixel(x, y, image::Rgba([14, 22, 40, 255]));
        }
    }
    for y in 48..50.min(h) {
        for x in 0..w {
            img.put_pixel(x, y, image::Rgba([34, 211, 238, 255]));
        }
    }
    img
}

fn load_app_icon() -> egui::IconData {
    const RGBA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon_64.rgba"));
    egui::IconData {
        rgba: RGBA.to_vec(),
        width: 64,
        height: 64,
    }
}

fn main() -> eframe::Result<()> {
    let mut screenshot_target: Option<PathBuf> = None;
    let mut initial_scan_path: Option<PathBuf> = None;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            screenshot_target = Some(PathBuf::from(&args[i + 1]));
            i += 2;
        } else if let Some(rest) = args[i].strip_prefix("--screenshot=") {
            screenshot_target = Some(PathBuf::from(rest));
            i += 1;
        } else if !args[i].starts_with('-') && initial_scan_path.is_none() {
            initial_scan_path = Some(PathBuf::from(&args[i]));
            i += 1;
        } else {
            i += 1;
        }
    }

    let viewport = egui::ViewportBuilder::default()
        .with_title("DiskLens — Telemetria de Armazenamento & Dashboards")
        .with_inner_size([CLIENT_WIDTH, CLIENT_HEIGHT])
        .with_min_inner_size([MIN_WIDTH, MIN_HEIGHT])
        .with_icon(load_app_icon());

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "DiskLens",
        native_options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx);
            theme::apply_theme(&cc.egui_ctx);
            Ok(Box::new(DiskAnalyzerApp::new(
                screenshot_target,
                initial_scan_path,
            )))
        }),
    )
}
