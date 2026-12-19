// Lokana workspace berizin + Excel (.xlsx) viewer/edit.
//
// Keamanan (docs/LOKANA-MUSE-WORKSPACE.md):
// - Hanya folder yang dipilih user lewat dialog sistem yang terdaftar.
// - Izin create/read/edit/delete terpisah per folder, default read-only.
// - Semua path relatif divalidasi di dalam root (anti path traversal,
//   termasuk symlink yang menunjuk keluar root).
// - Delete memindah ke trash Lokana (bisa dipulihkan), bukan hapus permanen.
// - Edit Excel: backup otomatis dulu, tulis ke file sementara, ganti atomik.
// - Audit log + STOP/kill switch menghentikan semua operasi workspace.
//
// Excel memakai umya-spreadsheet: baca + edit .xlsx dengan round-trip
// formula/format sebisa library. Nilai formula yang ditampilkan adalah
// nilai tersimpan (cached) dari file; Excel menghitung ulang saat dibuka.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};
use std::path::{Component, Path, PathBuf};
use tauri::{AppHandle, Manager};

use crate::embed_glue::{
    apply_hide, apply_resize, hide_ribbon_gate_child_h, hung_circuit_open, monitor_sleep_ms,
    monitor_tick, ribbon_backoff_ms, ribbon_reassert_due, watchdog_should_stop,
    watchdog_tick_decision, EmbedRect, EmbedState, RibbonHealth, TickOutcome, WatchdogTick,
};
#[cfg(target_os = "windows")]
use crate::embed_glue::embed_win;

pub const MAX_PREVIEW_ROWS: u32 = 200;
pub const MAX_PREVIEW_COLS: u32 = 30;
pub const MAX_LIST_ENTRIES: usize = 2000;
pub const MAX_LIST_DEPTH: usize = 8;
pub const MAX_TEXT_BYTES: u64 = 256 * 1024;

// ---- Excel parse cache (v0.1.3) ----
// Preview/summary results are cached by canonical path +
// file length + mtime + request shape. Any edit/restore/
// delete through Lokana invalidates the path; an external
// edit changes length/mtime and therefore the key. Bounded
// to 24 entries so a large workbook cannot grow RAM without
// limit. The cache holds derived views only — the file on
// disk stays the source of truth for edit round-trips.
enum CachedExcel {
    Preview(SheetPreview),
    Summary(WorkbookSummary),
}

struct ExcelCache {
    entries: HashMap<String, CachedExcel>,
    order: Vec<String>,
    hits: usize,
    misses: usize,
}

fn excel_cache() -> &'static Mutex<ExcelCache> {
    static CACHE: OnceLock<Mutex<ExcelCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(ExcelCache {
        entries: HashMap::new(),
        order: Vec::new(),
        hits: 0,
        misses: 0,
    }))
}

fn excel_cache_key(path: &Path, kind: &str, detail: &str) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    Some(format!(
        "{}|{}|{}|{kind}|{detail}",
        canonical.display(),
        meta.len(),
        modified
    ))
}

fn excel_cache_put(key: String, value: CachedExcel) {
    let mut cache = excel_cache().lock().unwrap();
    if !cache.entries.contains_key(&key) {
        cache.order.push(key.clone());
    }
    cache.entries.insert(key, value);
    while cache.order.len() > 24 {
        let oldest = cache.order.remove(0);
        cache.entries.remove(&oldest);
    }
}

pub fn invalidate_excel_cache(path: &Path) {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let prefix = format!("{}|", canonical.display());
    let mut cache = excel_cache().lock().unwrap();
    cache.entries.retain(|k, _| !k.starts_with(&prefix));
    cache.order.retain(|k| !k.starts_with(&prefix));
}

pub fn excel_cache_stats() -> (usize, usize, usize) {
    let cache = excel_cache().lock().unwrap();
    (cache.hits, cache.misses, cache.entries.len())
}

pub fn preview_workbook_cached(
    path: &Path,
    sheet_name: Option<&str>,
    search: Option<&str>,
) -> Result<SheetPreview, String> {
    let detail = format!("{}|{}", sheet_name.unwrap_or(""), search.unwrap_or(""));
    if let Some(key) = excel_cache_key(path, "preview", &detail) {
        let mut cache = excel_cache().lock().unwrap();
        let cached = match cache.entries.get(&key) {
            Some(CachedExcel::Preview(preview)) => Some(preview.clone()),
            _ => None,
        };
        if let Some(preview) = cached {
            cache.hits += 1;
            return Ok(preview);
        }
        cache.misses += 1;
        drop(cache);
        let out = preview_workbook(path, sheet_name, search)?;
        excel_cache_put(key, CachedExcel::Preview(out.clone()));
        return Ok(out);
    }
    preview_workbook(path, sheet_name, search)
}

pub fn summarize_workbook_cached(path: &Path) -> Result<WorkbookSummary, String> {
    if let Some(key) = excel_cache_key(path, "summary", "") {
        let mut cache = excel_cache().lock().unwrap();
        let cached = match cache.entries.get(&key) {
            Some(CachedExcel::Summary(summary)) => Some(summary.clone()),
            _ => None,
        };
        if let Some(summary) = cached {
            cache.hits += 1;
            return Ok(summary);
        }
        cache.misses += 1;
        drop(cache);
        let out = summarize_workbook(path)?;
        excel_cache_put(key, CachedExcel::Summary(out.clone()));
        return Ok(out);
    }
    summarize_workbook(path)
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Permissions {
    #[serde(default)]
    pub create: bool,
    #[serde(default)]
    pub read: bool,
    #[serde(default)]
    pub edit: bool,
    #[serde(default)]
    pub delete: bool,
}

impl Permissions {
    pub fn read_only() -> Self {
        Permissions { create: false, read: true, edit: false, delete: false }
    }
    pub fn allows(&self, op: &str) -> bool {
        match op {
            "create" => self.create,
            "read" => self.read,
            "edit" => self.edit,
            "delete" => self.delete,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default = "Permissions::read_only")]
    pub permissions: Permissions,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuditEntry {
    pub time: u64,
    pub workspace: String,
    pub action: String,
    pub target: String,
    pub result: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Store {
    #[serde(default)]
    pub(crate) workspaces: Vec<Workspace>,
    #[serde(default)]
    pub(crate) audit: Vec<AuditEntry>,
    #[serde(default)]
    pub(crate) stopped: bool,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn store_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let _ = std::fs::create_dir_all(&dir);
    Ok(dir.join("workspaces.json"))
}

pub(crate) fn load_store_at(data_dir: &Path) -> Store {
    std::fs::read_to_string(data_dir.join("workspaces.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn load_store(app: &AppHandle) -> Store {
    let Ok(path) = store_path(app) else { return Store::default() };
    path.parent().map(load_store_at).unwrap_or_default()
}

/// Replace `dest` with `tmp`. std::fs::rename FAILS on Windows
/// when dest already exists, which silently froze
/// workspaces.json at its first write: picked folders and STOP
/// changes never persisted (v0.1.5 root cause). Remove dest
/// first, then rename; fall back to copy.
pub(crate) fn replace_file(tmp: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(tmp, dest).or_else(|_| {
        std::fs::copy(tmp, dest).map(|_| ()).map_err(|e| e.to_string())
    })
}

pub(crate) fn save_store_at(data_dir: &Path, store: &Store) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    let tmp = data_dir.join("workspaces.json.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    replace_file(&tmp, &data_dir.join("workspaces.json"))
}

fn save_store(app: &AppHandle, store: &Store) -> Result<(), String> {
    let path = store_path(app)?;
    save_store_at(path.parent().unwrap_or(Path::new(".")), store)
}

pub(crate) fn audit_at(data_dir: &Path, workspace: &str, action: &str, target: &str, result: &str) {
    // Serialize load-modify-save: concurrent consent/GUI audits
    // must not overwrite each other's store (workspaces/STOP).
    static AUDIT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = AUDIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = load_store_at(data_dir);
    store.audit.push(AuditEntry {
        time: now_ms(),
        workspace: workspace.to_string(),
        action: action.to_string(),
        target: target.to_string(),
        result: result.to_string(),
    });
    if store.audit.len() > 300 {
        let drop = store.audit.len() - 300;
        store.audit.drain(..drop);
    }
    let _ = save_store_at(data_dir, &store);
}

fn audit(app: &AppHandle, workspace: &str, action: &str, target: &str, result: &str) {
    if let Ok(path) = store_path(app) {
        if let Some(dir) = path.parent() {
            audit_at(dir, workspace, action, target, result);
        }
    }
}

/// Resolve `rel` di dalam `root`. Menolak path absolut, `..` keluar root,
/// dan symlink yang hasil canonical-nya keluar root.
pub fn resolve_in_root(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err("Path absolut tidak diizinkan; gunakan path relatif di dalam workspace.".into());
    }
    let mut out = root.to_path_buf();
    for comp in rel_path.components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return Err("Path keluar dari workspace tidak diizinkan.".into()),
        }
    }
    // Symlink check: canonical target (atau parent terdekat yang ada)
    // harus tetap di dalam canonical root.
    if let Ok(root_canon) = root.canonicalize() {
        let mut probe = out.clone();
        loop {
            if let Ok(canon) = probe.canonicalize() {
                if !canon.starts_with(&root_canon) {
                    return Err("Path menunjuk keluar workspace (symlink) dan ditolak.".into());
                }
                break;
            }
            if !probe.pop() {
                break;
            }
        }
    }
    Ok(out)
}

pub(crate) fn get_workspace_at(data_dir: &Path, id: &str, op: &str) -> Result<Workspace, String> {
    let store = load_store_at(data_dir);
    if store.stopped {
        return Err("STOP aktif: semua akses workspace dihentikan. Tekan Lanjutkan untuk membuka lagi.".into());
    }
    let ws = store
        .workspaces
        .iter()
        .find(|w| w.id == id)
        .cloned()
        .ok_or_else(|| "Workspace tidak terdaftar. Pilih folder dulu lewat workspace picker.".to_string())?;
    if !ws.permissions.allows(op) {
        return Err(format!(
            "Izin '{op}' mati untuk workspace '{}'. Nyalakan dulu di panel Excel/Workspace.",
            ws.name
        ));
    }
    Ok(ws)
}

fn get_workspace(app: &AppHandle, id: &str, op: &str) -> Result<Workspace, String> {
    let path = store_path(app)?;
    get_workspace_at(path.parent().unwrap_or(Path::new(".")), id, op)
}

#[derive(Serialize)]
pub struct WsState {
    pub workspaces: Vec<Workspace>,
    pub audit: Vec<AuditEntry>,
    pub stopped: bool,
}

#[tauri::command]
pub fn ws_list(app: AppHandle) -> WsState {
    let store = load_store(&app);
    let audit = store.audit.iter().rev().take(50).cloned().collect();
    WsState { workspaces: store.workspaces, audit, stopped: store.stopped }
}

/// Register a folder the user just picked (v0.1.5 hotfix).
/// Picking a folder is an explicit user action, so it also
/// clears a persisted STOP and forces read permission ON:
/// before this, a STOP left over from an earlier click made
/// every ws_list_files fail, so Excel files never appeared
/// even though the folder was picked correctly (URBAN REP).
pub fn normalize_workspace_path(input: &str) -> Result<PathBuf, String> {
    let mut text = input.trim().trim_matches('"').trim().to_string();
    if text.is_empty() {
        return Err("Path kosong. Pilih folder/file atau tempel path lengkap, misalnya D:\\HMJTI.".into());
    }
    // Windows verbatim paths from canonicalize/dialogs: strip
    // \\?\ only for plain drive/UNC forms so stored paths stay
    // readable and strip_prefix comparisons keep working.
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        text = format!(r"\\{rest}");
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        text = rest.to_string();
    }
    let path = PathBuf::from(&text);
    if !path.is_absolute() {
        return Err(format!("Path harus lengkap/absolut, diterima: {text}"));
    }
    Ok(path)
}

pub(crate) fn register_workspace(store: &mut Store, path_str: &str, name: &str) -> Workspace {
    store.stopped = false;
    let normalized = normalize_workspace_path(path_str)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path_str.to_string());
    if let Some(existing) = store.workspaces.iter_mut().find(|w| {
        w.path.eq_ignore_ascii_case(&normalized)
    }) {
        existing.permissions.read = true;
        return existing.clone();
    }
    let ws = Workspace {
        id: format!("ws-{}-{}", now_ms(), store.workspaces.len() + 1),
        name: name.to_string(),
        path: normalized,
        permissions: Permissions::read_only(),
    };
    store.workspaces.push(ws.clone());
    ws
}

#[tauri::command]
pub fn ws_pick_folder(app: AppHandle) -> Result<Option<Workspace>, String> {
    let Some(path) = rfd::FileDialog::new()
        .set_title("Pilih folder workspace yang boleh diakses Lokana")
        .pick_folder()
    else {
        return Ok(None);
    };
    let mut store = load_store(&app);
    let path_str = path.to_string_lossy().to_string();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path_str.clone());
    // Validate exactly what the dialog returned before saving:
    // scan-0-without-error must never happen again.
    let normalized = normalize_workspace_path(&path_str)?;
    if !normalized.exists() {
        return Err(format!("Dialog mengembalikan path yang tidak ada: {}", normalized.display()));
    }
    if !normalized.is_dir() {
        return Err(format!("Dialog mengembalikan bukan folder: {}", normalized.display()));
    }
    std::fs::read_dir(&normalized).map_err(|e| {
        format!("Folder {} tidak bisa dibaca backend: {e}. Periksa izin Windows.", normalized.display())
    })?;
    let ws = register_workspace(&mut store, &normalized.to_string_lossy(), &name);
    save_store(&app, &store)?;
    audit(&app, &ws.name, "pick_folder", &ws.path, "terdaftar, izin baca aktif, STOP dibersihkan");
    Ok(Some(ws))
}

#[derive(Clone, Serialize)]
pub struct PickedPath {
    pub workspace: Workspace,
    pub rel: String,
    pub path: String,
    pub is_dir: bool,
}

fn register_picked_path(app: &AppHandle, raw: &str) -> Result<PickedPath, String> {
    let path = normalize_workspace_path(raw)?;
    if !path.exists() {
        return Err(format!("Path tidak ditemukan backend: {}", path.display()));
    }
    let (folder, rel, is_dir) = if path.is_dir() {
        (path.clone(), String::new(), true)
    } else if path.is_file() {
        let parent = path.parent().ok_or("File tidak punya folder induk.")?.to_path_buf();
        let rel = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        (parent, rel, false)
    } else {
        return Err(format!("Path bukan file/folder biasa: {}", path.display()));
    };
    std::fs::read_dir(&folder).map_err(|e| {
        format!("Folder {} tidak bisa dibaca backend: {e}", folder.display())
    })?;
    let name = folder.file_name().map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| folder.to_string_lossy().to_string());
    let mut store = load_store(app);
    let ws = register_workspace(&mut store, &folder.to_string_lossy(), &name);
    save_store(app, &store)?;
    audit(app, &ws.name, "add_path", &path.to_string_lossy(), "terdaftar dari file/folder/manual/drag-drop");
    Ok(PickedPath { workspace: ws, rel, path: path.to_string_lossy().to_string(), is_dir })
}

#[tauri::command]
pub fn ws_add_path(app: AppHandle, path: String) -> Result<PickedPath, String> {
    register_picked_path(&app, &path)
}

#[tauri::command]
pub fn ws_pick_file(app: AppHandle) -> Result<Option<PickedPath>, String> {
    let Some(path) = rfd::FileDialog::new()
        .set_title("Pilih file Excel")
        .add_filter("Excel / CSV", &["xlsx", "xlsm", "xlsb", "xls", "csv", "ods"])
        .pick_file()
    else {
        return Ok(None);
    };
    Ok(Some(register_picked_path(&app, &path.to_string_lossy())?))
}

#[tauri::command]
pub fn ws_pick_files(app: AppHandle) -> Result<Vec<PickedPath>, String> {
    let Some(paths) = rfd::FileDialog::new()
        .set_title("Pilih file Excel (bisa banyak)")
        .add_filter("Semua file", &["*"])
        .add_filter("Excel / CSV", &["xlsx", "xlsm", "xlsb", "xls", "csv", "ods"])
        .pick_files()
    else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for path in paths {
        out.push(register_picked_path(&app, &path.to_string_lossy())?);
    }
    Ok(out)
}

#[tauri::command]
pub fn ws_open_example(app: AppHandle) -> Result<PickedPath, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("contoh-lokana");
    std::fs::create_dir_all(dir.join("Weekly Stock").join("URBAN REP"))
        .map_err(|e| e.to_string())?;
    let csv = dir.join("Weekly Stock").join("URBAN REP").join("Contoh Sales & Stock.csv");
    if !csv.exists() {
        std::fs::write(&csv, "Pelanggan,Piutang,Status\nToko Jaya,1500000,Belum lunas\nToko Makmur,500000,Lunas\n")
            .map_err(|e| e.to_string())?;
    }
    register_picked_path(&app, &dir.to_string_lossy())
}

#[tauri::command]
pub fn ws_set_permissions(
    app: AppHandle,
    id: String,
    create: bool,
    read: bool,
    edit: bool,
    delete: bool,
) -> Result<Workspace, String> {
    let mut store = load_store(&app);
    let ws = store
        .workspaces
        .iter_mut()
        .find(|w| w.id == id)
        .ok_or("Workspace tidak ditemukan.")?;
    ws.permissions = Permissions { create, read, edit, delete };
    let out = ws.clone();
    save_store(&app, &store)?;
    audit(&app, &out.name, "set_permissions", &out.path,
          &format!("create={create} read={read} edit={edit} delete={delete}"));
    Ok(out)
}

#[tauri::command]
pub fn ws_remove(app: AppHandle, id: String) -> Result<(), String> {
    let mut store = load_store(&app);
    let removed = store.workspaces.iter().find(|w| w.id == id).cloned();
    store.workspaces.retain(|w| w.id != id);
    save_store(&app, &store)?;
    if let Some(ws) = removed {
        audit(&app, &ws.name, "remove_workspace", &ws.path, "izin dicabut");
    }
    Ok(())
}

#[tauri::command]
pub fn ws_stop(app: AppHandle) -> Result<(), String> {
    let mut store = load_store(&app);
    store.stopped = true;
    save_store(&app, &store)?;
    audit(&app, "-", "STOP", "-", "semua akses workspace dihentikan");
    Ok(())
}

#[tauri::command]
pub fn ws_resume(app: AppHandle) -> Result<(), String> {
    let mut store = load_store(&app);
    store.stopped = false;
    save_store(&app, &store)?;
    audit(&app, "-", "resume", "-", "akses workspace dibuka lagi oleh user");
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
pub struct FileEntry {
    pub rel: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub ext: String,
    /// v0.1.4: can Lokana preview this file as Excel/CSV today?
    pub supported: bool,
    /// Human status for unsupported spreadsheet formats, so a
    /// .xls/.xlsb file is shown with a clear reason instead of
    /// silently disappearing from the picker (URBAN REP bug).
    pub status: String,
    /// Last-modified epoch ms (0 if unknown) for newest-first sort.
    pub modified_ms: u64,
}

pub fn spreadsheet_support(ext: &str) -> (bool, &'static str) {
    match ext {
        "xlsx" | "xlsm" => (true, "Excel siap dibuka"),
        "csv" => (true, "CSV siap dibuka"),
        "xlsb" => (false, "Format .xlsb belum didukung preview; simpan sebagai .xlsx di Excel"),
        "xls" => (false, "Format .xls lama belum didukung preview; simpan sebagai .xlsx di Excel"),
        "ods" => (false, "Format .ods belum didukung preview; simpan sebagai .xlsx"),
        _ => (false, ""),
    }
}
pub fn is_spreadsheet_ext(ext: &str) -> bool {
    matches!(ext, "xlsx" | "xlsm" | "xlsb" | "xls" | "csv" | "ods")
}

#[derive(Clone, Debug, Serialize)]
pub struct ScanReport {
    pub root: String,
    pub start: String,
    pub exists: bool,
    pub is_dir: bool,
    pub canonical: String,
    pub read_permission: bool,
    pub stopped: bool,
    pub first_level_entries: usize,
    pub total_entries: usize,
    pub file_count: usize,
    pub dir_count: usize,
    pub excel_count: usize,
    pub supported_count: usize,
    pub max_depth_reached: usize,
    pub truncated: bool,
    pub extensions: BTreeMap<String, usize>,
    pub errors: Vec<String>,
    pub rejected: Vec<String>,
    pub files: Vec<FileEntry>,
}

/// Recursive workspace scan with full diagnostics (v0.1.6).
/// "Scan 0, no error" is a bug: every empty result now says
/// exactly which path the backend received, whether it
/// exists, what read_dir returned, which extensions were
/// seen, and why entries were rejected.
pub fn scan_workspace(root: &Path, subdir: &str) -> ScanReport {
    let mut report = ScanReport {
        root: root.to_string_lossy().to_string(),
        start: String::new(),
        exists: root.exists(),
        is_dir: root.is_dir(),
        canonical: root.canonicalize().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        read_permission: true,
        stopped: false,
        first_level_entries: 0,
        total_entries: 0,
        file_count: 0,
        dir_count: 0,
        excel_count: 0,
        supported_count: 0,
        max_depth_reached: 0,
        truncated: false,
        extensions: BTreeMap::new(),
        errors: Vec::new(),
        rejected: Vec::new(),
        files: Vec::new(),
    };
    let start = match resolve_in_root(root, subdir) {
        Ok(p) => p,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    report.start = start.to_string_lossy().to_string();
    report.exists = start.exists();
    report.is_dir = start.is_dir();
    if !report.exists {
        report.errors.push(format!("Folder tidak ditemukan backend: {}", start.display()));
        return report;
    }
    if !report.is_dir {
        report.errors.push(format!("Path bukan folder: {}", start.display()));
        return report;
    }
    let mut stack: Vec<(PathBuf, usize)> = vec![(start.clone(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        report.max_depth_reached = report.max_depth_reached.max(depth);
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => {
                report.errors.push(format!(
                    "read_dir gagal untuk {}: {e}. Periksa izin Windows/OneDrive/antivirus.",
                    dir.display()
                ));
                continue;
            }
        };
        let mut children: Vec<PathBuf> = Vec::new();
        for entry in entries {
            match entry {
                Ok(e) => children.push(e.path()),
                Err(e) => report.rejected.push(format!("entri di {} ditolak OS: {e}", dir.display())),
            }
        }
        if depth == 0 {
            report.first_level_entries = children.len();
            if children.is_empty() {
                report.errors.push(format!(
                    "read_dir {} berhasil tetapi mengembalikan 0 entri level pertama. Folder benar-benar kosong dari sisi backend, atau isinya shortcut/placeholder yang tidak terbaca sebagai file.",
                    dir.display()
                ));
            }
        }
        children.sort_by_key(|p| p.to_string_lossy().to_lowercase());
        for path in children {
            if report.files.len() >= MAX_LIST_ENTRIES {
                report.truncated = true;
                report.rejected.push(format!(
                    "batas {MAX_LIST_ENTRIES} entri tercapai; file berikutnya tidak dipindai"
                ));
                break;
            }
            let meta = match std::fs::symlink_metadata(&path) {
                Ok(m) => Some(m),
                Err(e) => {
                    report.rejected.push(format!("{}: metadata gagal: {e}", path.display()));
                    None
                }
            };
            let is_symlink = meta.as_ref().map(|m| m.file_type().is_symlink()).unwrap_or(false);
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false) && !is_symlink;
            if is_symlink {
                report.rejected.push(format!(
                    "{}: symlink/junction tidak diikuti demi keamanan workspace",
                    path.display()
                ));
            }
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let rel = path.strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| {
                    report.rejected.push(format!(
                        "{}: strip_prefix root {} gagal, nama file dipakai sebagai rel",
                        path.display(), root.display()
                    ));
                    name.clone()
                });
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !is_dir {
                *report.extensions.entry(if ext.is_empty() { "(tanpa ekstensi)".into() } else { ext.clone() })
                    .or_insert(0) += 1;
                if ext == "lnk" {
                    report.rejected.push(format!(
                        "{}: shortcut .lnk, bukan file Excel asli; pilih file/folder targetnya",
                        path.display()
                    ));
                }
            }
            let (supported, status) = spreadsheet_support(&ext);
            let modified_ms = meta.as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if is_dir { report.dir_count += 1; } else { report.file_count += 1; }
            if is_spreadsheet_ext(&ext) && !is_dir {
                report.excel_count += 1;
                if supported { report.supported_count += 1; }
            }
            report.files.push(FileEntry {
                rel, name, is_dir,
                size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                ext, supported, status: status.to_string(), modified_ms,
            });
            if is_dir {
                if depth < MAX_LIST_DEPTH {
                    stack.push((path, depth + 1));
                } else {
                    report.rejected.push(format!(
                        "{}: kedalaman maksimum {MAX_LIST_DEPTH} tercapai, subfolder tidak dipindai",
                        path.display()
                    ));
                }
            }
        }
        if report.truncated { break; }
    }
    report.files.sort_by(|a, b| {
        let rank = |e: &FileEntry| if is_spreadsheet_ext(&e.ext) && !e.is_dir { 0 } else if e.is_dir { 1 } else { 2 };
        rank(a).cmp(&rank(b))
            .then(b.modified_ms.cmp(&a.modified_ms))
            .then(a.rel.to_lowercase().cmp(&b.rel.to_lowercase()))
    });
    report.total_entries = report.files.len();
    if report.excel_count == 0 && report.errors.is_empty() {
        report.errors.push(format!(
            "Scan selesai: {} entri, {} file, ekstensi ditemukan {:?}, tetapi 0 Excel/CSV. File mungkin di folder lain, berupa shortcut, atau ekstensinya bukan spreadsheet.",
            report.total_entries, report.file_count, report.extensions
        ));
    }
    report
}

pub fn list_files_in(root: &Path, subdir: &str) -> Result<Vec<FileEntry>, String> {
    let report = scan_workspace(root, subdir);
    if (!report.exists || !report.is_dir) && !report.errors.is_empty() {
        return Err(report.errors.join(" "));
    }
    Ok(report.files)
}

#[tauri::command]
pub fn ws_scan_files(app: AppHandle, id: String, subdir: Option<String>) -> Result<ScanReport, String> {
    let store = load_store(&app);
    let ws = get_workspace(&app, &id, "read")?;
    let mut report = scan_workspace(Path::new(&ws.path), subdir.as_deref().unwrap_or(""));
    report.read_permission = ws.permissions.read;
    report.stopped = store.stopped;
    audit(&app, &ws.name, "scan_files", &ws.path, &format!(
        "level1={} total={} excel={} errors={} rejected={}",
        report.first_level_entries, report.total_entries, report.excel_count,
        report.errors.len(), report.rejected.len()
    ));
    Ok(report)
}

#[tauri::command]
pub fn ws_list_files(app: AppHandle, id: String, subdir: Option<String>) -> Result<Vec<FileEntry>, String> {
    Ok(ws_scan_files(app, id, subdir)?.files)
}

#[tauri::command]
pub fn ws_create_file(app: AppHandle, id: String, rel: String, content: String) -> Result<String, String> {
    let ws = get_workspace(&app, &id, "create")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    if target.exists() {
        return Err("File sudah ada; create tidak menimpa file lama.".into());
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&target, content).map_err(|e| e.to_string())?;
    audit(&app, &ws.name, "create_file", &rel, "dibuat");
    Ok(rel)
}

#[tauri::command]
pub fn ws_read_text(app: AppHandle, id: String, rel: String) -> Result<String, String> {
    let ws = get_workspace(&app, &id, "read")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    let meta = std::fs::metadata(&target).map_err(|e| e.to_string())?;
    if meta.len() > MAX_TEXT_BYTES {
        return Err("File teks terlalu besar untuk dibaca utuh (maks 256 KB).".into());
    }
    let text = std::fs::read_to_string(&target).map_err(|e| e.to_string())?;
    audit(&app, &ws.name, "read_text", &rel, "dibaca");
    Ok(text)
}

fn trash_dir(app: &AppHandle, ws_id: &str) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("trash").join(ws_id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

#[derive(Serialize)]
pub struct TrashEntry {
    pub trash_name: String,
    pub original_rel: String,
    pub size: u64,
}

/// Pindah file ke trash Lokana. Mengembalikan nama di trash untuk restore.
/// Pemanggil (UI/agent) wajib konfirmasi user sebelum memanggil ini.
pub fn delete_to_trash(app: &AppHandle, ws: &Workspace, rel: &str) -> Result<String, String> {
    let target = resolve_in_root(Path::new(&ws.path), rel)?;
    if !target.is_file() {
        return Err("Hanya file yang bisa dihapus ke trash (bukan folder).".into());
    }
    let dir = trash_dir(app, &ws.id)?;
    let base = target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let trash_name = format!("{}__{}", now_ms(), base);
    std::fs::rename(&target, dir.join(&trash_name)).map_err(|e| format!("Gagal memindah ke trash: {e}"))?;
    invalidate_excel_cache(&target);
    // Catat asal file supaya restore tahu tujuannya.
    let _ = std::fs::write(dir.join(format!("{trash_name}.origin")), rel);
    audit(app, &ws.name, "delete_to_trash", rel, &trash_name);
    Ok(trash_name)
}

#[tauri::command]
pub fn ws_delete_file(app: AppHandle, id: String, rel: String) -> Result<String, String> {
    let ws = get_workspace(&app, &id, "delete")?;
    delete_to_trash(&app, &ws, &rel)
}

#[tauri::command]
pub fn ws_list_trash(app: AppHandle, id: String) -> Result<Vec<TrashEntry>, String> {
    let ws = get_workspace(&app, &id, "read")?;
    let dir = trash_dir(&app, &ws.id)?;
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".origin") {
                continue;
            }
            let original_rel = std::fs::read_to_string(dir.join(format!("{name}.origin"))).unwrap_or_default();
            out.push(TrashEntry {
                trash_name: name,
                original_rel,
                size: entry.metadata().map(|m| m.len()).unwrap_or(0),
            });
        }
    }
    out.sort_by(|a, b| b.trash_name.cmp(&a.trash_name));
    Ok(out)
}

#[tauri::command]
pub fn ws_restore_trash(app: AppHandle, id: String, trash_name: String) -> Result<String, String> {
    let ws = get_workspace(&app, &id, "edit")?;
    if trash_name.contains('/') || trash_name.contains('\\') || trash_name.contains("..") {
        return Err("Nama trash tidak valid.".into());
    }
    let dir = trash_dir(&app, &ws.id)?;
    let original_rel = std::fs::read_to_string(dir.join(format!("{trash_name}.origin")))
        .map_err(|_| "Catatan asal file trash tidak ditemukan.".to_string())?;
    let target = resolve_in_root(Path::new(&ws.path), original_rel.trim())?;
    if target.exists() {
        return Err("File tujuan sudah ada lagi; restore dibatalkan agar tidak menimpa.".into());
    }
    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::rename(dir.join(&trash_name), &target).map_err(|e| e.to_string())?;
    invalidate_excel_cache(&target);
    let _ = std::fs::remove_file(dir.join(format!("{trash_name}.origin")));
    audit(&app, &ws.name, "restore_trash", &original_rel, "dipulihkan");
    Ok(original_rel)
}

// ---------------- Excel ----------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CellEdit {
    pub cell: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CellDiff {
    pub cell: String,
    pub old_value: String,
    pub old_formula: String,
    pub new_value: String,
}

#[derive(Clone, Serialize)]
pub struct SheetPreview {
    pub sheets: Vec<String>,
    pub sheet: String,
    /// Baris x kolom; tiap cell {v: nilai tampil, f: formula atau ""}
    pub rows: Vec<Vec<PreviewCell>>,
    pub max_row: u32,
    pub max_col: u32,
    pub truncated: bool,
}

#[derive(Clone, Serialize)]
pub struct PreviewCell {
    pub v: String,
    pub f: String,
}

pub fn col_name(mut col: u32) -> String {
    let mut s = String::new();
    while col > 0 {
        let rem = (col - 1) % 26;
        s.insert(0, (b'A' + rem as u8) as char);
        col = (col - 1) / 26;
    }
    if s.is_empty() { "A".into() } else { s }
}

/// "B12" -> (col=2, row=12). Menolak referensi tidak valid.
pub fn parse_cell_ref(cell: &str) -> Result<(u32, u32), String> {
    let cell = cell.trim().to_uppercase().replace('$', "");
    let split = cell.find(|c: char| c.is_ascii_digit()).ok_or_else(|| format!("Referensi cell tidak valid: {cell}"))?;
    let (letters, digits) = cell.split_at(split);
    if letters.is_empty() || digits.is_empty() || !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(format!("Referensi cell tidak valid: {cell}"));
    }
    let mut col: u32 = 0;
    for c in letters.chars() {
        col = col * 26 + (c as u32 - 'A' as u32 + 1);
    }
    let row: u32 = digits.parse().map_err(|_| format!("Referensi cell tidak valid: {cell}"))?;
    if col == 0 || row == 0 || col > 16384 || row > 1_048_576 {
        return Err(format!("Referensi cell di luar batas Excel: {cell}"));
    }
    Ok((col, row))
}

fn sheet_dims(sheet: &umya_spreadsheet::Worksheet) -> (u32, u32) {
    let mut max_row = 0u32;
    let mut max_col = 0u32;
    for cell in sheet.cells() {
        let coord = cell.get_coordinate();
        max_col = max_col.max(coord.get_col_num());
        max_row = max_row.max(coord.get_row_num());
    }
    (max_row, max_col)
}

pub fn preview_workbook(path: &Path, sheet_name: Option<&str>, search: Option<&str>) -> Result<SheetPreview, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "csv" {
        return preview_csv(path, search);
    }
    if ext == "xls" || ext == "xlsb" || ext == "ods" {
        let (_, status) = spreadsheet_support(&ext);
        return Err(status.to_string());
    }
    let book = umya_spreadsheet::reader::xlsx::read(path)
        .map_err(|e| format!("Gagal membuka Excel: {e:?}"))?;
    let sheets: Vec<String> = book.sheet_collection().iter().map(|s| s.name().to_string()).collect();
    if sheets.is_empty() {
        return Err("Workbook tidak punya sheet.".into());
    }
    let chosen = sheet_name
        .filter(|n| sheets.iter().any(|s| s == n))
        .unwrap_or(&sheets[0])
        .to_string();
    let sheet = book.sheet_by_name(&chosen).map_err(|e| format!("Sheet tidak ditemukan: {e:?}"))?;
    let (max_row, max_col) = sheet_dims(sheet);
    let rows_cap = max_row.min(MAX_PREVIEW_ROWS);
    let cols_cap = max_col.min(MAX_PREVIEW_COLS);
    let needle = search.unwrap_or("").trim().to_lowercase();
    let mut rows = Vec::new();
    for r in 1..=rows_cap.max(1) {
        let mut row = Vec::new();
        let mut hit = needle.is_empty();
        for c in 1..=cols_cap.max(1) {
            let (v, f) = match sheet.cell((c, r)) {
                Some(cell) => (cell.value().to_string(), cell.formula().to_string()),
                None => (String::new(), String::new()),
            };
            if !hit && v.to_lowercase().contains(&needle) {
                hit = true;
            }
            row.push(PreviewCell { v, f });
        }
        if hit {
            rows.push(row);
        }
    }
    Ok(SheetPreview {
        sheets,
        sheet: chosen,
        rows,
        max_row,
        max_col,
        truncated: max_row > MAX_PREVIEW_ROWS || max_col > MAX_PREVIEW_COLS,
    })
}

fn preview_csv(path: &Path, search: Option<&str>) -> Result<SheetPreview, String> {
    let raw = std::fs::read(path).map_err(|e| format!("Gagal membaca CSV: {e}"))?;
    if raw.len() > 64 * 1024 * 1024 { return Err("CSV terlalu besar untuk preview (maks 64 MB).".into()); }
    let text = String::from_utf8_lossy(&raw).replace("\r\n", "\n");
    let first = text.lines().next().unwrap_or("");
    let delim = if first.matches(';').count() > first.matches(',').count() { ';' } else { ',' };
    let needle = search.unwrap_or("").trim().to_lowercase();
    let mut rows = Vec::new();
    let mut max_col = 0u32;
    let mut total = 0u32;
    for line in text.lines() {
        total += 1;
        if total > MAX_PREVIEW_ROWS { continue; }
        let mut cells = Vec::new();
        let mut cur = String::new();
        let mut quoted = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '"' {
                if quoted && chars.peek() == Some(&'"') { cur.push('"'); chars.next(); } else { quoted = !quoted; }
            } else if c == delim && !quoted {
                cells.push(PreviewCell { v: cur.clone(), f: String::new() }); cur.clear();
            } else { cur.push(c); }
        }
        cells.push(PreviewCell { v: cur, f: String::new() });
        max_col = max_col.max(cells.len() as u32);
        if needle.is_empty() || cells.iter().any(|c| c.v.to_lowercase().contains(&needle)) {
            rows.push(cells.into_iter().take(MAX_PREVIEW_COLS as usize).collect());
        }
    }
    Ok(SheetPreview { sheets: vec!["CSV".into()], sheet: "CSV".into(), rows, max_row: total, max_col, truncated: total > MAX_PREVIEW_ROWS || max_col > MAX_PREVIEW_COLS })
}

#[tauri::command]
pub fn xl_open(
    app: AppHandle,
    id: String,
    rel: String,
    sheet: Option<String>,
    search: Option<String>,
) -> Result<SheetPreview, String> {
    let ws = get_workspace(&app, &id, "read")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    let ext = target.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (supported, status) = spreadsheet_support(&ext);
    if !supported && is_spreadsheet_ext(&ext) {
        return Err(status.to_string());
    }
    let out = preview_workbook_cached(&target, sheet.as_deref(), search.as_deref())?;
    audit(&app, &ws.name, "excel_open", &rel, &format!("sheet {}", out.sheet));
    Ok(out)
}

/// v0.1.8: buka file terizin di Microsoft Excel asli (aplikasi default
/// Windows untuk spreadsheet). Ini BUKAN embedding OLE dan bukan iframe:
/// Excel asli berjalan sebagai aplikasi Windows sendiri, sementara grid
/// Lokana tetap terkontrol penuh oleh Lokana/agent/MCP.
#[tauri::command]
pub fn xl_open_external(app: AppHandle, id: String, rel: String) -> Result<String, String> {
    let ws = get_workspace(&app, &id, "read")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    if !target.is_file() { return Err("File tidak ditemukan.".into()); }
    #[cfg(target_os = "windows")]
    {
        // ShellExecuteW "open", bukan cmd /C start: cmd adalah
        // proses console yang berkedip dari GUI tanpa console
        // dan mengacak path berspasi/quote. Pola sama dengan
        // open_file di lib.rs.
        use windows::core::{w, PCWSTR};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide: Vec<u16> = target
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let r = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (r.0 as isize) <= 32 {
            return Err("Gagal membuka Excel asli (ShellExecuteW).".into());
        }
    }
    #[cfg(target_os = "macos")]
    {
        crate::hidden_cmd::hidden_command("open").arg(&target).spawn()
            .map_err(|e| format!("Gagal membuka aplikasi spreadsheet: {e}"))?;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        crate::hidden_cmd::hidden_command("xdg-open").arg(&target).spawn()
            .map_err(|e| format!("Gagal membuka aplikasi spreadsheet: {e}"))?;
    }
    audit(&app, &ws.name, "excel_open_external", &rel, "opened in desktop spreadsheet app");
    Ok("File dibuka di Excel/aplikasi spreadsheet asli. Grid Lokana tetap bisa mengontrol cell/range/formula.".into())
}

/// Cleanup COM bersama (akar read-only): instance Excel
/// hasil New-Object yang Visible tanpa Close/Quit/Release
/// tetap hidup memegang lock file sesudah PowerShell keluar,
/// sehingga open berikutnya (embed/edit) jatuh read-only
/// "File in Use" yang ditelan DisplayAlerts=$false. Setiap
/// skrip COM sekali-jalan WAJIB finally Close-LokanaExcel:
/// workbook ditutup tanpa simpan (Save eksplisit sudah
/// jalan sebelum finally), DisplayAlerts dipulihkan ke
/// nilai awal, Quit, ReleaseComObject, GC finalizer supaya
/// lock benar-benar lepas sebelum proses PowerShell keluar.
/// Pengecualian satu-satunya: excel_com_open (embed), yang
/// instance-nya memang harus tetap hidup tertempel.
const COM_FINALLY_PS: &str = r#"
function Close-LokanaExcel($excel, $wb, $alerts0) {
  if ($null -ne $wb) { try { $wb.Close($false) } catch {} }
  if ($null -ne $excel) {
    try { $excel.DisplayAlerts = $alerts0 } catch {}
    try { $excel.Quit() } catch {}
  }
  foreach ($o in @($wb, $excel)) {
    if ($null -ne $o) { try { [void][Runtime.InteropServices.Marshal]::ReleaseComObject($o) } catch {} }
  }
  [GC]::Collect(); [GC]::WaitForPendingFinalizers()
}
"#;

/// v0.1.8 COM Automation control: Lokana meminta Excel asli (bila
/// terpasang di Windows) menulis satu cell/range A1 lalu menyimpan.
/// Nilai diteruskan lewat environment variable, bukan disisipkan ke
/// skrip, untuk menghindari injeksi. Backup dibuat dulu, izin edit
/// wajib, audit dicatat. Bila Excel/COM tidak tersedia, error jelas
/// dan grid Lokana tetap menjadi jalur terkontrol penuh.
#[tauri::command]
pub async fn xl_excel_com_edit(
    app: AppHandle,
    id: String,
    rel: String,
    sheet: String,
    cell: String,
    value: String,
) -> Result<ApplyResult, String> {
    let ws = get_workspace(&app, &id, "edit")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    let (col, row) = parse_cell_ref(&cell)?;
    let cell_ref = format!("{}{}", col_name(col), row);
    if value.len() > 8000 { return Err("Nilai cell terlalu panjang.".into()); }
    if sheet.len() > 128 || sheet.chars().any(|c| c.is_control()) {
        return Err("Nama sheet tidak valid.".into());
    }
    let edits = vec![CellEdit { cell: cell_ref.clone(), value: value.clone() }];
    let diff = diff_edits(&target, &sheet, &edits)?;
    let backups = backup_dir(&app, &ws.id)?;
    std::fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
    let base = target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "workbook.xlsx".into());
    let backup_name = format!("{}__{}", now_ms(), base);
    std::fs::copy(&target, backups.join(&backup_name)).map_err(|e| format!("Gagal membuat backup: {e}"))?;

    #[cfg(target_os = "windows")]
    {
        let script = format!("{}\n{}", COM_FINALLY_PS, r#"
$ErrorActionPreference = 'Stop'
$excel = $null; $wb = $null; $alerts0 = $true
try {
  $excel = New-Object -ComObject Excel.Application
  $excel.Visible = $true
  $alerts0 = $excel.DisplayAlerts
  $excel.DisplayAlerts = $false
  $wb = $excel.Workbooks.Open($env:LOKANA_XL_PATH, 0, $false, 5, '', '', $true)
  if ($wb.ReadOnly) { throw "File terkunci/read-only (masih dibuka instance Excel lain): $($wb.FullName). Tutup instance itu lalu coba lagi; edit dibatalkan, file tidak diubah." }
  $ws = $wb.Worksheets.Item($env:LOKANA_XL_SHEET)
  $range = $ws.Range($env:LOKANA_XL_CELL)
  if ($env:LOKANA_XL_VALUE.StartsWith('=')) { $range.Formula = $env:LOKANA_XL_VALUE }
  else { $range.Value2 = $env:LOKANA_XL_VALUE }
  $wb.Save()
} finally { Close-LokanaExcel $excel $wb $alerts0 }
"#);
        excel_com_powershell(&script, &[
            ("LOKANA_XL_PATH", target.to_string_lossy().to_string()),
            ("LOKANA_XL_SHEET", sheet.clone()),
            ("LOKANA_XL_CELL", cell_ref.clone()),
            ("LOKANA_XL_VALUE", value.clone()),
        ]).map_err(|e| format!(
            "Excel asli/COM tidak bisa mengedit (backup aman {backup_name}): {e}"
        ))?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        return Err("Kontrol COM Excel asli hanya tersedia di Windows dengan Microsoft Excel terpasang. Gunakan grid Lokana yang terkontrol penuh.".into());
    }
    invalidate_excel_cache(&target);
    audit(&app, &ws.name, "excel_com_edit", &rel,
          &format!("sheet {sheet} cell {cell_ref} via Excel COM, backup {backup_name}"));
    Ok(ApplyResult { diff, backup_name })
}


/// v0.1.9 deep real-Excel COM control. Full Excel features live in
/// Microsoft Excel itself; Lokana detects it, opens the workbook there,
/// and controls workbook/sheet/range/formula/format/chart/pivot-refresh
/// through COM Automation with permission, backup (writes), and audit.
/// The Lokana grid is a controlled companion, not a claim of embedded
/// full Excel. All user values pass via environment variables.
#[derive(Serialize)]
pub struct ExcelComStatus {
    pub installed: bool,
    pub version: String,
    pub detail: String,
}

/// Timeout COM (audit hang v0.3.12): output tanpa timeout lama
/// tanpa timeout — Excel hung/dialog menunggu membuat
/// PowerShell COM menggantung selamanya, thread watchdog/
/// command ikut macet dan inflight tidak pernah lepas.
/// Sekarang: spawn + baca stdout/stderr di thread pembaca
/// (anti deadlock pipe penuh), poll try_wait, kill
/// PowerShell sesudah timeout, error menyebut timeout-nya.
/// Excel-nya sendiri tidak dibunuh (workbook user aman).
pub const COM_TIMEOUT_MS: u64 = 20_000;
pub const COM_WATCHDOG_TIMEOUT_MS: u64 = 8_000;
/// Single-flight COM global (veto): semua PowerShell COM
/// Excel (open/reassert/edit/action/status) serial lewat
/// satu mutex, tidak pernah dua COM bersamaan ke Excel.
fn com_single_flight() -> &'static Mutex<()> {
    static COM_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    COM_LOCK.get_or_init(|| Mutex::new(()))
}
fn excel_com_powershell(script: &str, envs: &[(&str, String)]) -> Result<String, String> {
    excel_com_powershell_timeout(script, envs, COM_TIMEOUT_MS)
}
fn excel_com_powershell_timeout(
    script: &str,
    envs: &[(&str, String)],
    timeout_ms: u64,
) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        use std::io::Read;
        let _com_guard = com_single_flight().lock().unwrap();
        let mut cmd = crate::hidden_cmd::hidden_command("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", script])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        for (k, v) in envs { cmd.env(k, v); }
        let mut child = cmd.spawn()
            .map_err(|e| format!("Gagal menjalankan COM Automation Excel: {e}"))?;
        let mut out_pipe = child.stdout.take();
        let mut err_pipe = child.stderr.take();
        let out_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(pipe) = out_pipe.as_mut() { let _ = pipe.read_to_end(&mut buf); }
            buf
        });
        let err_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(pipe) = err_pipe.as_mut() { let _ = pipe.read_to_end(&mut buf); }
            buf
        });
        let start = std::time::Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if start.elapsed().as_millis() as u64 >= timeout_ms {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = out_thread.join();
                        let _ = err_thread.join();
                        return Err(format!(
                            "COM Excel timeout {timeout_ms}ms: Excel tidak merespons (Not Responding/dialog menunggu?). PowerShell COM dihentikan, Excel tidak dibunuh."
                        ));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => return Err(format!("Gagal menunggu COM Automation Excel: {e}")),
            }
        };
        let stdout = out_thread.join().unwrap_or_default();
        let stderr = err_thread.join().unwrap_or_default();
        if !status.success() {
            return Err(format!("Excel asli/COM gagal: {}", String::from_utf8_lossy(&stderr).trim()));
        }
        Ok(String::from_utf8_lossy(&stdout).trim().to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (script, envs, timeout_ms);
        Err("Microsoft Excel asli lewat COM hanya tersedia di Windows dengan Excel terpasang.".into())
    }
}

#[tauri::command]
pub async fn xl_excel_status() -> ExcelComStatus {
    let script = format!("{}\n{}", COM_FINALLY_PS, r#"
$ErrorActionPreference = 'Stop'
$excel = $null
try {
  $excel = New-Object -ComObject Excel.Application
  Write-Output $excel.Version
} finally { Close-LokanaExcel $excel $null $true }
"#);
    match excel_com_powershell(&script, &[]) {
        Ok(v) => ExcelComStatus { installed: true, version: v.clone(),
            detail: format!("Microsoft Excel asli terdeteksi (versi {v}). Fitur penuh Excel ada di Excel asli; Lokana mengontrolnya lewat COM.") },
        Err(e) => ExcelComStatus { installed: false, version: String::new(),
            detail: format!("Microsoft Excel asli tidak terdeteksi: {e} Grid Lokana tetap pendamping terkontrol.") },
    }
}

#[tauri::command]
pub async fn xl_excel_com_action(
    app: AppHandle,
    id: String,
    rel: String,
    sheet: String,
    range: String,
    action: String,
    value: String,
) -> Result<String, String> {
    let write = matches!(action.as_str(),
        "write" | "format_bold" | "format_fill" | "number_format" | "add_sheet" | "chart" | "pivot_refresh" | "calculate_save");
    if !matches!(action.as_str(),
        "read" | "write" | "format_bold" | "format_fill" | "number_format" | "add_sheet" | "chart" | "pivot_refresh" | "calculate_save" | "sheets") {
        return Err("Aksi Excel asli tidak dikenal.".into());
    }
    let ws = get_workspace(&app, &id, if write { "edit" } else { "read" })?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    if !target.is_file() { return Err("File tidak ditemukan.".into()); }
    if sheet.len() > 128 || sheet.chars().any(|c| c.is_control()) { return Err("Nama sheet tidak valid.".into()); }
    if range.len() > 64 || !range.chars().all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '$') {
        return Err("Range tidak valid. Contoh: A1 atau A1:D20.".into());
    }
    if value.len() > 8000 { return Err("Nilai terlalu panjang.".into()); }
    let mut backup_name = String::new();
    if write {
        let backups = backup_dir(&app, &ws.id)?;
        std::fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
        let base = target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "workbook.xlsx".into());
        backup_name = format!("{}__{}", now_ms(), base);
        std::fs::copy(&target, backups.join(&backup_name)).map_err(|e| format!("Gagal membuat backup: {e}"))?;
    }
    let script = format!("{}\n{}", COM_FINALLY_PS, r#"
$ErrorActionPreference = 'Stop'
$excel = $null; $wb = $null; $alerts0 = $true
try {
  $excel = New-Object -ComObject Excel.Application
  $excel.Visible = $true
  $alerts0 = $excel.DisplayAlerts
  $excel.DisplayAlerts = $false
  $action = $env:LOKANA_XL_ACTION
  $isWrite = @('write','format_bold','format_fill','number_format','add_sheet','chart','pivot_refresh','calculate_save') -contains $action
  # Aksi baca membuka ReadOnly eksplisit: tidak mengambil
  # lock, tidak memicu dialog File in Use. Aksi tulis cek
  # $wb.ReadOnly LANGSUNG sesudah Open — DisplayAlerts
  # $false menelan dialog File in Use dan Excel diam-diam
  # membuka read-only; tanpa cek ini Save gagal samar atau
  # edit hilang.
  if ($isWrite) { $wb = $excel.Workbooks.Open($env:LOKANA_XL_PATH, 0, $false, 5, '', '', $true) }
  else { $wb = $excel.Workbooks.Open($env:LOKANA_XL_PATH, 0, $true, 5, '', '', $true) }
  if ($isWrite -and $wb.ReadOnly) { throw "File terkunci/read-only (masih dibuka instance Excel lain): $($wb.FullName). Tutup instance itu lalu coba lagi; aksi dibatalkan, file tidak diubah." }
  if ($action -eq 'sheets') {
    $names = @(); foreach ($s in $wb.Worksheets) { $names += $s.Name }
    Write-Output ($names -join ', ')
  } else {
    $ws = $wb.Worksheets.Item($env:LOKANA_XL_SHEET)
    $range = $ws.Range($env:LOKANA_XL_RANGE)
    switch ($action) {
      'read' { Write-Output ([string]$range.Value2) }
      'write' {
        if ($env:LOKANA_XL_VALUE.StartsWith('=')) { $range.Formula = $env:LOKANA_XL_VALUE }
        else { $range.Value2 = $env:LOKANA_XL_VALUE }
        $wb.Save(); Write-Output 'written'
      }
      'format_bold' { $range.Font.Bold = $true; $wb.Save(); Write-Output 'bold' }
      'format_fill' { $range.Interior.Color = 65535; $wb.Save(); Write-Output 'fill' }
      'number_format' { $range.NumberFormat = $env:LOKANA_XL_VALUE; $wb.Save(); Write-Output 'number_format' }
      'add_sheet' {
        $new = $wb.Worksheets.Add()
        if ($env:LOKANA_XL_VALUE) { $new.Name = $env:LOKANA_XL_VALUE }
        $wb.Save(); Write-Output $new.Name
      }
      'chart' {
        $co = $ws.ChartObjects().Add(120, 120, 520, 320)
        $co.Chart.SetSourceData($range)
        $co.Chart.ChartType = 51
        $wb.Save(); Write-Output 'chart'
      }
      'pivot_refresh' {
        foreach ($pt in $ws.PivotTables()) { $pt.RefreshTable() }
        $wb.RefreshAll(); $wb.Save(); Write-Output 'pivot_refreshed'
      }
      'calculate_save' { $excel.Calculate(); $wb.Save(); Write-Output 'calculated' }
    }
  }
} finally { Close-LokanaExcel $excel $wb $alerts0 }
"#);
    let out = excel_com_powershell(&script, &[
        ("LOKANA_XL_PATH", target.to_string_lossy().to_string()),
        ("LOKANA_XL_SHEET", sheet.clone()),
        ("LOKANA_XL_RANGE", if range.is_empty() { "A1".into() } else { range.clone() }),
        ("LOKANA_XL_ACTION", action.clone()),
        ("LOKANA_XL_VALUE", value.clone()),
    ])?;
    if write { invalidate_excel_cache(&target); }
    audit(&app, &ws.name, "excel_com_action", &rel,
          &format!("action {action} sheet {sheet} range {range} via Excel COM, backup {backup_name}"));
    Ok(if backup_name.is_empty() { out } else { format!("{out} (backup {backup_name})") })
}

// ---- v0.2.0: Microsoft Excel ASLI di dalam pane tengah Lokana ----
//
// Riset (docs/REVIEW-v0.2.0.md): SetParent cross-process + WS_CHILD
// membuat Excel modern crash/readonly (parent & child wajib satu
// proses), OLE embedding deprecated sejak Office 2010. Jalur stabil:
// Excel asli berjalan sebagai prosesnya sendiri dengan fitur penuh,
// jendelanya frame utuh (v0.3.10: caption dicabut = ribbon collapse),
// dimiliki (owned) jendela Lokana, dan
// ditempel persis pada rect pane tengah — mengikuti move/resize/
// minimize Lokana seperti WhatsApp Web di dalam Lokana. Ini bukan
// redirect dan bukan grid buatan; tanpa grid buatan bila Excel
// tidak terpasang/gagal ditempel. Kontrol COM tetap lewat
// xl_excel_com_action/xl_excel_com_edit (izin, backup, audit).
#[derive(Serialize, Clone)]
pub struct ExcelEmbedStatus {
    pub embedded: bool,
    pub visible: bool,
    pub path: String,
    pub detail: String,
}

fn embed_state() -> &'static Mutex<Option<EmbedState>> {
    static STATE: OnceLock<Mutex<Option<EmbedState>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(None))
}

fn embed_status_of(st: &Option<EmbedState>) -> ExcelEmbedStatus {
    match st {
        Some(s) if s.opening && s.excel_hwnd == 0 => ExcelEmbedStatus {
            embedded: true,
            visible: s.visible,
            path: s.path.clone(),
            detail: "Membuka Excel di dalam Lokana…".into(),
        },
        Some(s) => ExcelEmbedStatus {
            embedded: true,
            visible: s.visible,
            path: s.path.clone(),
            // v0.3.11 veto syarat sukses: ribbon host 0/belum
            // penuh = verdict GAGAL yang terlihat, bukan
            // "terbuka" hijau. Watchdog monitor tetap mencoba
            // restore; Excel tidak ditutup paksa (workbook
            // pengguna tidak dikorbankan untuk verdict).
            detail: if s.diag.contains("NOT RESPONDING") {
                "Excel NOT RESPONDING di dalam Lokana. Lokana berhenti menyentuhnya (tanpa glue/COM berulang) sampai Excel responsif lagi; lihat Detail teknis.".into()
            } else if s.com_diag.contains("wbReadOnly=True") {
                "Excel tertempel tapi file READ-ONLY (terkunci instance Excel lain / write-reserved). Tutup instance lain itu, lalu buka lagi; lihat Detail teknis (wbFullName/ownerFile/zoneId).".into()
            } else if s.diag.contains("RIBBON: HILANG") {
                "Excel tertempel tapi RIBBON HILANG (tab File/Home/Insert tidak ada). Watchdog mencoba memulihkan; buka Detail teknis dan kirim screenshot-nya.".into()
            } else if s.diag.contains("RIBBON: BELUM PENUH") {
                "Excel tertempel tapi ribbon BELUM PENUH (tabs-only/minimized). Watchdog mencoba memulihkan; lihat Detail teknis.".into()
            } else {
                "Terbuka di dalam Lokana.".into()
            },
        },
        None => ExcelEmbedStatus { embedded: false, visible: false, path: String::new(),
            detail: "Belum ditempel di Lokana. Klik coba lagi.".into() },
    }
}

/// v0.3.11 ribbon watchdog state (corrector veto): monitor
/// re-checks ribbon health every tick (covers resize, panel
/// open/close/drag, service switch back) and reasserts COM
/// restore throttled/capped (embed_glue::ribbon_reassert_due).
/// Attempts reset on open and on hidden->visible transition.
#[cfg(target_os = "windows")]
static RIBBON_ATTEMPTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
#[cfg(target_os = "windows")]
static RIBBON_LAST_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(target_os = "windows")]
static RIBBON_INFLIGHT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(target_os = "windows")]
static RIBBON_WAS_VISIBLE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Berhenti spawn: COM sehat tapi child MsoCommandBar tetap
/// 0 (embed_glue::watchdog_should_stop). Reset saat open
/// (Fresh + Reopen) dan transisi hidden->visible — hide
/// ditangani sebelum stopped (watchdog_tick_decision).
#[cfg(target_os = "windows")]
static RIBBON_STOPPED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Circuit breaker hung + diag watchdog (audit hang):
/// streak deteksi IsHungAppWindow, probe Full terakhir
/// (throttle EnumChildWindows), error terakhir untuk
/// Detail teknis screenshot-able.
#[cfg(target_os = "windows")]
static RIBBON_HUNG_STREAK: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
#[cfg(target_os = "windows")]
static RIBBON_LAST_FULL_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
#[cfg(target_os = "windows")]
fn ribbon_last_error() -> &'static Mutex<String> {
    static LAST: OnceLock<Mutex<String>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(String::new()))
}
#[cfg(target_os = "windows")]
fn ribbon_watchdog_diag(excel_hwnd: isize) -> String {
    use std::sync::atomic::Ordering;
    format!(
        "watchdog: state={} attempts={}/{} inflight={} hungStreak={} hung={} circuitOpen={} lastError=[{}]",
        if RIBBON_STOPPED.load(Ordering::SeqCst) { "BERHENTI" }
        else if RIBBON_INFLIGHT.load(Ordering::SeqCst) { "COM-berjalan" }
        else { "siaga" },
        RIBBON_ATTEMPTS.load(Ordering::SeqCst),
        crate::embed_glue::RIBBON_REASSERT_MAX,
        RIBBON_INFLIGHT.load(Ordering::SeqCst) as u8,
        RIBBON_HUNG_STREAK.load(Ordering::SeqCst),
        embed_win::is_hung(excel_hwnd) as u8,
        hung_circuit_open(RIBBON_HUNG_STREAK.load(Ordering::SeqCst)) as u8,
        ribbon_last_error().lock().unwrap().clone(),
    ) + &format!(
        " excelPid={} dialogModal={}",
        embed_win::excel_pid(excel_hwnd),
        {
            let d = embed_win::excel_dialogs(excel_hwnd);
            if d.is_empty() { "tidak-ada".to_string() } else { d.join(";") }
        }
    )
}

#[cfg(target_os = "windows")]
fn ribbon_watchdog_reset() {
    use std::sync::atomic::Ordering;
    RIBBON_ATTEMPTS.store(0, Ordering::SeqCst);
    RIBBON_LAST_MS.store(now_ms(), Ordering::SeqCst);
    RIBBON_WAS_VISIBLE.store(true, Ordering::SeqCst);
    RIBBON_STOPPED.store(false, Ordering::SeqCst);
    RIBBON_HUNG_STREAK.store(0, Ordering::SeqCst);
    RIBBON_LAST_FULL_MS.store(0, Ordering::SeqCst);
    *ribbon_last_error().lock().unwrap() = String::new();
}

#[cfg(target_os = "windows")]
fn ribbon_watchdog_tick(excel_hwnd: isize) {
    use std::sync::atomic::Ordering;
    let (visible, opening, open_id, path) = {
        let guard = embed_state().lock().unwrap();
        match guard.as_ref() {
            Some(st) if st.excel_hwnd == excel_hwnd => {
                (st.visible, st.opening, st.open_id, st.path.clone())
            }
            _ => return,
        }
    };
    if opening {
        return;
    }
    // Korektor iterasi 2: keputusan murni watchdog_tick_
    // decision — !visible ditangani SEBELUM stopped, jadi
    // hide saat stopped tetap mengosongkan WAS_VISIBLE dan
    // show berikut reset budget + membersihkan STOPPED.
    // Urutan lama (STOPPED dulu) membuat watchdog mati
    // permanen sesudah stop + pindah layanan + kembali.
    let (decision, was_visible) = watchdog_tick_decision(
        visible,
        RIBBON_WAS_VISIBLE.load(Ordering::SeqCst),
        RIBBON_STOPPED.load(Ordering::SeqCst),
    );
    RIBBON_WAS_VISIBLE.store(was_visible, Ordering::SeqCst);
    match decision {
        WatchdogTick::Hidden | WatchdogTick::Stopped => return,
        WatchdogTick::Run { reset: true } => {
            // Service switch back / panel reopen: fresh budget.
            // LAST=now (bukan 0): transisi visible tidak boleh
            // spawn COM seketika; attempt pertama sesudah
            // backoff 4s bila ribbon masih hilang.
            RIBBON_ATTEMPTS.store(0, Ordering::SeqCst);
            RIBBON_LAST_MS.store(now_ms(), Ordering::SeqCst);
            RIBBON_STOPPED.store(false, Ordering::SeqCst);
            RIBBON_HUNG_STREAK.store(0, Ordering::SeqCst);
            RIBBON_LAST_FULL_MS.store(0, Ordering::SeqCst);
        }
        WatchdogTick::Run { reset: false } => {}
    }
    if RIBBON_INFLIGHT.load(Ordering::SeqCst) {
        return;
    }
    // Circuit breaker hung: Excel Not Responding tidak
    // boleh di-probe COM / di-restore. 2 deteksi beruntun
    // = berhenti + diag; streak bersih saat responsif lagi
    // (tick berikut boleh menilai ulang, budget tetap).
    if embed_win::is_hung(excel_hwnd) {
        let streak = RIBBON_HUNG_STREAK.fetch_add(1, Ordering::SeqCst) + 1;
        if hung_circuit_open(streak) && !RIBBON_STOPPED.swap(true, Ordering::SeqCst) {
            *ribbon_last_error().lock().unwrap() =
                "Excel NOT RESPONDING: watchdog BERHENTI spawn COM sampai open/transisi visible berikut".into();
            let mut guard = embed_state().lock().unwrap();
            if let Some(st) = guard.as_mut() {
                if st.excel_hwnd == excel_hwnd && st.open_id == open_id {
                    st.com_diag = format!(
                        "{} | {}",
                        st.com_diag,
                        ribbon_watchdog_diag(excel_hwnd)
                    );
                    st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
                }
            }
        }
        return;
    }
    RIBBON_HUNG_STREAK.store(0, Ordering::SeqCst);
    let attempts = RIBBON_ATTEMPTS.load(Ordering::SeqCst);
    // Cap/cooldown dicek SEBELUM probe EnumChildWindows:
    // lama probe jalan tiap tick walau attempt habis.
    match ribbon_backoff_ms(attempts) {
        None => return,
        Some(wait)
            if now_ms().saturating_sub(RIBBON_LAST_MS.load(Ordering::SeqCst)) < wait =>
        {
            return;
        }
        Some(_) => {}
    }
    // Ribbon Full terakhir <5s lalu: jangan EnumChildWindows
    // tiap tick; collapse terdeteksi maks 5s kemudian.
    if now_ms().saturating_sub(RIBBON_LAST_FULL_MS.load(Ordering::SeqCst)) < 5000
        && RIBBON_LAST_FULL_MS.load(Ordering::SeqCst) != 0
    {
        return;
    }
    let (health, _top) = embed_win::ribbon_health_of(excel_hwnd);
    if health == RibbonHealth::Full {
        RIBBON_LAST_FULL_MS.store(now_ms(), Ordering::SeqCst);
        return;
    }
    if !ribbon_reassert_due(
        health,
        attempts,
        RIBBON_LAST_MS.load(Ordering::SeqCst),
        now_ms(),
    ) {
        return;
    }
    // Dialog modal Excel: COM akan menggantung di belakang
    // dialog; jangan spawn, catat di diag watchdog.
    let dialogs = embed_win::excel_dialogs(excel_hwnd);
    if !dialogs.is_empty() {
        *ribbon_last_error().lock().unwrap() =
            format!("dialog modal Excel {}: watchdog tidak spawn COM", dialogs.join(";"));
        return;
    }
    RIBBON_INFLIGHT.store(true, Ordering::SeqCst);
    RIBBON_ATTEMPTS.store(attempts + 1, Ordering::SeqCst);
    RIBBON_LAST_MS.store(now_ms(), Ordering::SeqCst);
    std::thread::spawn(move || {
        // Watchdog tidak aktivasi (aktivasi sekali saat open).
        let result = excel_com_ribbon_reassert(excel_hwnd, &path, false);
        // COM sehat tapi child tetap 0: restore berikutnya
        // tidak mengubah apa pun; berhenti spawn powershell
        // (kedip + risiko lock) sampai open/visible berikut.
        let (health_after, _top) = embed_win::ribbon_health_of(excel_hwnd);
        // Korektor iterasi 2: penyelesaian inflight basi
        // (open_id sudah berganti karena Reopen/open baru,
        // atau opening sedang jalan) TIDAK boleh memasang
        // STOPPED sesudah reset Reopen — itu menghidupkan
        // lagi watchdog-mati-permanen lewat pintu belakang.
        let still_current = {
            let guard = embed_state().lock().unwrap();
            matches!(guard.as_ref(), Some(st)
                if st.excel_hwnd == excel_hwnd
                    && st.open_id == open_id
                    && !st.opening)
        };
        // COM timeout = Excel hung/dialog: berhenti, jangan
        // attempt kedua menembak COM ke Excel yang sama.
        let timed_out = result.contains("COM Excel timeout");
        if timed_out || result.contains("gagal") {
            *ribbon_last_error().lock().unwrap() = result.clone();
        }
        let stop = still_current
            && (watchdog_should_stop(&result, health_after) || timed_out);
        if stop {
            RIBBON_STOPPED.store(true, Ordering::SeqCst);
        }
        let result = if stop {
            format!(
                "{result} | watchdog BERHENTI spawn: COM ribbon sehat tapi child MsoCommandBar tetap h=0, restore COM tidak akan mengubahnya; kirim screenshot Detail teknis"
            )
        } else {
            result
        };
        // Snapshot di bawah lock, glue di LUAR lock (veto),
        // diag diterapkan hanya bila gen/open masih sama.
        let snapshot = {
            let guard = embed_state().lock().unwrap();
            guard.as_ref()
                .filter(|st| st.excel_hwnd == excel_hwnd && st.open_id == open_id)
                .cloned()
        };
        if let Some(snap) = snapshot {
            let show = snap.visible && embed_win::owner_usable(snap.owner_hwnd);
            let diag = if show
                && embed_win::settled(snap.excel_hwnd, snap.owner_hwnd, snap.rect, true)
            {
                None // settled: nol sentuhan, diag lama tetap
            } else {
                Some(embed_win::glue(
                    snap.excel_hwnd, snap.owner_hwnd, snap.rect, show, snap.gen, false,
                ))
            };
            let mut guard = embed_state().lock().unwrap();
            if let Some(st) = guard.as_mut() {
                if st.excel_hwnd == excel_hwnd
                    && st.open_id == open_id
                    && st.gen == snap.gen
                {
                    st.com_diag = format!(
                        "{} | watchdog#{} {} | {}",
                        st.com_diag,
                        attempts + 1,
                        result,
                        ribbon_watchdog_diag(excel_hwnd)
                    );
                    if let Some(diag) = diag {
                        st.diag = diag;
                        st.diag_hidden = !show;
                    }
                    if !st.com_diag.is_empty() && !st.diag.contains(&st.com_diag) {
                        st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
                    }
                } else if !st.visible && embed_win::is_visible(st.excel_hwnd) {
                    embed_win::show(st.excel_hwnd, false);
                }
            }
        }
        RIBBON_INFLIGHT.store(false, Ordering::SeqCst);
    });
}

fn embed_monitor(app: AppHandle, excel_hwnd: isize) {
    std::thread::spawn(move || {
        // Monitor adaptif (audit hang): 120ms hanya saat
        // belum stabil; geometri persis pane / backoff retry
        // = stabil 500ms; circuit hung = 2000ms. Lama 120ms
        // selamanya = glue+diag penuh 8,33x/dtk saat diam.
        let mut stable_streak: u32 = 0;
        loop {
        let hung_circuit = {
            #[cfg(target_os = "windows")]
            {
                hung_circuit_open(
                    RIBBON_HUNG_STREAK.load(std::sync::atomic::Ordering::SeqCst),
                )
            }
            #[cfg(not(target_os = "windows"))]
            {
                false
            }
        };
        std::thread::sleep(std::time::Duration::from_millis(monitor_sleep_ms(
            stable_streak >= 20,
            hung_circuit,
        )));
        // v0.3.7 B1: monitor_tick holds the state lock across
        // glue and is generation-stamped; a hide/resize either
        // runs wholly before a tick (tick then sees the new
        // state) or wholly after it. The v0.3.6 snapshot-then-
        // glue-outside-lock could resurrect hidden Excel and
        // enforce a stale rect/diag after a resize.
        match monitor_tick(embed_state(), excel_hwnd) {
            TickOutcome::Running => {
                #[cfg(target_os = "windows")]
                ribbon_watchdog_tick(excel_hwnd);
                let stable = {
                    let guard = embed_state().lock().unwrap();
                    guard.as_ref().map(|st| {
                        !st.visible
                            || st.diag.contains("persis pane")
                            || st.diag.contains("retry berkala backoff")
                            || st.diag.contains("NOT RESPONDING")
                    }).unwrap_or(false)
                };
                if stable {
                    stable_streak = stable_streak.saturating_add(1);
                } else {
                    stable_streak = 0;
                }
            }
            TickOutcome::Gone => return,
            TickOutcome::Closed(path) => {
                use tauri::Emitter;
                let _ = app.emit("xl-excel-embed-closed", path);
                return;
            }
        }
        }
    });
}

fn next_open_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}

/// v0.3.11 shared PowerShell ribbon restore/probe snippet
/// (corrector veto). Pure-logic mirror: embed_glue::
/// ribbon_restore_plan (unit-tested: probe-throw, Height
/// sehat rect 0, HideRibbon). Restore is NEVER gated on the
/// Height probe; toggles only when probed pressed (ExecuteMso
/// toggles); settle 400ms then re-probe so diag shows the
/// settled state, not a mid-layout read. Id display-options
/// v0.3.11 dibuang (tidak terverifikasi ada di Excel asli).
/// HideRibbon hanya di-toggle bila child MsoCommandBar
/// terukur h=0 (parameter $childH; -1 = belum terukur).
/// Registry/officeUI probe is READ-ONLY: user registry is
/// never modified or deleted by Lokana.
#[cfg(target_os = "windows")]
const RIBBON_PS: &str = r#"
function Restore-LokanaRibbon($excel, $childH) {
  $errs = @()
  $h0 = try { [int]$excel.CommandBars.Item('Ribbon').Height } catch { $errs += "height0:$($_.Exception.Message)"; '?' }
  $v0 = try { [bool]$excel.CommandBars.Item('Ribbon').Visible } catch { $errs += "visible0:$($_.Exception.Message)"; '?' }
  $m0 = try { [bool]$excel.CommandBars.GetPressedMso('MinimizeRibbon') } catch { $errs += "min0:$($_.Exception.Message)"; '?' }
  $hide0 = try { [bool]$excel.CommandBars.GetPressedMso('HideRibbon') } catch { $errs += "hideRibbon0:$($_.Exception.Message)"; '?' }
  $f0 = try { [bool]$excel.DisplayFullScreen } catch { $errs += "fs0:$($_.Exception.Message)"; '?' }
  # UNGATED restore (veto): jalan apa pun hasil probe di atas.
  # Id display-options v0.3.11 DIBUANG: tidak terverifikasi
  # ada di Excel asli (kemungkinan karangan yang selalu
  # throw), dan restore tidak boleh bergantung id tebakan.
  # Set hanya bila probed salah (veto: tanpa set unconditional
  # yang memicu layout Excel tiap reassert). SHOW.TOOLBAR
  # jalan bila child terukur 0 / belum terukur / Height<40 /
  # Visible bukan True — kasus Height nominal + child 0 tetap
  # ter-restore, ribbon sehat tidak disentuh.
  if ($f0 -eq $true) { try { $excel.DisplayFullScreen = $false } catch { $errs += "fsSet:$($_.Exception.Message)" } }
  $showRet = 'skip-sehat'
  if ($childH -le 0 -or $v0 -ne $true -or ($h0 -is [int] -and $h0 -lt 40)) {
    $showRet = try { $excel.ExecuteExcel4Macro('SHOW.TOOLBAR("Ribbon",True)') } catch { $errs += "showToolbar:$($_.Exception.Message)"; '?' }
  }
  if ($v0 -ne $true) { try { $excel.CommandBars.Item('Ribbon').Visible = $true } catch { $errs += "visibleSet:$($_.Exception.Message)" } }
  # HideRibbon HANYA di-toggle bila child MsoCommandBar
  # terukur h=0: ExecuteMso adalah toggle, toggle buta saat
  # child sehat/belum terukur bisa justru menyembunyikan
  # ribbon. $childH -1 = belum terukur (sebelum glue).
  if ($hide0 -eq $true -and $childH -eq 0) { try { $excel.CommandBars.ExecuteMso('HideRibbon') } catch { $errs += "hideRibbonToggle:$($_.Exception.Message)" } }
  if ($m0 -eq $true) { try { $excel.CommandBars.ExecuteMso('MinimizeRibbon') } catch { $errs += "unminimize:$($_.Exception.Message)" } }
  # Tanpa sleep settle (veto): re-probe langsung.
  $h1 = try { [int]$excel.CommandBars.Item('Ribbon').Height } catch { $errs += "height1:$($_.Exception.Message)"; '?' }
  $v1 = try { [bool]$excel.CommandBars.Item('Ribbon').Visible } catch { $errs += "visible1:$($_.Exception.Message)"; '?' }
  $m1 = try { [bool]$excel.CommandBars.GetPressedMso('MinimizeRibbon') } catch { $errs += "min1:$($_.Exception.Message)"; '?' }
  $hide1 = try { [bool]$excel.CommandBars.GetPressedMso('HideRibbon') } catch { $errs += "hideRibbon1:$($_.Exception.Message)"; '?' }
  $f1 = try { [bool]$excel.DisplayFullScreen } catch { $errs += "fs1:$($_.Exception.Message)"; '?' }
  $errText = (($errs -join '; ') -replace '[|\r\n]', ' ')
  return ("ribbonHeight={0}->{1} ribbonVisible={2}->{3} ribbonMinimized={4}->{5} hideRibbon={6}->{7} hideRibbonGateChildH={8} fullscreen={9}->{10} showToolbarRet={11} settleMs=0 ribbonErr=[{12}]" -f $h0, $h1, $v0, $v1, $m0, $m1, $hide0, $hide1, $childH, $f0, $f1, $showRet, $errText)
}
function Get-LokanaWorkbookDiag($excel, $wb) {
  # Diag workbook TARGET, bukan ActiveWorkbook: workbook
  # aktif bisa workbook lain (instance kedua, Protected
  # View, file lain) dan ReadOnly-nya menyesatkan.
  $errs = @()
  $pv = try { [int]$excel.ProtectedViewWindows.Count } catch { $errs += "protectedView:$($_.Exception.Message)"; '?' }
  $winCount = try { [int]$excel.Windows.Count } catch { $errs += "windows:$($_.Exception.Message)"; '?' }
  $wbCount = try { [int]$excel.Workbooks.Count } catch { $errs += "workbooks:$($_.Exception.Message)"; '?' }
  if ($null -eq $wb) {
    $errText = (($errs -join '; ') -replace '[|\r\n]', ' ')
    return ("wbTarget=tidak-ditemukan protectedViewWindows={0} windows={1} workbooks={2} wbErr=[{3}]" -f $pv, $winCount, $wbCount, $errText)
  }
  $full = try { $wb.FullName } catch { $errs += "fullName:$($_.Exception.Message)"; '?' }
  $ro = try { [bool]$wb.ReadOnly } catch { $errs += "readOnly:$($_.Exception.Message)"; '?' }
  $ror = try { [bool]$wb.ReadOnlyRecommended } catch { $errs += "readOnlyRecommended:$($_.Exception.Message)"; '?' }
  $wr = try { [bool]$wb.WriteReserved } catch { $errs += "writeReserved:$($_.Exception.Message)"; '?' }
  $wrb = try { [string]$wb.WriteReservedBy } catch { $errs += "writeReservedBy:$($_.Exception.Message)"; '?' }
  $ownerFile = 'tidak'; $ownerName = ''
  $zoneId = 'tidak-ada'
  try {
    $dir = Split-Path $full -Parent; $leaf = Split-Path $full -Leaf
    $ownerPath = Join-Path $dir ('~$' + $leaf)
    if (Test-Path -LiteralPath $ownerPath) {
      $ownerFile = 'ada'
      try { $ownerName = ((Get-Content -LiteralPath $ownerPath -Raw -ErrorAction Stop) -replace '[^\x20-\x7E]', ' ').Trim() } catch {}
      if ($ownerName.Length -gt 64) { $ownerName = $ownerName.Substring(0, 64) }
    }
    $zone = Get-Content -LiteralPath $full -Stream Zone.Identifier -ErrorAction SilentlyContinue
    foreach ($line in @($zone)) { if ($line -match 'ZoneId=(\d+)') { $zoneId = $Matches[1] } }
  } catch { $errs += "ownerZone:$($_.Exception.Message)" }
  $fullClean = ($full -replace '[|\r\n]', ' ')
  $wrbClean = ($wrb -replace '[|\r\n]', ' ')
  $ownerClean = ($ownerName -replace '[|\r\n]', ' ')
  $errText = (($errs -join '; ') -replace '[|\r\n]', ' ')
  return ("wbFullName=[{0}] wbReadOnly={1} writeReserved={2} writeReservedBy=[{3}] wbReadOnlyRecommended={4} protectedViewWindows={5} ownerFile={6} ownerName=[{7}] zoneId={8} windows={9} workbooks={10} wbErr=[{11}]" -f $fullClean, $ro, $wr, $wrbClean, $ror, $pv, $ownerFile, $ownerClean, $zoneId, $winCount, $wbCount, $errText)
}
function Get-LokanaRibbonRegistry($excel) {
  try {
    $ver = $excel.Version
    $opt = "HKCU:\Software\Microsoft\Office\$ver\Excel\Options"
    $names = @()
    if (Test-Path $opt) {
      $names = @((Get-ItemProperty $opt).PSObject.Properties.Name | Where-Object { $_ -match 'Ribbon|Toolbar|QAT|XML|FullScreen' })
    }
    $ui1 = Join-Path $env:APPDATA 'Microsoft\Excel\Excel.officeUI'
    $ui2 = Join-Path $env:LOCALAPPDATA 'Microsoft\Office\Excel.officeUI'
    $s1 = if (Test-Path $ui1) { (Get-Item $ui1).Length } else { 'absent' }
    $s2 = if (Test-Path $ui2) { (Get-Item $ui2).Length } else { 'absent' }
    return ("registryExcelOptions=[{0}] ribbonishValues=[{1}] officeUI_roamingBytes={2} officeUI_localBytes={3} (probe read-only, registry tidak diubah)" -f $opt, ($names -join ','), $s1, $s2)
  } catch {
    return ("registryProbeErr=[{0}]" -f ($_.Exception.Message -replace '[|\r\n]', ' '))
  }
}
"#;

/// COM open + WindowState assertion, FIRST open saja.
/// Reopen file yang sama TIDAK lewat sini lagi: New-Object
/// membuat instance kedua yang membuka file yang sama
/// read-only (akar read-only) — reopen memakai reassert
/// instance persis yang sudah tertempel.
/// SDI decision (tetap, tertulis di REVIEW): a second workbook
/// window / Protected View window is NOT glued; only the
/// application window returned here is. If COM attaches to a
/// different Excel instance than the glued hwnd, the diag says
/// so and the glued hwnd stays authoritative for glue.
#[cfg(target_os = "windows")]
fn excel_com_open(target: &Path) -> Result<(isize, String), String> {
    let script = format!("{}\n{}", RIBBON_PS, r#"
$ErrorActionPreference = 'Stop'
$excel = New-Object -ComObject Excel.Application
# v0.2.1 root cause: without UserControl, Excel created by automation
# QUITS when the PowerShell COM client exits and releases its reference,
# so the glued window vanished and Lokana silently fell back to the grid.
$excel.UserControl = $true
# Visible SEBELUM Workbooks.Open: ribbon host MsoCommandBar
# dibangun saat jendela Excel pertama tampil; membuka
# workbook saat Excel masih invisible lalu Visible sesudahnya
# adalah urutan yang belum pernah dihilangkan sebagai
# variabel host h=0. Rust menunggu child MsoCommandBar
# terukur sesudah skrip ini, sebelum glue.
$excel.Visible = $true
try { $excel.Interactive = $true } catch {}
$alerts0 = $excel.DisplayAlerts
$excel.DisplayAlerts = $false
try {
  $wb = $excel.Workbooks.Open($env:LOKANA_XL_PATH, 0, $false, 5, '', '', $true)
} finally {
  # DisplayAlerts dipulihkan: $false permanen menelan dialog
  # File in Use berikutnya dan menyembunyikan read-only.
  try { $excel.DisplayAlerts = $alerts0 } catch {}
}
# v0.3.6: APPLICATION window xlNormal (SetWindowPos must stick),
# WORKBOOK window xlMaximized so it fills the Excel frame.
try { if ($excel.WindowState -ne -4143) { $excel.WindowState = -4143 } } catch {}
try { if ($wb.Windows.Item(1).WindowState -ne -4137) { $wb.Windows.Item(1).WindowState = -4137 } } catch {}
# Ribbon restore UNGATED (veto v0.3.11), childH=-1 belum
# terukur sebelum glue: HideRibbon tidak di-toggle di sini,
# reassert pasca-glue yang mengukur child h=0 yang boleh.
$ribbonDiag = Restore-LokanaRibbon $excel -1
$wbDiag = Get-LokanaWorkbookDiag $excel $wb
$regDiag = Get-LokanaRibbonRegistry $excel
$appState = try { $excel.WindowState } catch { '?' }
$wbState = try { $wb.Windows.Item(1).WindowState } catch { '?' }
Write-Output ("{0}|{1}|appWindowState={2} wbWindowState={3} visibleSebelumOpen=1 {4} {5} {6}" -f $excel.Hwnd, $excel.Version, $appState, $wbState, $ribbonDiag, $wbDiag, $regDiag)
"#);
    let out = excel_com_powershell(&script, &[
        ("LOKANA_XL_PATH", target.to_string_lossy().to_string()),
    ]).map_err(|e| format!("Excel asli gagal dibuka di dalam Lokana ({e}). "))?;
    let hwnd_raw: isize = out.split('|').next().and_then(|v| v.trim().parse().ok())
        .filter(|v| *v != 0)
        .ok_or("Excel asli tidak memberi handle jendela.")?;
    // B7/B9: COM state in Detail teknis (app/workbook
    // WindowState, Excel window/workbook counts).
    let com_diag = out.split('|').skip(1).collect::<Vec<_>>().join("|");
    Ok((hwnd_raw, com_diag))
}

/// v0.3.11 reassert (corrector veto): attach to the EXACT
/// glued instance, activate its window/workbook, ungated
/// restore + settle re-probe. v0.3.10 used GetActiveObject
/// (oldest ROT instance) and only noted a mismatch while
/// restoring the wrong Excel. Now: AccessibleObjectFromWindow
/// OBJID_NATIVEOM on the EXCEL7 child of the glued hwnd gives
/// that instance's Window object; GetActiveObject is fallback
/// only, and a hwnd mismatch SKIPS restore and reports failure
/// (wrong-instance is never success). Runs after glue (open
/// completion, activate=true SEKALI) and from the monitor
/// ribbon watchdog (activate=false: aktivasi berulang adalah
/// variabel yang dihilangkan; watchdog hanya restore).
/// Workbook target dicari dari FullName == path tertempel,
/// bukan ActiveWorkbook.
#[cfg(target_os = "windows")]
fn excel_com_ribbon_reassert(expect_hwnd: isize, target_path: &str, activate: bool) -> String {
    let excel7 = embed_win::excel7_child(expect_hwnd);
    // Korektor iterasi 2: child absent (None) = -1 belum
    // terukur, BUKAN 0. unwrap_or(0) lama mengubah absent
    // jadi "terukur h=0" dan membuka gate toggle
    // HideRibbon — bertentangan desain childH=-1.
    let child_h = hide_ribbon_gate_child_h(embed_win::ribbon_health_of(expect_hwnd).1);
    let body = r#"
$ErrorActionPreference = 'Stop'
$attach = 'gagal'; $excel = $null; $win = $null; $attachErr = ''
$excel7 = [IntPtr][int64]$env:LOKANA_XL_EXCEL7
if ($excel7 -ne [IntPtr]::Zero) {
  try {
    # Add-Type compile SEKALI ke DLL cache TEMP (veto: tanpa
    # compile C# tiap spawn reassert); spawn berikut load DLL.
    if (-not ('LokanaOleacc' -as [type])) {
      $oleDll = Join-Path $env:TEMP 'LokanaOleacc-v1.dll'
      if (Test-Path -LiteralPath $oleDll) {
        Add-Type -Path $oleDll
      } else {
        Add-Type -OutputAssembly $oleDll -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class LokanaOleacc {
  [DllImport("oleacc.dll")]
  public static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint dwObjectID, ref Guid riid, [MarshalAs(UnmanagedType.IDispatch)] out object ppvObject);
}
'@
        Add-Type -Path $oleDll
      }
    }
    $iid = [Guid]'{00020400-0000-0000-C000-000000000046}'
    $obj = $null
    $hr = [LokanaOleacc]::AccessibleObjectFromWindow($excel7, [uint32]4294967280, [ref]$iid, [ref]$obj)
    if ($hr -eq 0 -and $null -ne $obj) { $win = $obj; $excel = $obj.Application; $attach = 'nativeOM' }
    else { $attachErr = "nativeOM hr=$hr objNull=$($null -eq $obj)" }
  } catch { $attachErr = "nativeOM:$($_.Exception.Message)" }
} else { $attachErr = 'nativeOM:EXCEL7 child tidak ditemukan' }
if ($null -eq $excel) {
  try { $excel = [Runtime.InteropServices.Marshal]::GetActiveObject('Excel.Application'); $attach = 'rot' }
  catch { $attachErr = "$attachErr rot:$($_.Exception.Message)" }
}
$attachErr = ($attachErr -replace '[|\r\n]', ' ')
if ($null -eq $excel) {
  Write-Output ("attach=gagal hwndTertempel={0} excel7={1} restore TIDAK diterapkan attachErr=[{2}]" -f $env:LOKANA_XL_HWND, $env:LOKANA_XL_EXCEL7, $attachErr)
  exit 0
}
$hwndCOM = try { [int64]$excel.Hwnd } catch { 0 }
if ($hwndCOM -ne [int64]$env:LOKANA_XL_HWND) {
  Write-Output ("attach={0}-beda hwndCOM={1} hwndTertempel={2} restore TIDAK diterapkan (instance lain, bukan sukses) attachErr=[{3}]" -f $attach, $hwndCOM, $env:LOKANA_XL_HWND, $attachErr)
  exit 0
}
$wb = $null
foreach ($cand in $excel.Workbooks) {
  try { if ($cand.FullName -ieq $env:LOKANA_XL_PATH) { $wb = $cand; break } } catch {}
}
# Korektor iterasi 2: WindowState di-reassert di SETIAP
# reassert (Reopen file sama, Fresh pasca-glue, watchdog):
# application xlNormal (-4143, SetWindowPos pane harus
# menempel) + workbook target xlMaximized (-4137, mengisi
# frame Excel). Fresh open memang memasangnya, tapi Reopen
# lama hanya aktivasi + ribbon restore — state yang drift
# (app maximized/minimized, workbook normal kecil di dalam
# frame) tidak pernah dipulihkan pada jalur Reopen.
$stateErrs = @()
$appState0 = try { [int]$excel.WindowState } catch { $stateErrs += "appState0:$($_.Exception.Message)"; '?' }
$wbState0 = if ($null -ne $wb) { try { [int]$wb.Windows.Item(1).WindowState } catch { $stateErrs += "wbState0:$($_.Exception.Message)"; '?' } } else { 'target-tidak-ditemukan' }
try { if ($appState0 -ne -4143) { $excel.WindowState = -4143 } } catch { $stateErrs += "appXlNormal:$($_.Exception.Message)" }
if ($null -ne $wb) { try { if ($wbState0 -ne -4137) { $wb.Windows.Item(1).WindowState = -4137 } } catch { $stateErrs += "wbXlMaximized:$($_.Exception.Message)" } }
$appState1 = try { [int]$excel.WindowState } catch { $stateErrs += "appState1:$($_.Exception.Message)"; '?' }
$wbState1 = if ($null -ne $wb) { try { [int]$wb.Windows.Item(1).WindowState } catch { $stateErrs += "wbState1:$($_.Exception.Message)"; '?' } } else { 'target-tidak-ditemukan' }
$stateErrText = (($stateErrs -join '; ') -replace '[|\r\n]', ' ')
$actErr = ''
if ($env:LOKANA_XL_ACTIVATE -eq '1') {
  try { if ($null -ne $win) { $win.Activate() } else { $excel.ActiveWindow.Activate() } } catch { $actErr = "windowActivate:$($_.Exception.Message)" }
  try { if ($null -ne $wb) { $wb.Activate() } } catch { $actErr = "$actErr wbActivate:$($_.Exception.Message)" }
}
$actErr = ($actErr -replace '[|\r\n]', ' ')
$ribbonDiag = Restore-LokanaRibbon $excel ([int]$env:LOKANA_XL_CHILD_H)
$wbDiag = Get-LokanaWorkbookDiag $excel $wb
Write-Output ("attach={0} hwndCOM={1} hwndTertempel={2} excel7={3} activate={4} activateErr=[{5}] appWindowState={6}->{7} wbWindowState={8}->{9} windowStateErr=[{10}] {11} {12} attachErr=[{13}]" -f $attach, $hwndCOM, $env:LOKANA_XL_HWND, $env:LOKANA_XL_EXCEL7, $env:LOKANA_XL_ACTIVATE, $actErr, $appState0, $appState1, $wbState0, $wbState1, $stateErrText, $ribbonDiag, $wbDiag, $attachErr)
"#;
    let script = format!("{}\n{}", RIBBON_PS, body);
    // Watchdog/open reassert: timeout lebih pendek (8s)
    // supaya Excel hung tidak menggantung inflight lama;
    // open pertama tetap 20s lewat excel_com_open.
    match excel_com_powershell_timeout(
        &script,
        &[
            ("LOKANA_XL_HWND", expect_hwnd.to_string()),
            ("LOKANA_XL_EXCEL7", excel7.to_string()),
            ("LOKANA_XL_PATH", target_path.to_string()),
            ("LOKANA_XL_CHILD_H", child_h.to_string()),
            ("LOKANA_XL_ACTIVATE", if activate { "1".into() } else { "0".into() }),
        ],
        COM_WATCHDOG_TIMEOUT_MS,
    ) {
        Ok(out) => out.trim().to_string(),
        Err(e) => format!("reassert pasca-glue gagal: {e}"),
    }
}

#[tauri::command]
pub async fn xl_excel_embed_open(
    app: AppHandle, id: String, rel: String, rect: EmbedRect,
) -> Result<ExcelEmbedStatus, String> {
    let ws = get_workspace(&app, &id, "read")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    if !target.is_file() { return Err("File tidak ditemukan.".into()); }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = rect;
        return Err("Excel asli di dalam Lokana hanya tersedia di Windows dengan Microsoft Excel terpasang. ".into());
    }
    #[cfg(target_os = "windows")]
    {
        let owner = app.get_window("main")
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as isize)
            .ok_or("Jendela utama Lokana tidak ditemukan.")?;
        let target_s = target.to_string_lossy().to_string();
        let open_id = next_open_id();
        // Decide under the lock, install placeholder/opening
        // state BEFORE any COM call (iterasi 2 B1/B7/B8):
        // - same file alive: reopen; WindowState reasserted via
        //   COM below, hide during it wins.
        // - different file alive: yatim handling — restore the
        //   old window to a normal frame/owner FIRST so an async
        //   WM_CLOSE save dialog is visible and answerable, then
        //   WM_CLOSE. Its orig_style is carried in the
        //   placeholder: if COM reuses the same instance/hwnd,
        //   orig_style must be the pre-strip original, never the
        //   stripped style captured from a glued window.
        // - none: fresh placeholder.
        #[derive(Clone, Copy)]
        enum Plan { Reopen(isize), Fresh(isize) }
        let plan = {
            let mut guard = embed_state().lock().unwrap();
            if let Some(st) = guard.as_mut() {
                if st.opening {
                    return Err("Excel sedang dibuka di dalam Lokana, tunggu sebentar lalu coba lagi.".into());
                }
                if st.path == target_s && embed_win::alive(st.excel_hwnd) {
                    st.opening = true;
                    st.open_id = open_id;
                    st.cancel = String::new();
                    st.owner_hwnd = owner;
                    st.gen += 1;
                    st.rect = rect;
                    st.visible = true;
                    Plan::Reopen(st.excel_hwnd)
                } else {
                    let (prev_hwnd, prev_orig, prev_ex) =
                        if embed_win::alive(st.excel_hwnd) {
                            (st.excel_hwnd, st.orig_style, st.orig_ex_style)
                        } else {
                            (0, 0, 0)
                        };
                    if prev_hwnd != 0 {
                        embed_win::restore(prev_hwnd, prev_orig, prev_ex);
                        embed_win::close(prev_hwnd);
                    }
                    *guard = Some(EmbedState {
                        excel_hwnd: 0, owner_hwnd: owner,
                        orig_style: 0, orig_ex_style: 0,
                        rect, visible: true, path: target_s.clone(),
                        diag: String::new(), gen: 1, com_diag: String::new(),
                        opening: true, open_id, cancel: String::new(),
                        diag_hidden: false,
                        prev_hwnd, prev_orig_style: prev_orig,
                        prev_orig_ex_style: prev_ex,
                    });
                    Plan::Fresh(prev_hwnd)
                }
            } else {
                *guard = Some(EmbedState {
                    excel_hwnd: 0, owner_hwnd: owner,
                    orig_style: 0, orig_ex_style: 0,
                    rect, visible: true, path: target_s.clone(),
                    diag: String::new(), gen: 1, com_diag: String::new(),
                    opening: true, open_id, cancel: String::new(),
                    diag_hidden: false,
                    prev_hwnd: 0, prev_orig_style: 0, prev_orig_ex_style: 0,
                });
                Plan::Fresh(0)
            }
        };
        // COM outside the lock: hide/resize/detach/close landing
        // here mutate the placeholder and win at completion.
        // Reopen file sama TIDAK open ulang: excel_com_open
        // (New-Object) membuat instance kedua yang membuka
        // file yang sama read-only — akar read-only. Reopen =
        // reassert instance persis tertempel + aktivasi sekali.
        // Ganti file: tunggu instance lama benar-benar mati
        // (lock lepas) sebelum COM open, maks 3 detik; dialog
        // simpan yang menunggu membuat hwnd tetap hidup dan
        // diag menyebutnya, bukan diam-diam instance kedua.
        let com = match plan {
            Plan::Reopen(hwnd) => Ok((
                hwnd,
                format!(
                    "reopen tanpa open ulang (instance persis) | {}",
                    excel_com_ribbon_reassert(hwnd, &target_s, true)
                ),
            )),
            Plan::Fresh(prev_hwnd) => {
                let mut lock_note = String::new();
                if prev_hwnd != 0 {
                    let start = std::time::Instant::now();
                    while embed_win::alive(prev_hwnd)
                        && start.elapsed() < std::time::Duration::from_millis(3000)
                    {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    lock_note = format!(
                        "tungguLockLepasMs={} prevHwndHidup={} | ",
                        start.elapsed().as_millis(),
                        embed_win::alive(prev_hwnd)
                    );
                }
                excel_com_open(&target).map(|(hwnd, diag)| {
                    // Tunggu MsoCommandBar terukur sebelum glue.
                    let (mso_h, waited) = embed_win::wait_top_mso(hwnd, 2500);
                    (
                        hwnd,
                        format!(
                            "{lock_note}{diag} msoWaitMs={waited} msoTopH={}",
                            mso_h.map(|h| h.to_string()).unwrap_or_else(|| "absent".into())
                        ),
                    )
                })
            }
        };
        let (hwnd_raw, com_diag) = match com {
            Ok(v) => v,
            Err(e) => {
                let mut guard = embed_state().lock().unwrap();
                if let Some(st) = guard.as_ref() {
                    if st.open_id == open_id {
                        if matches!(plan, Plan::Reopen(_)) {
                            // Keep the glued window; only the
                            // reassert failed, say so in diag.
                            let mut st = guard.take().unwrap();
                            st.opening = false;
                            st.com_diag = format!("reassert WindowState gagal: {e}");
                            *guard = Some(st);
                        } else {
                            *guard = None;
                        }
                    }
                }
                return Err(e);
            }
        };
        if !embed_win::alive(hwnd_raw) {
            let mut guard = embed_state().lock().unwrap();
            if let Some(st) = guard.as_ref() {
                if st.open_id == open_id && matches!(plan, Plan::Fresh(_)) {
                    *guard = None;
                }
            }
            return Err("Jendela Excel asli tidak ditemukan setelah dibuka.".into());
        }
        // Completion under the lock: latest recorded
        // visible/rect/cancel decides, never the stale open args.
        let (_status, focus_hwnd, spawn_monitor) = {
            let mut guard = embed_state().lock().unwrap();
            let Some(st) = guard.as_mut() else {
                return Ok(embed_status_of(&None));
            };
            if st.open_id != open_id {
                // Superseded while COM ran; do not glue over the
                // newer state.
                return Ok(embed_status_of(&guard.clone()));
            }
            st.opening = false;
            if st.cancel == "close" {
                let h = if st.excel_hwnd != 0 { st.excel_hwnd } else { hwnd_raw };
                embed_win::close(h);
                if matches!(plan, Plan::Fresh(_)) {
                    *guard = None;
                }
                return Ok(embed_status_of(&guard.clone()));
            }
            if st.cancel == "detach" {
                let h = if st.excel_hwnd != 0 { st.excel_hwnd } else { hwnd_raw };
                let (o, oe) = if st.excel_hwnd != 0 {
                    (st.orig_style, st.orig_ex_style)
                } else if hwnd_raw == st.prev_hwnd && st.prev_orig_style != 0 {
                    (st.prev_orig_style, st.prev_orig_ex_style)
                } else {
                    (embed_win::style(h), embed_win::ex_style(h))
                };
                embed_win::restore(h, o, oe);
                *guard = None;
                return Ok(embed_status_of(&None));
            }
            let spawn = matches!(plan, Plan::Fresh(_));
            if spawn {
                st.excel_hwnd = hwnd_raw;
                // Same instance/hwnd reused after ganti-file:
                // orig from before the strip, not from the
                // (restored or still stripped) window now.
                if hwnd_raw == st.prev_hwnd && st.prev_orig_style != 0 {
                    st.orig_style = st.prev_orig_style;
                    st.orig_ex_style = st.prev_orig_ex_style;
                } else {
                    st.orig_style = embed_win::style(hwnd_raw);
                    st.orig_ex_style = embed_win::ex_style(hwnd_raw);
                }
                embed_win::forget(hwnd_raw);
                st.com_diag = com_diag;
            } else {
                st.com_diag = if hwnd_raw != st.excel_hwnd {
                    format!("{com_diag} hwndCOM={hwnd_raw} BEDA dari hwnd tertempel {} (instance Excel lain; glue tetap hwnd tertempel)", st.excel_hwnd)
                } else {
                    com_diag
                };
            }
            // v0.3.11: native orig_style for diag inventory.
            embed_win::set_orig(st.excel_hwnd, st.orig_style, st.orig_ex_style);
            // Glue with the LATEST recorded rect/visible: a hide
            // during COM means show=false here, no focus, Excel
            // does not tembus.
            let show = st.visible && embed_win::owner_usable(st.owner_hwnd);
            st.diag = embed_win::glue(st.excel_hwnd, st.owner_hwnd, st.rect, show, st.gen, true);
            st.diag_hidden = !show;
            if !st.com_diag.is_empty() {
                st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
            }
            let focus = if show { st.excel_hwnd } else { 0 };
            (embed_status_of(&guard.clone()), focus, spawn)
        };
        // Veto B5: reassert ribbon AFTER glue (COM restore in
        // excel_com_open ran before the style step). Outside the
        // state lock; result appended to com_diag and diag
        // refreshed with one re-glue so the screenshot shows
        // Height pasca-glue next to the measured rects.
        // Reopen sudah reassert+aktivasi di atas; reassert
        // pasca-glue hanya Fresh (aktivasi Excel sekali).
        if focus_hwnd != 0 && matches!(plan, Plan::Fresh(_))
            && embed_win::ribbon_health_of(focus_hwnd).0 != RibbonHealth::Full
        {
            // Reassert pasca-glue hanya bila ribbon belum
            // penuh (veto: fresh open sehat = 1 PowerShell,
            // bukan 2). Watchdog jadi cadangan berikutnya.
            let reassert = excel_com_ribbon_reassert(focus_hwnd, &target_s, true);
            let mut guard = embed_state().lock().unwrap();
            if let Some(st) = guard.as_mut() {
                if st.open_id == open_id {
                    st.com_diag = format!("{} | {}", st.com_diag, reassert);
                    let show = st.visible && embed_win::owner_usable(st.owner_hwnd);
                    st.diag = embed_win::glue(st.excel_hwnd, st.owner_hwnd, st.rect, show, st.gen, true);
                    st.diag_hidden = !show;
                    if !st.com_diag.is_empty() {
                        st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
                    }
                }
            }
        }
        // v0.2.1: prove the Excel window survives after glue;
        // fail loudly instead of silently falling back to the
        // Lokana grid. Visibility expectation follows the latest
        // recorded state (hidden during open is success).
        let mut verified = false;
        for _ in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let (alive, visible, is_vis) = {
                let guard = embed_state().lock().unwrap();
                match guard.as_ref() {
                    Some(st) if st.open_id == open_id => (
                        embed_win::alive(st.excel_hwnd),
                        st.visible,
                        embed_win::is_visible(st.excel_hwnd),
                    ),
                    _ => (false, false, false),
                }
            };
            if alive && (!visible || is_vis) {
                verified = true;
                break;
            }
            if !alive {
                break;
            }
            // Still settling: re-glue with latest state.
            let mut guard = embed_state().lock().unwrap();
            if let Some(st) = guard.as_mut() {
                if st.open_id == open_id {
                    let show = st.visible && embed_win::owner_usable(st.owner_hwnd);
                    st.diag = embed_win::glue(st.excel_hwnd, st.owner_hwnd, st.rect, show, st.gen, true);
                    st.diag_hidden = !show;
                    if !st.com_diag.is_empty() {
                        st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
                    }
                }
            }
        }
        if !verified {
            let mut guard = embed_state().lock().unwrap();
            if let Some(st) = guard.as_ref() {
                if st.open_id == open_id && matches!(plan, Plan::Fresh(_)) {
                    *guard = None;
                }
            }
            return Err("Jendela Excel asli tertutup/tidak terlihat sesaat setelah dibuka di dalam Lokana. Pastikan Microsoft Excel terpasang dan tidak ada dialog Excel (recovery/macro/aktivasi) yang menunggu.".into());
        }
        // Korektor iterasi 2: reset watchdog pada Fresh DAN
        // Reopen. Lama reset hanya di dalam spawn_monitor
        // (Fresh), jadi Reopen file sama sesudah watchdog
        // stopped tetap stopped permanen. Monitor hanya
        // di-spawn Fresh (Reopen memakai monitor lama).
        ribbon_watchdog_reset();
        if spawn_monitor {
            embed_monitor(app.clone(), hwnd_raw);
        }
        if focus_hwnd != 0 {
            // Focus only if still visible at the very end.
            let still_visible = embed_state().lock().unwrap()
                .as_ref().map(|st| st.visible && st.open_id == open_id).unwrap_or(false);
            if still_visible {
                embed_win::focus(focus_hwnd);
            }
        }
        audit(&app, &ws.name, "excel_embed_open", &rel,
              "Microsoft Excel asli ditempel di pane tengah Lokana (owned window frame utuh + COM)");
        Ok(embed_status_of(&embed_state().lock().unwrap().clone()))
    }
}

#[tauri::command]
pub async fn xl_excel_embed_resize(rect: EmbedRect, visible: bool) -> ExcelEmbedStatus {
    apply_resize(embed_state(), rect, visible);
    embed_status_of(&embed_state().lock().unwrap().clone())
}

#[tauri::command]
pub async fn xl_excel_embed_hide() -> ExcelEmbedStatus {
    apply_hide(embed_state());
    embed_status_of(&embed_state().lock().unwrap().clone())
}

/// Lepas Excel dari Lokana: kembalikan jadi jendela Excel normal.
/// During a COM open this records cancel=detach on the
/// placeholder; completion leaves the new window normal.
#[tauri::command]
pub async fn xl_excel_embed_detach(app: AppHandle) -> ExcelEmbedStatus {
    let mut guard = embed_state().lock().unwrap();
    if let Some(st) = guard.as_mut() {
        if st.opening {
            st.cancel = "detach".into();
            st.visible = false;
            st.gen += 1;
            audit(&app, "Excel", "excel_embed_detach", &st.path, "Detach diminta selama Excel dibuka (COM)");
            return embed_status_of(&None);
        }
    }
    let st = guard.take();
    drop(guard);
    if let Some(st) = &st {
        #[cfg(target_os = "windows")]
        embed_win::restore(st.excel_hwnd, st.orig_style, st.orig_ex_style);
        audit(&app, "Excel", "excel_embed_detach", &st.path, "Excel dilepas jadi jendela normal");
    }
    embed_status_of(&None)
}

/// Tutup Excel yang ditempel; Excel sendiri bertanya simpan bila kotor.
/// During a COM open this records cancel=close; completion
/// WM_CLOSEs the new window (save dialog on a normal frame if
/// it was never glued, on the glued frame otherwise).
#[tauri::command]
pub async fn xl_excel_embed_close(app: AppHandle) -> ExcelEmbedStatus {
    let mut guard = embed_state().lock().unwrap();
    if let Some(st) = guard.as_mut() {
        if st.opening {
            st.cancel = "close".into();
            st.visible = false;
            st.gen += 1;
            audit(&app, "Excel", "excel_embed_close", &st.path, "Close diminta selama Excel dibuka (COM)");
            return embed_status_of(&guard.clone());
        }
    }
    let snapshot = guard.clone();
    drop(guard);
    if let Some(st) = &snapshot {
        #[cfg(target_os = "windows")]
        embed_win::close(st.excel_hwnd);
        audit(&app, "Excel", "excel_embed_close", &st.path, "WM_CLOSE ke Excel asli di dalam Lokana");
    }
    embed_status_of(&snapshot)
}

#[tauri::command]
pub async fn xl_excel_embed_status() -> ExcelEmbedStatus {
    #[cfg(target_os = "windows")]
    {
        let mut guard = embed_state().lock().unwrap();
        if let Some(st) = &*guard {
            if !st.opening && !embed_win::alive(st.excel_hwnd) { *guard = None; }
        }
        return embed_status_of(&guard.clone());
    }
    #[cfg(not(target_os = "windows"))]
    embed_status_of(&None)
}

/// Screenshot-able rect diagnostics for Detail teknis (v0.3.6, inset/attempts v0.3.7).
#[tauri::command]
pub async fn xl_excel_embed_diag() -> String {
    let guard = embed_state().lock().unwrap();
    #[cfg(target_os = "windows")]
    if let Some(st) = &*guard {
        if !st.diag.is_empty() {
            return format!("{}\n{}", st.diag, ribbon_watchdog_diag(st.excel_hwnd));
        }
    }
    match &*guard {
        Some(st) if !st.diag.is_empty() => st.diag.clone(),
        Some(st) if st.opening => format!("Lokana v{} Excel diag seq={} visible={} (membuka Excel via COM…)", env!("CARGO_PKG_VERSION"), st.gen, st.visible),
        Some(_) => format!("Lokana v{} Excel diag: belum ada pengukuran rect.", env!("CARGO_PKG_VERSION")),
        None => format!("Lokana v{} Excel diag: Excel belum ditempel.", env!("CARGO_PKG_VERSION")),
    }
}

#[cfg(test)]
mod embed_tests {
    use super::*;
    #[test]
    fn embed_status_fallback_is_honest() {
        let s = embed_status_of(&None);
        assert!(!s.embedded && s.detail.contains("coba lagi"));
    }
}

fn diff_edits(path: &Path, sheet_name: &str, edits: &[CellEdit]) -> Result<Vec<CellDiff>, String> {
    let book = umya_spreadsheet::reader::xlsx::read(path).map_err(|e| format!("Gagal membuka Excel: {e:?}"))?;
    let sheet = book.sheet_by_name(sheet_name).map_err(|_| format!("Sheet '{sheet_name}' tidak ditemukan."))?;
    let mut diff = Vec::new();
    for edit in edits {
        let (col, row) = parse_cell_ref(&edit.cell)?;
        let (old_value, old_formula) = match sheet.cell((col, row)) {
            Some(cell) => (cell.value().to_string(), cell.formula().to_string()),
            None => (String::new(), String::new()),
        };
        diff.push(CellDiff {
            cell: format!("{}{}", col_name(col), row),
            old_value,
            old_formula,
            new_value: edit.value.clone(),
        });
    }
    Ok(diff)
}

#[tauri::command]
pub fn xl_preview_edit(
    app: AppHandle,
    id: String,
    rel: String,
    sheet: String,
    edits: Vec<CellEdit>,
) -> Result<Vec<CellDiff>, String> {
    let ws = get_workspace(&app, &id, "read")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    diff_edits(&target, &sheet, &edits)
}

fn backup_dir(app: &AppHandle, ws_id: &str) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("excel-backups").join(ws_id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Terapkan edit cell ke file .xlsx: backup dulu ke `backup_dir`,
/// tulis hasil ke file sementara di folder yang sama, lalu rename atomik.
/// Mengembalikan (diff, nama file backup).
pub fn apply_edits_to_file(
    path: &Path,
    sheet_name: &str,
    edits: &[CellEdit],
    backups: &Path,
) -> Result<(Vec<CellDiff>, String), String> {
    if edits.is_empty() {
        return Err("Tidak ada edit yang diajukan.".into());
    }
    if edits.len() > 500 {
        return Err("Terlalu banyak edit sekaligus (maks 500 cell).".into());
    }
    let diff = diff_edits(path, sheet_name, edits)?;
    std::fs::create_dir_all(backups).map_err(|e| e.to_string())?;
    let base = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "workbook.xlsx".into());
    let backup_name = format!("{}__{}", now_ms(), base);
    std::fs::copy(path, backups.join(&backup_name)).map_err(|e| format!("Gagal membuat backup: {e}"))?;

    let mut book = umya_spreadsheet::reader::xlsx::read(path).map_err(|e| format!("Gagal membuka Excel: {e:?}"))?;
    {
        let sheet = book.sheet_by_name_mut(sheet_name).map_err(|_| format!("Sheet '{sheet_name}' tidak ditemukan."))?;
        for edit in edits {
            let (col, row) = parse_cell_ref(&edit.cell)?;
            let value = edit.value.trim();
            let cell = sheet.cell_mut((col, row));
            if let Some(formula) = value.strip_prefix('=') {
                cell.set_formula(formula);
            } else if value.is_empty() {
                cell.set_value_string("");
            } else if let Ok(num) = value.replace(',', ".").parse::<f64>() {
                // Hanya anggap angka bila seluruh teks memang angka
                // (hindari "0812..." nomor HP berubah jadi angka).
                if value.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+'))
                    && !(value.len() > 1 && value.starts_with('0') && !value.starts_with("0."))
                {
                    cell.set_value_number(num);
                } else {
                    cell.set_value_string(value);
                }
            } else if value.eq_ignore_ascii_case("true") {
                cell.set_value_bool(true);
            } else if value.eq_ignore_ascii_case("false") {
                cell.set_value_bool(false);
            } else {
                cell.set_value_string(value);
            }
        }
    }
    let parent = path.parent().ok_or("Folder file Excel tidak valid.")?;
    let tmp = parent.join(format!(".lokana-tmp-{}-{base}", now_ms()));
    umya_spreadsheet::writer::xlsx::write(&book, &tmp)
        .map_err(|e| format!("Gagal menulis Excel sementara: {e:?}"))?;
    replace_file(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Gagal mengganti file Excel (file asli utuh, backup ada): {e}")
    })?;
    invalidate_excel_cache(path);
    Ok((diff, backup_name))
}

#[derive(Serialize)]
pub struct ApplyResult {
    pub diff: Vec<CellDiff>,
    pub backup_name: String,
}

#[tauri::command]
pub fn xl_apply_edit(
    app: AppHandle,
    id: String,
    rel: String,
    sheet: String,
    edits: Vec<CellEdit>,
) -> Result<ApplyResult, String> {
    let ws = get_workspace(&app, &id, "edit")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    let backups = backup_dir(&app, &ws.id)?;
    let (diff, backup_name) = apply_edits_to_file(&target, &sheet, &edits, &backups)?;
    audit(&app, &ws.name, "excel_apply_edit", &rel,
          &format!("sheet {sheet}, {} cell, backup {backup_name}", diff.len()));
    Ok(ApplyResult { diff, backup_name })
}

#[derive(Serialize)]
pub struct BackupEntry {
    pub backup_name: String,
    pub size: u64,
}

#[tauri::command]
pub fn xl_list_backups(app: AppHandle, id: String) -> Result<Vec<BackupEntry>, String> {
    let ws = get_workspace(&app, &id, "read")?;
    let dir = backup_dir(&app, &ws.id)?;
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            out.push(BackupEntry {
                backup_name: entry.file_name().to_string_lossy().to_string(),
                size: entry.metadata().map(|m| m.len()).unwrap_or(0),
            });
        }
    }
    out.sort_by(|a, b| b.backup_name.cmp(&a.backup_name));
    Ok(out)
}

#[tauri::command]
pub fn xl_restore_backup(app: AppHandle, id: String, rel: String, backup_name: String) -> Result<(), String> {
    let ws = get_workspace(&app, &id, "edit")?;
    if backup_name.contains('/') || backup_name.contains('\\') || backup_name.contains("..") {
        return Err("Nama backup tidak valid.".into());
    }
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    let backup = backup_dir(&app, &ws.id)?.join(&backup_name);
    if !backup.is_file() {
        return Err("Backup tidak ditemukan.".into());
    }
    // Backup file saat ini dulu sebelum restore, supaya restore bisa dibatalkan.
    let backups = backup_dir(&app, &ws.id)?;
    let base = target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "workbook.xlsx".into());
    let _ = std::fs::copy(&target, backups.join(format!("{}__pre-restore__{}", now_ms(), base)));
    std::fs::copy(&backup, &target).map_err(|e| e.to_string())?;
    invalidate_excel_cache(&target);
    audit(&app, &ws.name, "excel_restore_backup", &rel, &backup_name);
    Ok(())
}

// ---- Ringkasan lokal (irit token) + analisis admin kongsi ----

#[derive(Clone, Serialize)]
pub struct SheetSummary {
    pub sheet: String,
    pub rows: u32,
    pub cols: u32,
    pub headers: Vec<String>,
    pub formula_cells: usize,
    pub error_cells: usize,
    /// Total kolom numerik: nama header -> total
    pub numeric_totals: BTreeMap<String, f64>,
}

#[derive(Clone, Serialize)]
pub struct ChartPoint { pub label: String, pub value: f64 }
#[derive(Clone, Serialize)]
pub struct ChartSeries { pub sheet: String, pub title: String, pub points: Vec<ChartPoint> }
#[derive(Clone, Serialize)]
pub struct WorkbookSummary {
    pub sheets: Vec<SheetSummary>,
    pub kongsi: Vec<String>,
    #[serde(default)]
    pub charts: Vec<ChartSeries>,
    #[serde(default)]
    pub cleaning_changes: Vec<crate::excel::CleaningChange>,
}

fn parse_number(s: &str) -> Option<f64> {
    let t = s.trim().replace("Rp", "").replace('.', "").replace(',', ".");
    t.parse::<f64>().ok()
}

/// Analisis lokal sederhana untuk admin kongsi dari baris tabel
/// (baris pertama = header). Proses lokal, bukan dikirim mentah ke model.
pub fn analyze_kongsi(headers: &[String], rows: &[Vec<String>]) -> Vec<String> {
    let mut out = Vec::new();
    let lower: Vec<String> = headers.iter().map(|h| h.to_lowercase()).collect();
    let find = |keys: &[&str]| lower.iter().position(|h| keys.iter().any(|k| h.contains(k)));

    // Piutang: total per pelanggan + yang belum lunas.
    if let (Some(name_i), Some(amount_i)) = (
        find(&["pelanggan", "customer", "nama", "toko"]),
        find(&["piutang", "tagihan", "jumlah", "total", "nominal", "sisa"]),
    ) {
        let status_i = find(&["status", "lunas", "keterangan"]);
        let mut per_customer: BTreeMap<String, f64> = BTreeMap::new();
        let mut unpaid = 0usize;
        let mut total = 0.0;
        for row in rows {
            let name = row.get(name_i).cloned().unwrap_or_default();
            let amount = row.get(amount_i).and_then(|v| parse_number(v)).unwrap_or(0.0);
            if name.trim().is_empty() {
                continue;
            }
            let status = status_i.and_then(|i| row.get(i)).map(|s| s.to_lowercase()).unwrap_or_default();
            let is_paid = status.contains("lunas") && !status.contains("belum");
            if !is_paid {
                *per_customer.entry(name).or_default() += amount;
                total += amount;
                unpaid += 1;
            }
        }
        if unpaid > 0 {
            out.push(format!("Piutang belum lunas: {unpaid} baris, total Rp{total:.0}"));
            for (name, amount) in per_customer.iter().take(10) {
                out.push(format!("- {name}: Rp{amount:.0}"));
            }
        }
    }

    // Stok menipis.
    if let (Some(item_i), Some(stock_i)) = (
        find(&["barang", "produk", "item", "sku"]),
        find(&["stok", "stock", "sisa stok", "qty", "jumlah stok"]),
    ) {
        let mut low = Vec::new();
        for row in rows {
            let item = row.get(item_i).cloned().unwrap_or_default();
            if let Some(stock) = row.get(stock_i).and_then(|v| parse_number(v)) {
                if stock <= 5.0 && !item.trim().is_empty() {
                    low.push(format!("- {item}: stok {stock:.0}"));
                }
            }
        }
        if !low.is_empty() {
            out.push(format!("Stok menipis (<=5): {} barang", low.len()));
            out.extend(low.into_iter().take(10));
        }
    }

    // Pivot sederhana: SUMIF per nilai kolom teks pertama untuk tiap
    // kolom numerik (maks 3 kolom numerik, 8 grup terbesar).
    if headers.len() >= 2 && !rows.is_empty() {
        for (ci, header) in headers.iter().enumerate().skip(1).take(4) {
            let mut groups: BTreeMap<String, f64> = BTreeMap::new();
            let mut numeric = 0usize;
            for row in rows {
                if let Some(n) = row.get(ci).and_then(|v| parse_number(v)) {
                    numeric += 1;
                    let key = row.first().cloned().unwrap_or_default();
                    if !key.trim().is_empty() {
                        *groups.entry(key).or_default() += n;
                    }
                }
            }
            if numeric >= 2 && groups.len() >= 2 {
                let mut sorted: Vec<_> = groups.into_iter().collect();
                sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                out.push(format!("SUMIF per {} untuk kolom {}:", headers[0], header));
                for (k, v) in sorted.into_iter().take(8) {
                    out.push(format!("- {k}: {v:.0}"));
                }
            }
        }
    }
    out
}

pub fn summarize_workbook(path: &Path) -> Result<WorkbookSummary, String> {
    let book = umya_spreadsheet::reader::xlsx::read(path).map_err(|e| format!("Gagal membuka Excel: {e:?}"))?;
    let mut sheets = Vec::new();
    let mut kongsi = Vec::new();
    for sheet in book.sheet_collection() {
        let (max_row, max_col) = sheet_dims(sheet);
        let cols = max_col.min(MAX_PREVIEW_COLS);
        let headers: Vec<String> = (1..=cols).map(|c| sheet.value((c, 1))).collect();
        let mut formula_cells = 0usize;
        let mut error_cells = 0usize;
        for cell in sheet.cells() {
            if !cell.formula().is_empty() {
                formula_cells += 1;
            }
            let v = cell.value();
            if v.starts_with('#') {
                error_cells += 1;
            }
        }
        let mut numeric_totals: BTreeMap<String, f64> = BTreeMap::new();
        let mut table_rows: Vec<Vec<String>> = Vec::new();
        for r in 2..=max_row.min(2000) {
            let mut row = Vec::new();
            for c in 1..=cols {
                let v = sheet.value((c, r));
                if let Some(n) = parse_number(&v) {
                    let header = headers.get((c - 1) as usize).cloned().unwrap_or_else(|| col_name(c));
                    if !header.trim().is_empty() {
                        *numeric_totals.entry(header).or_default() += n;
                    }
                }
                row.push(v);
            }
            if row.iter().any(|v| !v.trim().is_empty()) {
                table_rows.push(row);
            }
        }
        kongsi.extend(analyze_kongsi(&headers, &table_rows));
        sheets.push(SheetSummary {
            sheet: sheet.name().to_string(),
            rows: max_row,
            cols: max_col,
            headers,
            formula_cells,
            error_cells,
            numeric_totals,
        });
    }
    // Excel power audit lokal (v0.1.2): evaluator formula, dobel,
    // kosong, anomali, cleaning preview, chart data. Lokal, irit token.
    let grids: Vec<crate::excel::SheetGrid> = book.sheet_collection().iter().map(|sheet| {
        let (max_row, max_col) = sheet_dims(sheet);
        let mut grid = crate::excel::SheetGrid { name: sheet.name().to_string(), max_row, max_col, ..Default::default() };
        for cell in sheet.cells() {
            let coord = cell.get_coordinate();
            grid.cells.insert((coord.get_col_num(), coord.get_row_num()), (cell.value().to_string(), cell.formula().to_string()));
        }
        grid
    }).collect();
    let audit = crate::excel::audit_workbook(&grids);
    kongsi.push(format!("Audit Excel lokal: {} formula dihitung ulang, {} basi/beda, {} error", audit.formula_checked, audit.formula_mismatch, audit.errors));
    kongsi.extend(audit.lines.into_iter().take(30));
    for grid in &grids {
        let proposals = crate::excel::cleaning_proposals(grid);
        if !proposals.is_empty() {
            kongsi.push(format!("[{}] Usulan cleaning (preview, belum diubah): {}", grid.name, proposals.into_iter().take(8).collect::<Vec<_>>().join("; ")));
        }
        let rows = grid.rows(2000);
        if rows.len() > 1 {
            let chart = crate::excel::chart_data(&rows[0], &rows[1..]);
            if !chart.is_empty() {
                kongsi.push(format!("[{}] Chart batang (top grup): {}", grid.name, chart.iter().map(|(k, v)| format!("{k}={}", crate::excel::fmt_num(*v))).collect::<Vec<_>>().join(", ")));
            }
        }
    }
    if grids.len() >= 2 {
        let a = grids[0].rows(2000);
        let b = grids[1].rows(2000);
        if a.len() > 1 && b.len() > 1 && a[0].len() >= 2 && b[0].len() >= 2 {
            let diff = crate::excel::reconcile(&a, &b, 0, 1);
            if !diff.is_empty() {
                kongsi.push(format!("Rekonsiliasi {} vs {} (kunci kolom 1): {} beda", grids[0].name, grids[1].name, diff.len()));
                kongsi.extend(diff.into_iter().take(15));
            } else {
                kongsi.push(format!("Rekonsiliasi {} vs {}: cocok", grids[0].name, grids[1].name));
            }
        }
    }
    let mut charts = Vec::new();
    let mut cleaning_changes = Vec::new();
    for grid in &grids {
        cleaning_changes.extend(crate::excel::cleaning_changes(grid));
        let rows = grid.rows(2000);
        if rows.len() > 1 {
            let points: Vec<ChartPoint> = crate::excel::chart_data(&rows[0], &rows[1..]).into_iter()
                .map(|(label, value)| ChartPoint { label, value }).collect();
            if points.len() >= 2 {
                charts.push(ChartSeries { sheet: grid.name.clone(), title: format!("Top grup {}", grid.name), points });
            }
        }
    }
    cleaning_changes.truncate(500);
    Ok(WorkbookSummary { sheets, kongsi, charts, cleaning_changes })
}

#[tauri::command]
pub fn xl_summary(app: AppHandle, id: String, rel: String) -> Result<WorkbookSummary, String> {
    let ws = get_workspace(&app, &id, "read")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    let out = summarize_workbook_cached(&target)?;
    audit(&app, &ws.name, "excel_summary", &rel, &format!("{} sheet", out.sheets.len()));
    Ok(out)
}

pub fn workbook_grids(path: &Path) -> Result<Vec<crate::excel::SheetGrid>, String> {
    let book = umya_spreadsheet::reader::xlsx::read(path).map_err(|e| format!("Gagal membuka Excel: {e:?}"))?;
    Ok(book.sheet_collection().iter().map(|sheet| {
        let (max_row, max_col) = sheet_dims(sheet);
        let mut grid = crate::excel::SheetGrid { name: sheet.name().to_string(), max_row, max_col, ..Default::default() };
        for cell in sheet.cells() {
            let coord = cell.get_coordinate();
            grid.cells.insert((coord.get_col_num(), coord.get_row_num()), (cell.value().to_string(), cell.formula().to_string()));
        }
        grid
    }).collect())
}

#[tauri::command]
pub fn xl_cleaning_preview(app: AppHandle, id: String, rel: String, sheet: String) -> Result<Vec<crate::excel::CleaningChange>, String> {
    let ws = get_workspace(&app, &id, "read")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    let grids = workbook_grids(&target)?;
    let grid = grids.iter().find(|g| g.name == sheet).ok_or_else(|| format!("Sheet '{sheet}' tidak ditemukan."))?;
    let changes = crate::excel::cleaning_changes(grid);
    audit(&app, &ws.name, "excel_cleaning_preview", &rel, &format!("sheet {sheet}, {} usulan", changes.len()));
    Ok(changes.into_iter().take(500).collect())
}

/// Apply ONLY the cleaning changes the user ticked. Each change is
/// revalidated against the file on disk (old value must still match,
/// formula cells are never cleaned), then the normal backup +
/// atomic-write path runs. Undo = restore the returned backup.
#[tauri::command]
pub fn xl_cleaning_apply(app: AppHandle, id: String, rel: String, sheet: String, changes: Vec<crate::excel::CleaningChange>) -> Result<ApplyResult, String> {
    if changes.is_empty() { return Err("Tidak ada perubahan cleaning yang dipilih.".into()); }
    if changes.len() > 500 { return Err("Terlalu banyak perubahan cleaning sekaligus (maks 500).".into()); }
    let ws = get_workspace(&app, &id, "edit")?;
    let target = resolve_in_root(Path::new(&ws.path), &rel)?;
    let edits: Vec<CellEdit> = changes.iter().map(|c| CellEdit { cell: c.cell.clone(), value: c.new.clone() }).collect();
    let diff = diff_edits(&target, &sheet, &edits)?;
    for (change, d) in changes.iter().zip(diff.iter()) {
        if change.sheet != sheet { return Err(format!("Perubahan {} berasal dari sheet lain ({}).", change.cell, change.sheet)); }
        if !d.old_formula.is_empty() { return Err(format!("Cell {} berisi formula; cleaning tidak menyentuh formula.", change.cell)); }
        if d.old_value != change.old { return Err(format!("Cell {} sudah berubah sejak preview ('{}' -> '{}'); muat ulang cleaning.", change.cell, change.old, d.old_value)); }
    }
    let backups = backup_dir(&app, &ws.id)?;
    let (diff, backup_name) = apply_edits_to_file(&target, &sheet, &edits, &backups)?;
    audit(&app, &ws.name, "excel_cleaning_apply", &rel, &format!("sheet {sheet}, {} cell, backup {backup_name}", diff.len()));
    Ok(ApplyResult { diff, backup_name })
}

// ---- API untuk agent tools (Muse) ----

pub fn agent_list_workspaces(app: &AppHandle) -> String {
    let store = load_store(app);
    if store.stopped {
        return "STOP aktif: akses workspace dihentikan user.".into();
    }
    if store.workspaces.is_empty() {
        return "Belum ada workspace berizin. Minta user memilih folder di panel Excel/Workspace Lokana.".into();
    }
    let items: Vec<serde_json::Value> = store
        .workspaces
        .iter()
        .map(|w| serde_json::json!({
            "id": w.id, "name": w.name,
            "permissions": {
                "create": w.permissions.create, "read": w.permissions.read,
                "edit": w.permissions.edit, "delete": w.permissions.delete
            }
        }))
        .collect();
    serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
}

pub fn agent_list_files(app: &AppHandle, id: &str, subdir: &str) -> String {
    match get_workspace(app, id, "read").and_then(|ws| {
        let files = list_files_in(Path::new(&ws.path), subdir)?;
        audit(app, &ws.name, "agent_list_files", subdir, &format!("{} entri", files.len()));
        Ok(files)
    }) {
        Ok(files) => serde_json::to_string(&files).unwrap_or_else(|_| "[]".into()),
        Err(e) => format!("ERROR: {e}"),
    }
}

pub fn agent_read_excel(app: &AppHandle, id: &str, rel: &str, sheet: Option<&str>, range: Option<&str>) -> String {
    let ws = match get_workspace(app, id, "read") {
        Ok(w) => w,
        Err(e) => return format!("ERROR: {e}"),
    };
    let target = match resolve_in_root(Path::new(&ws.path), rel) {
        Ok(t) => t,
        Err(e) => return format!("ERROR: {e}"),
    };
    // Range opsional "A1:F50" membatasi konteks yang dikirim ke model.
    let (r1, c1, r2, c2) = match range {
        Some(r) if r.contains(':') => {
            let mut parts = r.split(':');
            let a = parts.next().unwrap_or("A1");
            let b = parts.next().unwrap_or("A1");
            match (parse_cell_ref(a), parse_cell_ref(b)) {
                (Ok((ca, ra)), Ok((cb, rb))) => (ra.min(rb), ca.min(cb), ra.max(rb).min(ra.min(rb) + 99), cb.max(ca).min(ca.min(cb) + 29)),
                _ => return "ERROR: Range tidak valid, contoh A1:F50.".into(),
            }
        }
        _ => (1, 1, 50, 15),
    };
    let book = match umya_spreadsheet::reader::xlsx::read(&target) {
        Ok(b) => b,
        Err(e) => return format!("ERROR: Gagal membuka Excel: {e:?}"),
    };
    let sheet_names: Vec<String> = book.sheet_collection().iter().map(|s| s.name().to_string()).collect();
    let chosen = sheet.filter(|n| sheet_names.iter().any(|s| s == n)).map(|s| s.to_string())
        .unwrap_or_else(|| sheet_names.first().cloned().unwrap_or_default());
    let Ok(sh) = book.sheet_by_name(&chosen) else {
        return "ERROR: Sheet tidak ditemukan.".into();
    };
    let mut lines = vec![format!("File: {rel} | Sheet: {chosen} | Range: {}{}:{}{}", col_name(c1), r1, col_name(c2), r2)];
    for r in r1..=r2 {
        let mut cells = Vec::new();
        for c in c1..=c2 {
            match sh.cell((c, r)) {
                Some(cell) => {
                    let f = cell.formula();
                    if f.is_empty() {
                        cells.push(cell.value().to_string());
                    } else {
                        cells.push(format!("{} (={})", cell.value(), f));
                    }
                }
                None => cells.push(String::new()),
            }
        }
        if cells.iter().any(|v| !v.trim().is_empty()) {
            lines.push(format!("{r}: {}", cells.join(" | ")));
        }
    }
    audit(app, &ws.name, "agent_read_excel", rel, &format!("sheet {chosen}"));
    lines.join("\n").chars().take(12_000).collect()
}

pub fn agent_summarize_excel(app: &AppHandle, id: &str, rel: &str) -> String {
    let ws = match get_workspace(app, id, "read") {
        Ok(w) => w,
        Err(e) => return format!("ERROR: {e}"),
    };
    let target = match resolve_in_root(Path::new(&ws.path), rel) {
        Ok(t) => t,
        Err(e) => return format!("ERROR: {e}"),
    };
    match summarize_workbook_cached(&target) {
        Ok(summary) => {
            audit(app, &ws.name, "agent_summarize_excel", rel, "ringkasan lokal");
            serde_json::to_string(&summary).unwrap_or_else(|_| "{}".into()).chars().take(12_000).collect()
        }
        Err(e) => format!("ERROR: {e}"),
    }
}

pub fn agent_preview_excel_edit(app: &AppHandle, id: &str, rel: &str, sheet: &str, edits: &[CellEdit]) -> Result<Vec<CellDiff>, String> {
    let ws = get_workspace(app, id, "read")?;
    let target = resolve_in_root(Path::new(&ws.path), rel)?;
    let diff = diff_edits(&target, sheet, edits)?;
    audit(app, &ws.name, "agent_preview_excel_edit", rel, &format!("{} cell", diff.len()));
    Ok(diff)
}

pub fn agent_apply_excel_edit(app: &AppHandle, id: &str, rel: &str, sheet: &str, edits: &[CellEdit]) -> String {
    let ws = match get_workspace(app, id, "edit") {
        Ok(w) => w,
        Err(e) => return format!("ERROR: {e}"),
    };
    let target = match resolve_in_root(Path::new(&ws.path), rel) {
        Ok(t) => t,
        Err(e) => return format!("ERROR: {e}"),
    };
    let backups = match backup_dir(app, &ws.id) {
        Ok(d) => d,
        Err(e) => return format!("ERROR: {e}"),
    };
    match apply_edits_to_file(&target, sheet, edits, &backups) {
        Ok((diff, backup_name)) => {
            audit(app, &ws.name, "agent_apply_excel_edit", rel,
                  &format!("sheet {sheet}, {} cell, backup {backup_name}", diff.len()));
            format!("Edit Excel diterapkan: {} cell di sheet {sheet}. Backup: {backup_name}", diff.len())
        }
        Err(e) => format!("ERROR: {e}"),
    }
}

pub fn agent_delete_file(app: &AppHandle, id: &str, rel: &str) -> String {
    let ws = match get_workspace(app, id, "delete") {
        Ok(w) => w,
        Err(e) => return format!("ERROR: {e}"),
    };
    match delete_to_trash(app, &ws, rel) {
        Ok(name) => format!("File dipindah ke trash Lokana: {name} (bisa dipulihkan dari panel Excel/Workspace)."),
        Err(e) => format!("ERROR: {e}"),
    }
}

// ---- API path-based untuk MCP stdio (tanpa AppHandle) ----

pub(crate) fn data_dir_of(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok()
}

pub fn mcp_list_workspaces(data_dir: &Path) -> String {
    let store = load_store_at(data_dir);
    if store.stopped {
        return "STOP aktif: akses workspace dihentikan user.".into();
    }
    let items: Vec<serde_json::Value> = store.workspaces.iter().map(|w| serde_json::json!({
        "id": w.id, "name": w.name,
        "permissions": {"create": w.permissions.create, "read": w.permissions.read,
                        "edit": w.permissions.edit, "delete": w.permissions.delete}
    })).collect();
    serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
}

pub fn mcp_list_files(data_dir: &Path, id: &str, subdir: &str) -> String {
    match get_workspace_at(data_dir, id, "read").and_then(|ws| {
        let files = list_files_in(Path::new(&ws.path), subdir)?;
        audit_at(data_dir, &ws.name, "mcp_list_files", subdir, &format!("{} entri", files.len()));
        Ok(files)
    }) {
        Ok(files) => serde_json::to_string(&files).unwrap_or_else(|_| "[]".into()),
        Err(e) => format!("ERROR: {e}"),
    }
}

pub fn mcp_read_excel(data_dir: &Path, id: &str, rel: &str, sheet: Option<&str>, range: Option<&str>) -> String {
    // Reuse the exact bounded reader by temporarily materialising the
    // same logic through preview_workbook + range filtering.
    let ws = match get_workspace_at(data_dir, id, "read") {
        Ok(w) => w,
        Err(e) => return format!("ERROR: {e}"),
    };
    let target = match resolve_in_root(Path::new(&ws.path), rel) {
        Ok(t) => t,
        Err(e) => return format!("ERROR: {e}"),
    };
    let (r1, c1, r2, c2) = match range {
        Some(r) if r.contains(':') => {
            let mut parts = r.split(':');
            let a = parts.next().unwrap_or("A1");
            let b = parts.next().unwrap_or("A1");
            match (parse_cell_ref(a), parse_cell_ref(b)) {
                (Ok((ca, ra)), Ok((cb, rb))) => {
                    let (rlo, clo) = (ra.min(rb), ca.min(cb));
                    (rlo, clo, ra.max(rb).min(rlo + 99), cb.max(ca).min(clo + 29))
                }
                _ => return "ERROR: Range tidak valid, contoh A1:F50.".into(),
            }
        }
        _ => (1, 1, 50, 15),
    };
    let book = match umya_spreadsheet::reader::xlsx::read(&target) {
        Ok(b) => b,
        Err(e) => return format!("ERROR: Gagal membuka Excel: {e:?}"),
    };
    let names: Vec<String> = book.sheet_collection().iter().map(|s| s.name().to_string()).collect();
    let chosen = sheet.filter(|n| names.iter().any(|s| s == n)).map(|s| s.to_string())
        .unwrap_or_else(|| names.first().cloned().unwrap_or_default());
    let Ok(sh) = book.sheet_by_name(&chosen) else { return "ERROR: Sheet tidak ditemukan.".into() };
    let mut lines = vec![format!("File: {rel} | Sheet: {chosen} | Range: {}{}:{}{}", col_name(c1), r1, col_name(c2), r2)];
    for r in r1..=r2 {
        let mut cells = Vec::new();
        for c in c1..=c2 {
            match sh.cell((c, r)) {
                Some(cell) => {
                    let f = cell.formula();
                    if f.is_empty() { cells.push(cell.value().to_string()); }
                    else { cells.push(format!("{} (={})", cell.value(), f)); }
                }
                None => cells.push(String::new()),
            }
        }
        if cells.iter().any(|v| !v.trim().is_empty()) {
            lines.push(format!("{r}: {}", cells.join(" | ")));
        }
    }
    audit_at(data_dir, &ws.name, "mcp_read_excel", rel, &format!("sheet {chosen}"));
    lines.join("\n").chars().take(12_000).collect()
}

pub fn mcp_summarize_excel(data_dir: &Path, id: &str, rel: &str) -> String {
    let ws = match get_workspace_at(data_dir, id, "read") {
        Ok(w) => w,
        Err(e) => return format!("ERROR: {e}"),
    };
    let target = match resolve_in_root(Path::new(&ws.path), rel) {
        Ok(t) => t,
        Err(e) => return format!("ERROR: {e}"),
    };
    match summarize_workbook_cached(&target) {
        Ok(summary) => {
            audit_at(data_dir, &ws.name, "mcp_summarize_excel", rel, "ringkasan lokal");
            serde_json::to_string(&summary).unwrap_or_else(|_| "{}".into()).chars().take(12_000).collect()
        }
        Err(e) => format!("ERROR: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lokana-ws-test-{}-{}", tag, now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_sample(path: &Path) {
        let mut book = umya_spreadsheet::new_file();
        {
            let sheet = book.sheet_mut(0).unwrap();
            sheet.set_name("Piutang");
            let headers = ["Pelanggan", "Piutang", "Status"];
            for (i, h) in headers.iter().enumerate() {
                sheet.cell_mut(((i + 1) as u32, 1)).set_value_string(*h);
            }
            sheet.cell_mut("A2").set_value_string("Toko Jaya");
            sheet.cell_mut("B2").set_value_number(1500000.0);
            sheet.cell_mut("C2").set_value_string("Belum lunas");
            sheet.cell_mut("A3").set_value_string("Toko Makmur");
            sheet.cell_mut("B3").set_value_number(500000.0);
            sheet.cell_mut("C3").set_value_string("Lunas");
            sheet.cell_mut("B4").set_formula("SUM(B2:B3)");
        }
        umya_spreadsheet::writer::xlsx::write(&book, path).unwrap();
    }

    #[test]
    fn permissions_default_read_only() {
        let p = Permissions::read_only();
        assert!(p.allows("read"));
        assert!(!p.allows("create"));
        assert!(!p.allows("edit"));
        assert!(!p.allows("delete"));
        assert!(!p.allows("apa-aja"));
    }

    #[test]
    fn path_traversal_rejected() {
        let root = temp_dir("trav");
        assert!(resolve_in_root(&root, "../keluar.xlsx").is_err());
        assert!(resolve_in_root(&root, "a/../../keluar.xlsx").is_err());
        assert!(resolve_in_root(&root, "/etc/passwd").is_err());
        assert!(resolve_in_root(&root, "data/kongsi.xlsx").is_ok());
        assert!(resolve_in_root(&root, "./kongsi.xlsx").is_ok());
    }

    #[test]
    fn cell_ref_parse_and_col_name() {
        assert_eq!(parse_cell_ref("B12").unwrap(), (2, 12));
        assert_eq!(parse_cell_ref("$AA$3").unwrap(), (27, 3));
        assert!(parse_cell_ref("12B").is_err());
        assert!(parse_cell_ref("B0").is_err());
        assert_eq!(col_name(27), "AA");
        assert_eq!(col_name(1), "A");
    }

    #[test]
    fn excel_preview_reads_values_and_formulas() {
        let dir = temp_dir("preview");
        let path = dir.join("kongsi.xlsx");
        make_sample(&path);
        let preview = preview_workbook(&path, None, None).unwrap();
        assert_eq!(preview.sheets, vec!["Piutang".to_string()]);
        assert_eq!(preview.rows[0][0].v, "Pelanggan");
        assert_eq!(preview.rows[1][1].v, "1500000");
        assert_eq!(preview.rows[3][1].f, "SUM(B2:B3)");
        // Search filter hanya baris yang cocok.
        let filtered = preview_workbook(&path, None, Some("makmur")).unwrap();
        assert_eq!(filtered.rows.len(), 1);
    }

    #[test]
    fn excel_edit_with_backup_and_diff() {
        let dir = temp_dir("edit");
        let backups = dir.join("backups");
        let path = dir.join("kongsi.xlsx");
        make_sample(&path);
        let edits = vec![
            CellEdit { cell: "B2".into(), value: "1750000".into() },
            CellEdit { cell: "C2".into(), value: "Lunas".into() },
            CellEdit { cell: "D2".into(), value: "=B2*2".into() },
        ];
        let (diff, backup_name) = apply_edits_to_file(&path, "Piutang", &edits, &backups).unwrap();
        assert_eq!(diff[0].old_value, "1500000");
        assert_eq!(diff[0].new_value, "1750000");
        assert!(backups.join(&backup_name).is_file(), "backup harus ada");
        let preview = preview_workbook(&path, None, None).unwrap();
        assert_eq!(preview.rows[1][1].v, "1750000");
        assert_eq!(preview.rows[1][2].v, "Lunas");
        assert_eq!(preview.rows[1][3].f, "B2*2");
        // Formula lama tidak rusak.
        assert_eq!(preview.rows[3][1].f, "SUM(B2:B3)");
    }

    #[test]
    fn kongsi_analysis_piutang_and_sumif() {
        let headers = vec!["Pelanggan".to_string(), "Piutang".to_string(), "Status".to_string()];
        let rows = vec![
            vec!["Toko Jaya".into(), "1500000".into(), "Belum lunas".into()],
            vec!["Toko Makmur".into(), "500000".into(), "Lunas".into()],
            vec!["Toko Jaya".into(), "250000".into(), "Belum lunas".into()],
        ];
        let out = analyze_kongsi(&headers, &rows).join("\n");
        assert!(out.contains("Piutang belum lunas: 2 baris, total Rp1750000"), "{out}");
        assert!(out.contains("Toko Jaya: Rp1750000"), "{out}");
        assert!(out.contains("SUMIF per Pelanggan"), "{out}");
    }

    #[test]
    fn recursive_listing_finds_urban_rep_excel_in_subfolders() {
        let dir = temp_dir("urban-rep");
        let weekly = dir.join("Weekly Stock").join("URBAN REP");
        std::fs::create_dir_all(weekly.join("Sales & Stock")).unwrap();
        std::fs::create_dir_all(dir.join("Arsip")).unwrap();
        for name in [
            "Weekly Stock/URBAN REP/Sales Urban Rep Januari 2026.xlsx",
            "Weekly Stock/URBAN REP/Stock & Sales - Cabang Urban Rep (Final).xlsm",
            "Weekly Stock/URBAN REP/Sales & Stock/Rekap Mingguan Urban Rep.xlsx",
            "Weekly Stock/URBAN REP/Format Lama.xls",
            "Weekly Stock/URBAN REP/Binary.xlsb",
            "Arsip/catatan.txt",
        ] {
            let path = dir.join(name);
            std::fs::write(&path, b"x").unwrap();
        }
        // Simulate a large workbook name/size without writing 31 MB.
        let files = list_files_in(&dir, "").unwrap();
        let spreadsheets: Vec<_> = files.iter().filter(|f| is_spreadsheet_ext(&f.ext)).collect();
        assert_eq!(spreadsheets.len(), 5, "{files:?}");
        assert!(files.iter().any(|f| f.rel == "Weekly Stock/URBAN REP/Sales & Stock/Rekap Mingguan Urban Rep.xlsx" && f.supported));
        assert!(files.iter().any(|f| f.ext == "xls" && !f.supported && f.status.contains(".xls")));
        assert!(files.iter().any(|f| f.ext == "xlsb" && !f.supported && f.status.contains(".xlsb")));
        assert!(files.iter().any(|f| f.is_dir && f.rel == "Weekly Stock/URBAN REP"));
    }

    #[test]
    fn summary_counts_formulas_and_totals() {
        let dir = temp_dir("summary");
        let path = dir.join("kongsi.xlsx");
        make_sample(&path);
        let summary = summarize_workbook(&path).unwrap();
        assert_eq!(summary.sheets[0].formula_cells, 1);
        assert_eq!(summary.sheets[0].numeric_totals.get("Piutang"), Some(&2000000.0));
        assert!(summary.kongsi.join("\n").contains("Toko Jaya"));
    }

    #[test]
    fn excel_cache_hits_and_invalidates_on_edit() {
        let dir = temp_dir("cache");
        let backups = dir.join("backups");
        let path = dir.join("kongsi-cache.xlsx");
        make_sample(&path);
        let first = preview_workbook_cached(&path, None, None).unwrap();
        assert_eq!(first.rows[1][1].v, "1500000");
        let (hits_before, _, _) = excel_cache_stats();
        let second = preview_workbook_cached(&path, None, None).unwrap();
        assert_eq!(second.rows[1][1].v, "1500000");
        let (hits_after, _, _) = excel_cache_stats();
        assert!(hits_after > hits_before, "preview kedua harus dari cache");
        // Edit invalidates: next preview must show the new value,
        // never the stale cached one. Backup stays intact.
        let edits = vec![CellEdit { cell: "B2".into(), value: "1750000".into() }];
        let (_, backup_name) = apply_edits_to_file(&path, "Piutang", &edits, &backups).unwrap();
        assert!(backups.join(&backup_name).is_file());
        let third = preview_workbook_cached(&path, None, None).unwrap();
        assert_eq!(third.rows[1][1].v, "1750000");
        let summary = summarize_workbook_cached(&path).unwrap();
        assert_eq!(summary.sheets[0].numeric_totals.get("Piutang"), Some(&2250000.0));
    }
    #[test]
    fn pick_folder_clears_stop_and_forces_read() {
        // v0.1.5: STOP persisted from an earlier click must not
        // block listing after the user picks a folder again.
        let mut store = Store { stopped: true, ..Default::default() };
        let ws = register_workspace(&mut store, "C:\\Users\\x\\Documents\\URBAN REP", "URBAN REP");
        assert!(!store.stopped);
        assert!(ws.permissions.read);
        // Re-picking an existing folder with read off re-enables it.
        store.workspaces[0].permissions.read = false;
        store.stopped = true;
        let again = register_workspace(&mut store, "C:\\Users\\x\\Documents\\URBAN REP", "URBAN REP");
        assert!(!store.stopped && again.permissions.read);
        assert_eq!(store.workspaces.len(), 1);
    }

    #[test]
    fn listing_sorts_spreadsheets_first_with_modified() {
        let dir = temp_dir("sort-newest");
        std::fs::write(dir.join("Sales 1-14 & Stock 15 Des MII SFI_check.xlsx"), vec![0u8; 2048]).unwrap();
        std::fs::write(dir.join("catatan.txt"), b"x").unwrap();
        std::fs::create_dir_all(dir.join("Template MD (Group Mochan)")).unwrap();
        let files = list_files_in(&dir, "").unwrap();
        assert_eq!(files[0].ext, "xlsx");
        assert!(files[0].modified_ms > 0);
        assert_eq!(files[0].size, 2048);
    }
    #[test]
    fn store_persists_across_repeated_saves() {
        // Windows rename-over-existing regression: second and
        // third saves must actually update workspaces.json.
        let dir = temp_dir("store-persist");
        let mut store = Store::default();
        save_store_at(&dir, &store).unwrap();
        let ws = register_workspace(&mut store, "C:\\URBAN REP", "URBAN REP");
        save_store_at(&dir, &store).unwrap();
        let loaded = load_store_at(&dir);
        assert_eq!(loaded.workspaces.len(), 1);
        assert_eq!(loaded.workspaces[0].id, ws.id);
        assert!(loaded.workspaces[0].permissions.read);
        store.stopped = true;
        save_store_at(&dir, &store).unwrap();
        assert!(load_store_at(&dir).stopped);
        store.stopped = false;
        save_store_at(&dir, &store).unwrap();
        assert!(!load_store_at(&dir).stopped);
    }
    #[test]
    fn scan_diagnostics_hmjti_like_and_empty_and_missing() {
        // D:\HMJTI-like structure: drive folder, subfolders,
        // uppercase extension, shortcut, non-Excel files.
        let dir = temp_dir("hmjti");
        let root = dir.join("HMJTI");
        std::fs::create_dir_all(root.join("Keuangan & Admin")).unwrap();
        std::fs::write(root.join("Keuangan & Admin").join("Anggaran 2026.XLSX"), b"x").unwrap();
        std::fs::write(root.join("data.csv"), b"a,b\n1,2\n").unwrap();
        std::fs::write(root.join("shortcut.xlsx.lnk"), b"x").unwrap();
        std::fs::write(root.join("foto.jpg"), b"x").unwrap();
        let report = scan_workspace(&root, "");
        assert!(report.exists && report.is_dir);
        assert_eq!(report.first_level_entries, 4);
        assert_eq!(report.excel_count, 2, "{report:?}");
        assert_eq!(report.supported_count, 2);
        assert!(report.extensions.contains_key("xlsx"));
        assert!(report.rejected.iter().any(|r| r.contains(".lnk")));
        assert!(report.files.iter().any(|f| f.rel.contains("Anggaran 2026.XLSX")));
        // Empty folder: scan 0 must carry an explicit reason.
        let empty = dir.join("Kosong");
        std::fs::create_dir_all(&empty).unwrap();
        let report = scan_workspace(&empty, "");
        assert_eq!(report.total_entries, 0);
        assert!(!report.errors.is_empty());
        assert!(report.errors.join(" ").contains("0 entri"));
        // Missing folder: explicit backend path + error.
        let report = scan_workspace(&dir.join("TidakAda"), "");
        assert!(!report.exists);
        assert!(report.errors.join(" ").contains("tidak ditemukan"));
        // No Excel but other files: extensions are reported.
        let no_excel = dir.join("BukanExcel");
        std::fs::create_dir_all(&no_excel).unwrap();
        std::fs::write(no_excel.join("dokumen.pdf"), b"x").unwrap();
        let report = scan_workspace(&no_excel, "");
        assert_eq!(report.excel_count, 0);
        assert!(report.errors.join(" ").contains("pdf"));
    }

    #[test]
    fn normalize_windows_paths() {
        assert_eq!(
            normalize_workspace_path(r#" "D:\HMJTI" "#).unwrap(),
            PathBuf::from(r"D:\HMJTI")
        );
        assert_eq!(
            normalize_workspace_path(r"\\?\D:\HMJTI").unwrap(),
            PathBuf::from(r"D:\HMJTI")
        );
        assert!(normalize_workspace_path("HMJTI").is_err());
        assert!(normalize_workspace_path("").is_err());
    }
    #[test]
    fn scan_downloads_like_589_items_finds_root_xlsx() {
        // Pak proof: Downloads with 589 items incl. root xlsx
        // must never scan 0. Mix dirs/files/extensions.
        let dir = temp_dir("downloads589");
        let root = dir.join("Downloads");
        std::fs::create_dir_all(&root).unwrap();
        for name in ["TEST DASAR.xlsx", "Data_1000_SFI_Lengkap.xlsx", "Data_Mentah_1000_SFI.xlsx"] {
            std::fs::write(root.join(name), b"x").unwrap();
        }
        for i in 0..580 {
            let ext = ["pdf", "jpg", "zip", "docx", "mp4", "txt"][i % 6];
            std::fs::write(root.join(format!("file-{i:03}.{ext}")), b"x").unwrap();
        }
        for i in 0..6 {
            let sub = root.join(format!("subfolder-{i}"));
            std::fs::create_dir_all(&sub).unwrap();
            std::fs::write(sub.join("nested.xlsx"), b"x").unwrap();
        }
        let report = scan_workspace(&root, "");
        assert_eq!(report.first_level_entries, 589, "{report:?}");
        assert!(report.total_entries >= 595);
        assert_eq!(report.excel_count, 9);
        for name in ["TEST DASAR.xlsx", "Data_1000_SFI_Lengkap.xlsx", "Data_Mentah_1000_SFI.xlsx"] {
            assert!(report.files.iter().any(|f| f.name == name && f.supported), "{name} missing");
        }
        assert!(report.root.ends_with("Downloads"));
    }
    #[test]
    fn scan_all_common_folders_and_long_paths() {
        let dir = temp_dir("allfolders");
        for name in ["Downloads", "Documents", "Desktop", "HMJTI", "OneDrive", "Folder & Spasi"] {
            let root = dir.join(name);
            std::fs::create_dir_all(root.join("a").join("b").join("c")).unwrap();
            std::fs::write(root.join("laporan.xlsx"), b"x").unwrap();
            std::fs::write(root.join("foto.jpg"), b"x").unwrap();
            std::fs::write(root.join("a").join("b").join("c").join("dalam.csv"), b"a,b\n").unwrap();
            let report = scan_workspace(&root, "");
            assert_eq!(report.excel_count, 2, "{name}: {report:?}");
            assert!(report.files.iter().any(|f| f.name == "foto.jpg"));
            assert!(report.first_level_entries >= 3);
        }
        // Long nested path (Windows MAX_PATH-like depth of names).
        let mut deep = dir.join("Panjang");
        for i in 0..6 {
            deep = deep.join(format!("folder-dengan-nama-cukup-panjang-{i:02}"));
        }
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("file di path panjang & spasi.xlsx"), b"x").unwrap();
        let report = scan_workspace(&dir.join("Panjang"), "");
        assert_eq!(report.excel_count, 1, "{report:?}");
    }
}
