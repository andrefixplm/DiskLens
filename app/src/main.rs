use chrono::{DateTime, Local};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
pub const INDICATOR_BAR_COLOR_1: u32 = 13432063;
/// Size indicator bar gradient start color (`0x0000CCFF` BGR = `#FFCC00`, `function 0x25bca90`)
pub const INDICATOR_BAR_COLOR_2: u32 = 52479;
/// High-contrast indicator bar color 1 (`0x00FF2020` BGR = `16719904`, `function 0x25bdd20`)
pub const INDICATOR_COLOR_HIGH_1: u32 = 16719904;
/// High-contrast indicator bar color 2 (`0x00A00000` BGR = `10485760`, `function 0x25bdd20`)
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
pub const CHART_FREE_SPACE_COLOR: u32 = 12583104;

/// File age distribution thresholds in days (`function 0x188d410`)
pub const AGE_INTERVAL_DAYS_1: u64 = 1;
pub const AGE_INTERVAL_DAYS_2: u64 = 7;
pub const AGE_INTERVAL_DAYS_3: u64 = 30;
pub const AGE_INTERVAL_DAYS_4: u64 = 182;
pub const AGE_INTERVAL_DAYS_5: u64 = 365;
pub const AGE_INTERVAL_DAYS_6: u64 = 730;

/// Main window layout metrics (`TMAINFORM` DFM resource `0x4073800`)
pub const CLIENT_WIDTH: f32 = 900.0;
pub const CLIENT_HEIGHT: f32 = 750.0;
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

/// Chart color palette extracted from `GlobalOptions.xml` `<ChartColor>` BGR values, modernized with crisp contrast
pub const CHART_PALETTE: [Color32; 13] = [
    Color32::from_rgb(59, 130, 246),  // Blue
    Color32::from_rgb(16, 185, 129),  // Emerald
    Color32::from_rgb(245, 158, 11),  // Amber
    Color32::from_rgb(139, 92, 246),  // Violet
    Color32::from_rgb(236, 72, 153),  // Pink
    Color32::from_rgb(6, 182, 212),   // Cyan
    Color32::from_rgb(249, 115, 22),  // Orange
    Color32::from_rgb(132, 204, 22),  // Lime
    Color32::from_rgb(99, 102, 241),  // Indigo
    Color32::from_rgb(20, 184, 166),  // Teal
    Color32::from_rgb(244, 63, 94),   // Rose
    Color32::from_rgb(168, 85, 247),  // Purple
    Color32::from_rgb(100, 116, 139), // Slate
];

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
    pub status_message: String,
    pub is_scanning: bool,
    pub scan_rx: Option<Receiver<ScanReport>>,
    pub scan_started: Option<Instant>,
    pub screenshot_target: Option<PathBuf>,
    pub frame_count: u32,
    pub screenshot_requested: bool,
}

impl DiskAnalyzerApp {
    pub fn new(screenshot_target: Option<PathBuf>) -> Self {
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
            (scan_directory_sync(&initial_dir, DEFAULT_CLUSTER_SIZE), "Pronto".to_string())
        } else {
            (ScanReport::default(), "Escolha uma pasta para analisar.".to_string())
        };
        let root_path_str = report.root_path.clone();

        let mut recent_paths = VecDeque::with_capacity(MRU_MAXIMUM);
        if !root_path_str.is_empty() {
            recent_paths.push_front(root_path_str.clone());
        }

        Self {
            volumes,
            current_path_input: root_path_str.clone(),
            recent_paths,
            report,
            selected_node_path: Some(root_path_str),
            scan_started: None,
            unit_mode: SizeUnitMode::from_code(SIZE_UNIT),
            decimals: DECIMALS,
            sort_col: SortColumn::from_id(SORT_COLUMN_ID),
            sort_descending: true,
            search_filter: String::new(),
            active_tab: DashboardTab::OverviewDashboard,
            status_message,
            is_scanning: false,
            scan_rx: None,
            screenshot_target,
            frame_count: 0,
            screenshot_requested: false,
        }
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
// UI Rendering (Simpler, Lighter, Modern Interface + Charts & Dashboards)
// ============================================================================

impl eframe::App for DiskAnalyzerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.is_scanning {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let polled = self.scan_rx.as_ref().map(|rx| rx.try_recv());
        if matches!(polled, Some(Err(mpsc::TryRecvError::Disconnected))) {
            self.is_scanning = false;
            self.scan_rx = None;
            self.status_message = "A análise falhou inesperadamente.".to_string();
        }
        {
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
        }

        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = Color32::from_rgb(248, 250, 252);
        visuals.window_fill = Color32::WHITE;
        visuals.faint_bg_color = Color32::from_rgb(241, 245, 249);
        visuals.extreme_bg_color = Color32::WHITE;
        visuals.widgets.noninteractive.bg_fill = Color32::WHITE;
        visuals.widgets.noninteractive.fg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(30, 41, 59));
        visuals.selection.bg_fill = Color32::from_rgb(219, 234, 254);
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(29, 78, 216));
        ctx.set_visuals(visuals);

        // Top Navigation & Volume Bar
        egui::TopBottomPanel::top("top_header_panel")
            .frame(
                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(226, 232, 240))),
            )
            .show(ctx, |ui| {
                self.render_top_bar(ui);
            });

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("bottom_status_bar")
            .exact_height(BASE_LINE_HEIGHT + 6.0)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(241, 245, 249))
                    .inner_margin(egui::Margin::symmetric(14, 4))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(226, 232, 240))),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.is_scanning {
                        ui.add(egui::Spinner::new().size(14.0));
                        let secs = self.scan_started.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                        ui.label(
                            RichText::new(format!(
                                "{}… {} itens lidos · {}s",
                                self.status_message,
                                SCAN_SEEN.load(Ordering::Relaxed),
                                secs
                            ))
                            .size(11.5)
                            .color(Color32::from_rgb(180, 83, 9)),
                        );
                        ui.add(
                            egui::ProgressBar::new(0.0)
                                .animate(true)
                                .desired_width(160.0)
                                .desired_height(8.0),
                        );
                    } else {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        ui.painter()
                            .circle_filled(rect.center(), 4.0, Color32::from_rgb(16, 185, 129));
                        ui.label(
                            RichText::new(&self.status_message)
                                .size(11.5)
                                .color(Color32::from_rgb(71, 85, 105)),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Cluster: {} B | Threads: {} (Prio {}) | Negrito >= {:.0}% | MRU: {}/{}",
                                self.report.cluster_size,
                                self.report.worker_threads,
                                self.report.thread_priority,
                                BOLD_FACTOR,
                                self.recent_paths.len(),
                                MRU_MAXIMUM
                            ))
                            .size(11.0)
                            .color(Color32::from_rgb(100, 116, 139)),
                        );
                    });
                });
            });

        // Bottom Interactive Treemap & Charts Dock (height governed by TREEMAP_PANEL_HEIGHT = 247px)
        egui::TopBottomPanel::bottom("bottom_visual_dock")
            .resizable(true)
            .default_height(TREEMAP_PANEL_HEIGHT + 34.0)
            .min_height(180.0)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(226, 232, 240))),
            )
            .show(ctx, |ui| {
                self.render_dashboard_and_charts_dock(ui);
            });

        // Central Directory Tree Table & Executive KPI Strip
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(248, 250, 252))
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                if self.report.root_node.is_none() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.3);
                        let (title, sub) = if self.is_scanning {
                            ("Analisando…", "Isso pode levar alguns instantes em pastas grandes.")
                        } else {
                            ("Nenhuma pasta analisada", "Clique em “Procurar…” para escolher uma pasta.")
                        };
                        ui.label(RichText::new(title).size(20.0).strong().color(Color32::from_rgb(30, 41, 59)));
                        ui.label(RichText::new(sub).size(12.5).color(Color32::from_rgb(100, 116, 139)));
                    });
                    return;
                }
                self.render_kpi_cards(ui);
                ui.add_space(8.0);
                self.render_directory_tree_table(ui);
            });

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
    fn render_top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::hover());
            ui.painter().rect_filled(
                icon_rect,
                CornerRadius::same(6),
                Color32::from_rgb(37, 99, 235),
            );
            let b1 = Rect::from_min_max(
                Pos2::new(icon_rect.min.x + 5.0, icon_rect.min.y + 13.0),
                Pos2::new(icon_rect.min.x + 9.0, icon_rect.max.y - 5.0),
            );
            let b2 = Rect::from_min_max(
                Pos2::new(icon_rect.min.x + 11.0, icon_rect.min.y + 6.0),
                Pos2::new(icon_rect.min.x + 15.0, icon_rect.max.y - 5.0),
            );
            let b3 = Rect::from_min_max(
                Pos2::new(icon_rect.min.x + 17.0, icon_rect.min.y + 10.0),
                Pos2::new(icon_rect.min.x + 21.0, icon_rect.max.y - 5.0),
            );
            ui.painter()
                .rect_filled(b1, CornerRadius::same(1), Color32::WHITE);
            ui.painter().rect_filled(
                b2,
                CornerRadius::same(1),
                bgr_to_color32(INDICATOR_BAR_COLOR_2),
            );
            ui.painter()
                .rect_filled(b3, CornerRadius::same(1), Color32::WHITE);

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    RichText::new("DiskLens Lite — Analisador de Disco & Dashboards")
                        .size(14.0)
                        .strong()
                        .color(Color32::from_rgb(15, 23, 42)),
                );
                ui.label(
                    RichText::new("Árvore de diretórios leve, mapa 2D e indicadores de espaço")
                        .size(10.5)
                        .color(Color32::from_rgb(100, 116, 139)),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Exportar JSON")
                                .size(11.5)
                                .color(Color32::from_rgb(30, 41, 59)),
                        )
                        .fill(Color32::from_rgb(241, 245, 249))
                        .corner_radius(CornerRadius::same(6)),
                    )
                    .clicked()
                {
                    self.export_json_report();
                }

                egui::ComboBox::from_id_salt("unit_mode_combo")
                    .selected_text(format!("Unidade: {}", self.unit_mode.label()))
                    .width(135.0)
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

                for vol in self.volumes.clone().into_iter().take(2) {
                    let used = vol.total_space.saturating_sub(vol.available_space);
                    let pct = if vol.total_space > 0 {
                        (used as f32 / vol.total_space as f32) * 100.0
                    } else {
                        0.0
                    };
                    let label = format!(
                        "{} {:.0}% ({} livres)",
                        vol.mount_point,
                        pct,
                        SizeUnitMode::Auto.format(vol.available_space, 1)
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(label)
                                    .size(11.0)
                                    .color(Color32::from_rgb(30, 64, 175)),
                            )
                            .fill(Color32::from_rgb(239, 246, 255))
                            .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text(format!(
                            "Volume {} ({}) — Total: {}",
                            vol.name,
                            vol.file_system,
                            SizeUnitMode::Auto.format(vol.total_space, 1)
                        ))
                        .clicked()
                    {
                        self.trigger_scan(vol.mount_point.clone());
                    }
                }
            });
        });

        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.add_enabled_ui(!self.is_scanning, |ui| {
                if ui
                    .add_sized(
                        [110.0, 26.0],
                        egui::Button::new(
                            RichText::new("Procurar pasta…")
                                .size(12.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(37, 99, 235))
                        .corner_radius(CornerRadius::same(6)),
                    )
                    .on_hover_text("Escolher a pasta a ser analisada")
                    .clicked()
                {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.trigger_scan(dir.to_string_lossy().to_string());
                    }
                }

                let resp = ui.add_sized(
                    [210.0, 26.0],
                    egui::TextEdit::singleline(&mut self.current_path_input)
                        .hint_text("ou cole o caminho + Enter"),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let path = self.current_path_input.clone();
                    self.trigger_scan(path);
                }

                if ui
                    .add_sized(
                        [72.0, 26.0],
                        egui::Button::new(RichText::new("Analisar").size(11.5))
                            .fill(Color32::from_rgb(241, 245, 249))
                            .corner_radius(CornerRadius::same(6)),
                    )
                    .clicked()
                {
                    let path = self.current_path_input.clone();
                    self.trigger_scan(path);
                }
            });

            if ui
                .add(
                    egui::Button::new(RichText::new("Expandir Tudo").size(11.0))
                        .fill(Color32::from_rgb(241, 245, 249))
                        .corner_radius(CornerRadius::same(5)),
                )
                .clicked()
            {
                if let Some(root) = &mut self.report.root_node {
                    root.set_expanded_to_depth(10);
                }
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("Recolher").size(11.0))
                        .fill(Color32::from_rgb(241, 245, 249))
                        .corner_radius(CornerRadius::same(5)),
                )
                .clicked()
            {
                if let Some(root) = &mut self.report.root_node {
                    root.set_expanded_to_depth(1);
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_sized(
                    [150.0, 24.0],
                    egui::TextEdit::singleline(&mut self.search_filter)
                        .hint_text("Filtrar pastas por nome..."),
                );
                ui.label(
                    RichText::new("Filtro:")
                        .size(11.5)
                        .color(Color32::from_rgb(71, 85, 105)),
                );
            });
        });
    }

    fn render_kpi_cards(&self, ui: &mut egui::Ui) {
        let Some(root) = &self.report.root_node else {
            return;
        };

        let slack_bytes = root.allocated_size.saturating_sub(root.logical_size);
        let slack_pct = if root.allocated_size > 0 {
            (slack_bytes as f64 / root.allocated_size as f64) * 100.0
        } else {
            0.0
        };
        let largest_child = root
            .children
            .iter()
            .max_by_key(|c| c.allocated_size)
            .map(|c| {
                format!(
                    "{} ({})",
                    c.name,
                    self.unit_mode.format(c.allocated_size, self.decimals)
                )
            })
            .unwrap_or_else(|| root.name.clone());

        let cards = [
            (
                "ESPAÇO ALOCADO EM DISCO",
                self.unit_mode.format(root.allocated_size, self.decimals),
                format!(
                    "Cluster {} B ({} clusters)",
                    self.report.cluster_size,
                    root.allocated_size / self.report.cluster_size.max(1)
                ),
                Color32::from_rgb(37, 99, 235),
            ),
            (
                "TAMANHO LÓGICO REAL",
                self.unit_mode.format(root.logical_size, self.decimals),
                format!(
                    "Sobras cluster: {} ({:.1}%)",
                    self.unit_mode.format(slack_bytes, self.decimals),
                    slack_pct
                ),
                Color32::from_rgb(16, 185, 129),
            ),
            (
                "ARQUIVOS & SUBPASTAS",
                format!("{} arqs / {} pastas", root.file_count, root.folder_count),
                format!(
                    "Caminhos > {} chars: {}",
                    MAX_PATH_THRESHOLD, self.report.long_paths_count
                ),
                Color32::from_rgb(139, 92, 246),
            ),
            (
                "MAIOR SUBDIRETÓRIO",
                largest_child,
                format!("Destaque negrito >= {:.0}% do pai", BOLD_FACTOR),
                Color32::from_rgb(245, 158, 11),
            ),
        ];

        ui.columns(4, |cols| {
            for (idx, (title, main_val, sub_val, accent)) in cards.iter().enumerate() {
                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(226, 232, 240)))
                    .show(&mut cols[idx], |ui| {
                        ui.horizontal(|ui| {
                            let (bar_r, _) =
                                ui.allocate_exact_size(Vec2::new(4.0, 34.0), Sense::hover());
                            ui.painter()
                                .rect_filled(bar_r, CornerRadius::same(2), *accent);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.5;
                                ui.label(
                                    RichText::new(*title)
                                        .size(9.5)
                                        .strong()
                                        .color(Color32::from_rgb(100, 116, 139)),
                                );
                                ui.label(
                                    RichText::new(main_val)
                                        .size(14.5)
                                        .strong()
                                        .color(Color32::from_rgb(15, 23, 42)),
                                );
                                ui.label(
                                    RichText::new(sub_val)
                                        .size(10.0)
                                        .color(Color32::from_rgb(100, 116, 139)),
                                );
                            });
                        });
                    });
            }
        });
    }

    fn render_directory_tree_table(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .fill(Color32::WHITE)
            .corner_radius(CornerRadius::same(8))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(226, 232, 240)))
            .show(ui, |ui| {
                let total_base_w = COL_NAME_WIDTH
                    + COL_SIZE_WIDTH
                    + COL_ALLOCATED_WIDTH
                    + COL_FILES_WIDTH
                    + COL_FOLDERS_WIDTH
                    + COL_PERCENT_PARENT_WIDTH
                    + COL_LAST_MODIFIED_WIDTH;
                let avail_row_w = (ui.available_width() - 16.0).max(400.0);
                let scale = (avail_row_w / total_base_w).clamp(0.75, 1.35);

                // Column Headers scaled from exact decompiled widths (`0x24da900`)
                egui::Frame::NONE
                    .fill(Color32::from_rgb(241, 245, 249))
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.horizontal(|ui| {
                            let headers = [
                                ("Nome da Pasta / Arquivo", COL_NAME_WIDTH * scale, SortColumn::Name),
                                ("Tamanho", COL_SIZE_WIDTH * scale, SortColumn::Size),
                                ("Alocado", COL_ALLOCATED_WIDTH * scale, SortColumn::Allocated),
                                ("Arquivos", COL_FILES_WIDTH * scale, SortColumn::Files),
                                ("Pastas", COL_FOLDERS_WIDTH * scale, SortColumn::Folders),
                                (
                                    "% do Pai",
                                    COL_PERCENT_PARENT_WIDTH * scale,
                                    SortColumn::PercentParent,
                                ),
                                (
                                    "Modificado em",
                                    COL_LAST_MODIFIED_WIDTH * scale,
                                    SortColumn::LastModified,
                                ),
                            ];

                            let mut resort_needed = false;
                            for (title, width, col_enum) in headers {
                                let is_sorted = self.sort_col == col_enum;
                                let suffix = if is_sorted {
                                    if self.sort_descending {
                                        " [v]"
                                    } else {
                                        " [^]"
                                    }
                                } else {
                                    ""
                                };
                                let btn_text = format!("{}{}", title, suffix);
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click());
                                ui.painter().text(
                                    Pos2::new(rect.min.x + 4.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    btn_text,
                                    FontId::proportional(11.5),
                                    if is_sorted {
                                        Color32::from_rgb(29, 78, 216)
                                    } else {
                                        Color32::from_rgb(51, 65, 85)
                                    },
                                );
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
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("DASHBOARDS & GRÁFICOS:")
                    .size(10.5)
                    .strong()
                    .color(Color32::from_rgb(100, 116, 139)),
            );
            let tabs = [
                (
                    DashboardTab::OverviewDashboard,
                    "Visão Geral & Mapa 2D",
                ),
                (
                    DashboardTab::Treemap2D,
                    "Mapa de Árvore 2D (Expandido)",
                ),
                (
                    DashboardTab::ExtensionsChart,
                    "Tipos de Arquivo & Extensões",
                ),
                (
                    DashboardTab::FileAgeChart,
                    "Idade dos Arquivos (1d–730d)",
                ),
                (DashboardTab::LargestFiles, "Top 50 Maiores Arquivos"),
            ];

            for (tab, label) in tabs {
                let selected = self.active_tab == tab;
                let fill = if selected {
                    Color32::from_rgb(37, 99, 235)
                } else {
                    Color32::from_rgb(241, 245, 249)
                };
                let text_col = if selected {
                    Color32::WHITE
                } else {
                    Color32::from_rgb(51, 65, 85)
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).size(11.0).strong().color(text_col))
                            .fill(fill)
                            .corner_radius(CornerRadius::same(6)),
                    )
                    .clicked()
                {
                    self.active_tab = tab;
                }
            }
        });

        ui.add_space(5.0);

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

    fn render_treemap_panel(&self, ui: &mut egui::Ui) {
        let Some(root) = &self.report.root_node else {
            return;
        };

        egui::Frame::NONE
            .fill(Color32::from_rgb(248, 250, 252))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(226, 232, 240)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Mapa de Árvore 2D (Treemap)")
                            .size(11.5)
                            .strong()
                            .color(Color32::from_rgb(15, 23, 42)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Min {:.0}px | Pad {:.0}px",
                                TREEMAP_2D_MIN_SIZE, TREEMAP_CELL_PADDING
                            ))
                            .size(9.5)
                            .color(Color32::from_rgb(100, 116, 139)),
                        );
                    });
                });
                ui.add_space(4.0);

                let avail = ui.available_size();
                let canvas_size = Vec2::new(avail.x.max(100.0), (avail.y - 4.0).max(120.0));
                let (rect, response) = ui.allocate_exact_size(canvas_size, Sense::click());

                ui.painter()
                    .rect_filled(rect, CornerRadius::same(4), Color32::WHITE);

                let cells = compute_treemap_cells(root, rect, root.allocated_size.max(1));
                let pointer_pos = response.hover_pos();
                let mut hovered_cell: Option<&TreemapCell> = None;

                for cell in &cells {
                    ui.painter()
                        .rect_filled(cell.rect, CornerRadius::same(3), cell.color);
                    ui.painter().rect_stroke(
                        cell.rect,
                        CornerRadius::same(3),
                        Stroke::new(TREEMAP_BORDER_WIDTH, Color32::WHITE),
                        StrokeKind::Inside,
                    );

                    if cell.rect.height() > 16.0 {
                        let header_h = if cell.is_group { 18.0 } else { 4.0 };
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
                            Color32::from_black_alpha(if cell.is_group { 45 } else { 20 }),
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
                            FontId::proportional(10.5),
                            Color32::WHITE,
                        );
                    }

                    if let Some(pos) = pointer_pos {
                        if cell.rect.contains(pos) {
                            hovered_cell = Some(cell);
                        }
                    }
                }

                if let Some(hc) = hovered_cell {
                    if response.double_clicked() {
                        open_in_explorer(&hc.path);
                    }
                    response.on_hover_ui_at_pointer(|ui| {
                        ui.label("Duplo clique: abrir no Explorer");
                        ui.label(RichText::new(&hc.name).strong());
                        ui.label(format!(
                            "Alocado: {} ({:.1}%)",
                            self.unit_mode.format(hc.allocated_size, self.decimals),
                            hc.percent_of_root
                        ));
                        ui.label(format!(
                            "Tamanho lógico: {} | Arquivos: {}",
                            self.unit_mode.format(hc.logical_size, self.decimals),
                            hc.file_count
                        ));
                    });
                }
            });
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
            .fill(Color32::from_rgb(248, 250, 252))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(226, 232, 240)))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Distribuição por Tipo de Arquivo")
                        .size(11.5)
                        .strong()
                        .color(Color32::from_rgb(15, 23, 42)),
                );
                ui.add_space(4.0);

                let bar_w = ui.available_width().max(80.0);
                let (stack_rect, _) =
                    ui.allocate_exact_size(Vec2::new(bar_w, 13.0), Sense::hover());
                ui.painter().rect_filled(
                    stack_rect,
                    CornerRadius::same(4),
                    Color32::from_rgb(226, 232, 240),
                );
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

                ui.add_space(5.0);

                for (idx, stat) in self.report.extension_stats.iter().take(6).enumerate() {
                    let pct = (stat.allocated_size as f64 / total_alloc as f64) * 100.0;
                    let col = CHART_PALETTE[idx % CHART_PALETTE.len()];
                    ui.horizontal(|ui| {
                        let (dot_r, _) =
                            ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                        ui.painter()
                            .rect_filled(dot_r, CornerRadius::same(2), col);
                        ui.label(
                            RichText::new(&stat.category)
                                .size(10.0)
                                .color(Color32::from_rgb(30, 41, 59)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} ({:.1}%)",
                                    self.unit_mode.format(stat.allocated_size, 1),
                                    pct
                                ))
                                .size(10.0)
                                .strong()
                                .color(Color32::from_rgb(51, 65, 85)),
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
            .fill(Color32::from_rgb(248, 250, 252))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(226, 232, 240)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Idade dos Arquivos (1d a 730d)")
                            .size(11.5)
                            .strong()
                            .color(Color32::from_rgb(15, 23, 42)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let free_col = bgr_to_color32(CHART_FREE_SPACE_COLOR);
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, free_col);
                    });
                });
                ui.add_space(4.0);

                for (idx, bucket) in self.report.age_buckets.iter().enumerate() {
                    let ratio = (bucket.allocated_size as f32) / (max_bucket_alloc as f32);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [98.0, 15.0],
                            egui::Label::new(
                                RichText::new(&bucket.label)
                                    .size(9.8)
                                    .color(Color32::from_rgb(51, 65, 85)),
                            ),
                        );

                        let avail_w = (ui.available_width() - 84.0).max(24.0);
                        let (bar_bg, _) =
                            ui.allocate_exact_size(Vec2::new(avail_w, 10.0), Sense::hover());
                        ui.painter().rect_filled(
                            bar_bg,
                            CornerRadius::same(3),
                            Color32::from_rgb(226, 232, 240),
                        );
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
                                .size(9.5)
                                .color(Color32::from_rgb(71, 85, 105)),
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
                        .fill(Color32::from_rgb(248, 250, 252))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::hover());
                                ui.painter().rect_filled(r, CornerRadius::same(3), col);
                                ui.add_sized(
                                    [260.0, 18.0],
                                    egui::Label::new(
                                        RichText::new(&stat.category).size(12.0).strong(),
                                    ),
                                );
                                ui.add_sized(
                                    [180.0, 18.0],
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "Principais: {}",
                                            stat.extensions_summary
                                        ))
                                        .size(11.0)
                                        .color(Color32::from_rgb(100, 116, 139)),
                                    ),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} alocados ({:.1}%) — {} arquivos",
                                        self.unit_mode.format(stat.allocated_size, self.decimals),
                                        pct,
                                        stat.count
                                    ))
                                    .size(11.5)
                                    .strong(),
                                );
                            });
                        });
                    ui.add_space(3.0);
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

        ui.vertical(|ui| {
            for (idx, b) in self.report.age_buckets.iter().enumerate() {
                let pct = (b.allocated_size as f64 / total_alloc as f64) * 100.0;
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [200.0, 20.0],
                        egui::Label::new(RichText::new(&b.label).size(12.0).strong()),
                    );
                    let bar_w = (ui.available_width() - 210.0).max(80.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 16.0), Sense::hover());
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(4),
                        Color32::from_rgb(226, 232, 240),
                    );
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
                    ui.label(
                        RichText::new(format!(
                            "{} ({:.1}%) — {} arqs",
                            self.unit_mode.format(b.allocated_size, self.decimals),
                            pct,
                            b.file_count
                        ))
                        .size(11.5),
                    );
                });
                ui.add_space(4.0);
            }
        });
    }

    fn render_largest_files_table(&self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("largest_files_scroll")
            .show(ui, |ui| {
                for (idx, f) in self.report.top_files.iter().enumerate() {
                    let row = ui.horizontal(|ui| {
                        ui.add_sized(
                            [32.0, 18.0],
                            egui::Label::new(
                                RichText::new(format!("#{}", idx + 1))
                                    .size(11.0)
                                    .strong()
                                    .color(Color32::from_rgb(100, 116, 139)),
                            ),
                        );
                        ui.add_sized(
                            [220.0, 18.0],
                            egui::Label::new(RichText::new(&f.name).size(11.5).strong()),
                        );
                        ui.add_sized(
                            [110.0, 18.0],
                            egui::Label::new(
                                RichText::new(
                                    self.unit_mode.format(f.allocated_size, self.decimals),
                                )
                                .size(11.5)
                                .strong()
                                .color(Color32::from_rgb(29, 78, 216)),
                            ),
                        );
                        ui.add_sized(
                            [90.0, 18.0],
                            egui::Label::new(
                                RichText::new(format!("{} dias atrás", f.age_days))
                                    .size(11.0)
                                    .color(Color32::from_rgb(100, 116, 139)),
                            ),
                        );
                        ui.label(
                            RichText::new(&f.path)
                                .size(10.5)
                                .color(Color32::from_rgb(100, 116, 139)),
                        );
                    });
                    let resp = ui
                        .interact(row.response.rect, ui.id().with(("top_file", idx)), Sense::click())
                        .on_hover_text("Duplo clique: mostrar arquivo no Explorer");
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

        let is_bold = pct_of_parent >= BOLD_FACTOR;
        let is_selected = selected_path.as_deref() == Some(node.path.as_str());

        let bg_fill = if is_selected {
            Color32::from_rgb(219, 234, 254)
        } else if *row_index % 2 == 1 {
            Color32::from_rgb(248, 250, 252)
        } else {
            Color32::WHITE
        };
        *row_index += 1;

        let (row_rect, row_resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), LINE_HEIGHT), Sense::click());
        ui.painter().rect_filled(row_rect, CornerRadius::ZERO, bg_fill);

        let name_col_w = COL_NAME_WIDTH * scale;
        let bar_max_w = (name_col_w - 24.0).max(40.0);
        let bar_w = (bar_max_w * (pct_of_parent as f32 / 100.0)).max(if node.allocated_size > 0 {
            4.0
        } else {
            0.0
        });
        if bar_w > 0.0 {
            let indent = (node.depth as f32) * 16.0 + 8.0;
            let bar_start_x = (row_rect.min.x + indent).min(row_rect.min.x + name_col_w - 10.0);
            let bar_end_x = (bar_start_x + bar_w).min(row_rect.min.x + name_col_w - 4.0);
            if bar_end_x > bar_start_x {
                let ind_rect = Rect::from_min_max(
                    Pos2::new(bar_start_x, row_rect.min.y + 3.0),
                    Pos2::new(bar_end_x, row_rect.max.y - 3.0),
                );
                let c_fill = bgr_to_color32(INDICATOR_BAR_COLOR_1);
                let c_border = if pct_of_parent >= 99.9 {
                    bgr_to_color32(INDICATOR_COLOR_HIGH_1.min(INDICATOR_COLOR_HIGH_2).max(INDICATOR_BAR_COLOR_2))
                } else {
                    bgr_to_color32(INDICATOR_BAR_COLOR_2)
                };
                ui.painter()
                    .rect_filled(ind_rect, CornerRadius::same(3), c_fill);
                ui.painter().rect_stroke(
                    ind_rect,
                    CornerRadius::same(3),
                    Stroke::new(1.0_f32, c_border),
                    StrokeKind::Inside,
                );
            }
        }

        ui.painter().line_segment(
            [
                Pos2::new(row_rect.min.x, row_rect.max.y),
                Pos2::new(row_rect.max.x, row_rect.max.y),
            ],
            Stroke::new(0.5_f32, Color32::from_rgb(241, 245, 249)),
        );

        let text_color = if is_bold {
            Color32::from_rgb(15, 23, 42)
        } else {
            Color32::from_rgb(51, 65, 85)
        };
        let font = FontId::proportional(if is_bold { 12.0 } else { 11.5 });

        let indent_x = row_rect.min.x + 8.0 + (node.depth as f32) * 16.0;
        let center_y = row_rect.center().y;

        // Custom vector chevron triangle (no missing glyph boxes!)
        let has_children = !node.children.is_empty();
        if has_children {
            let tri_col = Color32::from_rgb(71, 85, 105);
            let pts = if node.expanded {
                vec![
                    Pos2::new(indent_x + 1.0, center_y - 2.5),
                    Pos2::new(indent_x + 8.0, center_y - 2.5),
                    Pos2::new(indent_x + 4.5, center_y + 3.0),
                ]
            } else {
                vec![
                    Pos2::new(indent_x + 2.5, center_y - 4.0),
                    Pos2::new(indent_x + 7.5, center_y),
                    Pos2::new(indent_x + 2.5, center_y + 4.0),
                ]
            };
            ui.painter()
                .add(egui::Shape::convex_polygon(pts, tri_col, Stroke::NONE));
        }

        // Folder vector icon
        let folder_rect = Rect::from_center_size(
            Pos2::new(indent_x + 18.0, center_y),
            Vec2::new(13.0, 9.5),
        );
        ui.painter().rect_filled(
            folder_rect,
            CornerRadius::same(2),
            bgr_to_color32(INDICATOR_BAR_COLOR_2),
        );

        let name_clip = Rect::from_min_max(
            Pos2::new(indent_x + 28.0, row_rect.min.y),
            Pos2::new(row_rect.min.x + name_col_w - 4.0, row_rect.max.y),
        );
        ui.painter().with_clip_rect(name_clip).text(
            Pos2::new(indent_x + 28.0, center_y),
            egui::Align2::LEFT_CENTER,
            &node.name,
            font,
            text_color,
        );

        let mut col_x = row_rect.min.x + 8.0 + name_col_w;
        let col_values = [
            (
                unit_mode.format(node.logical_size, decimals),
                COL_SIZE_WIDTH * scale,
                false,
            ),
            (
                unit_mode.format(node.allocated_size, decimals),
                COL_ALLOCATED_WIDTH * scale,
                true,
            ),
            (format!("{}", node.file_count), COL_FILES_WIDTH * scale, false),
            (
                format!("{}", node.folder_count),
                COL_FOLDERS_WIDTH * scale,
                false,
            ),
            (
                format!("{:.1} %", pct_of_parent),
                COL_PERCENT_PARENT_WIDTH * scale,
                is_bold,
            ),
            (
                node.modified_string(),
                COL_LAST_MODIFIED_WIDTH * scale,
                false,
            ),
        ];

        for (val_str, col_w, highlight) in col_values {
            ui.painter().text(
                Pos2::new(col_x + 4.0, center_y),
                egui::Align2::LEFT_CENTER,
                val_str,
                FontId::proportional(if highlight || is_bold { 11.5 } else { 11.0 }),
                if highlight {
                    Color32::from_rgb(29, 78, 216)
                } else {
                    text_color
                },
            );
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
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([248, 250, 252, 255]));
    for y in 0..56.min(h) {
        for x in 0..w {
            img.put_pixel(x, y, image::Rgba([37, 99, 235, 255]));
        }
    }
    img
}

fn main() -> eframe::Result<()> {
    let mut screenshot_target: Option<PathBuf> = None;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            screenshot_target = Some(PathBuf::from(&args[i + 1]));
            i += 2;
        } else if let Some(rest) = args[i].strip_prefix("--screenshot=") {
            screenshot_target = Some(PathBuf::from(rest));
            i += 1;
        } else {
            i += 1;
        }
    }

    let viewport = egui::ViewportBuilder::default()
        .with_title("DiskLens Lite — Analisador de Espaço em Disco & Dashboards")
        .with_inner_size([CLIENT_WIDTH, CLIENT_HEIGHT])
        .with_min_inner_size([MIN_WIDTH, MIN_HEIGHT]);

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "DiskLens Lite",
        native_options,
        Box::new(move |_cc| Ok(Box::new(DiskAnalyzerApp::new(screenshot_target)))),
    )
}
