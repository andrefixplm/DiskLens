//! Varredura do disco.
//!
//! Lê a árvore inteira, sem teto por pasta nem por nível. A memória não cresce com o número
//! de arquivos: cada arquivo vai para agregados (categoria/extensão e faixa de idade), para a
//! lista dos maiores (`TOP_FILES_LIMIT`) e para os contadores diretos da pasta onde está.
//! Cada thread tem o seu `Accumulator`; no fim eles se juntam.
//!
//! Regras:
//! - Links simbólicos e junções não são seguidos nem contados (no Windows, junção não é `is_dir`).
//! - Item que não pôde ser lido (pasta, entrada, metadata, thread que falhou) vai para
//!   `unreadable_count`, e a tela avisa que o total é parcial.
//! - A raiz e as subpastas passam pela mesma rotina (`list_dir`).
//! - A descida é iterativa, com pilha explícita: caminho fundo não estoura a pilha da thread.

use crate::{
    SortColumn, AGE_INTERVAL_DAYS_1, AGE_INTERVAL_DAYS_2, AGE_INTERVAL_DAYS_3, AGE_INTERVAL_DAYS_4,
    AGE_INTERVAL_DAYS_5, AGE_INTERVAL_DAYS_6, MAXIMUM_THREADS, MAX_PATH_THRESHOLD, SORT_COLUMN_ID,
    SSH_TIMEOUT_MS, THREAD_PRIORITY,
};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering as MemOrdering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Itens vistos pela varredura (arquivos, pastas e links), para o progresso na barra de status.
pub static SCAN_SEEN: AtomicU64 = AtomicU64::new(0);

/// Nós até este nível guardam os filhos. O nível 4 é folha: guarda só as somas do que há abaixo.
pub const MAX_TREE_DEPTH: usize = 4;
/// Quantos arquivos ficam na lista dos maiores.
pub const TOP_FILES_LIMIT: usize = 50;
const AGE_BUCKET_COUNT: usize = 7;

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
    /// Arquivos que estão direto nesta pasta (não os das subpastas).
    pub direct_file_count: u64,
    pub direct_logical_size: u64,
    pub direct_allocated_size: u64,
}

impl DirNode {
    fn empty(name: String, path: String, depth: usize) -> Self {
        Self {
            name,
            path,
            logical_size: 0,
            allocated_size: 0,
            file_count: 0,
            folder_count: 0,
            modified_epoch_secs: 0,
            expanded: depth < 2,
            depth,
            children: Vec::new(),
            direct_file_count: 0,
            direct_logical_size: 0,
            direct_allocated_size: 0,
        }
    }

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
                    pa.partial_cmp(&pb).unwrap_or(Ordering::Equal)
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
    /// Itens que não puderam ser lidos. Se for maior que zero, o total é parcial.
    pub unreadable_count: usize,
    pub root_node: Option<DirNode>,
    pub extension_stats: Vec<ExtensionStat>,
    pub age_buckets: Vec<AgeBucketStat>,
    pub top_files: Vec<FileEntry>,
}

/// Mesma fórmula de antes: arredonda para cima ao cluster (mínimo de 512 bytes).
pub fn calculate_allocated_size(logical_size: u64, cluster_size: u64) -> u64 {
    if logical_size == 0 {
        0
    } else {
        let cs = cluster_size.max(512);
        ((logical_size + cs - 1) / cs) * cs
    }
}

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

fn age_bucket_index(days: u64) -> usize {
    if days < AGE_INTERVAL_DAYS_1 {
        0
    } else if days < AGE_INTERVAL_DAYS_2 {
        1
    } else if days < AGE_INTERVAL_DAYS_3 {
        2
    } else if days < AGE_INTERVAL_DAYS_4 {
        3
    } else if days < AGE_INTERVAL_DAYS_5 {
        4
    } else if days < AGE_INTERVAL_DAYS_6 {
        5
    } else {
        6
    }
}

fn mtime_secs(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Soma de um arquivo, por categoria/extensão. Só guarda somas, sem nome nem caminho.
#[derive(Default)]
struct CategoryAcc {
    logical_size: u64,
    allocated_size: u64,
    count: u64,
    /// Alocado por extensão (minúscula, sem ponto; vazio = sem extensão).
    by_ext: HashMap<String, u64>,
}

#[derive(Default, Clone, Copy)]
struct AgeAcc {
    logical_size: u64,
    allocated_size: u64,
    count: u64,
}

/// Entrada da lista dos maiores. Ordem: maior alocado primeiro; empate, caminho em ordem
/// alfabética. Como o heap é máximo, o maior elemento é o pior, o que sai quando chega um melhor.
struct TopEntry(FileEntry);

impl PartialEq for TopEntry {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for TopEntry {}

impl PartialOrd for TopEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for TopEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .0
            .allocated_size
            .cmp(&self.0.allocated_size)
            .then_with(|| self.0.path.cmp(&other.0.path))
    }
}

/// Dados de um arquivo que a varredura já leu; o acumulador decide o que guardar.
struct FileFacts<'a> {
    path: &'a Path,
    ext: &'a str,
    logical_size: u64,
    allocated_size: u64,
    modified_epoch_secs: u64,
    age_days: u64,
    exceeds_max_path: bool,
}

/// Agregados de uma thread. Tamanho cresce com as extensões distintas e com 50 arquivos,
/// nunca com o número de arquivos.
#[derive(Default)]
struct Accumulator {
    categories: HashMap<&'static str, CategoryAcc>,
    ages: [AgeAcc; AGE_BUCKET_COUNT],
    top: BinaryHeap<TopEntry>,
    long_paths: usize,
    unreadable: usize,
}

impl Accumulator {
    fn add_file(&mut self, f: FileFacts<'_>) {
        let cat = categorize_extension(f.ext);
        let c = self.categories.entry(cat).or_default();
        c.logical_size += f.logical_size;
        c.allocated_size += f.allocated_size;
        c.count += 1;
        match c.by_ext.get_mut(f.ext) {
            Some(v) => *v += f.allocated_size,
            None => {
                c.by_ext.insert(f.ext.to_string(), f.allocated_size);
            }
        }

        let bucket = &mut self.ages[age_bucket_index(f.age_days)];
        bucket.logical_size += f.logical_size;
        bucket.allocated_size += f.allocated_size;
        bucket.count += 1;

        let path_text = f.path.to_string_lossy();
        if self.top_admits(f.allocated_size, &path_text) {
            let name = f
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            self.top.push(TopEntry(FileEntry {
                name,
                path: path_text.into_owned(),
                extension: f.ext.to_string(),
                logical_size: f.logical_size,
                allocated_size: f.allocated_size,
                modified_epoch_secs: f.modified_epoch_secs,
                age_days: f.age_days,
                exceeds_max_path: f.exceeds_max_path,
            }));
            if self.top.len() > TOP_FILES_LIMIT {
                self.top.pop();
            }
        }
    }

    /// Diz, sem alocar, se um arquivo com este alocado e caminho entraria na lista dos maiores.
    fn top_admits(&self, allocated: u64, path: &str) -> bool {
        if self.top.len() < TOP_FILES_LIMIT {
            return true;
        }
        match self.top.peek() {
            Some(worst) => {
                allocated > worst.0.allocated_size
                    || (allocated == worst.0.allocated_size && path < worst.0.path.as_str())
            }
            None => true,
        }
    }

    fn merge(&mut self, other: Accumulator) {
        for (cat, src) in other.categories {
            let dst = self.categories.entry(cat).or_default();
            dst.logical_size += src.logical_size;
            dst.allocated_size += src.allocated_size;
            dst.count += src.count;
            for (ext, alloc) in src.by_ext {
                *dst.by_ext.entry(ext).or_insert(0) += alloc;
            }
        }
        for (dst, src) in self.ages.iter_mut().zip(other.ages.iter()) {
            dst.logical_size += src.logical_size;
            dst.allocated_size += src.allocated_size;
            dst.count += src.count;
        }
        self.long_paths += other.long_paths;
        self.unreadable += other.unreadable;
        for entry in other.top {
            self.top.push(entry);
            if self.top.len() > TOP_FILES_LIMIT {
                self.top.pop();
            }
        }
    }
}

fn ext_label(ext: &str) -> String {
    if ext.is_empty() {
        "(sem ext)".to_string()
    } else {
        format!(".{ext}")
    }
}

fn build_extension_stats(categories: HashMap<&'static str, CategoryAcc>) -> Vec<ExtensionStat> {
    let mut stats: Vec<ExtensionStat> = categories
        .into_iter()
        .map(|(cat, c)| {
            let mut exts: Vec<(String, u64)> = c
                .by_ext
                .into_iter()
                .map(|(e, alloc)| (ext_label(&e), alloc))
                .collect();
            exts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let summary = exts
                .into_iter()
                .take(4)
                .map(|(e, _)| e)
                .collect::<Vec<_>>()
                .join(", ");
            ExtensionStat {
                category: cat.to_string(),
                extensions_summary: summary,
                logical_size: c.logical_size,
                allocated_size: c.allocated_size,
                count: c.count,
            }
        })
        .collect();
    stats.sort_by(|a, b| {
        b.allocated_size
            .cmp(&a.allocated_size)
            .then_with(|| a.category.cmp(&b.category))
    });
    stats
}

fn build_age_buckets(ages: [AgeAcc; AGE_BUCKET_COUNT]) -> Vec<AgeBucketStat> {
    // Intervalos exatos da função 0x188d410 do binário original.
    let defs: [(&str, u64, Option<u64>); AGE_BUCKET_COUNT] = [
        ("< 24h (Hoje)", 0, Some(AGE_INTERVAL_DAYS_1)),
        ("1 a 7 dias", AGE_INTERVAL_DAYS_1, Some(AGE_INTERVAL_DAYS_2)),
        ("7 a 30 dias", AGE_INTERVAL_DAYS_2, Some(AGE_INTERVAL_DAYS_3)),
        ("1 a 6 meses (182d)", AGE_INTERVAL_DAYS_3, Some(AGE_INTERVAL_DAYS_4)),
        ("6 a 12 meses (365d)", AGE_INTERVAL_DAYS_4, Some(AGE_INTERVAL_DAYS_5)),
        ("1 a 2 anos (730d)", AGE_INTERVAL_DAYS_5, Some(AGE_INTERVAL_DAYS_6)),
        ("> 2 anos (> 730d)", AGE_INTERVAL_DAYS_6, None),
    ];
    defs.iter()
        .zip(ages.iter())
        .map(|((label, min_days, max_days), a)| AgeBucketStat {
            label: (*label).to_string(),
            min_days: *min_days,
            max_days: *max_days,
            logical_size: a.logical_size,
            allocated_size: a.allocated_size,
            file_count: a.count,
        })
        .collect()
}

#[derive(Clone, Copy)]
struct ScanCtx {
    cluster_size: u64,
    now_secs: u64,
}

/// Uma pasta já lida: o nó com os contadores diretos e as subpastas ainda não percorridas.
struct Listing {
    node: DirNode,
    subdirs: Vec<PathBuf>,
}

/// Lê uma pasta: conta os arquivos diretos e devolve as subpastas. Usada para a raiz e
/// para todas as subpastas.
fn list_dir(path: PathBuf, depth: usize, ctx: ScanCtx, acc: &mut Accumulator) -> Listing {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("folder")
        .to_string();
    let mut node = DirNode::empty(name, path.to_string_lossy().to_string(), depth);
    let mut subdirs = Vec::new();

    let read = match fs::read_dir(&path) {
        Ok(read) => read,
        Err(_) => {
            acc.unreadable += 1;
            return Listing { node, subdirs };
        }
    };

    for item in read {
        SCAN_SEEN.fetch_add(1, MemOrdering::Relaxed);
        let entry = match item {
            Ok(entry) => entry,
            Err(_) => {
                acc.unreadable += 1;
                continue;
            }
        };
        let p = entry.path();
        let is_long = p.to_string_lossy().len() >= MAX_PATH_THRESHOLD;
        if is_long {
            acc.long_paths += 1;
        }
        let file_type = match entry.file_type() {
            Ok(t) => t,
            Err(_) => {
                acc.unreadable += 1;
                continue;
            }
        };
        // Link simbólico e junção: não seguidos e não contados. Não é erro.
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            match entry.metadata() {
                Ok(meta) => {
                    node.modified_epoch_secs = node.modified_epoch_secs.max(mtime_secs(&meta));
                }
                Err(_) => acc.unreadable += 1,
            }
            subdirs.push(p);
        } else if file_type.is_file() {
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(_) => {
                    acc.unreadable += 1;
                    continue;
                }
            };
            let mtime = mtime_secs(&meta);
            let logical = meta.len();
            let allocated = calculate_allocated_size(logical, ctx.cluster_size);
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            let age_days = ctx.now_secs.saturating_sub(mtime) / 86400;

            node.modified_epoch_secs = node.modified_epoch_secs.max(mtime);
            node.direct_file_count += 1;
            node.direct_logical_size += logical;
            node.direct_allocated_size += allocated;
            node.file_count += 1;
            node.logical_size += logical;
            node.allocated_size += allocated;

            acc.add_file(FileFacts {
                path: p.as_path(),
                ext: ext.as_str(),
                logical_size: logical,
                allocated_size: allocated,
                modified_epoch_secs: mtime,
                age_days,
                exceeds_max_path: is_long,
            });
        }
    }

    Listing { node, subdirs }
}

/// Soma um filho fechado no nó pai. Só guarda o filho se o pai está acima do nível folha.
fn absorb_child(parent: &mut DirNode, child: DirNode) {
    parent.logical_size += child.logical_size;
    parent.allocated_size += child.allocated_size;
    parent.file_count += child.file_count;
    parent.folder_count += 1 + child.folder_count;
    parent.modified_epoch_secs = parent.modified_epoch_secs.max(child.modified_epoch_secs);
    if parent.depth < MAX_TREE_DEPTH {
        parent.children.push(child);
    }
}

/// Percorre uma subárvore inteira com pilha explícita. Devolve o nó da pasta `path`.
fn scan_subtree(path: PathBuf, depth: usize, ctx: ScanCtx, acc: &mut Accumulator) -> DirNode {
    let mut stack = vec![list_dir(path, depth, ctx, acc)];
    loop {
        // Entra na próxima subpasta pendente da pasta do topo.
        if let Some(top) = stack.last_mut() {
            if let Some(sub) = top.subdirs.pop() {
                let child_depth = top.node.depth + 1;
                stack.push(list_dir(sub, child_depth, ctx, acc));
                continue;
            }
        }
        // O topo não tem mais pendências: fecha a pasta e soma no pai.
        let Some(done) = stack.pop() else {
            unreachable!("a pasta de partida fica no fundo da pilha até o fim");
        };
        match stack.last_mut() {
            Some(parent) => absorb_child(&mut parent.node, done.node),
            None => return done.node,
        }
    }
}

fn root_display_name(root: &Path) -> String {
    root.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root.to_str().unwrap_or("Disco Local"))
        .to_string()
}

pub fn scan_directory_sync(root_path: &Path, cluster_size: u64) -> ScanReport {
    let start = Instant::now();
    let ctx = ScanCtx {
        cluster_size,
        now_secs: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    };

    // A raiz passa pela mesma rotina das subpastas. Só as subpastas do primeiro nível são
    // repartidas entre as threads; cada thread tem o seu acumulador.
    let mut acc = Accumulator::default();
    let Listing {
        mut node,
        subdirs,
    } = list_dir(root_path.to_path_buf(), 0, ctx, &mut acc);
    node.name = root_display_name(root_path);

    let worker_count = MAXIMUM_THREADS.max(1);
    let mut chunks: Vec<Vec<PathBuf>> = (0..worker_count).map(|_| Vec::new()).collect();
    for (idx, dir) in subdirs.into_iter().enumerate() {
        chunks[idx % worker_count].push(dir);
    }

    let mut handles = Vec::new();
    for chunk in chunks.into_iter().filter(|c| !c.is_empty()) {
        // Se a thread não puder nascer, as pastas dela contam como não lidas.
        let folders_in_chunk = chunk.len();
        let spawned = thread::Builder::new()
            .name("disklens-scan".to_string())
            .spawn(move || {
                let mut local = Accumulator::default();
                let mut nodes = Vec::new();
                for dir in chunk {
                    nodes.push(scan_subtree(dir, 1, ctx, &mut local));
                }
                (nodes, local)
            });
        match spawned {
            Ok(handle) => handles.push((folders_in_chunk, handle)),
            Err(_) => acc.unreadable += folders_in_chunk,
        }
    }

    for (folders_in_chunk, handle) in handles {
        match handle.join() {
            Ok((nodes, local)) => {
                for child in nodes {
                    absorb_child(&mut node, child);
                }
                acc.merge(local);
            }
            // Thread que falhou: perde-se o trabalho dela. Conta as pastas dela como não lidas.
            Err(_) => acc.unreadable += folders_in_chunk,
        }
    }

    node.sort_recursive(SortColumn::from_id(SORT_COLUMN_ID), true);

    let Accumulator {
        categories,
        ages,
        top,
        long_paths,
        unreadable,
    } = acc;

    ScanReport {
        root_path: root_path.to_string_lossy().to_string(),
        scan_duration_ms: start.elapsed().as_millis() as u64,
        cluster_size,
        worker_threads: MAXIMUM_THREADS,
        thread_priority: THREAD_PRIORITY,
        ssh_timeout_ms: SSH_TIMEOUT_MS,
        long_paths_count: long_paths,
        unreadable_count: unreadable,
        root_node: Some(node),
        extension_stats: build_extension_stats(categories),
        age_buckets: build_age_buckets(ages),
        // into_sorted_vec: do melhor para o pior (maior alocado primeiro).
        top_files: top.into_sorted_vec().into_iter().map(|e| e.0).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use walkdir::WalkDir;

    const CLUSTER: u64 = 4096;

    /// Monta o caminho com separadores do Windows. Um `/` que sobra para o `cmd` vira opção.
    fn rel_path(root: &Path, rel: &str) -> PathBuf {
        rel.split('/').fold(root.to_path_buf(), |p, part| p.join(part))
    }

    /// Pasta temporária com nome único. O próprio teste cria e apaga tudo.
    struct TempTree {
        root: PathBuf,
        junctions: Vec<PathBuf>,
        locked: Vec<PathBuf>,
    }

    impl TempTree {
        fn new(name: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "disklens-scan-{name}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&root).expect("criar pasta temporária");
            Self {
                root,
                junctions: Vec::new(),
                locked: Vec::new(),
            }
        }

        fn at(&self, rel: &str) -> PathBuf {
            rel_path(&self.root, rel)
        }

        fn file(&self, rel: &str, size: usize) -> PathBuf {
            let p = rel_path(&self.root, rel);
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent).expect("criar pasta");
            }
            let mut f = File::create(&p).expect("criar arquivo");
            f.write_all(&vec![b'x'; size]).expect("escrever arquivo");
            p
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            // Antes as travas (senão a pasta trancada não pode ser apagada), depois os links.
            for dir in &self.locked {
                let _ = Command::new("icacls")
                    .arg(dir)
                    .arg("/reset")
                    .stdout(Stdio::null())
                    .status();
            }
            for junction in &self.junctions {
                // remove_dir só remove o link; não apaga o destino.
                let _ = fs::remove_dir(junction);
            }
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn make_junction(link: &Path, target: &Path) {
        let status = Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .status()
            .expect("iniciar cmd");
        assert!(status.success(), "mklink /J falhou");
    }

    fn alloc_of(len: u64) -> u64 {
        len.div_ceil(CLUSTER) * CLUSTER
    }

    /// Conta independente, com WalkDir, sem seguir links.
    #[derive(Debug, Default, PartialEq)]
    struct Totals {
        files: u64,
        folders: u64,
        logical: u64,
        allocated: u64,
    }

    fn walk_totals(root: &Path) -> Totals {
        let mut t = Totals::default();
        for entry in WalkDir::new(root).min_depth(1).follow_links(false) {
            let entry = entry.expect("WalkDir");
            let ft = entry.file_type();
            if ft.is_dir() {
                t.folders += 1;
            } else if ft.is_file() {
                let len = entry.metadata().expect("metadata").len();
                t.files += 1;
                t.logical += len;
                t.allocated += alloc_of(len);
            }
        }
        t
    }

    fn scan(root: &Path) -> ScanReport {
        scan_directory_sync(root, CLUSTER)
    }

    fn root_of(report: &ScanReport) -> &DirNode {
        report.root_node.as_ref().expect("raiz")
    }

    fn child<'a>(node: &'a DirNode, name: &str) -> &'a DirNode {
        node.children
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("sem pasta {name} em {}", node.path))
    }

    #[test]
    fn seis_mil_arquivos_sem_teto_por_pasta_nem_nivel() {
        let t = TempTree::new("seis-mil");
        let (mut logical_a, mut alloc_a) = (0u64, 0u64);
        for i in 0..1000usize {
            let size = (i * 37) % 5000;
            t.file(&format!("a/f{i}.bin"), size);
            logical_a += size as u64;
            alloc_a += alloc_of(size as u64);
        }
        // Cinco níveis abaixo da raiz: b/c/d/e/f.
        let (mut logical_f, mut alloc_f) = (0u64, 0u64);
        for i in 0..5000usize {
            let size = (i * 13) % 3000;
            t.file(&format!("b/c/d/e/f/g{i}.bin"), size);
            logical_f += size as u64;
            alloc_f += alloc_of(size as u64);
        }

        let report = scan(&t.root);
        let root = root_of(&report);
        eprintln!("varredura de 6000 arquivos: {} ms", report.scan_duration_ms);
        assert_eq!(report.unreadable_count, 0);
        assert_eq!(root.file_count, 6000);
        assert_eq!(root.logical_size, logical_a + logical_f);
        assert_eq!(root.allocated_size, alloc_a + alloc_f);

        let a = child(root, "a");
        assert_eq!(a.depth, 1);
        assert_eq!(a.file_count, 1000);
        assert_eq!(a.logical_size, logical_a);
        assert_eq!(a.allocated_size, alloc_a);

        // "e" está no nível 4: é folha e guarda a soma de "f" (nível 5).
        let e = child(child(child(child(root, "b"), "c"), "d"), "e");
        assert_eq!(e.depth, 4);
        assert!(e.children.is_empty());
        assert_eq!(e.file_count, 5000);
        assert_eq!(e.logical_size, logical_f);
        assert_eq!(e.allocated_size, alloc_f);
    }

    #[test]
    fn totais_batem_com_percurso_independente_em_arvore_variada() {
        let t = TempTree::new("variada");
        t.file("raiz1.txt", 10);
        t.file("raiz2.bin", 5000);
        t.file("vazio.dat", 0);
        for i in 0..10usize {
            t.file(&format!("a/a{i}.rs"), 100 + i * 700);
        }
        for i in 0..5usize {
            t.file(&format!("a/x/x{i}.md"), 4096 * i);
        }
        t.file("a/x/y/z/w/v/u/fundo1.zip", 123_456);
        t.file("a/x/y/z/w/v/u/fundo2.zip", 0);
        fs::create_dir_all(t.at("b")).expect("pasta vazia");
        t.file("c/d/e.txt", 77);
        t.file("c/d/e/f.txt", 88);

        let report = scan(&t.root);
        let root = root_of(&report);
        let oracle = walk_totals(&t.root);
        assert_eq!(report.unreadable_count, 0);
        assert_eq!(root.file_count, oracle.files);
        assert_eq!(root.folder_count, oracle.folders);
        assert_eq!(root.logical_size, oracle.logical);
        assert_eq!(root.allocated_size, oracle.allocated);

        for top in &root.children {
            let o = walk_totals(&t.root.join(&top.name));
            let got = (top.file_count, top.folder_count, top.logical_size, top.allocated_size);
            let want = (o.files, o.folders, o.logical, o.allocated);
            assert_eq!(got, want, "pasta {}", top.name);
        }

        assert_eq!(root.direct_file_count, 3);
        assert_eq!(root.direct_logical_size, 10 + 5000);
    }

    #[test]
    fn cinquenta_maiores_categorias_e_idades_batem_com_lista_completa() {
        let t = TempTree::new("agregados");
        let exts = ["rs", "ZIP", "", "xyz", "pdf", "mp4", "log"];
        let mut paths = Vec::new();
        for i in 0..120usize {
            let dir = format!("d{}/s{}", i % 4, i % 3);
            // Há empates de propósito (8192 em vários arquivos).
            let size = if i % 10 == 0 { 8192 } else { (i * 997) % 20_000 };
            let ext = exts[i % exts.len()];
            let name = if ext.is_empty() {
                format!("sem_ext{i}")
            } else {
                format!("arq{i}.{ext}")
            };
            paths.push(t.file(&format!("{dir}/{name}"), size));
        }

        // Idades variadas. Sem isso, todos os arquivos seriam de hoje.
        let now = SystemTime::now();
        let ages_days = [0.5f64, 3.0, 15.0, 90.0, 200.0, 500.0, 900.0];
        for (i, p) in paths.iter().enumerate() {
            let days = ages_days[i % ages_days.len()];
            let when = now - Duration::from_secs_f64(days * 86400.0);
            File::options()
                .write(true)
                .open(p)
                .expect("abrir arquivo")
                .set_modified(when)
                .expect("definir data");
        }

        let report = scan(&t.root);
        let root = root_of(&report);

        // Os 50 maiores: mesma ordem da lista completa (alocado desc, caminho asc).
        let mut all: Vec<(u64, String)> = WalkDir::new(&t.root)
            .into_iter()
            .map(|e| e.expect("WalkDir"))
            .filter(|e| e.file_type().is_file())
            .map(|e| {
                let len = e.metadata().expect("metadata").len();
                (alloc_of(len), e.path().to_string_lossy().to_string())
            })
            .collect();
        all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let got: Vec<(u64, String)> = report
            .top_files
            .iter()
            .map(|f| (f.allocated_size, f.path.clone()))
            .collect();
        assert_eq!(got.len(), TOP_FILES_LIMIT);
        assert_eq!(got, all[..TOP_FILES_LIMIT].to_vec());

        // Soma das categorias e das faixas de idade = total.
        let cat_count: u64 = report.extension_stats.iter().map(|c| c.count).sum();
        let cat_logical: u64 = report.extension_stats.iter().map(|c| c.logical_size).sum();
        let cat_alloc: u64 = report.extension_stats.iter().map(|c| c.allocated_size).sum();
        assert_eq!(cat_count, root.file_count);
        assert_eq!(cat_logical, root.logical_size);
        assert_eq!(cat_alloc, root.allocated_size);

        let age_count: u64 = report.age_buckets.iter().map(|b| b.file_count).sum();
        let age_logical: u64 = report.age_buckets.iter().map(|b| b.logical_size).sum();
        let age_alloc: u64 = report.age_buckets.iter().map(|b| b.allocated_size).sum();
        assert_eq!(age_count, root.file_count);
        assert_eq!(age_logical, root.logical_size);
        assert_eq!(age_alloc, root.allocated_size);

        // Cada faixa bate com a conta independente.
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut expected_buckets = [0u64; AGE_BUCKET_COUNT];
        for entry in WalkDir::new(&t.root).into_iter().map(|e| e.expect("WalkDir")) {
            if !entry.file_type().is_file() {
                continue;
            }
            let meta = entry.metadata().expect("metadata");
            let days = now_secs.saturating_sub(mtime_secs(&meta)) / 86400;
            expected_buckets[age_bucket_index(days)] += 1;
        }
        let got_buckets: Vec<u64> = report.age_buckets.iter().map(|b| b.file_count).collect();
        assert_eq!(got_buckets, expected_buckets.to_vec());
    }

    #[cfg(windows)]
    #[test]
    fn juncao_nao_e_seguida_nem_contada_em_dobro() {
        let mut t = TempTree::new("juncao");
        t.file("f1.bin", 1000);
        t.file("sub/f2.bin", 2000);
        t.file("sub/deeper/f3.bin", 3000);
        t.file("outro/o1.bin", 4000);
        t.file("outro/o2.bin", 5000);

        // Junção que volta para a própria pasta-mãe: se fosse seguida, laço infinito.
        let loop_link = t.at("sub/volta");
        make_junction(&loop_link, &t.root);
        t.junctions.push(loop_link);
        // Junção para uma pasta irmã: se fosse seguida, contaria o conteúdo duas vezes.
        let other_link = t.at("atalho");
        make_junction(&other_link, &t.at("outro"));
        t.junctions.push(other_link);

        let (tx, rx) = mpsc::channel();
        let root = t.root.clone();
        thread::spawn(move || {
            let _ = tx.send(scan(&root));
        });
        let report = rx
            .recv_timeout(Duration::from_secs(60))
            .expect("a varredura não terminou: laço pela junção?");

        let root = root_of(&report);
        assert_eq!(report.unreadable_count, 0, "junção ignorada não é erro");
        assert_eq!(root.file_count, 5);
        assert_eq!(root.logical_size, 1000 + 2000 + 3000 + 4000 + 5000);
        // sub, sub/deeper e outro. As junções não contam como pasta.
        assert_eq!(root.folder_count, 3);
    }

    #[test]
    fn raiz_inexistente_marca_total_parcial() {
        let missing = std::env::temp_dir().join(format!(
            "disklens-nao-existe-{}",
            std::process::id()
        ));
        let report = scan(&missing);
        assert!(report.unreadable_count > 0);
        assert_eq!(root_of(&report).file_count, 0);
    }

    #[cfg(windows)]
    #[test]
    fn pasta_sem_acesso_conta_como_item_sem_acesso() {
        let mut t = TempTree::new("sem-acesso");
        t.file("ok/a.bin", 100);
        t.file("ok/b.bin", 200);
        t.file("trancada/c.bin", 300);

        let locked = t.at("trancada");
        t.locked.push(locked.clone());
        let status = Command::new("icacls")
            .arg(&locked)
            .arg("/deny")
            .arg("*S-1-1-0:(OI)(CI)(R)")
            .stdout(Stdio::null())
            .status()
            .expect("iniciar icacls");
        assert!(status.success(), "icacls /deny falhou");
        assert!(
            fs::read_dir(&locked).is_err(),
            "a pasta deveria estar trancada"
        );

        let report = scan(&t.root);
        assert_eq!(report.unreadable_count, 1);
        let root = root_of(&report);
        assert_eq!(root.file_count, 2);
        assert_eq!(root.logical_size, 300);
        assert_eq!(child(root, "trancada").file_count, 0);
    }

    #[test]
    fn caminho_muito_fundo_nao_estoura_a_pilha() {
        let t = TempTree::new("fundo");
        let mut rel = String::new();
        for i in 0..200usize {
            rel.push_str(&format!("p{i}/"));
        }
        t.file(&format!("{rel}fundo.bin"), 4096);

        let report = scan(&t.root);
        assert_eq!(report.unreadable_count, 0);
        assert!(report.long_paths_count > 0);
        let root = root_of(&report);
        assert_eq!(root.file_count, 1);

        // Desce 4 níveis: p3 está no nível 4, é folha e guarda a soma do resto.
        let mut node = root;
        for i in 0..4usize {
            node = child(node, &format!("p{i}"));
        }
        assert_eq!(node.depth, 4);
        assert!(node.children.is_empty());
        assert_eq!(node.file_count, 1);
    }
}
