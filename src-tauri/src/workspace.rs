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
    apply_hide, apply_resize, com_rpc_rejected, exit_restore_started,
    hide_ribbon_gate, hung_circuit_open, mark_exit_restore_started,
    hung_recovery_decision, lock_recover, monitor_sleep_ms, monitor_spawn_decision, monitor_tick,
    oleacc_dll_name, return_reassert_due, ribbon_backoff_ms, ribbon_reassert_due,
    watchdog_escalation, watchdog_probe_due,
    watchdog_should_stop,
    watchdog_stop_reason, watchdog_tick_decision, workbook_path_key, BoolGuard, EmbedRect,
    EmbedState, GlueIntent, HungRecovery, RibbonHealth, TickOutcome, WatchdogEscalation,
    WatchdogTick, WorkbookTab,
    WorkbookTabs, HUNG_RECOVERY_COOLDOWN_MS,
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
    let mut cache = excel_cache().lock().unwrap_or_else(|e| e.into_inner());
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
    let mut cache = excel_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache.entries.retain(|k, _| !k.starts_with(&prefix));
    cache.order.retain(|k| !k.starts_with(&prefix));
}

pub fn excel_cache_stats() -> (usize, usize, usize) {
    let cache = excel_cache().lock().unwrap_or_else(|e| e.into_inner());
    (cache.hits, cache.misses, cache.entries.len())
}

pub fn preview_workbook_cached(
    path: &Path,
    sheet_name: Option<&str>,
    search: Option<&str>,
) -> Result<SheetPreview, String> {
    let detail = format!("{}|{}", sheet_name.unwrap_or(""), search.unwrap_or(""));
    if let Some(key) = excel_cache_key(path, "preview", &detail) {
        let mut cache = excel_cache().lock().unwrap_or_else(|e| e.into_inner());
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
        let mut cache = excel_cache().lock().unwrap_or_else(|e| e.into_inner());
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

/// Karantina file config rusak: rename ke
/// `<nama>.corrupt-<timestamp-ms>` di folder yang sama, data
/// TIDAK dihapus (bisa dipulihkan manual). Return path karantina.
pub(crate) fn quarantine_corrupt(path: &Path) -> Option<PathBuf> {
    if !path.is_file() {
        return None;
    }
    let name = path.file_name()?.to_string_lossy().to_string();
    let parent = path.parent()?;
    for n in 0..100 {
        let dest = parent.join(format!("{name}.corrupt-{}{}", now_ms(),
            if n == 0 { String::new() } else { format!("-{n}") }));
        if !dest.exists() && std::fs::rename(path, &dest).is_ok() {
            return Some(dest);
        }
    }
    None
}

/// Ada file karantina yang lebih baru dari file aktif (atau file
/// aktif hilang): config terakhir rusak dan belum digantikan
/// config sehat yang tersimpan sesudahnya.
pub(crate) fn corrupt_marker_newer(path: &Path) -> bool {
    let Some(parent) = path.parent() else { return false };
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
        return false;
    };
    let prefix = format!("{name}.corrupt-");
    let active_mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let Ok(entries) = std::fs::read_dir(parent) else { return false };
    entries.flatten().any(|e| {
        e.file_name().to_string_lossy().starts_with(&prefix)
            && match (e.metadata().and_then(|m| m.modified()).ok(), active_mtime) {
                (Some(corrupt), Some(active)) => corrupt > active,
                (Some(_), None) => true,
                _ => false,
            }
    })
}

pub(crate) fn load_store_at(data_dir: &Path) -> Store {
    let path = data_dir.join("workspaces.json");
    match std::fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Store>(&text) {
            Ok(store) => store,
            Err(_) => {
                // Rusak = fail-closed: karantina (data utuh di
                // file .corrupt-*) + STOP aktif, BUKAN default
                // kosong yang menghapus STOP/workspace senyap
                // lalu tertimpa audit/save berikutnya.
                quarantine_corrupt(&path);
                Store { stopped: true, ..Store::default() }
            }
        },
        Err(_) => {
            // File hilang tapi karantina lebih baru: tetap
            // fail-closed sampai user memilih folder/resume
            // (save sehat sesudahnya membuat marker basi).
            Store { stopped: corrupt_marker_newer(&path), ..Store::default() }
        }
    }
}

fn load_store(app: &AppHandle) -> Store {
    let Ok(path) = store_path(app) else { return Store::default() };
    path.parent().map(load_store_at).unwrap_or_default()
}

/// Replace `dest` with `tmp` without deleting the old file first.
/// On Windows MoveFileExW performs a same-volume replacement;
/// elsewhere rename is atomic on the same filesystem. `tmp` is
/// deliberately created beside `dest` by callers.
pub(crate) fn replace_file(tmp: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };

        let source: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
        let target: Vec<u16> = dest.as_os_str().encode_wide().chain(Some(0)).collect();
        return unsafe {
            MoveFileExW(
                PCWSTR(source.as_ptr()),
                PCWSTR(target.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
        .map_err(|e| e.to_string());
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::fs::rename(tmp, dest).map_err(|e| e.to_string())
    }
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
function Close-LokanaExcel($excel, $wb, $alerts0, $keepWb = $false, $keepInstance = $false) {
  Set-LokanaComStage 'cleanup-finally'
  # Multi-workbook: $keepWb = workbook sudah terbuka sebelum
  # skrip ini (tab Lokana) — jangan ditutup. Quit HANYA bila
  # tidak ada workbook tersisa DAN instance dibuat skrip ini
  # sendiri ($keepInstance = attach instance tab/user, veto
  # PR #27 blocker 3: instance existing tidak pernah di-Quit,
  # walau workbook-nya sedang kosong).
  if ($null -ne $wb -and -not $keepWb) { try { $wb.Close($false) } catch {} }
  if ($null -ne $excel) {
    try { $excel.DisplayAlerts = $alerts0 } catch {}
    $sisa = try { [int]$excel.Workbooks.Count } catch { 0 }
    if ($sisa -eq 0 -and -not $keepInstance) { try { $excel.Quit() } catch {} }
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
    // Veto ronde 2 blocker 3: COM/Win32 sinkron di thread
    // blocking khusus (spawn_blocking), bukan thread async.
    tauri::async_runtime::spawn_blocking(move || {
        xl_excel_com_edit_sync(app, id, rel, sheet, cell, value)
    })
    .await
    .unwrap_or_else(|e| Err(layperson_detail("Permintaan ke Excel gagal dijalankan. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread COM Excel gagal: {e}"))))
}
fn xl_excel_com_edit_sync(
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
        // Blocker 3: file tab diedit di instance pemilik tab
        // (nativeOM), keepWb hidup, tidak read-only. Tab
        // belum terdaftar tapi workbook yatim/user terbuka:
        // probe adopsi instance itu. New-Object hanya bila
        // tidak ada instance existing sama sekali.
        let target_s = target.to_string_lossy().to_string();
        let attach_hwnd = com_attach_hwnd_for_path(&target_s)
            .or_else(|| {
                excel_com_probe_workbook(&target_s)
                    .ok()
                    .flatten()
                    .map(|(hwnd, _, _)| hwnd)
            })
            .or_else(com_attach_hwnd_any);
        let script = format!(
            "{}\n{}\n{}",
            COM_FINALLY_PS,
            com_excel_acquire_ps(attach_hwnd),
            r#"
$wb = $null; $alerts0 = $true; $wbSudahTerbuka = $false
try {
  $visSebelumOpen = try { if ([bool]$excel.Visible) { 1 } else { 0 } } catch { '?' }
if ($attach -eq 'new') { $excel.Visible = $true }
  $alerts0 = $excel.DisplayAlerts
  $markerHwnd = if ($attach -eq 'new') { [string]$excel.Hwnd } else { $env:LOKANA_XL_HWND }
  try { Set-Content -LiteralPath $env:LOKANA_COM_MARKER -Value ($markerHwnd + '|' + $(if ($alerts0) { '1' } else { '0' })) } catch {}
  $excel.DisplayAlerts = $false
  Set-LokanaComStage 'sebelum-open'
  foreach ($cand in $excel.Workbooks) { try { if ($cand.FullName -ieq $env:LOKANA_XL_PATH) { $wb = $cand; $wbSudahTerbuka = $true; break } } catch {} }
  if ($null -eq $wb) {
    Set-LokanaComStage 'workbooks-open'
    $wb = $excel.Workbooks.Open($env:LOKANA_XL_PATH, 0, $false, 5, '', '', $true)
    Set-LokanaComStage 'sesudah-open'
    # Marker |wb|baru HANYA workbook yang baru dibuka skrip
    # ini: timeout sesudah ini boleh menutup/menampilkan
    # window workbook ini saja. Workbook existing
    # (wbSudahTerbuka) tidak mendapat marker |wb dan tidak
    # disentuh cleanup timeout.
    $wbWinHwndBaru = try { [int64]$wb.Windows.Item(1).Hwnd } catch { 0 }
    if ($wbWinHwndBaru -ne 0) { try { Set-Content -LiteralPath $env:LOKANA_COM_MARKER -Value ([string]$wbWinHwndBaru + '|' + $(if ($alerts0) { '1' } else { '0' }) + '|wb|baru') } catch {} }
  } else { Set-LokanaComStage 'workbook-sudah-terbuka' }
  if ($wb.ReadOnly) { throw "File terkunci/read-only (masih dibuka instance Excel lain): $($wb.FullName) attach=$attach wbSudahTerbuka=$wbSudahTerbuka. Tutup instance itu lalu coba lagi; edit dibatalkan, file tidak diubah." }
  Set-LokanaComStage 'edit-cell'
  $ws = $wb.Worksheets.Item($env:LOKANA_XL_SHEET)
  $range = $ws.Range($env:LOKANA_XL_CELL)
  if ($env:LOKANA_XL_VALUE.StartsWith('=')) { $range.Formula = $env:LOKANA_XL_VALUE }
  else { $range.Value2 = $env:LOKANA_XL_VALUE }
  Set-LokanaComStage 'simpan-workbook'
  $wb.Save()
} finally { Close-LokanaExcel $excel $wb $alerts0 $wbSudahTerbuka ($attach -ne 'new') }
"#
        );
        let envs = com_attach_envs(attach_hwnd, vec![
            ("LOKANA_COM_OPERATION", "edit-cell".to_string()),
            ("LOKANA_XL_PATH", target_s),
            ("LOKANA_XL_SHEET", sheet.clone()),
            ("LOKANA_XL_CELL", cell_ref.clone()),
            ("LOKANA_XL_VALUE", value.clone()),
        ]);
        excel_com_acquire_run(&script, &envs, attach_hwnd).map_err(|e| format!(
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

/// Timeout COM (audit hang v0.3.12 + veto ronde 2 blocker 3):
/// async command tidak lagi menjalankan COM sinkron di
/// thread async (spawn_blocking di command), antrean
/// single-flight punya deadline, timeout membunuh TREE
/// proses (cucu yang mewarisi pipe ikut mati), join reader
/// berbatas waktu, try_wait Err tidak leak, dan kill saat
/// open/edit/action membersihkan DisplayAlerts + orphan
/// sebisa mungkin dengan diag jujur.
pub const COM_TIMEOUT_MS: u64 = 20_000;
pub const COM_WATCHDOG_TIMEOUT_MS: u64 = 8_000;
pub const COM_READER_DEADLINE_MS: u64 = 1_500;
/// Deadline antrean single-flight (murni): menunggu giliran
/// COM tidak boleh tanpa batas; separuh timeout eksekusi,
/// dijepit 1-10dtk. Lewat deadline = tidak spawn, error
/// menyebut antrean, bukan menggantung command selamanya.
pub fn com_queue_deadline_ms(timeout_ms: u64) -> u64 {
    (timeout_ms / 2).clamp(1_000, 10_000)
}
/// Keturunan proses dari pasangan (pid, ppid) (murni):
/// BFS dari root, urutan bunuh = terbalik BFS (cucu dulu).
pub fn descendants_of(pairs: &[(u32, u32)], root: u32) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    let mut frontier = vec![root];
    while let Some(parent) = frontier.pop() {
        for &(pid, ppid) in pairs {
            if ppid == parent && pid != root && !out.contains(&pid) {
                out.push(pid);
                frontier.push(pid);
            }
        }
    }
    out.reverse();
    out
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ComWaitDecision {
    Running,
    TimedOutKillTree,
    WaitErrorKillTree,
}
pub fn com_wait_decision(
    try_wait: Result<Option<i32>, ()>,
    elapsed_ms: u64,
    timeout_ms: u64,
) -> ComWaitDecision {
    match try_wait {
        Err(()) => ComWaitDecision::WaitErrorKillTree,
        Ok(Some(_)) => ComWaitDecision::Running,
        Ok(None) if elapsed_ms >= timeout_ms => ComWaitDecision::TimedOutKillTree,
        Ok(None) => ComWaitDecision::Running,
    }
}
/// Reader pipe berbatas (murni): sesudah deadline, reader
/// ditinggal (detach) — join tanpa batas lama membuat
/// single-flight mati permanen bila cucu mewarisi pipe.
pub fn reader_collect_expired(elapsed_ms: u64) -> bool {
    elapsed_ms >= COM_READER_DEADLINE_MS
}
/// Keputusan collect pasangan reader (veto ronde 3
/// blocker 3): stdout+stderr berbagi SATU deadline.
/// Lama sekuensial (stdout 1,5+1,5dtk lalu stderr
/// 1,5+1,5dtk = sampai 6dtk menahan ComGate) dan collect
/// membunuh tree lagi sesudah child exit (PID root bisa
/// sudah dipakai ulang proses lain; timeout path sudah
/// membunuh tree sebelum collect, jadi kill kedua
/// redundan + berbahaya). Sesudah deadline: detach saja,
/// TANPA kill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CollectPairDecision {
    Done,
    Wait,
    Detach,
}
pub fn collect_pair_decision(
    out_done: bool,
    err_done: bool,
    elapsed_ms: u64,
) -> CollectPairDecision {
    if out_done && err_done {
        CollectPairDecision::Done
    } else if reader_collect_expired(elapsed_ms) {
        CollectPairDecision::Detach
    } else {
        CollectPairDecision::Wait
    }
}
/// Antrean ComGate penuh (veto ronde 3 blocker 2):
/// PowerShell TIDAK di-spawn, jadi attempt watchdog tidak
/// boleh terbakar. Deadline antrean watchdog 4dtk vs COM
/// user 20dtk: dua kali antre penuh lama menghabiskan
/// budget 2 attempt tanpa satu pun spawn.
pub fn com_queue_full(result: &str) -> bool {
    result.contains("antrean penuh")
}
/// Refund attempt watchdog sesudah antrean penuh (murni):
/// hanya bila hasil antrean penuh, open masih current,
/// dan counter masih persis attempts_before+1 (reset
/// open/show yang mendarat di tengah tidak ditimpa).
/// Mengembalikan nilai attempts sesudah refund.
pub fn watchdog_attempt_refund(
    result: &str,
    attempts_before: u32,
    attempts_now: u32,
    still_current: bool,
) -> Option<u32> {
    if com_queue_full(result) && still_current
        && attempts_now == attempts_before + 1
    {
        Some(attempts_before)
    } else {
        None
    }
}
/// Marker COM "hwnd|alerts0" (residual ronde 3):
/// DisplayAlerts awal dicatat skrip sebelum diubah, jadi
/// cleanup sesudah kill memulihkan nilai AWAL, bukan
/// selalu $true. Marker lama tanpa alerts = None.
pub fn parse_com_marker(text: &str) -> (isize, Option<bool>) {
    let mut parts = text.trim().split('|');
    let hwnd: isize = parts.next()
        .and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    let alerts = match parts.next().map(|v| v.trim()) {
        Some("1") | Some("True") | Some("true") => Some(true),
        Some("0") | Some("False") | Some("false") => Some(false),
        _ => None,
    };
    (hwnd, alerts)
}
/// Marker workbook (veto2 V1): skrip Fresh open menulis
/// "hwnd|alerts0|wb" SEGERA sesudah Workbooks.Open lolos
/// cek read-only, sebelum Activate/WindowState/ribbon/
/// diag yang bisa timeout/error. Field ketiga "wb" =
/// hwnd ini window WORKBOOK target yang hidup dan wajib
/// terdaftar tab bila langkah sesudahnya gagal; marker
/// pra-Open (instance/attach, tanpa "wb") tidak pernah
/// didaftarkan sebagai tab file ini.
#[allow(dead_code)]
pub fn parse_com_marker_workbook(text: &str) -> Option<isize> {
    parse_com_marker_workbook_origin(text).map(|(hwnd, _baru)| hwnd)
}

/// Marker workbook + asal-usulnya: field keempat "baru"
/// hanya ditulis edit/action sesudah Workbooks.Open atas
/// workbook yang BELUM terbuka sebelum skrip jalan
/// (wbSudahTerbuka=false). Workbook existing yang dipakai
/// ulang tidak pernah mendapat marker |wb dari edit/action,
/// jadi timeout tidak mendaftarkan/menutup workbook user
/// yang sudah terbuka. Marker open tab "hwnd|alerts0|wb"
/// (tanpa "baru") tetap jalur registrasi tab seperti lama.
#[allow(dead_code)]
pub fn parse_com_marker_workbook_origin(text: &str) -> Option<(isize, bool)> {
    let mut parts = text.trim().split('|');
    let hwnd: isize = parts.next()
        .and_then(|v| v.trim().parse().ok())?;
    let _alerts = parts.next()?;
    if hwnd == 0 || parts.next().map(|v| v.trim()) != Some("wb") {
        return None;
    }
    Some((hwnd, parts.next().map(|v| v.trim()) == Some("baru")))
}

/// Label operasi/stage COM untuk Detail teknis: hanya
/// [A-Za-z0-9:_-], maks 64 char. Nilai dari env/file stage
/// temp tidak boleh menyuntikkan baris/token diag palsu.
pub fn sanitize_com_label(raw: &str, fallback: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'))
        .take(64)
        .collect();
    if clean.is_empty() {
        fallback.to_string()
    } else {
        clean
    }
}

/// Nilai env COM terakhir (runner menimpa label operasi
/// mentah pemanggil dengan versi tersanitasi).
pub fn com_env_value<'a>(envs: &'a [(&str, String)], name: &str) -> Option<&'a str> {
    envs.iter()
        .rev()
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.as_str())
}

/// Ekor stderr PowerShell untuk Detail teknis timeout:
/// baris stack dibuang sanitizer seperti error biasa, tapi
/// pesan terakhir TIDAK dibuang (lama timeout membuang
/// seluruh stdout/stderr hasil collect). Maks 600 char
/// terakhir, satu baris.
pub fn powershell_stderr_tail(raw: &str) -> String {
    if raw.trim().is_empty() {
        return "kosong".to_string();
    }
    let clean = sanitize_powershell_error(raw);
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() <= 600 {
        clean
    } else {
        let tail: String = chars[chars.len() - 600..].iter().collect();
        format!("...{tail}")
    }
}

/// Detail teknis timeout COM (murni): operasi + stage
/// terakhir dari file LOKANA_COM_STAGE + ekor stderr wajib
/// ikut, supaya hang bisa dilokalisir (attach/open/save/
/// ribbon) tanpa menebak dari pesan generik.
pub fn com_timeout_detail(
    timeout_ms: u64,
    operation: &str,
    stage: &str,
    stderr_raw: &str,
    out_detached: bool,
    err_detached: bool,
) -> String {
    format!(
        "COM Excel timeout {timeout_ms}ms operasi={} stage={} stderrTail=[{}]: Excel tidak merespons (Not Responding/dialog menunggu?). Tree PowerShell COM dihentikan (readerDetach stdout={} stderr={}), Excel tidak dibunuh.",
        sanitize_com_label(operation, "com-excel"),
        sanitize_com_label(stage, "tidak-tercatat"),
        powershell_stderr_tail(stderr_raw),
        out_detached as u8,
        err_detached as u8,
    )
}

/// Restore DisplayAlerts sesudah kill benar-benar sukses?
/// Token eksplisit dari skrip cleanup ("ok nilai=1|0"
/// harus cocok nilai awal); output lama/ambigu
/// "displayAlertsDipulihkan=0" (dulu juga berarti gagal)
/// tidak pernah dianggap sukses.
pub fn display_alerts_restore_ok(out: &str, alerts0: bool) -> bool {
    let want = if alerts0 {
        "displayAlertsDipulihkan=ok nilai=1"
    } else {
        "displayAlertsDipulihkan=ok nilai=0"
    };
    out.contains(want) && !out.contains("displayAlertsDipulihkan=gagal")
}

/// Fail-fast dialog modal sebelum spawn COM (murni):
/// hanya bila window target persis hidup, kelas XLMAIN,
/// helper excel_dialogs menemukan dialog #32770 visible
/// milik PID yang sama, DAN window target nonaktif
/// (dialog modal menonaktifkan pemiliknya; dialog
/// modeless seperti Find/Replace tidak memblokir COM dan
/// tidak boleh ikut fail-fast). Tanpa target eksplisit
/// (probe multi-instance / instance baru) tidak fail-fast:
/// dialog instance lain tidak boleh memblokir operasi ini.
pub fn modal_dialog_fail_fast(
    alive: bool,
    class: &str,
    dialog_count: usize,
    owner_enabled: bool,
) -> bool {
    alive && class == "XLMAIN" && dialog_count > 0 && !owner_enabled
}

/// Token propagasi HWND workbook lewat pesan error COM
/// (veto2 V1): runner COM membaca marker sebelum file
/// marker dihapus dan menempelkan "lokanaWbHwnd=<hwnd>"
/// ke error (timeout maupun error biasa), jadi jalur
/// error open bisa mendaftarkan window hidup itu sebagai
/// tab SEBELUM rollback tab lama. Token khas supaya
/// hwnd= lain di diag/cleanup tidak salah dibaca.
#[allow(dead_code)]
pub fn com_error_workbook_hwnd(msg: &str) -> Option<isize> {
    let rest = msg.split("lokanaWbHwnd=").nth(1)?;
    let num: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    num.parse::<isize>().ok().filter(|v| *v != 0)
}

/// Keputusan registrasi jalur error Fresh (veto2 V1,
/// murni): window workbook hidup selalu jadi tab;
/// cancel detach = tab ikut dilepas normal oleh rollback,
/// selain itu tab disembunyikan (tab lama yang tampil).
/// HWND mati/nol = tidak ada yang didaftarkan.
#[allow(dead_code)]
pub fn error_registration_action(hwnd: isize, alive: bool, cancel: &str) -> &'static str {
    if hwnd == 0 || !alive {
        "none"
    } else if cancel == "detach" {
        "register-detach"
    } else {
        "register-hide"
    }
}

/// Orphan cleanup boleh WM_CLOSE? (veto ronde 3 blocker
/// 3): alive(hwnd) saja tidak cukup — hwnd bisa dipakai
/// ulang jendela aplikasi lain sesudah Excel orphan mati.
/// Wajib kelas XLMAIN, PID valid, bukan hwnd tertempel,
/// dan bukan PID instance tertempel (jendela workbook
/// lain milik instance user tidak ditutup).
pub fn orphan_close_allowed(
    marker_hwnd: isize,
    glued_hwnd: isize,
    class: &str,
    marker_pid: u32,
    glued_pid: u32,
) -> bool {
    marker_hwnd != 0
        && marker_hwnd != glued_hwnd
        && class == "XLMAIN"
        && marker_pid != 0
        && (glued_pid == 0 || marker_pid != glued_pid)
}

/// Aksi orphan sesudah timeout COM (veto PR #27 blocker 4):
/// WM_CLOSE hanya ke orphan VISIBLE dan HANYA bila restore
/// DisplayAlerts terbukti sukses ke nilai awal true
/// (dialog simpan benar-benar bisa tampil). Restore gagal/
/// tidak tercatat, atau nilai awal false (dialog simpan
/// tetap tertelan), = Leave: window visible dibiarkan
/// untuk keputusan user, tidak ditutup paksa. Orphan
/// hidden TIDAK pernah di-WM_CLOSE; tampilkan normal
/// supaya user sendiri yang memutuskan simpan/buang.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OrphanTimeoutAction {
    CloseVisible,
    ShowHidden,
    Leave,
}
#[allow(dead_code)]
pub fn orphan_timeout_action(
    marker_hwnd: isize,
    glued_hwnd: isize,
    class: &str,
    marker_pid: u32,
    glued_pid: u32,
    visible: bool,
    alerts_restore_ok: bool,
    alerts0: Option<bool>,
) -> OrphanTimeoutAction {
    if !orphan_close_allowed(marker_hwnd, glued_hwnd, class, marker_pid, glued_pid) {
        return OrphanTimeoutAction::Leave;
    }
    if !visible {
        return OrphanTimeoutAction::ShowHidden;
    }
    if alerts_restore_ok && alerts0 == Some(true) {
        OrphanTimeoutAction::CloseVisible
    } else {
        OrphanTimeoutAction::Leave
    }
}

/// Aksi timeout untuk workbook BARU dibuka skrip edit/
/// action (marker |wb|baru): window workbook itu saja yang
/// boleh ditutup/ditampilkan, termasuk bila instance-nya
/// instance tertempel yang sama (PID sama dengan tab lain
/// bukan alasan Leave — marker membuktikan skrip ini yang
/// membukanya). Workbook existing tidak pernah sampai sini
/// (tanpa marker |wb|baru). Gate DisplayAlerts sama dengan
/// orphan: CloseVisible hanya sesudah restore sukses ke
/// true; hidden ditampilkan, tidak di-WM_CLOSE.
#[allow(dead_code)]
pub fn new_workbook_timeout_action(
    marker_hwnd: isize,
    glued_hwnd: isize,
    class: &str,
    marker_pid: u32,
    expected_pid: u32,
    visible: bool,
    alerts_restore_ok: bool,
    alerts0: Option<bool>,
) -> OrphanTimeoutAction {
    if marker_hwnd == 0
        || marker_hwnd == glued_hwnd
        || class != "XLMAIN"
        || marker_pid == 0
        || (expected_pid != 0 && marker_pid != expected_pid)
    {
        return OrphanTimeoutAction::Leave;
    }
    if !visible {
        return OrphanTimeoutAction::ShowHidden;
    }
    if alerts_restore_ok && alerts0 == Some(true) {
        OrphanTimeoutAction::CloseVisible
    } else {
        OrphanTimeoutAction::Leave
    }
}

/// Hasil probe workbook yatim (blocker 7): output skrip
/// probe "probeFound=1 wbWindowHwnd=123 readOnly=False
/// visible=False candidates=2". Murni supaya teruji tanpa
/// Excel berlisensi di CI.
#[allow(dead_code)]
pub fn parse_probe_output(out: &str) -> Option<(isize, bool, bool)> {
    if !out.contains("probeFound=1") {
        return None;
    }
    let field = |name: &str| -> Option<String> {
        out.split_whitespace().find_map(|tok| {
            tok.strip_prefix(name).map(|v| v.trim().to_string())
        })
    };
    let hwnd: isize = field("wbWindowHwnd=")?.parse().ok()?;
    if hwnd == 0 {
        return None;
    }
    let read_only = field("readOnly=").map(|v| v == "True").unwrap_or(false);
    let visible = field("visible=").map(|v| v == "True").unwrap_or(false);
    Some((hwnd, read_only, visible))
}

/// Instance existing untuk Fresh open (blocker 3): tab hidup
/// pemilik instance SDI yang sama, tab aktif didahulukan.
/// Fresh TIDAK New-Object per workbook; New-Object hanya
/// bila tidak ada tab hidup sama sekali (instance pertama).
#[allow(dead_code)]
pub fn fresh_attach_target(
    tabs: &[(String, isize, bool)],
    active_path: &str,
) -> Option<isize> {
    let active_key = workbook_path_key(active_path);
    tabs.iter()
        .find(|(path, hwnd, alive)| {
            *alive && *hwnd != 0 && workbook_path_key(path) == active_key
        })
        .or_else(|| tabs.iter().find(|(_, hwnd, alive)| *alive && *hwnd != 0))
        .map(|(_, hwnd, _)| *hwnd)
}

/// Rencana tab detached (blocker 2): HWND disimpan saat
/// detach, jadi aktivasi = re-glue window yang sama (bukan
/// Fresh read-only) dan x = tutup workbook lewat COM window
/// itu (bukan cuma hapus tab). HWND mati = Fresh/remove.
#[allow(dead_code)]
pub fn detached_tab_action(detached: bool, hwnd: isize, alive: bool) -> &'static str {
    if hwnd != 0 && alive {
        if detached { "re-glue" } else { "switch" }
    } else {
        "fresh"
    }
}

/// Single-flight COM global dengan antrean berdeadline +
/// guard RAII + poison-recovery (veto ronde 2 blocker 3).
/// Semua PowerShell COM Excel serial; yang menunggu lewat
/// deadline gagal cepat, tidak menumpuk tanpa batas.
struct ComGate {
    state: Mutex<ComGateState>,
    cv: std::sync::Condvar,
}
struct ComGateState {
    busy: bool,
    queue: std::collections::VecDeque<u64>,
    next: u64,
}
struct ComGateGuard;
impl Drop for ComGateGuard {
    fn drop(&mut self) {
        let gate = com_gate();
        let mut st = crate::embed_glue::lock_recover(&gate.state);
        st.busy = false;
        gate.cv.notify_all();
    }
}
fn com_gate() -> &'static ComGate {
    static GATE: OnceLock<ComGate> = OnceLock::new();
    GATE.get_or_init(|| ComGate {
        state: Mutex::new(ComGateState {
            busy: false,
            queue: std::collections::VecDeque::new(),
            next: 1,
        }),
        cv: std::sync::Condvar::new(),
    })
}
fn com_gate_acquire(deadline_ms: u64) -> Option<ComGateGuard> {
    let gate = com_gate();
    let start = std::time::Instant::now();
    let mut st = crate::embed_glue::lock_recover(&gate.state);
    let ticket = st.next;
    st.next += 1;
    st.queue.push_back(ticket);
    loop {
        if !st.busy && st.queue.front() == Some(&ticket) {
            st.queue.pop_front();
            st.busy = true;
            return Some(ComGateGuard);
        }
        let elapsed = start.elapsed().as_millis() as u64;
        if elapsed >= deadline_ms {
            st.queue.retain(|t| *t != ticket);
            gate.cv.notify_all();
            return None;
        }
        let wait = std::time::Duration::from_millis(deadline_ms - elapsed);
        let (guard, _timeout) = gate
            .cv
            .wait_timeout(st, wait)
            .unwrap_or_else(|e| e.into_inner());
        st = guard;
    }
}

#[derive(Clone, Copy)]
struct ComCleanup {
    close_orphan: bool,
    restore_alerts: bool,
    /// Window instance yang DisplayAlerts-nya dipulihkan
    /// lewat nativeOM persis (0 = pakai hwnd marker).
    /// Varian attach/close (blocker 4) tidak pernah
    /// WM_CLOSE orphan: window itu tab user yang hidup.
    alerts_hwnd: isize,
}
struct ComRunError {
    msg: String,
    killed: bool,
}

fn excel_com_powershell(script: &str, envs: &[(&str, String)]) -> Result<String, String> {
    // Open/edit/action/status membuat instance sendiri:
    // kill di tengah wajib cleanup alerts + orphan.
    excel_com_powershell_cleanup(
        script, envs, COM_TIMEOUT_MS,
        ComCleanup { close_orphan: true, restore_alerts: true, alerts_hwnd: 0 },
    )
}
fn excel_com_powershell_timeout(
    script: &str,
    envs: &[(&str, String)],
    timeout_ms: u64,
) -> Result<String, String> {
    // Reassert menempel instance tertempel, tidak mengubah
    // DisplayAlerts dan tidak membuat orphan: tanpa cleanup
    // yang bisa menutup Excel user.
    excel_com_powershell_cleanup(
        script, envs, timeout_ms,
        ComCleanup { close_orphan: false, restore_alerts: false, alerts_hwnd: 0 },
    )
}
/// Varian attach instance existing / tutup tab (veto PR #27
/// blocker 3+4): TIDAK ada orphan cleanup — window target
/// adalah tab workbook user yang hidup (bisa hidden, bisa
/// unsaved), WM_CLOSE sesudah timeout akan mem-bypass
/// dialog simpan. DisplayAlerts saja yang dipulihkan, ke
/// instance persis pemilik window tab (nativeOM).
fn excel_com_powershell_attached(
    script: &str,
    envs: &[(&str, String)],
    timeout_ms: u64,
    alerts_hwnd: isize,
) -> Result<String, String> {
    excel_com_powershell_cleanup(
        script, envs, timeout_ms,
        ComCleanup { close_orphan: false, restore_alerts: true, alerts_hwnd },
    )
}
fn excel_com_powershell_cleanup(
    script: &str,
    envs: &[(&str, String)],
    timeout_ms: u64,
    cleanup: ComCleanup,
) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let operation = sanitize_com_label(
            com_env_value(envs, "LOKANA_COM_OPERATION").unwrap_or(""),
            "com-excel",
        );
        // Fail-fast dialog modal: COM ke instance yang
        // sedang menampilkan dialog modal #32770 akan
        // menggantung di belakang dialog sampai timeout.
        // Hanya target eksplisit operasi ini (alerts_hwnd /
        // LOKANA_XL_HWND) yang diperiksa helper
        // excel_dialogs; probe multi-instance dan instance
        // baru tanpa target tidak diblokir dialog instance
        // lain. Tanpa spawn, tanpa antre gate.
        let modal_target = if cleanup.alerts_hwnd != 0 {
            cleanup.alerts_hwnd
        } else {
            com_env_value(envs, "LOKANA_XL_HWND")
                .and_then(|v| v.trim().parse::<isize>().ok())
                .unwrap_or(0)
        };
        if modal_target != 0 {
            let dialogs = embed_win::excel_dialogs(modal_target);
            if modal_dialog_fail_fast(
                embed_win::alive(modal_target),
                &embed_win::window_class(modal_target),
                dialogs.len(),
                embed_win::is_enabled(modal_target),
            ) {
                return Err(layperson_com_error(&format!(
                    "dialog modal Excel operasi={operation} stage=praflight-dialog-modal hwnd={modal_target} dialog=[{}]: PowerShell COM tidak di-spawn supaya tidak menggantung di belakang dialog. Jawab/tutup dialog Excel itu dulu, lalu coba lagi.",
                    dialogs.join(";")
                )));
            }
        }
        let queue_deadline = com_queue_deadline_ms(timeout_ms);
        let Some(_gate) = com_gate_acquire(queue_deadline) else {
            return Err(layperson_com_error(&format!(
                "COM Excel antrean penuh operasi={operation} stage=antrean: menunggu giliran single-flight lewat deadline {queue_deadline}ms, PowerShell tidak di-spawn. Coba lagi sebentar."
            )));
        };
        // Marker hwnd instance yang dibuat skrip (ditulis
        // skrip sesudah New-Object) untuk cleanup orphan,
        // dan file stage terakhir skrip (LOKANA_COM_STAGE)
        // untuk Detail teknis timeout.
        static MARKER_SEQ: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let seq = MARKER_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let marker = std::env::temp_dir().join(format!(
            "lokana-com-marker-{}-{}-{}.txt",
            std::process::id(), now_ms(), seq
        ));
        let stage_file = std::env::temp_dir().join(format!(
            "lokana-com-stage-{}-{}-{}.txt",
            std::process::id(), now_ms(), seq
        ));
        let mut all_envs: Vec<(&str, String)> = envs.to_vec();
        all_envs.push((
            "LOKANA_COM_MARKER",
            marker.to_string_lossy().to_string(),
        ));
        all_envs.push((
            "LOKANA_COM_STAGE",
            stage_file.to_string_lossy().to_string(),
        ));
        all_envs.push(("LOKANA_COM_OPERATION", operation));
        // Helper stage disuntik runner: semua skrip COM
        // lewat sini bisa Set-LokanaComStage '<tahap>'
        // sebelum langkah yang bisa menggantung.
        let staged_script = format!(
            "function Set-LokanaComStage($s) {{ try {{ if ($env:LOKANA_COM_STAGE) {{ Set-Content -LiteralPath $env:LOKANA_COM_STAGE -Value $s }} }} catch {{}} }}\nSet-LokanaComStage 'mulai'\n{script}"
        );
        let result = run_powershell_raw(&staged_script, &all_envs, timeout_ms);
        let out = match result {
            Ok(v) => Ok(v),
            Err(e) => {
                // Veto2 V1: marker workbook dibaca SEBELUM
                // cleanup + file marker dihapus. Marker open
                // tab (|wb) dipropagasikan lewat token error
                // dan pemanggil mendaftarkannya sebagai tab
                // sebelum rollback, tidak di-orphan-close.
                // Marker edit/action |wb|baru sebaliknya:
                // workbook baru dibuka skrip itu sendiri,
                // cleanup timeout menutup/menampilkannya
                // saja (workbook existing tanpa marker |wb
                // tidak disentuh). DisplayAlerts tetap
                // dipulihkan cleanup seperti biasa.
                let wb_origin = std::fs::read_to_string(&marker)
                    .ok()
                    .and_then(|t| parse_com_marker_workbook_origin(&t));
                let (wb_register, wb_baru) = match wb_origin {
                    Some((hwnd, false)) => (Some(hwnd), None),
                    Some((hwnd, true)) => (None, Some(hwnd)),
                    None => (None, None),
                };
                let mut cleanup = cleanup;
                if wb_register.is_some() || wb_baru.is_some() {
                    // Generic orphan-close instance tidak
                    // jalan untuk window workbook: registrasi
                    // tab (open) atau targeted close (baru).
                    cleanup.close_orphan = false;
                }
                let note = if e.killed
                    && (cleanup.close_orphan
                        || cleanup.restore_alerts
                        || wb_baru.is_some())
                {
                    com_cleanup_after_kill(&marker, cleanup)
                } else {
                    String::new()
                };
                let token = match (wb_register, wb_baru) {
                    (Some(h), _) => format!(" lokanaWbHwnd={h}"),
                    (_, Some(h)) => format!(" lokanaWbBaruHwnd={h}"),
                    _ => String::new(),
                };
                Err(format!("{}{}{}", e.msg, note, token))
            }
        };
        let _ = std::fs::remove_file(&marker);
        let _ = std::fs::remove_file(&stage_file);
        out
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (script, envs, timeout_ms, cleanup);
        Err("Microsoft Excel asli lewat COM hanya tersedia di Windows dengan Excel terpasang.".into())
    }
}

/// Cleanup sesudah kill (veto ronde 2 blocker 3 + PR #27
/// blocker 4): finally PowerShell tidak jalan saat dibunuh,
/// jadi DisplayAlerts bisa tertinggal false dan instance
/// orphan memegang lock read-only. Urutan wajib:
/// 1) pulihkan DisplayAlerts DULU, ke instance persis
///    pemilik window target (nativeOM, bukan ROT yang bisa
///    instance lain), hanya bila marker mencatat nilai awal
///    (skrip yang tidak mengubah alerts tidak disentuh);
/// 2) orphan visible boleh WM_CLOSE HANYA bila langkah 1
///    terbukti sukses ke nilai awal true (dialog simpan
///    benar-benar bisa tampil); restore gagal/tidak
///    tercatat/nilai awal false = dibiarkan untuk user.
///    Orphan HIDDEN tidak pernah di-WM_CLOSE — ditampilkan
///    normal supaya user memutuskan sendiri. Workbook
///    |wb|baru edit/action: targeted close/show window
///    workbook itu saja dengan gate yang sama; workbook
///    existing tanpa marker itu tidak disentuh.
/// Varian attach/close tab: close_orphan=false, langkah 2
/// generic tidak jalan (targeted |wb|baru tetap jalan).
#[cfg(target_os = "windows")]
fn com_cleanup_after_kill(marker: &std::path::Path, cleanup: ComCleanup) -> String {
    let mut notes: Vec<String> = Vec::new();
    let marker_text = std::fs::read_to_string(marker).unwrap_or_default();
    let (marker_hwnd, marker_alerts0) = parse_com_marker(&marker_text);
    let wb_baru = parse_com_marker_workbook_origin(&marker_text)
        .and_then(|(hwnd, baru)| if baru { Some(hwnd) } else { None });
    let mut alerts_restore_ok = false;
    if cleanup.restore_alerts {
        match marker_alerts0 {
            Some(alerts0) => {
                let target = if cleanup.alerts_hwnd != 0 {
                    cleanup.alerts_hwnd
                } else {
                    marker_hwnd
                };
                if target != 0
                    && embed_win::alive(target)
                    && embed_win::window_class(target) == "XLMAIN"
                {
                    let script = format!(
                        "{}\n{}\n{}",
                        OLEACC_LOAD_PS,
                        NATIVEOM_FN_PS,
                        r#"
try {
  $excel = Get-LokanaExcelFromExcel7 ([IntPtr][int64]$env:LOKANA_XL_EXCEL7)
  if ($null -eq $excel) { throw 'nativeOM gagal' }
  $excel.DisplayAlerts = ($env:LOKANA_ALERTS0 -eq '1')
  Write-Output ("displayAlertsDipulihkan=ok nilai=" + $env:LOKANA_ALERTS0 + " hwnd=" + $env:LOKANA_XL_HWND + " attach=nativeOM")
} catch { Write-Output ("displayAlertsDipulihkan=gagal err=" + $_.Exception.Message) }
"#
                    );
                    let alerts = if alerts0 { "1" } else { "0" };
                    match run_powershell_raw(
                        &script,
                        &[
                            ("LOKANA_COM_OPERATION", "cleanup-displayalerts".to_string()),
                            ("LOKANA_ALERTS0", alerts.to_string()),
                            ("LOKANA_XL_HWND", target.to_string()),
                            (
                                "LOKANA_XL_EXCEL7",
                                embed_win::excel7_child(target).to_string(),
                            ),
                            ("LOKANA_OLEACC_DLL", oleacc_dll_file_name()),
                            ("LOKANA_OLEACC_SRC", OLEACC_SRC.to_string()),
                        ],
                        3_000,
                    ) {
                        Ok(out) => {
                            alerts_restore_ok =
                                display_alerts_restore_ok(&out, alerts0);
                            notes.push(out.trim().to_string());
                        }
                        Err(e) => notes.push(format!(
                            "cleanup DisplayAlerts gagal: {}",
                            e.msg
                        )),
                    }
                } else {
                    notes.push(format!(
                        "DisplayAlerts tidak dipulihkan (window target hwnd={target} tidak hidup/bukan XLMAIN)"
                    ));
                }
            }
            None => notes.push(
                "DisplayAlerts tidak diubah skrip ini (marker tanpa alerts0), tidak disentuh"
                    .to_string(),
            ),
        }
    }
    if let Some(wb_hwnd) = wb_baru {
        // Workbook baru dibuka skrip edit/action ini saja:
        // targeted close/show window-nya, tab/workbook
        // existing lain di instance yang sama tidak
        // disentuh. PID wajib cocok instance attach bila
        // diketahui (hwnd bisa dipakai ulang jendela lain).
        let glued = crate::embed_glue::lock_recover(embed_state())
            .as_ref()
            .map(|st| st.excel_hwnd)
            .unwrap_or(0);
        let class = if embed_win::alive(wb_hwnd) {
            embed_win::window_class(wb_hwnd)
        } else {
            String::new()
        };
        let wb_pid = embed_win::excel_pid(wb_hwnd);
        let expected_pid = if cleanup.alerts_hwnd != 0 {
            embed_win::excel_pid(cleanup.alerts_hwnd)
        } else {
            0
        };
        let visible = embed_win::is_visible(wb_hwnd);
        match new_workbook_timeout_action(
            wb_hwnd, glued, &class, wb_pid, expected_pid, visible,
            alerts_restore_ok, marker_alerts0,
        ) {
            OrphanTimeoutAction::CloseVisible => {
                embed_win::close(wb_hwnd);
                notes.push(format!(
                    "workbook baru dibuka skrip ini hwnd={wb_hwnd} pid={wb_pid} dikirim WM_CLOSE sesudah restore DisplayAlerts sukses (dialog simpan tampil bila unsaved); workbook existing tidak disentuh"
                ));
            }
            OrphanTimeoutAction::ShowHidden => {
                embed_win::show(wb_hwnd, true);
                embed_win::focus(wb_hwnd);
                notes.push(format!(
                    "workbook baru dibuka skrip ini HIDDEN hwnd={wb_hwnd} pid={wb_pid} ditampilkan normal, TIDAK di-WM_CLOSE (unsaved tidak boleh bypass dialog simpan); workbook existing tidak disentuh"
                ));
            }
            OrphanTimeoutAction::Leave => {
                notes.push(format!(
                    "workbook baru dibuka skrip ini tidak ditutup paksa (hwnd={wb_hwnd} kelas={class} pid={wb_pid} pidAttach={expected_pid} hwndTertempel={glued} visible={visible} alertsRestoreOk={alerts_restore_ok} alerts0={marker_alerts0:?}); tutup/simpan dari jendela Excel itu, workbook existing tidak disentuh"
                ));
            }
        }
    } else if cleanup.close_orphan {
        let glued = crate::embed_glue::lock_recover(embed_state())
            .as_ref()
            .map(|st| st.excel_hwnd)
            .unwrap_or(0);
        // Validasi kelas+PID sebelum WM_CLOSE (ronde 3):
        // hwnd marker bisa dipakai ulang jendela lain.
        let class = if embed_win::alive(marker_hwnd) {
            embed_win::window_class(marker_hwnd)
        } else {
            String::new()
        };
        let marker_pid = embed_win::excel_pid(marker_hwnd);
        let glued_pid = if glued != 0 {
            embed_win::excel_pid(glued)
        } else {
            0
        };
        let visible = embed_win::is_visible(marker_hwnd);
        match orphan_timeout_action(
            marker_hwnd, glued, &class, marker_pid, glued_pid, visible,
            alerts_restore_ok, marker_alerts0,
        ) {
            OrphanTimeoutAction::CloseVisible => {
                embed_win::close(marker_hwnd);
                notes.push(format!(
                    "orphan Excel visible hwnd={marker_hwnd} pid={marker_pid} kelas={class} dikirim WM_CLOSE sesudah restore DisplayAlerts sukses (dialog simpan tampil bila unsaved)"
                ));
            }
            OrphanTimeoutAction::ShowHidden => {
                // Jangan WM_CLOSE hidden unsaved: tampilkan
                // normal, user yang memutuskan simpan/buang.
                embed_win::show(marker_hwnd, true);
                embed_win::focus(marker_hwnd);
                notes.push(format!(
                    "orphan Excel HIDDEN hwnd={marker_hwnd} pid={marker_pid} ditampilkan normal, TIDAK di-WM_CLOSE (unsaved tidak boleh bypass dialog simpan); tutup/simpan dari jendela Excel itu"
                ));
            }
            OrphanTimeoutAction::Leave => {
                notes.push(format!(
                    "orphan tidak ditutup paksa (markerHwnd={marker_hwnd} kelas={class} pid={marker_pid} hwndTertempel={glued} pidTertempel={glued_pid} visible={visible} alertsRestoreOk={alerts_restore_ok} alerts0={marker_alerts0:?}); bila file terkunci read-only, tutup instance Excel yatim dari Task Manager"
                ));
            }
        }
    }
    if notes.is_empty() {
        String::new()
    } else {
        format!(" Cleanup sesudah kill: {}.", notes.join("; "))
    }
}

/// Bunuh tree proses PowerShell COM (veto ronde 2): cucu
/// yang mewarisi pipe stdout/stderr ikut mati, reader tidak
/// menggantung. Excel COM server BUKAN anak PowerShell,
/// jadi workbook user tidak ikut dibunuh di sini.
#[cfg(target_os = "windows")]
fn kill_process_tree(root_pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW,
        PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, TerminateProcess, PROCESS_TERMINATE,
    };
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    pairs.push((entry.th32ProcessID, entry.th32ParentProcessID));
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
    let mut victims = descendants_of(&pairs, root_pid);
    victims.push(root_pid);
    for pid in victims {
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(handle, 1);
                let _ = CloseHandle(handle);
            }
        }
    }
}

/// v0.3.18: stderr PowerShell mentah (stack `At line:`/
/// `CategoryInfo`/`FullyQualifiedErrorId`/excerpt `+ throw`)
/// tidak pernah tampil ke user. Ambil baris pesan nyata saja.
pub fn sanitize_powershell_error(raw: &str) -> String {
    let mut kept: Vec<String> = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty()
            || t.starts_with("At line:")
            || t.starts_with("+")
            || t.contains("CategoryInfo")
            || t.contains("FullyQualifiedErrorId")
            || t.starts_with("~~~")
        {
            continue;
        }
        kept.push(t.to_string());
    }
    let joined = kept.join(" ");
    if joined.is_empty() {
        "Excel tidak memberi alasan yang bisa dibaca.".to_string()
    } else {
        joined
    }
}

/// v0.3.18: pisah pesan layperson (banner/toast) dari diag
/// teknis. Format: `layperson |||LOKANA_DETAIL||| diag`.
/// UI menampilkan bagian pertama; detail hanya di balik
/// tombol Detail teknis. Token internal rollback tetap di
/// bagian detail supaya parsing pemanggil tidak berubah.
/// Pisah teks awam (banner/toast/status) dari detail
/// teknis: `awam |||LOKANA_DETAIL||| detail`. UI hanya
/// menampilkan bagian awam; detail masuk Detail teknis.
pub fn layperson_detail(lay: &str, detail: &str) -> String {
    format!("{lay} |||LOKANA_DETAIL||| {detail}")
}

pub fn layperson_com_error(detail: &str) -> String {
    let clean = sanitize_powershell_error(detail);
    let lay = if clean.contains("Attach instance Excel")
        || clean.contains("instance Excel beda")
        || clean.contains("pemilik tab gagal")
    {
        "Excel yang tertempel tidak bisa dihubungi Lokana, jadi file belum dibuka supaya tidak terbuka dua kali. Tutup Excel lain bila ada, lalu coba lagi."
    } else if clean.contains("terkunci/read-only") || clean.contains("READ-ONLY") {
        "File ini sedang terbuka di Excel lain, jadi Lokana tidak membukanya dua kali. Tutup Excel itu, lalu coba lagi."
    } else if clean.contains("antrean penuh") {
        "Excel sedang sibuk menangani permintaan lain. Tunggu sebentar, lalu coba lagi."
    } else if clean.contains("dialog modal Excel") {
        "Excel sedang menampilkan dialog yang menunggu jawaban. Jawab atau tutup dialog Excel itu dulu, lalu coba lagi."
    } else if clean.contains("timeout") {
        "Excel tidak merespons, jadi permintaan ini dihentikan — file Anda tidak ditutup paksa. Tunggu sebentar, jawab dialog Excel bila ada, lalu coba lagi."
    } else {
        "Excel asli gagal dibuka di dalam Lokana. Coba lagi; bila tetap gagal, buka Detail teknis untuk laporannya."
    };
    layperson_detail(lay, &clean)
}

#[cfg(target_os = "windows")]
fn run_powershell_raw(
    script: &str,
    envs: &[(&str, String)],
    timeout_ms: u64,
) -> Result<String, ComRunError> {
    use std::io::Read;
    // Label operasi + file stage terakhir untuk Detail
    // teknis timeout (runner mengisi keduanya; cleanup
    // internal hanya operasi).
    let operation = sanitize_com_label(
        com_env_value(envs, "LOKANA_COM_OPERATION").unwrap_or(""),
        "com-excel",
    );
    let stage_path = com_env_value(envs, "LOKANA_COM_STAGE")
        .map(|s| s.to_string());
    let read_stage = |stage_path: &Option<String>| -> String {
        stage_path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| sanitize_com_label(&t, "tidak-tercatat"))
            .unwrap_or_else(|| "tidak-tercatat".to_string())
    };
    let mut cmd = crate::hidden_cmd::hidden_command("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for (k, v) in envs { cmd.env(k, v); }
    let spawn_operation = operation.clone();
    let mut child = cmd.spawn().map_err(|e| ComRunError {
        msg: layperson_com_error(&format!("Gagal menjalankan COM Automation Excel operasi={spawn_operation} stage=mulai: {e}")),
        killed: false,
    })?;
    let root_pid = child.id();
    let (out_tx, out_rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let (err_tx, err_rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = out_pipe.as_mut() { let _ = pipe.read_to_end(&mut buf); }
        let _ = out_tx.send(buf);
    });
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = err_pipe.as_mut() { let _ = pipe.read_to_end(&mut buf); }
        let _ = err_tx.send(buf);
    });
    // Kumpulkan reader berbatas (veto ronde 3 blocker 3):
    // stdout+stderr paralel berbagi satu deadline 1,5dtk,
    // sesudah itu detach TANPA kill. Kill di sini lama
    // redundan (timeout path sudah membunuh tree) dan
    // berbahaya sesudah child exit (PID root bisa dipakai
    // ulang proses lain dalam jendela collect).
    let collect_pair = |
        out_rx: &std::sync::mpsc::Receiver<Vec<u8>>,
        err_rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    | -> (Vec<u8>, bool, Vec<u8>, bool) {
        let start = std::time::Instant::now();
        let mut out: Option<Vec<u8>> = None;
        let mut err: Option<Vec<u8>> = None;
        let mut out_detached = false;
        let mut err_detached = false;
        loop {
            match collect_pair_decision(
                out.is_some(), err.is_some(),
                start.elapsed().as_millis() as u64,
            ) {
                CollectPairDecision::Done => break,
                CollectPairDecision::Detach => {
                    out_detached = out.is_none();
                    err_detached = err.is_none();
                    break;
                }
                CollectPairDecision::Wait => {}
            }
            if out.is_none() {
                match out_rx.recv_timeout(
                    std::time::Duration::from_millis(25),
                ) {
                    Ok(buf) => out = Some(buf),
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        out = Some(Vec::new());
                        out_detached = true;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
            if err.is_none() {
                match err_rx.recv_timeout(
                    std::time::Duration::from_millis(25),
                ) {
                    Ok(buf) => err = Some(buf),
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        err = Some(Vec::new());
                        err_detached = true;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        }
        (
            out.unwrap_or_default(), out_detached,
            err.unwrap_or_default(), err_detached,
        )
    };
    let start = std::time::Instant::now();
    let status = loop {
        let elapsed = start.elapsed().as_millis() as u64;
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if com_wait_decision(Ok(None), elapsed, timeout_ms)
                    == ComWaitDecision::TimedOutKillTree
                {
                    kill_process_tree(root_pid);
                    let _ = child.kill();
                    // Tunggu berbatas, bukan wait() tanpa batas.
                    for _ in 0..40 {
                        match child.try_wait() {
                            Ok(Some(_)) | Err(_) => break,
                            Ok(None) => std::thread::sleep(
                                std::time::Duration::from_millis(50)),
                        }
                    }
                    // Ekor stderr hasil collect TIDAK dibuang:
                    // ikut Detail teknis bersama operasi +
                    // stage terakhir skrip.
                    let (_o, out_detached, stderr_bytes, err_detached) =
                        collect_pair(&out_rx, &err_rx);
                    return Err(ComRunError {
                        msg: layperson_com_error(&com_timeout_detail(
                            timeout_ms,
                            &operation,
                            &read_stage(&stage_path),
                            &String::from_utf8_lossy(&stderr_bytes),
                            out_detached,
                            err_detached,
                        )),
                        killed: true,
                    });
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => {
                // try_wait Err tidak boleh leak child/reader.
                kill_process_tree(root_pid);
                let _ = child.kill();
                for _ in 0..40 {
                    match child.try_wait() {
                        Ok(Some(_)) | Err(_) => break,
                        Ok(None) => std::thread::sleep(
                            std::time::Duration::from_millis(50)),
                    }
                }
                let (_o, _od, stderr_bytes, _ed) =
                    collect_pair(&out_rx, &err_rx);
                return Err(ComRunError {
                    msg: layperson_com_error(&format!(
                        "Gagal menunggu COM Automation Excel operasi={} stage={} stderrTail=[{}]: {e}. Tree PowerShell dihentikan supaya tidak leak.",
                        operation,
                        read_stage(&stage_path),
                        powershell_stderr_tail(
                            &String::from_utf8_lossy(&stderr_bytes)
                        ),
                    )),
                    killed: true,
                });
            }
        }
    };
    let (stdout, out_detached, stderr, err_detached) =
        collect_pair(&out_rx, &err_rx);
    let reader_note = if out_detached || err_detached {
        format!(
            " readerDetach stdout={} stderr={} (pipe dipegang proses cucu, reader ditinggal sesudah deadline {}ms)",
            out_detached as u8, err_detached as u8, COM_READER_DEADLINE_MS
        )
    } else {
        String::new()
    };
    if !status.success() {
        return Err(ComRunError {
            msg: layperson_com_error(&format!(
                "Excel asli/COM gagal operasi={} stage={}: {}{}",
                operation,
                read_stage(&stage_path),
                sanitize_powershell_error(
                    &String::from_utf8_lossy(&stderr)
                ),
                reader_note
            )),
            killed: false,
        });
    }
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&stdout).trim(), reader_note
    ))
}

#[cfg(test)]
mod com_logic_tests {
    use super::*;
    #[test]
    fn com_queue_deadline_bounded() {
        assert_eq!(com_queue_deadline_ms(20_000), 10_000);
        assert_eq!(com_queue_deadline_ms(8_000), 4_000);
        assert_eq!(com_queue_deadline_ms(100), 1_000);
        assert_eq!(com_queue_deadline_ms(999_999), 10_000);
    }
    #[test]
    fn kill_tree_descendants_deepest_first() {
        // 100 PowerShell -> 101 cucu -> 102 cicit pemegang
        // pipe; 200 proses lain tidak disentuh.
        let pairs = [(100, 1), (101, 100), (102, 101), (200, 1), (103, 100)];
        let victims = descendants_of(&pairs, 100);
        assert!(victims.contains(&101) && victims.contains(&102)
            && victims.contains(&103));
        assert!(!victims.contains(&200) && !victims.contains(&100));
        assert!(victims.iter().position(|p| *p == 102)
            < victims.iter().position(|p| *p == 101),
            "cicit dibunuh sebelum cucu: {victims:?}");
        assert!(descendants_of(&pairs, 999).is_empty());
    }
    #[test]
    fn com_wait_and_reader_deadline_logic() {
        assert_eq!(com_wait_decision(Ok(None), 100, 8_000),
            ComWaitDecision::Running);
        assert_eq!(com_wait_decision(Ok(None), 8_000, 8_000),
            ComWaitDecision::TimedOutKillTree);
        assert_eq!(com_wait_decision(Err(()), 0, 8_000),
            ComWaitDecision::WaitErrorKillTree,
            "try_wait Err = kill tree, bukan leak");
        assert!(!reader_collect_expired(COM_READER_DEADLINE_MS - 1));
        assert!(reader_collect_expired(COM_READER_DEADLINE_MS));
    }
    #[test]
    fn collect_pair_shared_deadline_detach_no_kill() {
        // Satu deadline bersama: dua reader lambat tidak
        // lagi 1,5+1,5 sekuensial per stream (6dtk gate).
        assert_eq!(collect_pair_decision(true, true, 0),
            CollectPairDecision::Done);
        assert_eq!(collect_pair_decision(true, false, 100),
            CollectPairDecision::Wait);
        assert_eq!(collect_pair_decision(false, false,
            COM_READER_DEADLINE_MS - 1), CollectPairDecision::Wait);
        assert_eq!(collect_pair_decision(false, true,
            COM_READER_DEADLINE_MS), CollectPairDecision::Detach,
            "deadline bersama habis: detach, tanpa kill PID");
        assert_eq!(collect_pair_decision(true, true,
            COM_READER_DEADLINE_MS + 9_999), CollectPairDecision::Done,
            "selesai sebelum deadline tetap Done");
    }
    #[test]
    fn watchdog_queue_full_refunds_attempt() {
        // Antrean penuh 2x (COM user 20dtk vs deadline
        // antrean watchdog 4dtk) tidak menghabiskan budget.
        let q = "COM Excel antrean penuh: menunggu giliran             single-flight lewat deadline 4000ms, PowerShell             tidak di-spawn. Coba lagi sebentar.";
        assert!(com_queue_full(q));
        assert_eq!(watchdog_attempt_refund(q, 0, 1, true), Some(0),
            "attempt pertama refund penuh");
        assert_eq!(watchdog_attempt_refund(q, 0, 0, true), None,
            "counter sudah direset open/show: jangan timpa");
        assert_eq!(watchdog_attempt_refund(q, 1, 2, false), None,
            "open basi: tidak refund");
        assert_eq!(watchdog_attempt_refund(
            "COM Excel timeout 8000ms", 0, 1, true), None,
            "timeout nyata tetap menghabiskan attempt");
        assert_eq!(watchdog_attempt_refund(
            "attach=nativeOM ribbonHeight=0->0", 0, 1, true), None);
    }
    #[test]
    fn powershell_error_sanitized_and_layperson() {
        let raw = "Attach instance Excel beda attach=nativeOM hwndCOM=132760 hwndTertempel=67140 windowsInstance=[] attachErr=[]\nAt line:90 char:5\n+     throw \"Attach instance Excel beda\"\n+     ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~\n    + CategoryInfo          : OperationStopped: (Attach:String) [], RuntimeException\n    + FullyQualifiedErrorId : Attach instance Excel beda";
        let clean = sanitize_powershell_error(raw);
        assert!(clean.contains("hwndCOM=132760"));
        assert!(!clean.contains("At line"));
        assert!(!clean.contains("CategoryInfo"));
        assert!(!clean.contains("FullyQualifiedErrorId"));
        let msg = layperson_com_error(raw);
        let (lay, detail) = msg.split_once("|||LOKANA_DETAIL|||").unwrap();
        assert!(lay.contains("tidak bisa dihubungi"));
        assert!(!lay.contains("hwndCOM"));
        assert!(detail.contains("windowsInstance=[]"));
        assert!(!detail.contains("FullyQualifiedErrorId"));
    }
    #[test]
    fn layperson_timeout_antrean_token_detail() {
        // Timeout: substring watchdog tetap di detail.
        let t = layperson_com_error("COM Excel timeout 8000ms: Excel tidak merespons");
        let (lay, detail) = t.split_once("|||LOKANA_DETAIL|||").unwrap();
        assert!(lay.contains("tidak merespons") && !lay.contains("8000ms"));
        // Teks Jessica: file aman + langkah jawab dialog.
        assert!(lay.contains("file Anda tidak ditutup paksa"));
        assert!(lay.contains("jawab dialog Excel bila ada"));
        assert!(detail.contains("COM Excel timeout 8000ms"));
        // Antrean: com_queue_full/refund tetap bekerja dari
        // string terbungkus (substring di detail).
        let q = layperson_com_error(
            "COM Excel antrean penuh: menunggu giliran single-flight lewat deadline 4000ms, PowerShell tidak di-spawn. Coba lagi sebentar.",
        );
        assert!(com_queue_full(&q));
        assert_eq!(watchdog_attempt_refund(&q, 0, 1, true), Some(0));
        let (lay, detail) = q.split_once("|||LOKANA_DETAIL|||").unwrap();
        assert!(lay.contains("sedang sibuk") && !lay.contains("antrean penuh"));
        assert!(detail.contains("antrean penuh"));
        // Token internal sesudah marker tetap di detail.
        let tok = format!("{q} lokanaFreshOpenError=1");
        let (lay, detail) = tok.split_once("|||LOKANA_DETAIL|||").unwrap();
        assert!(!lay.contains("lokanaFreshOpenError"));
        assert!(detail.contains("lokanaFreshOpenError=1"));
    }
    #[test]
    fn orphan_marker_validation_and_alerts0() {
        assert_eq!(parse_com_marker("12345|1"), (12345, Some(true)));
        assert_eq!(parse_com_marker("12345|0"), (12345, Some(false)),
            "DisplayAlerts awal false dipulihkan false");
        assert_eq!(parse_com_marker("12345"), (12345, None));
        assert_eq!(parse_com_marker(""), (0, None));
        assert!(orphan_close_allowed(111, 222, "XLMAIN", 10, 20));
        assert!(!orphan_close_allowed(111, 222, "Chrome_WidgetWin_1", 10, 20),
            "hwnd dipakai ulang aplikasi lain: jangan WM_CLOSE");
        assert!(!orphan_close_allowed(222, 222, "XLMAIN", 10, 20),
            "hwnd tertempel tidak ditutup");
        assert!(!orphan_close_allowed(111, 222, "XLMAIN", 20, 20),
            "PID instance tertempel: jendela user tidak ditutup");
        assert!(!orphan_close_allowed(111, 222, "XLMAIN", 0, 20));
        assert!(orphan_close_allowed(111, 0, "XLMAIN", 10, 0));
    }
    #[test]
    fn timeout_detail_operation_stage_stderr_tail() {
        // Stage marker + label operasi + ekor stderr wajib
        // ada di Detail teknis, bukan dibuang timeout.
        let stderr = "pesan awal\nAt line:9 char:1\n+ throw x\n    + CategoryInfo : OperationStopped\nbaris terakhir stderr";
        let detail = com_timeout_detail(
            20_000, "edit-cell", "simpan-workbook", stderr, false, true,
        );
        assert!(detail.contains("COM Excel timeout 20000ms"));
        assert!(detail.contains("operasi=edit-cell"));
        assert!(detail.contains("stage=simpan-workbook"));
        assert!(detail.contains("stderrTail=["));
        assert!(detail.contains("baris terakhir stderr"),
            "ekor stderr tidak dibuang: {detail}");
        assert!(!detail.contains("CategoryInfo"));
        assert!(detail.contains("readerDetach stdout=0 stderr=1"));
        // Layperson tetap bersih, detail memuat semuanya.
        let msg = layperson_com_error(&detail);
        let (lay, det) = msg.split_once("|||LOKANA_DETAIL|||").unwrap();
        assert!(lay.contains("tidak merespons"));
        assert!(!lay.contains("edit-cell") && !lay.contains("stderrTail"));
        assert!(det.contains("stage=simpan-workbook"));
        // Label kotor disanitasi, stderr kosong jujur.
        assert_eq!(sanitize_com_label("edit cell|jahat\n", "x"), "editcelljahat");
        assert_eq!(sanitize_com_label("  ", "com-excel"), "com-excel");
        assert_eq!(powershell_stderr_tail(""), "kosong");
        let long = "a".repeat(900) + "EKOR";
        let tail = powershell_stderr_tail(&long);
        assert!(tail.ends_with("EKOR") && tail.chars().count() <= 603);
    }
    #[test]
    fn marker_wb_baru_hanya_workbook_baru() {
        // Edit/action: |wb|baru = baru dibuka skrip ini.
        assert_eq!(parse_com_marker_workbook_origin("4242|1|wb|baru"),
            Some((4242, true)));
        // Open tab: |wb tanpa baru = registrasi tab.
        assert_eq!(parse_com_marker_workbook_origin("4242|1|wb"),
            Some((4242, false)));
        // Workbook existing edit/action: marker instance
        // tanpa |wb, tidak pernah targeted close/register.
        assert_eq!(parse_com_marker_workbook_origin("4242|1"), None);
        assert_eq!(parse_com_marker_workbook_origin("4242|1|existing"), None);
        assert_eq!(parse_com_marker_workbook("4242|1|wb|baru"), Some(4242));
    }
    #[test]
    fn close_visible_hanya_restore_alerts_sukses() {
        // Orphan visible + restore sukses ke true: boleh.
        assert_eq!(orphan_timeout_action(
            111, 222, "XLMAIN", 10, 20, true, true, Some(true)),
            OrphanTimeoutAction::CloseVisible);
        // Restore gagal: jangan WM_CLOSE (dialog simpan
        // bisa tertelan DisplayAlerts false).
        assert_eq!(orphan_timeout_action(
            111, 222, "XLMAIN", 10, 20, true, false, Some(true)),
            OrphanTimeoutAction::Leave);
        // Restore sukses tapi nilai awal false: dialog
        // simpan tetap tertelan, jangan tutup paksa.
        assert_eq!(orphan_timeout_action(
            111, 222, "XLMAIN", 10, 20, true, true, Some(false)),
            OrphanTimeoutAction::Leave);
        // Alerts0 tidak tercatat: tidak terbukti aman.
        assert_eq!(orphan_timeout_action(
            111, 222, "XLMAIN", 10, 20, true, true, None),
            OrphanTimeoutAction::Leave);
        // Hidden tetap ditampilkan, tidak di-WM_CLOSE,
        // walau restore gagal.
        assert_eq!(orphan_timeout_action(
            111, 222, "XLMAIN", 10, 20, false, false, Some(true)),
            OrphanTimeoutAction::ShowHidden);
        // Token restore eksplisit; output ambigu lama bukan
        // sukses.
        assert!(display_alerts_restore_ok(
            "displayAlertsDipulihkan=ok nilai=1 hwnd=1", true));
        assert!(display_alerts_restore_ok(
            "displayAlertsDipulihkan=ok nilai=0 hwnd=1", false));
        assert!(!display_alerts_restore_ok(
            "displayAlertsDipulihkan=ok nilai=0 hwnd=1", true));
        assert!(!display_alerts_restore_ok(
            "displayAlertsDipulihkan=gagal err=x", true));
        assert!(!display_alerts_restore_ok(
            "displayAlertsDipulihkan=0 err=x", false));
    }
    #[test]
    fn workbook_baru_timeout_targeted_existing_aman() {
        // Baru di instance tertempel yang sama (PID sama
        // dengan tab lain): targeted close boleh sesudah
        // restore sukses.
        assert_eq!(new_workbook_timeout_action(
            333, 222, "XLMAIN", 20, 20, true, true, Some(true)),
            OrphanTimeoutAction::CloseVisible);
        // Restore gagal: Leave, bukan WM_CLOSE.
        assert_eq!(new_workbook_timeout_action(
            333, 222, "XLMAIN", 20, 20, true, false, Some(true)),
            OrphanTimeoutAction::Leave);
        // Hidden baru: tampilkan, jangan WM_CLOSE.
        assert_eq!(new_workbook_timeout_action(
            333, 222, "XLMAIN", 20, 20, false, false, Some(true)),
            OrphanTimeoutAction::ShowHidden);
        // HWND tertempel / PID beda dari instance attach /
        // kelas bukan XLMAIN: tidak disentuh.
        assert_eq!(new_workbook_timeout_action(
            222, 222, "XLMAIN", 20, 20, true, true, Some(true)),
            OrphanTimeoutAction::Leave);
        assert_eq!(new_workbook_timeout_action(
            333, 222, "XLMAIN", 99, 20, true, true, Some(true)),
            OrphanTimeoutAction::Leave);
        assert_eq!(new_workbook_timeout_action(
            333, 222, "Chrome_WidgetWin_1", 20, 20, true, true, Some(true)),
            OrphanTimeoutAction::Leave);
    }
    #[test]
    fn dialog_modal_fail_fast_hanya_target_valid() {
        assert!(modal_dialog_fail_fast(true, "XLMAIN", 1, false),
            "dialog + owner nonaktif = modal sungguhan");
        assert!(!modal_dialog_fail_fast(true, "XLMAIN", 1, true),
            "dialog modeless (owner aktif): COM jalan normal");
        assert!(!modal_dialog_fail_fast(true, "XLMAIN", 0, false),
            "tanpa dialog: COM jalan normal");
        assert!(!modal_dialog_fail_fast(false, "XLMAIN", 1, false),
            "target mati: bukan fail-fast dialog");
        assert!(!modal_dialog_fail_fast(true, "Chrome_WidgetWin_1", 1, false),
            "bukan XLMAIN: jangan blokir");
        // Pesan layperson dialog, detail memuat operasi.
        let msg = layperson_com_error(
            "dialog modal Excel operasi=edit-cell stage=praflight-dialog-modal hwnd=1 dialog=[#32770[Simpan]]: PowerShell COM tidak di-spawn",
        );
        let (lay, det) = msg.split_once("|||LOKANA_DETAIL|||").unwrap();
        assert!(lay.contains("dialog yang menunggu jawaban"));
        assert!(!lay.contains("edit-cell"));
        assert!(det.contains("praflight-dialog-modal"));
    }
}

#[tauri::command]
pub async fn xl_excel_status() -> ExcelComStatus {
    // Veto ronde 2 blocker 3: COM/Win32 sinkron di thread
    // blocking khusus (spawn_blocking), bukan thread async.
    tauri::async_runtime::spawn_blocking(xl_excel_status_sync)
        .await
        .unwrap_or_else(|e| ExcelComStatus {
            installed: false,
            version: String::new(),
            detail: layperson_detail("Pemeriksaan Excel gagal. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread COM Excel gagal: {e}")),
        })
}
fn xl_excel_status_sync() -> ExcelComStatus {
    // Blocker 3: status attach instance tab/XLMAIN existing
    // bila ada (tanpa Quit instance user); New-Object hanya
    // bila belum ada Excel hidup sama sekali.
    #[cfg(target_os = "windows")]
    let attach_hwnd = com_attach_hwnd_any().or_else(|| {
        embed_win::excel_main_windows()
            .into_iter()
            .find(|(_, excel7, _)| *excel7 != 0)
            .map(|(hwnd, _, _)| hwnd)
    });
    #[cfg(not(target_os = "windows"))]
    let attach_hwnd: Option<isize> = None;
    #[cfg(target_os = "windows")]
    let acquire = com_excel_acquire_ps(attach_hwnd);
    #[cfg(not(target_os = "windows"))]
    let acquire = String::new();
    let script = format!(
        "{}\n{}\n{}",
        COM_FINALLY_PS,
        acquire,
        r#"
try {
  if ($attach -eq 'new') {
    try { Set-Content -LiteralPath $env:LOKANA_COM_MARKER -Value ([string]$excel.Hwnd) } catch {}
  }
  Set-LokanaComStage 'baca-versi'
  Write-Output $excel.Version
} finally { Close-LokanaExcel $excel $null $true $false ($attach -ne 'new') }
"#
    );
    #[cfg(target_os = "windows")]
    let result = {
        let envs = com_attach_envs(attach_hwnd, vec![
            ("LOKANA_COM_OPERATION", "status-excel".to_string()),
        ]);
        excel_com_acquire_run(&script, &envs, attach_hwnd)
    };
    #[cfg(not(target_os = "windows"))]
    let result = excel_com_powershell(&script, &[
        ("LOKANA_COM_OPERATION", "status-excel".to_string()),
    ]);
    match result {
        Ok(v) => ExcelComStatus { installed: true, version: v.clone(),
            detail: layperson_detail(
                &format!("Microsoft Excel terdeteksi (versi {v}) dan siap dipakai di Lokana."),
                "Fitur penuh Excel ada di Excel asli; Lokana mengontrolnya lewat COM.",
            ) },
        Err(e) => ExcelComStatus { installed: false, version: String::new(),
            detail: layperson_detail(
                "Microsoft Excel belum terdeteksi di komputer ini, jadi file belum bisa dibuka sebagai Excel asli di Lokana.",
                &format!("Microsoft Excel asli tidak terdeteksi: {e} Grid Lokana tetap pendamping terkontrol."),
            ) },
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
    // Veto ronde 2 blocker 3: COM/Win32 sinkron di thread
    // blocking khusus (spawn_blocking), bukan thread async.
    tauri::async_runtime::spawn_blocking(move || {
        xl_excel_com_action_sync(app, id, rel, sheet, range, action, value)
    })
    .await
    .unwrap_or_else(|e| Err(layperson_detail("Permintaan ke Excel gagal dijalankan. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread COM Excel gagal: {e}"))))
}

/// Read a bounded range from the workbook currently open in the
/// user's Excel instance. Unlike mcp_read_excel (saved .xlsx on
/// disk), this observes live in-memory values and formulas. This
/// is read-only, workspace-scoped, and requires an exact registered
/// workbook path supplied by xl_workbook_tabs.
#[tauri::command]
pub async fn xl_excel_com_read_active(
    app: AppHandle,
    path: String,
    sheet: String,
    range: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        xl_excel_com_read_active_sync(app, path, sheet, range)
    })
    .await
    .unwrap_or_else(|e| Err(format!("Excel read thread gagal: {e}")))
}

fn xl_excel_com_read_active_sync(
    app: AppHandle,
    path: String,
    sheet: String,
    range: String,
) -> Result<String, String> {
    let path = PathBuf::from(path);
    let path_key = workbook_path_key(&path.to_string_lossy());
    let tab = lock_recover(workbook_registry()).iter()
        .find(|entry| workbook_path_key(&entry.tab.path) == path_key)
        .map(|entry| entry.tab.clone())
        .ok_or("Workbook tidak terdaftar/terbuka di Lokana; panggil lokana_workbook_list dulu.")?;
    let active = lock_recover(active_tab_path()).clone();
    if workbook_path_key(&active) != path_key {
        return Err(format!("Workbook bukan tab aktif. Aktif: {active}"));
    }
    let ws = get_workspace(&app, &tab.ws_id, "read")?;
    let target = resolve_in_root(Path::new(&ws.path), &tab.rel)?;
    if !target.is_file() || workbook_path_key(&target.to_string_lossy()) != path_key {
        return Err("Path workbook aktif tidak cocok dengan file workspace berizin.".into());
    }
    if sheet.trim().is_empty() || sheet.len() > 128 || sheet.chars().any(|c| c.is_control()) {
        return Err("Nama sheet tidak valid.".into());
    }
    let cells = validate_excel_active_range(&range)?;

    #[cfg(not(target_os = "windows"))]
    { let _ = (target, sheet, range); return Err("Baca workbook aktif melalui Excel asli hanya tersedia di Windows.".into()); }

    #[cfg(target_os = "windows")]
    {
        let target_s = target.to_string_lossy().to_string();
        let hwnd = com_attach_hwnd_for_path(&target_s)
            .or_else(|| excel_com_probe_workbook(&target_s).ok().flatten().map(|(h, _, _)| h))
            .or_else(com_attach_hwnd_any)
            .ok_or("Instance Excel pemilik workbook tidak ditemukan.")?;
        let script = format!(
            "{}\n{}\n{}",
            COM_FINALLY_PS,
            com_excel_acquire_ps(Some(hwnd)),
            r#"
$wb = $null; $alerts0 = $true; $wbSudahTerbuka = $false
try {
  $alerts0 = $excel.DisplayAlerts
  foreach ($cand in $excel.Workbooks) { try { if ($cand.FullName -ieq $env:LOKANA_XL_PATH) { $wb = $cand; $wbSudahTerbuka = $true; break } } catch {} }
  if ($null -eq $wb) { throw 'Workbook tidak sedang terbuka di instance Excel pemilik tab.' }
  $ws = $wb.Worksheets.Item($env:LOKANA_XL_SHEET)
  $rg = $ws.Range($env:LOKANA_XL_RANGE)
  $values = $rg.Value2
  $formulas = $rg.Formula
  $out = @{ range = $env:LOKANA_XL_RANGE; values = $values; formulas = $formulas }
  Write-Output (ConvertTo-Json -InputObject $out -Depth 8 -Compress)
} finally { Close-LokanaExcel $excel $wb $alerts0 $wbSudahTerbuka $true }
"#
        );
        let envs = com_attach_envs(Some(hwnd), vec![
            ("LOKANA_COM_OPERATION", "read-active".into()),
            ("LOKANA_XL_PATH", target.to_string_lossy().to_string()),
            ("LOKANA_XL_SHEET", sheet.clone()),
            ("LOKANA_XL_RANGE", range.clone()),
        ]);
        let out = excel_com_acquire_run(&script, &envs, Some(hwnd))?;
        audit(&app, &ws.name, "excel_com_read_active", &tab.rel, &format!("{}!{} ({} cell)", sheet, range, cells));
        Ok(out)
    }
}

fn excel_range_cell_count(range: &str) -> Option<usize> {
    fn cell(s: &str) -> Option<(usize, usize)> {
        let s = s.replace('$', "");
        let split = s.find(|c: char| c.is_ascii_digit())?;
        let (col_s, row_s) = s.split_at(split);
        if col_s.is_empty() || row_s.is_empty() || !col_s.bytes().all(|b| b.is_ascii_alphabetic()) || !row_s.bytes().all(|b| b.is_ascii_digit()) { return None; }
        let mut col = 0usize;
        for b in col_s.bytes() { col = col.checked_mul(26)?.checked_add((b.to_ascii_uppercase() - b'A' + 1) as usize)?; }
        let row = row_s.parse::<usize>().ok()?;
        if row == 0 { return None; }
        Some((col, row))
    }
    let mut parts = range.split(':');
    let (c1, r1) = cell(parts.next()?)?;
    let (c2, r2) = match parts.next() { Some(v) => cell(v)?, None => (c1, r1) };
    if parts.next().is_some() || c2 < c1 || r2 < r1 { return None; }
    (c2 - c1 + 1).checked_mul(r2 - r1 + 1)
}

fn validate_excel_active_range(range: &str) -> Result<usize, String> {
    if range.is_empty() || range.len() > 64 || !range.chars().all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '$') {
        return Err("Range tidak valid. Contoh: A1 atau A1:F20.".into());
    }
    let cells = excel_range_cell_count(range)
        .ok_or_else(|| "Format range tidak valid atau terlalu besar.".to_string())?;
    if cells > 500 {
        return Err("Batas baca workbook aktif adalah 500 cell per panggilan.".into());
    }
    Ok(cells)
}

fn xl_excel_com_action_sync(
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
    // Blocker 3: sama dengan COM edit — attach instance
    // pemilik tab/workbook yatim, keepWb hidup; New-Object
    // hanya instance pertama.
    #[cfg(target_os = "windows")]
    let attach_hwnd = {
        let target_s = target.to_string_lossy().to_string();
        com_attach_hwnd_for_path(&target_s)
            .or_else(|| {
                excel_com_probe_workbook(&target_s)
                    .ok()
                    .flatten()
                    .map(|(hwnd, _, _)| hwnd)
            })
            .or_else(com_attach_hwnd_any)
    };
    #[cfg(not(target_os = "windows"))]
    let attach_hwnd: Option<isize> = None;
    #[cfg(target_os = "windows")]
    let acquire = com_excel_acquire_ps(attach_hwnd);
    #[cfg(not(target_os = "windows"))]
    let acquire = String::new();
    let script = format!(
        "{}\n{}\n{}",
        COM_FINALLY_PS,
        acquire,
        r#"
$wb = $null; $alerts0 = $true; $wbSudahTerbuka = $false
try {
  if ($attach -eq 'new') { $excel.Visible = $true }
  $alerts0 = $excel.DisplayAlerts
  $markerHwnd = if ($attach -eq 'new') { [string]$excel.Hwnd } else { $env:LOKANA_XL_HWND }
  try { Set-Content -LiteralPath $env:LOKANA_COM_MARKER -Value ($markerHwnd + '|' + $(if ($alerts0) { '1' } else { '0' })) } catch {}
  $excel.DisplayAlerts = $false
  Set-LokanaComStage 'sebelum-open'
  foreach ($cand in $excel.Workbooks) { try { if ($cand.FullName -ieq $env:LOKANA_XL_PATH) { $wb = $cand; $wbSudahTerbuka = $true; break } } catch {} }
  $action = $env:LOKANA_XL_ACTION
  $isWrite = @('write','format_bold','format_fill','number_format','add_sheet','chart','pivot_refresh','calculate_save') -contains $action
  # Aksi baca membuka ReadOnly eksplisit: tidak mengambil
  # lock, tidak memicu dialog File in Use. Aksi tulis cek
  # $wb.ReadOnly LANGSUNG sesudah Open — DisplayAlerts
  # $false menelan dialog File in Use dan Excel diam-diam
  # membuka read-only; tanpa cek ini Save gagal samar atau
  # edit hilang.
  # Workbook tab yang sudah terbuka dipakai apa adanya
  # (keepWb, nilai live, tidak read-only); Open hanya bila
  # belum ada di instance ini.
  if ($null -eq $wb) {
    Set-LokanaComStage 'workbooks-open'
    if ($isWrite) { $wb = $excel.Workbooks.Open($env:LOKANA_XL_PATH, 0, $false, 5, '', '', $true) }
    else { $wb = $excel.Workbooks.Open($env:LOKANA_XL_PATH, 0, $true, 5, '', '', $true) }
    Set-LokanaComStage 'sesudah-open'
    # Marker |wb|baru HANYA workbook yang baru dibuka skrip
    # ini (lihat edit-cell): timeout boleh targeted
    # close/show window ini saja, existing tidak disentuh.
    $wbWinHwndBaru = try { [int64]$wb.Windows.Item(1).Hwnd } catch { 0 }
    if ($wbWinHwndBaru -ne 0) { try { Set-Content -LiteralPath $env:LOKANA_COM_MARKER -Value ([string]$wbWinHwndBaru + '|' + $(if ($alerts0) { '1' } else { '0' }) + '|wb|baru') } catch {} }
  } else { Set-LokanaComStage 'workbook-sudah-terbuka' }
  if ($isWrite -and $wb.ReadOnly) { throw "File terkunci/read-only (masih dibuka instance Excel lain): $($wb.FullName) attach=$attach wbSudahTerbuka=$wbSudahTerbuka. Tutup instance itu lalu coba lagi; aksi dibatalkan, file tidak diubah." }
  Set-LokanaComStage ('aksi-' + $action)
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
} finally { Close-LokanaExcel $excel $wb $alerts0 $wbSudahTerbuka ($attach -ne 'new') }
"#
    );
    #[cfg(target_os = "windows")]
    let out = {
        let envs = com_attach_envs(attach_hwnd, vec![
            ("LOKANA_COM_OPERATION", format!("aksi-{action}")),
            ("LOKANA_XL_PATH", target.to_string_lossy().to_string()),
            ("LOKANA_XL_SHEET", sheet.clone()),
            ("LOKANA_XL_RANGE", if range.is_empty() { "A1".into() } else { range.clone() }),
            ("LOKANA_XL_ACTION", action.clone()),
            ("LOKANA_XL_VALUE", value.clone()),
        ]);
        excel_com_acquire_run(&script, &envs, attach_hwnd)?
    };
    #[cfg(not(target_os = "windows"))]
    let out = excel_com_powershell(&script, &[
        ("LOKANA_COM_OPERATION", format!("aksi-{action}")),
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


/// ---- Multi-workbook tabs (registry + session) ----
///
/// One tab per workbook file. The ACTIVE tab's SDI window is
/// the one glued into the pane (EmbedState, unchanged glue/
/// monitor/watchdog machinery); inactive tabs keep their own
/// Excel window hidden (owned, same instance, file lock held
/// exactly like a minimized Excel window — no orphan lock,
/// no second instance, no read-only copy). Pending tabs
/// (hwnd == 0) are restored-session or detached tabs that
/// have not been (re)opened yet; missing files stay listed
/// and marked, never silently dropped.
#[derive(Clone)]
struct OpenWorkbook {
    tab: WorkbookTab,
    hwnd: isize,
    orig_style: isize,
    orig_ex_style: isize,
    /// Detached = window dilepas jadi Excel normal TAPI
    /// HWND tetap disimpan (veto PR #27 blocker 2): klik tab
    /// re-glue window yang sama, x menutup workbook lewat
    /// COM window itu. Lama hwnd di-nol-kan, aktivasi jatuh
    /// Fresh read-only dan x cuma menghapus tab sesi.
    detached: bool,
}

fn workbook_registry() -> &'static Mutex<Vec<OpenWorkbook>> {
    static REGISTRY: OnceLock<Mutex<Vec<OpenWorkbook>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Vec::new()))
}

fn active_tab_path() -> &'static Mutex<String> {
    static ACTIVE: OnceLock<Mutex<String>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(String::new()))
}

fn registry_get(path: &str) -> Option<OpenWorkbook> {
    let key = workbook_path_key(path);
    lock_recover(workbook_registry())
        .iter()
        .find(|o| workbook_path_key(&o.tab.path) == key)
        .cloned()
}

fn registry_upsert(tab: WorkbookTab, hwnd: isize, orig_style: isize, orig_ex_style: isize) {
    let key = workbook_path_key(&tab.path);
    let mut guard = lock_recover(workbook_registry());
    if let Some(existing) = guard
        .iter_mut()
        .find(|o| workbook_path_key(&o.tab.path) == key)
    {
        existing.tab = tab;
        if hwnd != 0 {
            existing.hwnd = hwnd;
            existing.orig_style = orig_style;
            existing.orig_ex_style = orig_ex_style;
            // Upsert dari open sukses = window tertempel lagi.
            existing.detached = false;
        }
    } else {
        guard.push(OpenWorkbook {
            tab,
            hwnd,
            orig_style,
            orig_ex_style,
            detached: false,
        });
    }
}

fn registry_remove(path: &str) -> Option<OpenWorkbook> {
    let key = workbook_path_key(path);
    let mut guard = lock_recover(workbook_registry());
    let idx = guard
        .iter()
        .position(|o| workbook_path_key(&o.tab.path) == key)?;
    Some(guard.remove(idx))
}

fn registry_set_hwnd(path: &str, hwnd: isize) {
    let key = workbook_path_key(path);
    let mut guard = lock_recover(workbook_registry());
    if let Some(o) = guard
        .iter_mut()
        .find(|o| workbook_path_key(&o.tab.path) == key)
    {
        o.hwnd = hwnd;
    }
}

#[allow(dead_code)]
fn registry_set_detached(path: &str, detached: bool) {
    let key = workbook_path_key(path);
    let mut guard = lock_recover(workbook_registry());
    if let Some(o) = guard
        .iter_mut()
        .find(|o| workbook_path_key(&o.tab.path) == key)
    {
        o.detached = detached;
    }
}

/// HWND instance existing untuk Fresh/COM (blocker 3):
/// tab hidup mana pun (aktif didahulukan). None hanya bila
/// belum ada tab hidup — barulah New-Object instance pertama.
#[cfg(target_os = "windows")]
fn com_attach_hwnd_any() -> Option<isize> {
    let tabs: Vec<(String, isize, bool)> = lock_recover(workbook_registry())
        .iter()
        .map(|o| {
            (
                o.tab.path.clone(),
                o.hwnd,
                o.hwnd != 0 && embed_win::alive(o.hwnd),
            )
        })
        .collect();
    fresh_attach_target(&tabs, &lock_recover(active_tab_path()).clone())
}

/// HWND tab pemilik file ini bila window-nya hidup
/// (termasuk detached): COM edit/action file tab attach ke
/// instance ini, keepWb hidup, tidak read-only (blocker 3).
#[cfg(target_os = "windows")]
fn com_attach_hwnd_for_path(path: &str) -> Option<isize> {
    registry_get(path)
        .filter(|o| o.hwnd != 0 && embed_win::alive(o.hwnd))
        .map(|o| o.hwnd)
}

fn tabs_session_file(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("excel-workbook-tabs.json"))
}

/// Persist tab list + active tab (not HWNDs) so the session
/// reopens on next start. Same replace-file discipline as
/// workspaces.json (Windows rename-over-existing fails).
fn persist_tabs(app: &AppHandle) {
    let Some(file) = tabs_session_file(app) else { return };
    let saved = WorkbookTabs {
        tabs: lock_recover(workbook_registry())
            .iter()
            .map(|o| o.tab.clone())
            .collect(),
        active_path: lock_recover(active_tab_path()).clone(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&saved) {
        let tmp = file.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = replace_file(&tmp, &file);
        }
    }
}

static TABS_SESSION_LOADED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Load the saved session once per process: tabs become
/// pending (hwnd 0), missing files stay listed/marked, the
/// saved active tab is kept when its file still exists.
fn ensure_tabs_session_loaded(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    if TABS_SESSION_LOADED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(file) = tabs_session_file(app) else { return };
    let saved: WorkbookTabs = std::fs::read_to_string(&file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let restored = WorkbookTabs::restored(saved, |p| Path::new(p).is_file());
    {
        let mut guard = lock_recover(workbook_registry());
        if guard.is_empty() {
            for tab in restored.tabs {
                guard.push(OpenWorkbook {
                    tab,
                    hwnd: 0,
                    orig_style: 0,
                    orig_ex_style: 0,
                    detached: false,
                });
            }
        }
    }
    let mut active = lock_recover(active_tab_path());
    if active.is_empty() {
        *active = restored.active_path;
    }
}

#[derive(Serialize, Clone)]
pub struct WorkbookTabStatus {
    pub ws_id: String,
    pub rel: String,
    pub path: String,
    pub name: String,
    pub active: bool,
    pub exists: bool,
    pub open: bool,
    pub detached: bool,
}

#[derive(Serialize, Clone)]
pub struct WorkbookTabsState {
    pub tabs: Vec<WorkbookTabStatus>,
    pub active_path: String,
    pub needs_confirm: bool,
    pub confirm_path: String,
    pub confirm_name: String,
    pub detail: String,
    pub embedded: bool,
    pub visible: bool,
}

fn tabs_state(detail: &str) -> WorkbookTabsState {
    let active = lock_recover(active_tab_path()).clone();
    let active_key = workbook_path_key(&active);
    let embed = embed_status_of(&lock_recover(embed_state()).clone());
    let tabs = lock_recover(workbook_registry())
        .iter()
        .map(|o| {
            #[cfg(target_os = "windows")]
            let open = o.hwnd != 0 && embed_win::alive(o.hwnd);
            #[cfg(not(target_os = "windows"))]
            let open = false;
            WorkbookTabStatus {
                ws_id: o.tab.ws_id.clone(),
                rel: o.tab.rel.clone(),
                path: o.tab.path.clone(),
                name: o.tab.name.clone(),
                active: workbook_path_key(&o.tab.path) == active_key,
                exists: Path::new(&o.tab.path).is_file(),
                open,
                detached: o.detached,
            }
        })
        .collect();
    WorkbookTabsState {
        tabs,
        active_path: active,
        needs_confirm: false,
        confirm_path: String::new(),
        confirm_name: String::new(),
        detail: detail.to_string(),
        embedded: embed.embedded,
        visible: embed.visible,
    }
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
            // Circuit fight tampil di status (ronde 3
            // blocker 1): bukan "Terbuka" hijau saat Lokana
            // berhenti menyentuh koreksi Excel.
            detail: {
                #[cfg(target_os = "windows")]
                let circuit_ms = if s.excel_hwnd != 0 {
                    embed_win::circuit_remaining_ms(s.excel_hwnd)
                } else {
                    0
                };
                #[cfg(not(target_os = "windows"))]
                let circuit_ms = 0u64;
                if circuit_ms > 0 && s.visible {
                    layperson_detail(
                        "Excel belum mau menempel rapi di Lokana. Lokana berhenti mengoreksinya sebentar lalu mencoba lagi — pindah layanan lalu kembali juga bisa.",
                        &format!(
                            "Excel melawan penempelan: circuit breaker aktif {} detik lagi — Lokana berhenti menyentuh koreksi Excel sementara lalu mencoba lagi (pindah layanan/modal lalu kembali tetap menampilkan Excel).",
                            circuit_ms.div_ceil(1000)
                        ),
                    )
                // v0.3.11 veto: ribbon 0/belum penuh =
                // verdict GAGAL terlihat, bukan hijau.
                } else if s.diag.contains("NOT RESPONDING") {
                layperson_detail(
                    "Excel tidak merespons di dalam Lokana. Lokana menunggu sampai Excel responsif lagi; file Anda tidak ditutup paksa.",
                    "Excel NOT RESPONDING di dalam Lokana. Lokana berhenti menyentuhnya (tanpa glue/COM berulang) sampai Excel responsif lagi.",
                )
            } else if s.com_diag.contains("wbReadOnly=True") {
                layperson_detail(
                    "File ini hanya bisa dibaca karena sedang terbuka di Excel lain. Tutup Excel itu, lalu buka lagi file ini.",
                    "Excel tertempel tapi file READ-ONLY (terkunci instance Excel lain / write-reserved). Detail: wbFullName/ownerFile/zoneId.",
                )
            } else if s.diag.contains("RIBBON: HILANG") {
                layperson_detail(
                    "Excel terbuka, tapi menu atasnya (File, Home, Insert) belum muncul. Lokana mencoba memulihkannya; bila tetap begitu, buka Detail teknis dan kirim screenshot-nya.",
                    "Excel tertempel tapi RIBBON HILANG (tab File/Home/Insert tidak ada). Watchdog mencoba memulihkan.",
                )
            } else if s.diag.contains("RIBBON: BELUM PENUH") {
                layperson_detail(
                    "Excel terbuka, tapi menu atasnya belum tampil penuh. Lokana mencoba memulihkannya; bila tetap begitu, buka Detail teknis.",
                    "Excel tertempel tapi ribbon BELUM PENUH (tabs-only/minimized). Watchdog mencoba memulihkan.",
                )
                } else {
                    "Terbuka di dalam Lokana.".into()
                }
            },
        },
        None => ExcelEmbedStatus { embedded: false, visible: false, path: String::new(),
            detail: layperson_detail(
                "Excel belum tampil di dalam Lokana — coba lagi.",
                "embedded=false; belum ada window Excel tertempel.",
            ) },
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
/// Return dari switch WA/modal (v0.3.17): probe + reassert
/// pertama SEKETIKA dengan aktivasi, meniru jalur open.
/// Lama: LAST=now + cooldown 15dtk + activate=false =
/// ribbon hilang belasan detik sesudah kembali ke Excel.
#[cfg(target_os = "windows")]
static RIBBON_RETURN_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Berhenti spawn: COM sehat tapi child MsoCommandBar tetap
/// 0 (embed_glue::watchdog_should_stop). Reset saat open
/// (Fresh + Reopen) dan transisi hidden->visible — hide
/// ditangani sebelum stopped (watchdog_tick_decision).
#[cfg(target_os = "windows")]
static RIBBON_STOPPED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Eskalasi relayout frame (v0.3.19-4): sesudah watchdog
/// berhenti spawn COM (COM sehat, host h=0), satu relayout
/// frame per transisi visible dicoba sebelum menyerah.
/// Reset di open + transisi hidden->visible.
#[cfg(target_os = "windows")]
static RIBBON_RELAYOUT_DONE: std::sync::atomic::AtomicBool =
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
/// Throttle probe watchdog (veto ronde 3 blocker 4):
/// ribbon_health_of + excel_dialogs maks 1/dtk, termasuk
/// jalur dialog modal yang tidak memperbarui LAST_MS.
#[cfg(target_os = "windows")]
static RIBBON_LAST_PROBE_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
/// Hung-stop TERPISAH dari RIBBON_STOPPED (veto ronde 2
/// blocker 8): hung bukan BERHENTI permanen; sesudah
/// cooldown 30dtk dan Excel responsif, watchdog pulih
/// tanpa reset budget attempts.
#[cfg(target_os = "windows")]
static RIBBON_HUNG_STOPPED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(target_os = "windows")]
static RIBBON_HUNG_RECOVER_AFTER_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
#[cfg(target_os = "windows")]
fn ribbon_last_error() -> &'static Mutex<String> {
    static LAST: OnceLock<Mutex<String>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(String::new()))
}
#[cfg(target_os = "windows")]
fn ribbon_watchdog_diag(excel_hwnd: isize) -> String {
    use std::sync::atomic::Ordering;
    // Cache maks 1/dtk (veto ronde 2 blocker 4): diag ini
    // EnumWindows dialog; panggilan rapat memakai cache.
    static CACHE: OnceLock<Mutex<(u64, isize, String)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new((0, 0, String::new())));
    {
        let guard = lock_recover(cache);
        if guard.1 == excel_hwnd && now_ms().saturating_sub(guard.0) < 1000
            && !guard.2.is_empty()
        {
            return guard.2.clone();
        }
    }
    let text = format!(
        "watchdog: state={} attempts={}/{} inflight={} hungStreak={} hung={} circuitOpen={} lastError=[{}]",
        if RIBBON_STOPPED.load(Ordering::SeqCst) { "BERHENTI" }
        else if RIBBON_HUNG_STOPPED.load(Ordering::SeqCst) { "BERHENTI-hung-cooldown" }
        else if RIBBON_INFLIGHT.load(Ordering::SeqCst) { "COM-berjalan" }
        else { "siaga" },
        RIBBON_ATTEMPTS.load(Ordering::SeqCst),
        crate::embed_glue::RIBBON_REASSERT_MAX,
        RIBBON_INFLIGHT.load(Ordering::SeqCst) as u8,
        RIBBON_HUNG_STREAK.load(Ordering::SeqCst),
        embed_win::is_hung(excel_hwnd) as u8,
        hung_circuit_open(RIBBON_HUNG_STREAK.load(Ordering::SeqCst)) as u8,
        ribbon_last_error().lock().unwrap_or_else(|e| e.into_inner()).clone(),
    ) + &format!(
        " excelPid={} dialogModal={} hungRecoverAfterMs={}",
        embed_win::excel_pid(excel_hwnd),
        {
            let d = embed_win::excel_dialogs(excel_hwnd);
            if d.is_empty() { "tidak-ada".to_string() } else { d.join(";") }
        },
        RIBBON_HUNG_RECOVER_AFTER_MS.load(Ordering::SeqCst),
    );
    *lock_recover(cache) = (now_ms(), excel_hwnd, text.clone());
    text
}

#[cfg(target_os = "windows")]
fn ribbon_watchdog_reset() {
    use std::sync::atomic::Ordering;
    RIBBON_ATTEMPTS.store(0, Ordering::SeqCst);
    RIBBON_LAST_MS.store(now_ms(), Ordering::SeqCst);
    RIBBON_WAS_VISIBLE.store(true, Ordering::SeqCst);
    RIBBON_RETURN_PENDING.store(false, Ordering::SeqCst);
    RIBBON_STOPPED.store(false, Ordering::SeqCst);
    RIBBON_RELAYOUT_DONE.store(false, Ordering::SeqCst);
    RIBBON_HUNG_STOPPED.store(false, Ordering::SeqCst);
    RIBBON_HUNG_RECOVER_AFTER_MS.store(0, Ordering::SeqCst);
    RIBBON_HUNG_STREAK.store(0, Ordering::SeqCst);
    RIBBON_LAST_FULL_MS.store(0, Ordering::SeqCst);
    RIBBON_LAST_PROBE_MS.store(0, Ordering::SeqCst);
    *lock_recover(ribbon_last_error()) = String::new();
}

#[cfg(target_os = "windows")]
fn ribbon_watchdog_tick(excel_hwnd: isize) {
    use std::sync::atomic::Ordering;
    let (visible, opening, open_id, path) = {
        let guard = embed_state().lock().unwrap_or_else(|e| e.into_inner());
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
        WatchdogTick::Hidden => return,
        WatchdogTick::Stopped => {
            // Eskalasi v0.3.19-4: berhenti spawn COM bukan
            // menyerah permanen. Satu relayout frame per
            // transisi visible; sesudahnya budget COM segar
            // satu putaran (attempts=0, backoff dari sekarang)
            // supaya restore COM menilai layout baru.
            // Dialog modal/hung = tunda, relayout tidak
            // terbakar. Relayout sudah dicoba = diam + diag.
            if watchdog_escalation(true, RIBBON_RELAYOUT_DONE.load(Ordering::SeqCst))
                != WatchdogEscalation::RelayoutFrame
                || RIBBON_INFLIGHT.load(Ordering::SeqCst)
                || embed_win::is_hung(excel_hwnd)
                || !embed_win::excel_dialogs(excel_hwnd).is_empty()
            {
                return;
            }
            RIBBON_RELAYOUT_DONE.store(true, Ordering::SeqCst);
            let (health, top) = embed_win::ribbon_relayout(excel_hwnd);
            RIBBON_STOPPED.store(false, Ordering::SeqCst);
            RIBBON_ATTEMPTS.store(0, Ordering::SeqCst);
            RIBBON_LAST_MS.store(now_ms(), Ordering::SeqCst);
            RIBBON_LAST_FULL_MS.store(0, Ordering::SeqCst);
            *lock_recover(ribbon_last_error()) = format!(
                "relayout frame eskalasi watchdog: health={health:?} top={top:?}; budget COM segar satu putaran"
            );
            let watchdog_diag = ribbon_watchdog_diag(excel_hwnd);
            let mut guard = lock_recover(embed_state());
            if let Some(st) = guard.as_mut() {
                if st.excel_hwnd == excel_hwnd && st.open_id == open_id {
                    st.com_diag = format!(
                        "{} | relayoutFrame=1 health={health:?} top={top:?} | {}",
                        st.com_diag, watchdog_diag
                    );
                    st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
                }
            }
            return;
        }
        WatchdogTick::Run { reset: true } => {
            // Service switch back / panel reopen: fresh budget
            // + return-pending. Probe segera; ribbon belum
            // Full = reassert seketika activate=true (jalur
            // open), bukan cooldown 15dtk activate=false lama.
            RIBBON_ATTEMPTS.store(0, Ordering::SeqCst);
            RIBBON_RETURN_PENDING.store(true, Ordering::SeqCst);
            RIBBON_LAST_MS.store(
                now_ms().saturating_sub(crate::embed_glue::RIBBON_REASSERT_COOLDOWN_MS),
                Ordering::SeqCst,
            );
            RIBBON_STOPPED.store(false, Ordering::SeqCst);
            RIBBON_RELAYOUT_DONE.store(false, Ordering::SeqCst);
            RIBBON_HUNG_STREAK.store(0, Ordering::SeqCst);
            RIBBON_LAST_FULL_MS.store(0, Ordering::SeqCst);
            RIBBON_LAST_PROBE_MS.store(0, Ordering::SeqCst);
        }
        WatchdogTick::Run { reset: false } => {}
    }
    if RIBBON_INFLIGHT.load(Ordering::SeqCst) {
        return;
    }
    // Recovery hung (veto ronde 2 blocker 8): sesudah
    // cooldown, Excel responsif = watchdog hidup lagi
    // TANPA reset budget attempts; masih hung = cooldown
    // diperpanjang. Bukan BERHENTI permanen.
    if RIBBON_HUNG_STOPPED.load(Ordering::SeqCst) {
        match hung_recovery_decision(
            true,
            RIBBON_HUNG_RECOVER_AFTER_MS.load(Ordering::SeqCst),
            now_ms(),
            embed_win::is_hung(excel_hwnd),
        ) {
            HungRecovery::WaitCooldown | HungRecovery::NotStopped => return,
            HungRecovery::ExtendCooldown => {
                RIBBON_HUNG_RECOVER_AFTER_MS.store(
                    now_ms() + HUNG_RECOVERY_COOLDOWN_MS, Ordering::SeqCst);
                *lock_recover(ribbon_last_error()) =
                    "Excel masih NOT RESPONDING: cooldown watchdog diperpanjang 30dtk".into();
                return;
            }
            HungRecovery::Recovered => {
                RIBBON_HUNG_STOPPED.store(false, Ordering::SeqCst);
                RIBBON_HUNG_STREAK.store(0, Ordering::SeqCst);
                // Backoff sebelum COM berikut; attempts tetap.
                RIBBON_LAST_MS.store(now_ms(), Ordering::SeqCst);
                *lock_recover(ribbon_last_error()) =
                    "Excel responsif lagi: watchdog pulih sesudah cooldown hung (budget attempts tidak direset)".into();
            }
        }
    }
    // Circuit breaker hung: 2 deteksi beruntun = hung-stop
    // cooldown + diag (diag dihitung di LUAR lock state).
    if embed_win::is_hung(excel_hwnd) {
        let streak = RIBBON_HUNG_STREAK.load(Ordering::SeqCst);
        let streak = if streak < 2 {
            RIBBON_HUNG_STREAK.fetch_add(1, Ordering::SeqCst) + 1
        } else { streak };
        if hung_circuit_open(streak)
            && !RIBBON_HUNG_STOPPED.swap(true, Ordering::SeqCst)
        {
            RIBBON_HUNG_RECOVER_AFTER_MS.store(
                now_ms() + HUNG_RECOVERY_COOLDOWN_MS, Ordering::SeqCst);
            *lock_recover(ribbon_last_error()) =
                "Excel NOT RESPONDING: watchdog berhenti spawn COM, cooldown 30dtk lalu menilai ulang (bukan permanen)".into();
            let watchdog_diag = ribbon_watchdog_diag(excel_hwnd);
            let mut guard = lock_recover(embed_state());
            if let Some(st) = guard.as_mut() {
                if st.excel_hwnd == excel_hwnd && st.open_id == open_id {
                    st.com_diag = format!("{} | {}", st.com_diag, watchdog_diag);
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
    let return_pending = RIBBON_RETURN_PENDING.load(Ordering::SeqCst);
    match ribbon_backoff_ms(attempts) {
        None => return,
        Some(wait)
            if !(return_pending && attempts == 0)
                && now_ms().saturating_sub(RIBBON_LAST_MS.load(Ordering::SeqCst)) < wait =>
        {
            return;
        }
        Some(_) => {}
    }
    // Ribbon Full terakhir <5s lalu: jangan EnumChildWindows
    // tiap tick; collapse terdeteksi maks 5s kemudian.
    if !return_pending
        && now_ms().saturating_sub(RIBBON_LAST_FULL_MS.load(Ordering::SeqCst)) < 5000
        && RIBBON_LAST_FULL_MS.load(Ordering::SeqCst) != 0
    {
        return;
    }
    // Throttle probe maks 1/dtk (blocker 4): tick 120ms
    // tidak lagi EnumChild+EnumWindows 8,3/dtk, terutama
    // jalur dialog modal di bawah yang return tanpa
    // memperbarui LAST_MS/attempts.
    let last_probe = RIBBON_LAST_PROBE_MS.load(Ordering::SeqCst);
    if !watchdog_probe_due(
        if last_probe == 0 { None } else { Some(last_probe) },
        now_ms(),
    ) {
        return;
    }
    RIBBON_LAST_PROBE_MS.store(now_ms(), Ordering::SeqCst);
    let (health, _top) = embed_win::ribbon_health_of(excel_hwnd);
    if health == RibbonHealth::Full {
        RIBBON_RETURN_PENDING.store(false, Ordering::SeqCst);
        RIBBON_LAST_FULL_MS.store(now_ms(), Ordering::SeqCst);
        return;
    }
    if !return_reassert_due(health, return_pending, attempts)
        && !ribbon_reassert_due(
            health,
            attempts,
            RIBBON_LAST_MS.load(Ordering::SeqCst),
            now_ms(),
        )
    {
        return;
    }
    // Dialog modal Excel: COM akan menggantung di belakang
    // dialog; jangan spawn, catat di diag watchdog.
    let dialogs = embed_win::excel_dialogs(excel_hwnd);
    if !dialogs.is_empty() {
        *ribbon_last_error().lock().unwrap_or_else(|e| e.into_inner()) =
            format!("dialog modal Excel {}: watchdog tidak spawn COM", dialogs.join(";"));
        return;
    }
    RIBBON_INFLIGHT.store(true, Ordering::SeqCst);
    RIBBON_ATTEMPTS.store(attempts + 1, Ordering::SeqCst);
    RIBBON_LAST_MS.store(now_ms(), Ordering::SeqCst);
    let activate = RIBBON_RETURN_PENDING.swap(false, Ordering::SeqCst);
    std::thread::spawn(move || {
        // Inflight guard RAII (veto ronde 2 blocker 8):
        // panic pun melepas inflight; catch_unwind mencatat
        // panic ke diag, bukan nyangkut permanen.
        let _inflight = BoolGuard(&RIBBON_INFLIGHT);
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Reassert pertama sesudah return: aktivasi seperti
        // jalur open. Attempt berikut tanpa aktivasi.
        let result = excel_com_ribbon_reassert(excel_hwnd, &path, activate);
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
            let guard = embed_state().lock().unwrap_or_else(|e| e.into_inner());
            matches!(guard.as_ref(), Some(st)
                if st.excel_hwnd == excel_hwnd
                    && st.open_id == open_id
                    && !st.opening)
        };
        // Timeout / RPC rejected / COM sehat child 0 =
        // berhenti spawn (veto ronde 2 blocker 8: RPC
        // rejected lama tidak menghentikan watchdog).
        let timed_out = result.contains("COM Excel timeout");
        if timed_out || com_rpc_rejected(&result) || result.contains("gagal") {
            *lock_recover(ribbon_last_error()) = result.clone();
        }
        // Antrean ComGate penuh (blocker 2): PowerShell
        // tidak di-spawn, attempt refund + retry ~1dtk
        // (bukan backoff 15/30dtk, budget tidak terbakar).
        let result = match watchdog_attempt_refund(
            &result,
            attempts,
            RIBBON_ATTEMPTS.load(Ordering::SeqCst),
            still_current,
        ) {
            Some(refunded)
                if RIBBON_ATTEMPTS.compare_exchange(
                    attempts + 1, refunded,
                    Ordering::SeqCst, Ordering::SeqCst,
                ).is_ok() =>
            {
                let wait = ribbon_backoff_ms(refunded).unwrap_or(15_000);
                RIBBON_LAST_MS.store(
                    now_ms() + 1_000 - wait.min(now_ms() + 1_000),
                    Ordering::SeqCst,
                );
                *lock_recover(ribbon_last_error()) =
                    "antrean COM penuh (COM lain berjalan): attempt watchdog tidak dihitung, coba lagi ~1dtk".into();
                format!(
                    "{result} | antrean penuh: attempt watchdog TIDAK dihitung (refund ke {refunded}), retry ~1dtk"
                )
            }
            _ => result,
        };
        let stop_reason = watchdog_stop_reason(&result, health_after);
        let _ = watchdog_should_stop(&result, health_after);
        let stop = still_current && stop_reason.is_some();
        if stop {
            RIBBON_STOPPED.store(true, Ordering::SeqCst);
        }
        let result = if stop {
            format!(
                "{result} | watchdog BERHENTI spawn: {}; kirim screenshot Detail teknis",
                stop_reason.unwrap_or("berhenti")
            )
        } else {
            result
        };
        // Snapshot di bawah lock, glue di LUAR lock (veto),
        // diag diterapkan hanya bila gen/open masih sama.
        let snapshot = {
            let guard = embed_state().lock().unwrap_or_else(|e| e.into_inner());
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
                    snap.excel_hwnd, snap.owner_hwnd, snap.rect, show, snap.gen, GlueIntent::Monitor,
                ))
            };
            // Diag watchdog (EnumWindows) + hide di LUAR
            // lock state (veto ronde 2 blocker 2).
            let watchdog_diag = ribbon_watchdog_diag(excel_hwnd);
            let mut hide_hwnd = 0;
            {
                let mut guard = lock_recover(embed_state());
                if let Some(st) = guard.as_mut() {
                    if st.excel_hwnd == excel_hwnd
                        && st.open_id == open_id
                        && st.gen == snap.gen
                    {
                        st.com_diag = format!(
                            "{} | watchdog#{} {} | {}",
                            st.com_diag, attempts + 1, result, watchdog_diag
                        );
                        if let Some(diag) = diag {
                            st.diag = diag;
                            st.diag_hidden = !show;
                        }
                        if !st.com_diag.is_empty()
                            && !st.diag.contains(&st.com_diag)
                        {
                            st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
                        }
                    } else if !st.visible {
                        hide_hwnd = st.excel_hwnd;
                    }
                }
            }
            if hide_hwnd != 0 {
                embed_win::show(hide_hwnd, false);
            }
        }
        }));
        if run.is_err() {
            *lock_recover(ribbon_last_error()) =
                "watchdog panic tertangkap: inflight dilepas guard RAII, watchdog tidak nyangkut; kirim screenshot Detail teknis".into();
        }
    });
}

fn embed_monitor(app: AppHandle, excel_hwnd: isize) {
    // Satu monitor per hwnd (veto ronde 2 blocker 4): hwnd
    // dipakai ulang Excel baru dilayani monitor lama yang
    // membaca state terbaru; spawn kedua ditolak registry.
    #[cfg(target_os = "windows")]
    {
        let mut guard = lock_recover(monitor_registry());
        if !monitor_spawn_decision(guard.contains(&excel_hwnd)) {
            return;
        }
        guard.insert(excel_hwnd);
    }
    std::thread::spawn(move || {
        // Registry cleanup saat panic/return (residual
        // ronde 3): guard Drop melepas hwnd dari registry,
        // monitor berikut bisa spawn lagi; lama panic =
        // registry nyangkut, monitor mati permanen.
        #[cfg(target_os = "windows")]
        struct MonitorGuard(isize);
        #[cfg(target_os = "windows")]
        impl Drop for MonitorGuard {
            fn drop(&mut self) {
                monitor_unregister(self.0);
            }
        }
        #[cfg(target_os = "windows")]
        let _monitor_guard = MonitorGuard(excel_hwnd);
        // Monitor adaptif (veto ronde 2 blocker 4): stabil
        // EKSPLISIT (TickReport.stable dari settled/hidden,
        // bukan substring diag) = sleep 1000ms; belum stabil
        // 120ms tapi glue/diag monitor maks 1/dtk; circuit
        // hung 2000ms. Clamp terverifikasi = settled.
        let mut stable = false;
        let mut last_glue_ms: u64 = 0;
        loop {
            let hung_circuit = {
                #[cfg(target_os = "windows")]
                {
                    hung_circuit_open(
                        RIBBON_HUNG_STREAK.load(std::sync::atomic::Ordering::SeqCst),
                    ) || RIBBON_HUNG_STOPPED
                        .load(std::sync::atomic::Ordering::SeqCst)
                }
                #[cfg(not(target_os = "windows"))]
                {
                    false
                }
            };
            std::thread::sleep(std::time::Duration::from_millis(monitor_sleep_ms(
                stable,
                hung_circuit,
            )));
            let allow_glue = now_ms().saturating_sub(last_glue_ms) >= 1000
                || last_glue_ms == 0;
            // Panic tick tidak membunuh monitor (residual
            // ronde 3): tangkap, diam 1dtk, lanjut; registry
            // tetap bersih lewat MonitorGuard bila thread
            // benar-benar berakhir.
            let report = match std::panic::catch_unwind(
                std::panic::AssertUnwindSafe(|| {
                    monitor_tick(embed_state(), excel_hwnd, allow_glue)
                }),
            ) {
                Ok(r) => r,
                Err(_) => {
                    stable = false;
                    std::thread::sleep(
                        std::time::Duration::from_millis(1000));
                    continue;
                }
            };
            if allow_glue {
                last_glue_ms = now_ms();
            }
            match report.outcome {
                TickOutcome::Running => {
                    stable = report.stable;
                    #[cfg(target_os = "windows")]
                    if std::panic::catch_unwind(
                        std::panic::AssertUnwindSafe(|| {
                            ribbon_watchdog_tick(excel_hwnd)
                        }),
                    ).is_err() {
                        stable = false;
                        std::thread::sleep(
                            std::time::Duration::from_millis(1000));
                    }
                }
                TickOutcome::Gone | TickOutcome::Closed(_) => {
                    if let TickOutcome::Closed(path) = report.outcome {
                        // Workbook ditutup dari Excel sendiri:
                        // tab-nya ikut tertutup (bukan pending
                        // restore), aktif pindah ke tetangga
                        // kanan/kiri (blocker 6, bukan tab
                        // pertama), sesi diperbarui, UI
                        // mengaktifkan tab aktif baru itu.
                        let neighbour = {
                            let pure = WorkbookTabs {
                                tabs: lock_recover(workbook_registry())
                                    .iter()
                                    .map(|o| o.tab.clone())
                                    .collect(),
                                active_path: lock_recover(active_tab_path())
                                    .clone(),
                            };
                            pure.neighbour_candidates(&path, |p| {
                                Path::new(p).is_file()
                            })
                            .into_iter()
                            .next()
                        };
                        registry_remove(&path);
                        {
                            let mut active = lock_recover(active_tab_path());
                            if workbook_path_key(&active) == workbook_path_key(&path) {
                                *active = neighbour
                                    .as_ref()
                                    .map(|t| t.path.clone())
                                    .unwrap_or_default();
                            }
                        }
                        persist_tabs(&app);
                        use tauri::Emitter;
                        let _ = app.emit("xl-excel-embed-closed", path);
                    }
                    return;
                }
            }
        }
    });
}

#[cfg(target_os = "windows")]
fn monitor_registry() -> &'static Mutex<std::collections::HashSet<isize>> {
    static MONITORS: OnceLock<Mutex<std::collections::HashSet<isize>>> =
        OnceLock::new();
    MONITORS.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}
#[cfg(target_os = "windows")]
fn monitor_unregister(excel_hwnd: isize) {
    lock_recover(monitor_registry()).remove(&excel_hwnd);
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
function Restore-LokanaRibbon($excel, $childH, $childVis) {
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
  if ($hide0 -eq $true -and ($childH -eq 0 -or $childVis -eq 0)) { try { $excel.CommandBars.ExecuteMso('HideRibbon') } catch { $errs += "hideRibbonToggle:$($_.Exception.Message)" } }
  if ($m0 -eq $true) { try { $excel.CommandBars.ExecuteMso('MinimizeRibbon') } catch { $errs += "unminimize:$($_.Exception.Message)" } }
  # Tanpa sleep settle (veto): re-probe langsung.
  $h1 = try { [int]$excel.CommandBars.Item('Ribbon').Height } catch { $errs += "height1:$($_.Exception.Message)"; '?' }
  $v1 = try { [bool]$excel.CommandBars.Item('Ribbon').Visible } catch { $errs += "visible1:$($_.Exception.Message)"; '?' }
  $m1 = try { [bool]$excel.CommandBars.GetPressedMso('MinimizeRibbon') } catch { $errs += "min1:$($_.Exception.Message)"; '?' }
  $hide1 = try { [bool]$excel.CommandBars.GetPressedMso('HideRibbon') } catch { $errs += "hideRibbon1:$($_.Exception.Message)"; '?' }
  $f1 = try { [bool]$excel.DisplayFullScreen } catch { $errs += "fs1:$($_.Exception.Message)"; '?' }
  $errText = (($errs -join '; ') -replace '[|\r\n]', ' ')
  return ("ribbonHeight={0}->{1} ribbonVisible={2}->{3} ribbonMinimized={4}->{5} hideRibbon={6}->{7} hideRibbonGateChildH={8} hideRibbonGateChildVis={13} fullscreen={9}->{10} showToolbarRet={11} settleMs=0 ribbonErr=[{12}]" -f $h0, $h1, $v0, $v1, $m0, $m1, $hide0, $hide1, $childH, $f0, $f1, $showRet, $errText, $childVis)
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

/// COM open workbook tab baru di instance SDI EXISTING
/// (veto PR #27 blocker 3): attach instance pemilik tab
/// hidup (nativeOM) dan Workbooks.Open di instance itu —
/// satu instance nyata, window+ribbon sendiri per workbook.
/// New-Object HANYA instance pertama (belum ada tab hidup).
/// Workbook yang sudah terbuka di instance itu dipakai apa
/// adanya (wbSudahTerbuka, keepWb hidup); copy read-only
/// yang baru dibuka karena lock instance lain ditutup lagi
/// dan open gagal jujur (rollback tab lama di pemanggil),
/// tidak pernah ditempel sebagai tab read-only.
/// Reopen file yang sama tidak lewat sini: switch tab
/// memakai window persis + reassert.
#[cfg(target_os = "windows")]
fn excel_com_open(
    target: &Path,
    attach_hwnd: Option<isize>,
) -> Result<(isize, String), String> {
    let script = format!(
        "{}\n{}\n{}",
        RIBBON_PS,
        com_excel_acquire_ps(attach_hwnd),
        r#"
# v0.2.1 root cause: without UserControl, Excel created by automation
# QUITS when the PowerShell COM client exits and releases its reference,
# so the glued window vanished and Lokana silently fell back to the grid.
$excel.UserControl = $true
# Visible SEBELUM Workbooks.Open hanya untuk instance baru:
# ribbon host MsoCommandBar dibangun saat jendela Excel
# pertama tampil. Instance existing sudah tampil (tab lain
# hidden satu-satu, bukan Application invisible) — Visible
# paksa di sana bisa memunculkan tab hidden.
if ($attach -eq 'new') { $excel.Visible = $true }
try { $excel.Interactive = $true } catch {}
$alerts0 = $excel.DisplayAlerts
$markerHwnd = if ($attach -eq 'new') { [string]$excel.Hwnd } else { $env:LOKANA_XL_HWND }
try { Set-Content -LiteralPath $env:LOKANA_COM_MARKER -Value ($markerHwnd + '|' + $(if ($alerts0) { '1' } else { '0' })) } catch {}
$excel.DisplayAlerts = $false
$wb = $null; $wbSudahTerbuka = $false
try {
  Set-LokanaComStage 'sebelum-open'
  foreach ($cand in $excel.Workbooks) { try { if ($cand.FullName -ieq $env:LOKANA_XL_PATH) { $wb = $cand; $wbSudahTerbuka = $true; break } } catch {} }
  if ($null -eq $wb) {
    Set-LokanaComStage 'workbooks-open'
    $wb = $excel.Workbooks.Open($env:LOKANA_XL_PATH, 0, $false, 5, '', '', $true)
    Set-LokanaComStage 'sesudah-open'
  } else { Set-LokanaComStage 'workbook-sudah-terbuka' }
  Set-LokanaComStage 'cek-readonly'
  if ($wb.ReadOnly) {
    $roName = $wb.FullName
    if (-not $wbSudahTerbuka) {
      # Copy read-only baru: tutup lagi, jangan jadi tab
      # hidden yatim pemegang lock baca. Instance baru yang
      # kosong di-Quit; instance existing tidak disentuh.
      try { $wb.Close($false) } catch {}
      if ($attach -eq 'new') {
        $sisa = try { [int]$excel.Workbooks.Count } catch { 0 }
        if ($sisa -eq 0) { try { $excel.Quit() } catch {} }
      }
    }
    throw "File terkunci/read-only (masih dibuka instance Excel lain): $roName attach=$attach wbSudahTerbuka=$wbSudahTerbuka. Tutup instance itu lalu coba lagi."
  }
} finally {
  # DisplayAlerts dipulihkan: $false permanen menelan dialog
  # File in Use berikutnya dan menyembunyikan read-only.
  try { $excel.DisplayAlerts = $alerts0 } catch {}
}
# Marker HWND workbook SEGERA sesudah Workbooks.Open lolos
# cek read-only (veto2 V1), sebelum Activate/WindowState/
# ribbon/diag yang bisa timeout/error: window hidup ini
# dipropagasikan lewat error dan terdaftar tab sebelum
# rollback, bukan orphan pemegang lock tanpa tab.
$wbWinHwndEarly = try { [int64]$wb.Windows.Item(1).Hwnd } catch { 0 }
if ($wbWinHwndEarly -ne 0) {
  try { Set-Content -LiteralPath $env:LOKANA_COM_MARKER -Value ([string]$wbWinHwndEarly + '|' + $(if ($alerts0) { '1' } else { '0' }) + '|wb') } catch {}
}
# Aktivasi window workbook target dulu: WindowState +
# CommandBars ribbon SDI mengikuti window aktif, restore
# sesudah ini mengenai ribbon workbook tab ini.
Set-LokanaComStage 'aktivasi-workbook'
try { $wb.Windows.Item(1).Activate() } catch {}
try { $wb.Activate() } catch {}
# Free-native WindowState MINIMAL saat open saja, dicatat:
# hanya pulihkan minimized (xlMinimized -4140) ke xlNormal
# supaya window bisa tampil; maximized/normal dibiarkan
# apa adanya (position-sync glue yang mengatur rect,
# maximize user = detached). TIDAK paksa xlMaximized
# workbook / xlNormal app berulang.
$appState0 = try { [int]$excel.WindowState } catch { '?' }
$wbState0 = try { [int]$wb.Windows.Item(1).WindowState } catch { '?' }
$windowStateDipaksa = 'tidak'
try { if ($appState0 -eq -4140) { $excel.WindowState = -4143; $windowStateDipaksa = 'appMinimized->xlNormal' } } catch {}
try { if ($wbState0 -eq -4140) { $wb.Windows.Item(1).WindowState = -4143; $windowStateDipaksa = "$windowStateDipaksa wbMinimized->xlNormal" } } catch {}
# Ribbon restore UNGATED (veto v0.3.11), childH=-1 belum
# terukur sebelum glue: HideRibbon tidak di-toggle di sini,
# reassert pasca-glue yang mengukur child h=0 yang boleh.
Set-LokanaComStage 'ribbon-restore'
$ribbonDiag = Restore-LokanaRibbon $excel -1 -1
Set-LokanaComStage 'diag-workbook'
$wbDiag = Get-LokanaWorkbookDiag $excel $wb
$regDiag = Get-LokanaRibbonRegistry $excel
$appState = try { $excel.WindowState } catch { '?' }
$wbState = try { $wb.Windows.Item(1).WindowState } catch { '?' }
# SDI (Excel >= 2013): tiap workbook punya top-level window
# sendiri. Yang ditempel = HWND window workbook INI
# ($wb.Windows.Item(1).Hwnd), bukan Application.Hwnd yang
# menunjuk window aktif instance (bisa workbook tab lain).
$wbWinHwnd = try { [int64]$wb.Windows.Item(1).Hwnd } catch { 0 }
if ($wbWinHwnd -eq 0) { $wbWinHwnd = [int64]$excel.Hwnd }
try { Set-Content -LiteralPath $env:LOKANA_COM_MARKER -Value ([string]$wbWinHwnd + '|' + $(if ($alerts0) { '1' } else { '0' }) + '|wb') } catch {}
Set-LokanaComStage 'selesai'
Write-Output ("{0}|{1}|appHwnd={2} wbWindowHwnd={0} attach={8} wbSudahTerbuka={9} appWindowState={3} wbWindowState={4} visibleSebelumOpen=$visSebelumOpen appWindowStateSebelum=$appState0 wbWindowStateSebelum=$wbState0 windowStateDipaksa=[$windowStateDipaksa] {5} {6} {7}" -f $wbWinHwnd, $excel.Version, $excel.Hwnd, $appState, $wbState, $ribbonDiag, $wbDiag, $regDiag, $attach, $wbSudahTerbuka)
"#
    );
    let envs = com_attach_envs(attach_hwnd, vec![
        ("LOKANA_COM_OPERATION", "buka-workbook".to_string()),
        (
            "LOKANA_XL_PATH",
            target.to_string_lossy().to_string(),
        ),
    ]);
    let out = excel_com_acquire_run(&script, &envs, attach_hwnd)
        .map_err(|e| format!("{e} lokanaFreshOpenError=1"))?;
    let hwnd_raw: isize = out.split('|').next().and_then(|v| v.trim().parse().ok())
        .filter(|v| *v != 0)
        .ok_or("Excel asli tidak memberi handle jendela. lokanaFreshOpenError=1")?;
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
/// Sumber C# Oleacc; nama DLL cache membawa SHA-256 konten
/// ini (veto ronde 2 blocker 6), bukan nama prediktabel
/// nama prediktabel lama yang bisa parsial/stale/pre-plant.
#[cfg(target_os = "windows")]
const OLEACC_SRC: &str = "using System;\nusing System.Runtime.InteropServices;\npublic static class LokanaOleacc {\n  [DllImport(\"oleacc.dll\")]\n  public static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint dwObjectID, ref Guid riid, [MarshalAs(UnmanagedType.IDispatch)] out object ppvObject);\n}\n";
#[cfg(target_os = "windows")]
fn oleacc_dll_file_name() -> String {
    use sha2::Digest;
    let mut hasher = sha2::Sha256::new();
    hasher.update(OLEACC_SRC.as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    oleacc_dll_name(&hex)
}
/// Muat tipe Oleacc (DLL cache hash konten, veto ronde 2
/// blocker 6): nama dari Rust (SHA-256 sumber), compile ke
/// temp UNIK lalu rename ke nama final (tidak ada DLL
/// parsial di nama final), load gagal = hapus + compile
/// ulang SEKALI. Dipakai attach, probe yatim, dan cleanup
/// DisplayAlerts — satu jalur, bukan salinan per skrip.
#[cfg(target_os = "windows")]
const OLEACC_LOAD_PS: &str = r#"
function Ensure-LokanaOleacc {
  if (Get-Command Set-LokanaComStage -ErrorAction SilentlyContinue) { Set-LokanaComStage 'muat-oleacc' }
  if ('LokanaOleacc' -as [type]) { return }
  $oleDll = Join-Path $env:TEMP $env:LOKANA_OLEACC_DLL
  $oleSrc = $env:LOKANA_OLEACC_SRC
  function Build-LokanaOleacc {
    $tmpDll = $oleDll + '.' + $PID + '.' + [Guid]::NewGuid().ToString('N') + '.tmp.dll'
    try {
      Add-Type -OutputAssembly $tmpDll -TypeDefinition $oleSrc
      try { Move-Item -LiteralPath $tmpDll -Destination $oleDll -Force -ErrorAction Stop }
      catch {
        Remove-Item -LiteralPath $tmpDll -Force -ErrorAction SilentlyContinue
        if (-not (Test-Path -LiteralPath $oleDll)) { throw }
      }
    } catch {
      Remove-Item -LiteralPath $tmpDll -Force -ErrorAction SilentlyContinue
      throw
    }
  }
  if (Test-Path -LiteralPath $oleDll) {
    try { Add-Type -Path $oleDll -ErrorAction Stop }
    catch {
      $script:attachErr = "dllCache=load-gagal-hapus-compile-ulang:$($_.Exception.Message)"
      Remove-Item -LiteralPath $oleDll -Force -ErrorAction SilentlyContinue
      Build-LokanaOleacc
      Add-Type -Path $oleDll -ErrorAction Stop
      $script:attachErr = "$script:attachErr dllCache=compile-ulang-ok"
    }
  } else {
    Build-LokanaOleacc
    try { Add-Type -Path $oleDll -ErrorAction Stop }
    catch {
      $script:attachErr = "dllCache=load-baru-gagal-hapus-compile-ulang:$($_.Exception.Message)"
      Remove-Item -LiteralPath $oleDll -Force -ErrorAction SilentlyContinue
      Build-LokanaOleacc
      Add-Type -Path $oleDll -ErrorAction Stop
    }
  }
}
"#;
/// nativeOM: AccessibleObjectFromWindow OBJID_NATIVEOM pada
/// child EXCEL7 memberi Window object instance PERSIS
/// pemilik window itu (bukan ROT instance tertua).
#[cfg(target_os = "windows")]
const NATIVEOM_FN_PS: &str = r#"
function Get-LokanaWindowFromExcel7($excel7) {
  if ($excel7 -eq [IntPtr]::Zero) { return $null }
  Ensure-LokanaOleacc
  $iid = [Guid]'{00020400-0000-0000-C000-000000000046}'
  $obj = $null
  $hr = [LokanaOleacc]::AccessibleObjectFromWindow($excel7, [uint32]4294967280, [ref]$iid, [ref]$obj)
  if ($hr -eq 0 -and $null -ne $obj) { return $obj }
  $script:attachErr = "nativeOM hr=$hr objNull=$($null -eq $obj)"
  return $null
}
function Get-LokanaExcelFromExcel7($excel7) {
  $win = Get-LokanaWindowFromExcel7 $excel7
  if ($null -eq $win) { return $null }
  return $win.Application
}
"#;
/// Attach COM ke instance Excel PERSIS pemilik window
/// tertempel (nativeOM EXCEL7, fallback ROT + verifikasi
/// window ada di instance itu). Dipakai reassert ribbon,
/// tutup workbook tab, dan acquire attach-or-new: instance
/// lain tidak pernah disentuh. LOKANA_XL_ATTACH_REQUIRED=1
/// (open/edit/action/close): gagal attach = throw, bukan
/// exit 0 diag — pemanggil tidak boleh mengira sukses.
#[cfg(target_os = "windows")]
const ATTACH_BODY_PS: &str = r#"
$ErrorActionPreference = 'Stop'
Set-LokanaComStage 'attach-instance'
$attach = 'gagal'; $excel = $null; $win = $null; $attachErr = ''
$winHwndNativeOM = 0
$excel7 = [IntPtr][int64]$env:LOKANA_XL_EXCEL7
if ($excel7 -ne [IntPtr]::Zero) {
  try {
    $win = Get-LokanaWindowFromExcel7 $excel7
    if ($null -ne $win) {
      $excel = $win.Application; $attach = 'nativeOM'
      $winHwndNativeOM = try { [int64]$win.Hwnd } catch { 0 }
    }
  } catch { $attachErr = "nativeOM:$($_.Exception.Message)" }
} else { $attachErr = 'nativeOM:EXCEL7 child tidak ditemukan' }
if ($null -eq $excel) {
  try { $excel = [Runtime.InteropServices.Marshal]::GetActiveObject('Excel.Application'); $attach = 'rot' }
  catch { $attachErr = "$attachErr rot:$($_.Exception.Message)" }
}
$attachErr = ($attachErr -replace '[|\r\n]', ' ')
function Get-LokanaWindowSet($app) {
  # v0.3.18: indeks Item(1..Count), bukan foreach COM yang
  # bisa kosong; window workbook tersembunyi/child-embed
  # tidak ada di Application.Windows, jadi set kedua dibaca
  # lewat Workbooks[].Windows.Item(1).Hwnd.
  $wins = @(); $wbWins = @()
  try {
    $n = [int]$app.Windows.Count
    for ($i = 1; $i -le $n; $i++) { try { $wins += [int64]$app.Windows.Item($i).Hwnd } catch {} }
  } catch {}
  try {
    $m = [int]$app.Workbooks.Count
    for ($i = 1; $i -le $m; $i++) { try { $wbWins += [int64]$app.Workbooks.Item($i).Windows.Item(1).Hwnd } catch {} }
  } catch {}
  # PSCustomObject: return array bersarang ter-flatten PS.
  return [pscustomobject]@{ Wins = $wins; WbWins = $wbWins }
}
if ($null -eq $excel) {
  if ($env:LOKANA_XL_ATTACH_REQUIRED -eq '1') {
    throw "Attach instance Excel pemilik tab gagal attach=$attach hwndTertempel=$env:LOKANA_XL_HWND excel7=$env:LOKANA_XL_EXCEL7 windowsInstance=[] workbookWindowsInstance=[] winHwndNativeOM=$winHwndNativeOM attachErr=[$attachErr]; tidak membuka instance/copy kedua."
  }
  Write-Output ("attach=gagal hwndTertempel={0} excel7={1} restore TIDAK diterapkan attachErr=[{2}]" -f $env:LOKANA_XL_HWND, $env:LOKANA_XL_EXCEL7, $attachErr)
  exit 0
}
Set-LokanaComStage 'verifikasi-instance'
$hwndCOM = try { [int64]$excel.Hwnd } catch { 0 }
$set = Get-LokanaWindowSet $excel
$winHwnds = @($set.Wins); $wbWinHwnds = @($set.WbWins)
# v0.3.18 akar false-reject v0.3.17: nativeOM dari EXCEL7
# descendant hwndTertempel = instance pemilik window itu
# menurut konstruksi. Application.Hwnd SDI = window workbook
# AKTIF (boleh tab lain) dan Application.Windows bisa []
# untuk window tersembunyi/child-embed; keduanya bukan bukti
# instance beda dan tidak boleh menolak nativeOM.
$instanceBenar = (($attach -eq 'nativeOM') -and (($winHwndNativeOM -eq [int64]$env:LOKANA_XL_HWND) -or ($winHwnds -contains [int64]$env:LOKANA_XL_HWND) -or ($wbWinHwnds -contains [int64]$env:LOKANA_XL_HWND))) -or ($hwndCOM -eq [int64]$env:LOKANA_XL_HWND) -or ($winHwnds -contains [int64]$env:LOKANA_XL_HWND) -or ($wbWinHwnds -contains [int64]$env:LOKANA_XL_HWND)
if (-not $instanceBenar -and $env:LOKANA_XL_CANDIDATES) {
  # Pulih, bukan throw: ROT memberi instance lain; adopsi
  # kandidat XLMAIN yang window/PID-nya cocok window
  # tertempel (PID dari Rust GetWindowThreadProcessId).
  foreach ($cand in ($env:LOKANA_XL_CANDIDATES -split ';')) {
    if (-not $cand) { continue }
    $parts = $cand -split ':'
    if ($parts.Count -lt 2) { continue }
    $candExcel7Raw = try { [int64]$parts[1] } catch { 0 }
    $candExcel7 = [IntPtr]$candExcel7Raw
    $candPid = if ($parts.Count -ge 3) { $parts[2] } else { '' }
    if ($candExcel7 -eq [IntPtr]::Zero) { continue }
    try {
      $candWin = Get-LokanaWindowFromExcel7 $candExcel7
      if ($null -eq $candWin) { continue }
      $candApp = $candWin.Application
      $candWinHwnd = try { [int64]$candWin.Hwnd } catch { 0 }
      $candSet = Get-LokanaWindowSet $candApp
      $candWbWins = @($candSet.WbWins)
      $pidCocok = ($env:LOKANA_XL_PID -and $env:LOKANA_XL_PID -ne '0' -and $candPid -and $candPid -ne '0' -and $candPid -eq $env:LOKANA_XL_PID)
      if ($pidCocok -and (($candWinHwnd -eq [int64]$env:LOKANA_XL_HWND) -or ($candWbWins -contains [int64]$env:LOKANA_XL_HWND))) {
        $excel = $candApp; $win = $candWin; $attach = 'nativeOM-adopsi'
        $winHwndNativeOM = $candWinHwnd
        $hwndCOM = try { [int64]$excel.Hwnd } catch { 0 }
        $winHwnds = @($candSet.Wins); $wbWinHwnds = $candWbWins
        $instanceBenar = $true
        break
      }
    } catch { $attachErr = "$attachErr adopsi:$($_.Exception.Message)" }
  }
  $attachErr = ($attachErr -replace '[|\r\n]', ' ')
}
if (-not $instanceBenar) {
  if ($env:LOKANA_XL_ATTACH_REQUIRED -eq '1') {
    throw "Attach instance Excel beda attach=$attach hwndCOM=$hwndCOM hwndTertempel=$env:LOKANA_XL_HWND windowsInstance=[$($winHwnds -join ',')] workbookWindowsInstance=[$($wbWinHwnds -join ',')] winHwndNativeOM=$winHwndNativeOM attachErr=[$attachErr]; tidak membuka instance/copy kedua."
  }
  Write-Output ("attach={0}-beda hwndCOM={1} hwndTertempel={2} windowsInstance=[{3}] workbookWindowsInstance=[{4}] winHwndNativeOM={5} restore TIDAK diterapkan (instance lain, bukan sukses) attachErr=[{6}]" -f $attach, $hwndCOM, $env:LOKANA_XL_HWND, ($winHwnds -join ','), ($wbWinHwnds -join ','), $winHwndNativeOM, $attachErr)
  exit 0
}
Set-LokanaComStage 'attach-selesai'
"#;
#[cfg(target_os = "windows")]
fn attach_ps() -> String {
    format!("{}\n{}\n{}", OLEACC_LOAD_PS, NATIVEOM_FN_PS, ATTACH_BODY_PS)
}
/// Acquire $excel untuk open/edit/action/status (blocker 3):
/// attach instance existing pemilik tab bila ada; New-Object
/// HANYA bila belum ada instance tab hidup (instance
/// pertama). $attach='new' menandai instance buatan skrip
/// ini (boleh Visible/Quit/orphan-cleanup); attach existing
/// tidak pernah di-Visible-kan paksa, di-Quit, atau
/// di-WM_CLOSE sesudah timeout.
#[cfg(target_os = "windows")]
fn com_excel_acquire_ps(attach_hwnd: Option<isize>) -> String {
    match attach_hwnd {
        Some(_) => attach_ps(),
        None => "$ErrorActionPreference = 'Stop'\nSet-LokanaComStage 'instance-baru'\n$attach = 'new'; $win = $null; $attachErr = ''\n$excel = New-Object -ComObject Excel.Application\nSet-LokanaComStage 'instance-baru-selesai'\n"
            .to_string(),
    }
}
#[cfg(target_os = "windows")]
/// Kandidat adopsi v0.3.18: semua XLMAIN hidup sebagai
/// `hwnd:excel7:pid` + PID window tertempel, supaya attach
/// ROT-beda bisa pulih ke instance pemilik window tertempel
/// (verifikasi PID + window set), bukan throw / instance kedua.
#[cfg(target_os = "windows")]
fn attach_candidate_envs(hwnd: isize) -> Vec<(&'static str, String)> {
    let candidates = embed_win::excel_main_windows()
        .into_iter()
        .map(|(h, excel7, _visible)| {
            format!("{h}:{excel7}:{}", embed_win::excel_pid(h))
        })
        .collect::<Vec<_>>()
        .join(";");
    vec![
        ("LOKANA_XL_CANDIDATES", candidates),
        ("LOKANA_XL_PID", embed_win::excel_pid(hwnd).to_string()),
    ]
}
#[cfg(target_os = "windows")]
fn com_attach_envs(
    attach_hwnd: Option<isize>,
    mut envs: Vec<(&'static str, String)>,
) -> Vec<(&'static str, String)> {
    if let Some(hwnd) = attach_hwnd {
        envs.push(("LOKANA_XL_HWND", hwnd.to_string()));
        envs.push((
            "LOKANA_XL_EXCEL7",
            embed_win::excel7_child(hwnd).to_string(),
        ));
        envs.push(("LOKANA_XL_ATTACH_REQUIRED", "1".to_string()));
        envs.extend(attach_candidate_envs(hwnd));
        envs.push(("LOKANA_OLEACC_DLL", oleacc_dll_file_name()));
        envs.push(("LOKANA_OLEACC_SRC", OLEACC_SRC.to_string()));
    }
    envs
}
/// Jalankan skrip COM acquire: varian cleanup mengikuti
/// asal instance — new = orphan cleanup boleh (visible
/// saja, blocker 4), attach existing = tanpa orphan
/// cleanup, DisplayAlerts dipulihkan ke window tab persis.
#[cfg(target_os = "windows")]
fn excel_com_acquire_run(
    script: &str,
    envs: &[(&str, String)],
    attach_hwnd: Option<isize>,
) -> Result<String, String> {
    match attach_hwnd {
        Some(hwnd) => {
            excel_com_powershell_attached(script, envs, COM_TIMEOUT_MS, hwnd)
        }
        None => excel_com_powershell(script, envs),
    }
}
/// Probe workbook yatim sebelum glue/open/close (blocker 7):
/// enumerasi semua window XLMAIN, attach nativeOM tiap
/// instance, cari workbook FullName == path. Ketemu =
/// adopsi window itu (tab hidden milik Lokana yang crash,
/// detached yang belum terdaftar, atau Excel user sendiri)
/// — bukan buka copy kedua read-only. Probe read-only:
/// tidak mengubah Visible/DisplayAlerts/workbook apa pun,
/// timeout tanpa orphan cleanup.
#[cfg(target_os = "windows")]
fn excel_com_probe_workbook(
    target_path: &str,
) -> Result<Option<(isize, bool, bool)>, String> {
    let candidates = embed_win::excel_main_windows();
    if candidates.is_empty() {
        return Ok(None);
    }
    let cand_env = candidates
        .iter()
        .map(|(hwnd, excel7, _)| format!("{hwnd}:{excel7}"))
        .collect::<Vec<_>>()
        .join(";");
    let body = r#"
$ErrorActionPreference = 'Stop'
Set-LokanaComStage 'probe-workbook'
$attachErr = ''
$found = $null; $foundRo = $false; $foundVis = $false; $checked = 0
foreach ($cand in ($env:LOKANA_XL_CANDIDATES -split ';')) {
  if (-not $cand) { continue }
  $parts = $cand -split ':'
  $excel7 = [IntPtr][int64]$parts[1]
  if ($excel7 -eq [IntPtr]::Zero) { continue }
  try {
    $excel = Get-LokanaExcelFromExcel7 $excel7
    if ($null -eq $excel) { continue }
    $checked++
    foreach ($wb in $excel.Workbooks) {
      try {
        if ($wb.FullName -ieq $env:LOKANA_XL_PATH) {
          $found = $wb
          $foundRo = try { [bool]$wb.ReadOnly } catch { $false }
          $foundVis = try { [bool]$wb.Windows.Item(1).Visible } catch { $false }
          break
        }
      } catch {}
    }
  } catch { $attachErr = "$attachErr probe:$($_.Exception.Message)" }
  if ($null -ne $found) { break }
}
$attachErr = ($attachErr -replace '[|\r\n]', ' ')
if ($null -ne $found) {
  $wbWinHwnd = try { [int64]$found.Windows.Item(1).Hwnd } catch { 0 }
  Write-Output ("probeFound=1 wbWindowHwnd={0} readOnly={1} visible={2} candidates={3} checked={4} attach=nativeOM probeErr=[{5}]" -f $wbWinHwnd, $foundRo, $foundVis, @($env:LOKANA_XL_CANDIDATES -split ';').Count, $checked, $attachErr)
} else {
  Write-Output ("probeFound=0 candidates={0} checked={1} probeErr=[{2}]" -f @($env:LOKANA_XL_CANDIDATES -split ';').Count, $checked, $attachErr)
}
"#;
    let script = format!("{}\n{}\n{}", OLEACC_LOAD_PS, NATIVEOM_FN_PS, body);
    let out = excel_com_powershell_attached(
        &script,
        &[
            ("LOKANA_COM_OPERATION", "probe-workbook".to_string()),
            ("LOKANA_XL_PATH", target_path.to_string()),
            ("LOKANA_XL_CANDIDATES", cand_env),
            ("LOKANA_OLEACC_DLL", oleacc_dll_file_name()),
            ("LOKANA_OLEACC_SRC", OLEACC_SRC.to_string()),
        ],
        COM_WATCHDOG_TIMEOUT_MS,
        0,
    )?;
    Ok(parse_probe_output(&out))
}
#[cfg(target_os = "windows")]
fn excel_com_ribbon_reassert(expect_hwnd: isize, target_path: &str, activate: bool) -> String {
    let excel7 = embed_win::excel7_child(expect_hwnd);
    // Korektor iterasi 2: child absent (None) = -1 belum
    // terukur, BUKAN 0. unwrap_or(0) lama mengubah absent
    // jadi "terukur h=0" dan membuka gate toggle
    // HideRibbon — bertentangan desain childH=-1.
    let (health, top) = embed_win::ribbon_health_of(expect_hwnd);
    let (child_h, child_vis) = hide_ribbon_gate(top, health);
    let body = r#"
Set-LokanaComStage 'cari-workbook'
$wb = $null
foreach ($cand in $excel.Workbooks) {
  try { if ($cand.FullName -ieq $env:LOKANA_XL_PATH) { $wb = $cand; break } } catch {}
}
$actErr = ''
if ($env:LOKANA_XL_ACTIVATE -eq '1') {
  Set-LokanaComStage 'aktivasi-workbook'
  # Aktivasi window workbook TARGET dulu: di SDI,
  # Application.WindowState + CommandBars ribbon mengikuti
  # window aktif, jadi restore sesudah ini mengenai ribbon
  # workbook tab ini, bukan tab lain.
  try { if ($null -ne $wb) { $wb.Windows.Item(1).Activate() } elseif ($null -ne $win) { $win.Activate() } } catch { $actErr = "windowActivate:$($_.Exception.Message)" }
  try { if ($null -ne $wb) { $wb.Activate() } } catch { $actErr = "$actErr wbActivate:$($_.Exception.Message)" }
}
# Free-native: WindowState TIDAK dipaksa di reassert/
# watchdog (dulu xlNormal+xlMaximized tiap reassert =
# deviasi layout berulang). Hanya dibaca untuk diag;
# pemaksaan minimal hanya saat open (minimized saja).
$stateErrs = @()
$appState0 = try { [int]$excel.WindowState } catch { $stateErrs += "appState0:$($_.Exception.Message)"; '?' }
$wbState0 = if ($null -ne $wb) { try { [int]$wb.Windows.Item(1).WindowState } catch { $stateErrs += "wbState0:$($_.Exception.Message)"; '?' } } else { 'target-tidak-ditemukan' }
$appState1 = $appState0
$wbState1 = $wbState0
$stateErrText = (($stateErrs -join '; ') -replace '[|\r\n]', ' ')
$actErr = ($actErr -replace '[|\r\n]', ' ')
Set-LokanaComStage 'ribbon-restore'
$ribbonDiag = Restore-LokanaRibbon $excel ([int]$env:LOKANA_XL_CHILD_H) ([int]$env:LOKANA_XL_CHILD_VIS)
Set-LokanaComStage 'diag-workbook'
$wbDiag = Get-LokanaWorkbookDiag $excel $wb
$wbWinHwnd = if ($null -ne $wb) { try { [int64]$wb.Windows.Item(1).Hwnd } catch { 0 } } else { 0 }
Write-Output ("attach={0} hwndCOM={1} hwndTertempel={2} wbWindowHwnd={3} excel7={4} activate={5} activateErr=[{6}] appWindowState={7}->{8} wbWindowState={9}->{10} windowStateDipaksa=tidak windowStateErr=[{11}] {12} {13} attachErr=[{14}]" -f $attach, $hwndCOM, $env:LOKANA_XL_HWND, $wbWinHwnd, $env:LOKANA_XL_EXCEL7, $env:LOKANA_XL_ACTIVATE, $actErr, $appState0, $appState1, $wbState0, $wbState1, $stateErrText, $ribbonDiag, $wbDiag, $attachErr)
"#;
    let script = format!("{}\n{}\n{}", RIBBON_PS, attach_ps(), body);
    // Watchdog/open reassert: timeout lebih pendek (8s)
    // supaya Excel hung tidak menggantung inflight lama;
    // open pertama tetap 20s lewat excel_com_open.
    let mut reassert_envs: Vec<(&str, String)> = vec![
            ("LOKANA_COM_OPERATION", "ribbon-reassert".to_string()),
            ("LOKANA_XL_HWND", expect_hwnd.to_string()),
            ("LOKANA_XL_EXCEL7", excel7.to_string()),
            ("LOKANA_XL_PATH", target_path.to_string()),
            ("LOKANA_XL_CHILD_H", child_h.to_string()),
            ("LOKANA_XL_CHILD_VIS", child_vis.to_string()),
            ("LOKANA_XL_ACTIVATE", if activate { "1".into() } else { "0".into() }),
            ("LOKANA_OLEACC_DLL", oleacc_dll_file_name()),
            ("LOKANA_OLEACC_SRC", OLEACC_SRC.to_string()),
        ];
    reassert_envs.extend(attach_candidate_envs(expect_hwnd));
    match excel_com_powershell_timeout(
        &script,
        &reassert_envs,
        COM_WATCHDOG_TIMEOUT_MS,
    ) {
        Ok(out) => out.trim().to_string(),
        Err(e) => format!("reassert pasca-glue gagal: {e}"),
    }
}

/// Tutup SATU workbook tab lewat COM instance persisnya:
/// mode probe hanya membaca Workbook.Saved (True = tidak ada
/// perubahan sejak simpan terakhir); mode save/discard
/// memanggil Workbook.Close(SaveChanges) sesudah user
/// memilih di dialog Lokana. Quit hanya bila Workbooks
/// kosong sesudahnya — tab workbook lain di instance SDI
/// yang sama tidak ikut mati. Timeout memakai varian
/// attached TANPA orphan cleanup (veto PR #27 blocker 4):
/// window tab bisa hidden+unsaved, WM_CLOSE sesudah kill
/// akan mem-bypass dialog simpan; tab tetap tercatat dan
/// user bisa mencoba x lagi. Output:
/// "wbFound=1 saved=True closed=1 workbooksAfter=2 quit=0 ..."
#[cfg(target_os = "windows")]
fn excel_com_close_workbook(
    expect_hwnd: isize,
    target_path: &str,
    mode: &str,
) -> Result<String, String> {
    let excel7 = embed_win::excel7_child(expect_hwnd);
    let body = r#"
Set-LokanaComStage 'cari-workbook'
$wb = $null
foreach ($cand in $excel.Workbooks) {
  try { if ($cand.FullName -ieq $env:LOKANA_XL_PATH) { $wb = $cand; break } } catch {}
}
if ($null -eq $wb) {
  $sisa0 = try { [int]$excel.Workbooks.Count } catch { '?' }
  Write-Output ("wbFound=0 saved=True closed=1 workbooksAfter={0} quit=0 attach={1} hwndCOM={2}" -f $sisa0, $attach, $hwndCOM)
  exit 0
}
Set-LokanaComStage 'probe-saved'
$saved = try { [bool]$wb.Saved } catch { $false }
$ro = try { [bool]$wb.ReadOnly } catch { '?' }
if ($env:LOKANA_XL_CLOSE_MODE -eq 'probe') {
  Write-Output ("wbFound=1 saved={0} readOnly={1} closed=0 attach={2} hwndCOM={3}" -f $saved, $ro, $attach, $hwndCOM)
  exit 0
}
$alerts0 = $excel.DisplayAlerts
try { Set-Content -LiteralPath $env:LOKANA_COM_MARKER -Value ([string]$env:LOKANA_XL_HWND + '|' + $(if ($alerts0) { '1' } else { '0' })) } catch {}
# DisplayAlerts mati selama Close: user sudah memilih
# simpan/buang di dialog Lokana, Excel tidak bertanya lagi.
$excel.DisplayAlerts = $false
Set-LokanaComStage 'tutup-workbook'
try {
  $wb.Close($env:LOKANA_XL_CLOSE_MODE -eq 'save')
} finally {
  try { $excel.DisplayAlerts = $alerts0 } catch {}
}
$masih = $false
foreach ($cand in $excel.Workbooks) {
  try { if ($cand.FullName -ieq $env:LOKANA_XL_PATH) { $masih = $true } } catch {}
}
$sisa = try { [int]$excel.Workbooks.Count } catch { -1 }
$quit = 0
if (-not $masih -and $sisa -eq 0) {
  try { $excel.Quit(); $quit = 1 } catch {}
}
Write-Output ("wbFound=1 saved={0} readOnly={1} closed={2} workbooksAfter={3} quit={4} attach={5} hwndCOM={6}" -f $saved, $ro, $(if ($masih) { 0 } else { 1 }), $sisa, $quit, $attach, $hwndCOM)
"#;
    let script = format!("{}\n{}", attach_ps(), body);
    let mut close_envs: Vec<(&str, String)> = vec![
            ("LOKANA_COM_OPERATION", format!("tutup-workbook-{mode}")),
            ("LOKANA_XL_HWND", expect_hwnd.to_string()),
            ("LOKANA_XL_EXCEL7", excel7.to_string()),
            ("LOKANA_XL_PATH", target_path.to_string()),
            ("LOKANA_XL_CLOSE_MODE", mode.to_string()),
            ("LOKANA_XL_ATTACH_REQUIRED", "1".to_string()),
            ("LOKANA_OLEACC_DLL", oleacc_dll_file_name()),
            ("LOKANA_OLEACC_SRC", OLEACC_SRC.to_string()),
        ];
    close_envs.extend(attach_candidate_envs(expect_hwnd));
    let out = excel_com_powershell_attached(
        &script,
        &close_envs,
        COM_TIMEOUT_MS,
        expect_hwnd,
    )?;
    if out.contains("closed=") {
        Ok(out.trim().to_string())
    } else {
        Err(format!(
            "Excel tidak mengonfirmasi tutup workbook: {}",
            out.trim()
        ))
    }
}

/// Lepas SEMUA tab jadi jendela Excel normal, HWND tetap
/// disimpan + detached=true (blocker 2). Extra = workbook
/// yang baru selesai dibuka saat detach diminta (cancel
/// detach selama COM): ikut terdaftar, tidak hidden yatim.
#[cfg(target_os = "windows")]
fn detach_all_windows(
    app: &AppHandle,
    extra: Option<(WorkbookTab, isize, isize, isize)>,
) {
    if let Some((tab, hwnd, orig, orig_ex)) = extra {
        let path = tab.path.clone();
        registry_upsert(tab, hwnd, orig, orig_ex);
        registry_set_detached(&path, true);
        *lock_recover(active_tab_path()) = path;
    }
    let active = lock_recover(active_tab_path()).clone();
    let all: Vec<OpenWorkbook> = lock_recover(workbook_registry()).clone();
    for open_wb in &all {
        if open_wb.hwnd != 0 && embed_win::alive(open_wb.hwnd) {
            if workbook_path_key(&open_wb.tab.path)
                == workbook_path_key(&active)
            {
                embed_win::restore(
                    open_wb.hwnd,
                    open_wb.orig_style,
                    open_wb.orig_ex_style,
                );
            } else {
                embed_win::restore_no_focus(
                    open_wb.hwnd,
                    open_wb.orig_style,
                    open_wb.orig_ex_style,
                );
            }
        }
        registry_set_detached(&open_wb.tab.path, true);
    }
    persist_tabs(app);
}

/// Registrasi window workbook hidup pada jalur error
/// Fresh (veto2 V1): timeout/error sesudah Workbooks.Open
/// tidak boleh meninggalkan window hidup tanpa tab
/// (orphan pemegang lock, tab lama tampil lagi di
/// rollback). HWND datang dari token marker error, atau
/// probe yatim bila marker tidak sempat tertulis (hang
/// di dalam Open sendiri). Didaftarkan + sesi persisten
/// SEBELUM rollback_failed_open; cancel detach membuat
/// rollback melepas tab ini juga jadi jendela normal,
/// selain itu window disembunyikan sebagai tab inactive
/// (klik tab = glue lagi window persis ini).
#[cfg(target_os = "windows")]
fn register_error_workbook(
    app: &AppHandle,
    tab: &WorkbookTab,
    hwnd: isize,
    prev_exists: bool,
    open_id: u64,
) -> bool {
    let cancel = lock_recover(embed_state())
        .as_ref()
        .filter(|st| st.open_id == open_id)
        .map(|st| st.cancel.clone())
        .unwrap_or_default();
    let action = error_registration_action(
        hwnd,
        hwnd != 0 && embed_win::alive(hwnd),
        &cancel,
    );
    if action == "none" {
        return false;
    }
    let orig = embed_win::style(hwnd);
    let orig_ex = embed_win::ex_style(hwnd);
    registry_upsert(tab.clone(), hwnd, orig, orig_ex);
    if !prev_exists {
        *lock_recover(active_tab_path()) = tab.path.clone();
    }
    persist_tabs(app);
    if action == "register-hide" {
        embed_win::show(hwnd, false);
    }
    true
}

/// Cancel/exit yang mendarat di fase completion glue/
/// reassert/verify (veto2 V3): opening tetap true sampai
/// completion tuntas, jadi detach/close/exit selama fase
/// itu tercatat sebagai cancel, bukan balapan detach_all
/// yang melewatkan window baru. Tab sudah terdaftar +
/// persisten sebelum glue, jadi detach/exit di sini
/// selalu memulihkan window baru juga; close menutup
/// window-nya dan tab lama tampil lagi. None = lanjut.
#[cfg(target_os = "windows")]
fn completion_cancel_status(
    app: &AppHandle,
    open_id: u64,
    tab: &WorkbookTab,
    hwnd: isize,
    orig: isize,
    orig_ex: isize,
    prev: &Option<EmbedState>,
) -> Option<ExcelEmbedStatus> {
    let (cancel, current) = {
        let guard = lock_recover(embed_state());
        match guard.as_ref() {
            Some(st) if st.open_id == open_id => (st.cancel.clone(), true),
            _ => (String::new(), false),
        }
    };
    if !current {
        return Some(embed_status_of(&lock_recover(embed_state()).clone()));
    }
    if exit_restore_started() || cancel == "detach" {
        {
            let mut guard = lock_recover(embed_state());
            if guard
                .as_ref()
                .map(|st| st.open_id == open_id)
                .unwrap_or(false)
            {
                *guard = None;
            }
        }
        detach_all_windows(app, Some((tab.clone(), hwnd, orig, orig_ex)));
        return Some(embed_status_of(&None));
    }
    if cancel == "close" {
        embed_win::close(hwnd);
        rollback_failed_open(
            app,
            open_id,
            prev.clone(),
            "tutup diminta selama Excel dibuka",
        );
        return Some(embed_status_of(&lock_recover(embed_state()).clone()));
    }
    None
}

/// Rollback open gagal (veto PR #27 blocker 1): tab lama
/// yang disembunyikan sebelum COM ditampilkan lagi persis
/// seperti sebelum open (state + aktif + glue), mengikuti
/// intent visible/rect terakhir selama COM. Lama: state
/// di-None-kan, tab lama hidden yatim, klik tab aktif
/// no-op. Cancel detach selama COM menang: semua tab
/// dilepas normal, bukan rollback tampil.
#[cfg(target_os = "windows")]
fn rollback_failed_open(
    app: &AppHandle,
    open_id: u64,
    prev: Option<EmbedState>,
    reason: &str,
) {
    let intent = {
        let guard = lock_recover(embed_state());
        match guard.as_ref() {
            Some(st) if st.open_id == open_id => {
                Some((st.visible, st.rect, st.cancel.clone()))
            }
            _ => None,
        }
    };
    let Some((visible, rect, cancel)) = intent else {
        return;
    };
    if cancel == "detach" {
        {
            let mut guard = lock_recover(embed_state());
            if guard
                .as_ref()
                .map(|st| st.open_id == open_id)
                .unwrap_or(false)
            {
                *guard = None;
            }
        }
        detach_all_windows(app, None);
        return;
    }
    let Some(mut prev) = prev.filter(|st| {
        st.excel_hwnd != 0 && embed_win::alive(st.excel_hwnd)
    }) else {
        let mut guard = lock_recover(embed_state());
        if guard
            .as_ref()
            .map(|st| st.open_id == open_id)
            .unwrap_or(false)
        {
            *guard = None;
        }
        return;
    };
    prev.visible = visible;
    prev.rect = rect;
    prev.opening = false;
    prev.cancel = String::new();
    prev.gen += 1;
    prev.diag = format!(
        "rollback open gagal: tab lama dipulihkan ({reason})\n{}",
        prev.diag
    );
    prev.diag_hidden = !visible;
    let (excel, owner, gen) = (prev.excel_hwnd, prev.owner_hwnd, prev.gen);
    let prev_path = prev.path.clone();
    {
        let mut guard = lock_recover(embed_state());
        if guard
            .as_ref()
            .map(|st| st.open_id == open_id)
            .unwrap_or(false)
        {
            *guard = Some(prev);
        } else {
            return;
        }
    }
    *lock_recover(active_tab_path()) = prev_path;
    registry_set_detached(&lock_recover(active_tab_path()).clone(), false);
    persist_tabs(app);
    embed_win::reset_fight(excel);
    let show = visible && embed_win::owner_usable(owner);
    let diag = embed_win::glue(excel, owner, rect, show, gen, GlueIntent::Explicit);
    let mut guard = lock_recover(embed_state());
    if let Some(st) = guard.as_mut() {
        if st.excel_hwnd == excel && st.gen == gen {
            st.diag = format!("rollback open gagal: tab lama dipulihkan ({reason})\n{diag}");
            st.diag_hidden = !show;
            if !st.com_diag.is_empty() {
                st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
            }
        }
    }
}

#[tauri::command]
pub async fn xl_excel_embed_open(
    app: AppHandle, id: String, rel: String, rect: EmbedRect,
) -> Result<ExcelEmbedStatus, String> {
    // Veto ronde 2 blocker 3: COM/Win32 sinkron di thread
    // blocking khusus (spawn_blocking), bukan thread async.
    tauri::async_runtime::spawn_blocking(move || {
        xl_excel_embed_open_sync(app, id, rel, rect)
    })
    .await
    .unwrap_or_else(|e| Err(layperson_detail("Permintaan ke Excel gagal dijalankan. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread COM Excel gagal: {e}"))))
}
fn xl_excel_embed_open_sync(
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
        // Veto ronde 2 blocker 2: lock state hanya mutasi/
        // snapshot; alive/restore/close/glue/owner_usable/
        // style semua Win32 cross-process di LUAR lock, dan
        // intent terakhir dicek lagi sesudah glue.
        ensure_tabs_session_loaded(&app);
        let tab = WorkbookTab {
            ws_id: id.clone(),
            rel: rel.clone(),
            path: target_s.clone(),
            name: target
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| rel.clone()),
        };
        // Multi-workbook: membuka file lain TIDAK menutup
        // workbook lama (perilaku lama = akar "tidak ada
        // pilihan workbook"). Window tab lama disembunyikan
        // (tetap terbuka di instance Excel yang sama, lock
        // file utuh), tab baru ditempel. File yang sudah
        // punya tab hidup diaktifkan tab-nya (dedupe; tidak
        // pernah open ulang = tidak read-only).
        #[derive(Clone, Copy)]
        enum Plan { Reopen(isize), Fresh(isize) }
        let (plan, hide_hwnd, prev_state) = loop {
            let snapshot = {
                let guard = lock_recover(embed_state());
                guard.as_ref().map(|st| {
                    (st.opening, st.path.clone(), st.excel_hwnd)
                })
            };
            // Snapshot tab lama untuk rollback blocker 1:
            // open gagal apa pun menampilkan tab ini lagi.
            let prev_snapshot = {
                let guard = lock_recover(embed_state());
                guard
                    .as_ref()
                    .filter(|st| !st.opening && st.excel_hwnd != 0)
                    .cloned()
            };
            if let Some((true, _, _)) = snapshot {
                return Err("Excel sedang dibuka di dalam Lokana, tunggu sebentar lalu coba lagi.".into());
            }
            let (cur_path, cur_hwnd) = snapshot
                .map(|(_, p, h)| (p, h))
                .unwrap_or_default();
            let existing = registry_get(&target_s)
                .filter(|o| o.hwnd != 0 && embed_win::alive(o.hwnd));
            let hide = if cur_hwnd != 0
                && embed_win::alive(cur_hwnd)
                && existing.as_ref().map(|o| o.hwnd) != Some(cur_hwnd)
            {
                cur_hwnd
            } else {
                0
            };
            let mut guard = lock_recover(embed_state());
            let still_same = match guard.as_ref() {
                None => cur_hwnd == 0 && cur_path.is_empty(),
                Some(st) => {
                    !st.opening && st.path == cur_path
                        && st.excel_hwnd == cur_hwnd
                }
            };
            if !still_same {
                if guard.as_ref().map(|st| st.opening).unwrap_or(false) {
                    return Err("Excel sedang dibuka di dalam Lokana, tunggu sebentar lalu coba lagi.".into());
                }
                continue;
            }
            match existing {
                Some(open_wb) => {
                    *guard = Some(EmbedState {
                        excel_hwnd: open_wb.hwnd, owner_hwnd: owner,
                        orig_style: open_wb.orig_style,
                        orig_ex_style: open_wb.orig_ex_style,
                        rect, visible: true, path: target_s.clone(),
                        diag: String::new(), gen: 1,
                        com_diag: String::new(),
                        opening: true, open_id, cancel: String::new(),
                        diag_hidden: false,
                        prev_hwnd: 0, prev_orig_style: 0,
                        prev_orig_ex_style: 0,
                    });
                    break (Plan::Reopen(open_wb.hwnd), hide, prev_snapshot);
                }
                None => {
                    *guard = Some(EmbedState {
                        excel_hwnd: 0, owner_hwnd: owner,
                        orig_style: 0, orig_ex_style: 0,
                        rect, visible: true, path: target_s.clone(),
                        diag: String::new(), gen: 1,
                        com_diag: String::new(),
                        opening: true, open_id, cancel: String::new(),
                        diag_hidden: false,
                        prev_hwnd: 0, prev_orig_style: 0,
                        prev_orig_ex_style: 0,
                    });
                    break (Plan::Fresh(0), hide, prev_snapshot);
                }
            }
        };
        // Free-native multi-tab: tab lama TIDAK disembunyikan
        // sebelum target visible terverifikasi (dulu SW_HIDE
        // inactive sebelum COM = deviasi + pane kosong bila
        // gagal). Hide tab lama sesudah verify di bawah.
        let prev_hide_hwnd = hide_hwnd;
        // COM di luar lock; hide/resize/detach/close selama
        // COM memutasi placeholder dan menang di completion.
        // Reopen/switch tab TIDAK open ulang (copy kedua =
        // read-only); Fresh membuka workbook baru di instance
        // yang sama (SDI: window + ribbon sendiri per file).
        let com = match plan {
            // Switch tab: reassert COM HANYA sesudah target
            // visible terverifikasi (post-glue di bawah),
            // bukan saat window target masih hidden.
            Plan::Reopen(hwnd) => Ok((
                hwnd,
                "switch tab tanpa open ulang (window workbook persis); reassert sesudah visible".to_string(),
            )),
            Plan::Fresh(_) => {
                // Blocker 7+3: deteksi workbook yatim/existing
                // SEBELUM glue/open. Ketemu di instance mana
                // pun (crash Lokana, detached belum terdaftar,
                // Excel user): adopsi window persisnya, bukan
                // copy kedua read-only. Tidak ketemu: buka di
                // instance tab existing; New-Object hanya
                // instance pertama.
                match excel_com_probe_workbook(&target_s) {
                    Err(e) => Err(format!(
                        "{e} deteksiWorkbookYatimGagal=1 tabLamaDipulihkan=1"
                    )),
                    Ok(Some((hwnd, true, _visible))) => Err(layperson_com_error(&format!(
                        "File sudah terbuka READ-ONLY di instance Excel lain hwnd={hwnd} tabReadOnlyTidakDitempel=1 tabLamaDipulihkan=1"
                    ))),
                    Ok(Some((hwnd, false, was_visible))) => {
                        // Adopsi: tunggu ribbon Full sebelum
                        // glue; reassert COM sesudah visible.
                        let (health, top, waited, timed_out) =
                            embed_win::wait_top_mso(hwnd, 2500);
                        Ok((
                            hwnd,
                            format!(
                                "orphanAdopt=1 visibleSebelumAdopt={} msoWaitMs={waited} msoWaitTimeout={} msoPreHealth={health:?} msoPreTop={top:?}; reassert sesudah visible",
                                was_visible as u8, timed_out as u8,
                            ),
                        ))
                    }
                    Ok(None) => excel_com_open(
                        &target,
                        com_attach_hwnd_any(),
                    )
                    .map(|(hwnd, diag)| {
                        let (health, top, waited, timed_out) =
                            embed_win::wait_top_mso(hwnd, 2500);
                        (
                            hwnd,
                            format!(
                                "{diag} msoWaitMs={waited} msoWaitTimeout={} msoPreHealth={health:?} msoPreTop={top:?}",
                                timed_out as u8,
                            ),
                        )
                    }),
                }
            }
        };
        let (hwnd_raw, com_diag) = match com {
            Ok(v) => v,
            Err(mut e) => {
                // Veto2 V1: window workbook yang terlanjur
                // hidup sesudah Workbooks.Open didaftarkan
                // tab + persisten SEBELUM rollback. HWND
                // dari token marker error; marker tidak
                // sampai (hang di dalam Open) = probe
                // yatim jalur error, adopsi window hidup
                // non-read-only yang sama.
                if matches!(plan, Plan::Fresh(_)) {
                    let mut cand = com_error_workbook_hwnd(&e)
                        .filter(|h| embed_win::alive(*h));
                    if cand.is_none() && e.contains("lokanaFreshOpenError=1") {
                        cand = excel_com_probe_workbook(&target_s)
                            .ok()
                            .flatten()
                            .filter(|(h, read_only, _)| {
                                !read_only && embed_win::alive(*h)
                            })
                            .map(|(h, _, _)| h);
                    }
                    if let Some(hwnd) = cand {
                        register_error_workbook(
                            &app,
                            &tab,
                            hwnd,
                            prev_state.is_some(),
                            open_id,
                        );
                    }
                }
                // Token internal V1 tidak tampil ke user.
                if let Some(h) = com_error_workbook_hwnd(&e) {
                    e = e.replace(&format!(" lokanaWbHwnd={h}"), "");
                    e = e.replace(&format!("lokanaWbHwnd={h})"), ")");
                }
                e = e.replace(" lokanaFreshOpenError=1", "");
                // Blocker 1: SEMUA error Fresh/Reopen
                // memulihkan tab lama + UI, bukan state None
                // dengan tab lama hidden yatim.
                rollback_failed_open(&app, open_id, prev_state.clone(), &e);
                return Err(e);
            }
        };
        if !embed_win::alive(hwnd_raw) {
            let e = "Jendela Excel asli tidak ditemukan setelah dibuka.";
            rollback_failed_open(&app, open_id, prev_state.clone(), e);
            return Err(e.into());
        }
        // Completion: mutasi/snapshot di bawah lock, glue di
        // luar lock, intent terakhir dicek sesudah glue.
        let fresh_orig = (embed_win::style(hwnd_raw), embed_win::ex_style(hwnd_raw));
        enum Completion {
            Early(ExcelEmbedStatus),
            CancelClose { hwnd: isize },
            CancelDetach { hwnd: isize, orig: isize, orig_ex: isize },
            Glue {
                excel: isize, owner: isize, rect: EmbedRect,
                visible: bool, gen: u64, orig: isize, orig_ex: isize,
                fresh: bool,
            },
        }
        let completion = {
            let mut guard = lock_recover(embed_state());
            let Some(st) = guard.as_mut() else {
                return Ok(embed_status_of(&None));
            };
            if st.open_id != open_id {
                return Ok(embed_status_of(&guard.clone()));
            }
            // Veto2 V3: opening TIDAK dimatikan di sini
            // untuk jalur Glue. Exit/detach/close di fase
            // glue/reassert/verify harus tetap tercatat
            // cancel dan ditangani completion_cancel_status;
            // opening baru false sesudah verify tuntas.
            if st.cancel == "close" {
                st.opening = false;
                // Tutup workbook yang baru dibuka; tab lama
                // (tetangga) dipulihkan tampil di luar lock,
                // bukan hidden yatim (blocker 1).
                let h = if st.excel_hwnd != 0 { st.excel_hwnd } else { hwnd_raw };
                Completion::CancelClose { hwnd: h }
            } else if st.cancel == "detach" {
                st.opening = false;
                // Detach selama COM: workbook baru ikut
                // terdaftar detached + SEMUA tab dilepas
                // normal dengan HWND tersimpan (blocker 2),
                // bukan cuma window baru.
                let h = if st.excel_hwnd != 0 { st.excel_hwnd } else { hwnd_raw };
                let (o, oe) = if st.excel_hwnd != 0 {
                    (st.orig_style, st.orig_ex_style)
                } else if hwnd_raw == st.prev_hwnd && st.prev_orig_style != 0 {
                    (st.prev_orig_style, st.prev_orig_ex_style)
                } else {
                    fresh_orig
                };
                Completion::CancelDetach { hwnd: h, orig: o, orig_ex: oe }
            } else {
            let fresh = matches!(plan, Plan::Fresh(_));
            if fresh {
                st.excel_hwnd = hwnd_raw;
                if hwnd_raw == st.prev_hwnd && st.prev_orig_style != 0 {
                    st.orig_style = st.prev_orig_style;
                    st.orig_ex_style = st.prev_orig_ex_style;
                } else {
                    st.orig_style = fresh_orig.0;
                    st.orig_ex_style = fresh_orig.1;
                }
                st.com_diag = com_diag;
            } else {
                st.com_diag = if hwnd_raw != st.excel_hwnd {
                    format!("{com_diag} hwndCOM={hwnd_raw} BEDA dari hwnd tertempel {} (instance Excel lain; glue tetap hwnd tertempel)", st.excel_hwnd)
                } else {
                    com_diag
                };
            }
            Completion::Glue {
                excel: st.excel_hwnd, owner: st.owner_hwnd,
                rect: st.rect, visible: st.visible, gen: st.gen,
                orig: st.orig_style, orig_ex: st.orig_ex_style, fresh,
            }
            }
        };
        let (focus_hwnd, spawn_monitor) = match completion {
            Completion::Early(status) => return Ok(status),
            Completion::CancelClose { hwnd } => {
                // Window visible (belum diglue / tertempel):
                // WM_CLOSE memunculkan dialog simpan Excel
                // bila unsaved, bukan bypass. Tab lama tampil
                // lagi sebagai tetangga.
                embed_win::close(hwnd);
                rollback_failed_open(
                    &app,
                    open_id,
                    prev_state.clone(),
                    "tutup diminta selama Excel dibuka",
                );
                return Ok(embed_status_of(
                    &lock_recover(embed_state()).clone(),
                ));
            }
            Completion::CancelDetach { hwnd, orig, orig_ex } => {
                {
                    let mut guard = lock_recover(embed_state());
                    if guard
                        .as_ref()
                        .map(|st| st.open_id == open_id)
                        .unwrap_or(false)
                    {
                        *guard = None;
                    }
                }
                detach_all_windows(
                    &app,
                    Some((tab.clone(), hwnd, orig, orig_ex)),
                );
                return Ok(embed_status_of(&None));
            }
            Completion::Glue { excel, owner: _, rect: _, visible: _, gen: _, orig, orig_ex, fresh } => {
                if fresh {
                    embed_win::forget(hwnd_raw);
                } else {
                    // Reopen file sama intent user (ronde 3
                    // blocker 1): fight memory lama (circuit/
                    // reverts hwnd sama) tidak boleh memblokir
                    // glue open ini; orig/counter dipertahankan.
                    embed_win::reset_fight(excel);
                }
                embed_win::set_orig(excel, orig, orig_ex);
                // Veto2 V3: registry + persist tab pada
                // completion SEBELUM glue/reassert/verify.
                // Exit di fase sesudah ini selalu menemukan
                // window baru di registry + sesi, lalu
                // memulihkannya normal; lama registrasi
                // sesudah verify membuat exit di fase itu
                // melewatkan window baru (hidden yatim +
                // sesi tanpa tab ini).
                registry_upsert(tab.clone(), hwnd_raw, orig, orig_ex);
                *lock_recover(active_tab_path()) = target_s.clone();
                persist_tabs(&app);
                if let Some(status) = completion_cancel_status(
                    &app, open_id, &tab, hwnd_raw, orig, orig_ex,
                    &prev_state,
                ) {
                    return Ok(status);
                }
                // Snapshot segar sesudah registrasi: hide/
                // resize yang mendarat selama COM/registry
                // menang atas snapshot completion lama.
                let (owner, rect, visible, gen) = {
                    let guard = lock_recover(embed_state());
                    match guard.as_ref().filter(|st| st.open_id == open_id) {
                        Some(st) => (st.owner_hwnd, st.rect, st.visible, st.gen),
                        None => return Ok(embed_status_of(&guard.clone())),
                    }
                };
                let show = visible && embed_win::owner_usable(owner);
                let diag = embed_win::glue(excel, owner, rect, show, gen, GlueIntent::Explicit);
                let mut hide_hwnd = 0;
                {
                    let mut guard = lock_recover(embed_state());
                    if let Some(st) = guard.as_mut() {
                        if st.open_id == open_id && st.gen == gen {
                            st.diag = diag;
                            st.diag_hidden = !show;
                            if !st.com_diag.is_empty() {
                                st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
                            }
                        } else if !st.visible {
                            hide_hwnd = st.excel_hwnd;
                        }
                    }
                }
                if hide_hwnd != 0 {
                    embed_win::show(hide_hwnd, false);
                }
                (if show { excel } else { 0 }, true)
            }
        };
        // Veto2 V3: cancel/exit yang mendarat selama glue
        // ditangani sebelum reassert COM yang panjang.
        let (reg_orig, reg_orig_ex) = registry_get(&target_s)
            .map(|o| (o.orig_style, o.orig_ex_style))
            .unwrap_or(fresh_orig);
        if let Some(status) = completion_cancel_status(
            &app, open_id, &tab, hwnd_raw, reg_orig, reg_orig_ex,
            &prev_state,
        ) {
            return Ok(status);
        }
        // Reassert pasca-glue Fresh DAN switch tab bila
        // ribbon workbook ini belum penuh (acceptance:
        // ribbon penuh terlihat+klikable di TIAP tab);
        // snapshot/glue di luar lock, cek intent lagi.
        // Tunggu Full DULU sesudah target visible (switch:
        // window baru saja di-show, layout docking belum
        // tentu selesai): reassert COM di tengah layout
        // adalah deviasi yang dihilangkan free-native.
        // Timeout jujur di diag; reassert hanya bila
        // sesudah tunggu ribbon tetap belum Full.
        let post_wait = if focus_hwnd != 0 {
            Some(embed_win::wait_top_mso(focus_hwnd, 1500))
        } else {
            None
        };
        if let Some((health, top, waited, timed_out)) = post_wait {
            if health == RibbonHealth::Full && waited >= 100 {
                let mut guard = lock_recover(embed_state());
                if let Some(st) = guard.as_mut() {
                    if st.open_id == open_id {
                        st.com_diag = format!(
                            "{} | msoPostWaitMs={waited} msoPostWaitTimeout={} msoPostHealth={health:?} msoPostTop={top:?} reassert=dilewati-ribbon-full",
                            st.com_diag, timed_out as u8,
                        );
                        st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
                    }
                }
            }
        }
        if focus_hwnd != 0
            && post_wait.map(|(health, _, _, _)| health) != Some(RibbonHealth::Full)
        {
            let (health, top, waited, timed_out) = post_wait.unwrap();
            let reassert = format!(
                "msoPostWaitMs={waited} msoPostWaitTimeout={} msoPostHealth={health:?} msoPostTop={top:?} | {}",
                timed_out as u8,
                excel_com_ribbon_reassert(focus_hwnd, &target_s, true),
            );
            let snapshot = {
                let guard = lock_recover(embed_state());
                guard.as_ref()
                    .filter(|st| st.open_id == open_id)
                    .map(|st| (st.excel_hwnd, st.owner_hwnd, st.rect, st.visible, st.gen))
            };
            if let Some((excel, owner, rect, visible, gen)) = snapshot {
                let show = visible && embed_win::owner_usable(owner);
                let diag = embed_win::glue(excel, owner, rect, show, gen, GlueIntent::Explicit);
                let mut hide_hwnd = 0;
                {
                    let mut guard = lock_recover(embed_state());
                    if let Some(st) = guard.as_mut() {
                        if st.open_id == open_id && st.gen == gen {
                            st.com_diag = format!("{} | {}", st.com_diag, reassert);
                            st.diag = diag;
                            st.diag_hidden = !show;
                            if !st.com_diag.is_empty() {
                                st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
                            }
                        } else if !st.visible {
                            hide_hwnd = st.excel_hwnd;
                        }
                    }
                }
                if hide_hwnd != 0 {
                    embed_win::show(hide_hwnd, false);
                }
            }
        }
        // Verifikasi jendela bertahan; alive/is_visible/glue
        // semua di luar lock state.
        let mut verified = false;
        for _ in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let snapshot = {
                let guard = lock_recover(embed_state());
                guard.as_ref()
                    .filter(|st| st.open_id == open_id)
                    .map(|st| (st.excel_hwnd, st.owner_hwnd, st.rect, st.visible, st.gen))
            };
            let Some((excel, owner, rect, visible, gen)) = snapshot else {
                break;
            };
            let alive = embed_win::alive(excel);
            let is_vis = embed_win::is_visible(excel);
            if alive && (!visible || is_vis) {
                verified = true;
                break;
            }
            if !alive {
                break;
            }
            let show = visible && embed_win::owner_usable(owner);
            let diag = embed_win::glue(excel, owner, rect, show, gen, GlueIntent::Explicit);
            let mut guard = lock_recover(embed_state());
            if let Some(st) = guard.as_mut() {
                if st.open_id == open_id && st.gen == gen {
                    st.diag = diag;
                    st.diag_hidden = !show;
                    if !st.com_diag.is_empty() {
                        st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
                    }
                }
            }
        }
        // Veto2 V3: cancel/exit selama reassert/verify
        // menang atas hasil verify; window baru sudah
        // terdaftar, detach/exit memulihkannya normal.
        if let Some(status) = completion_cancel_status(
            &app, open_id, &tab, hwnd_raw, reg_orig, reg_orig_ex,
            &prev_state,
        ) {
            return Ok(status);
        }
        if !verified {
            // Blocker 1: window baru yang masih hidup
            // terdaftar sebagai tab (klik tab = coba glue
            // lagi, bukan orphan hidden pemegang lock), tab
            // lama dipulihkan tampil.
            if embed_win::alive(hwnd_raw) {
                let (orig, orig_ex) = lock_recover(embed_state())
                    .as_ref()
                    .filter(|st| st.open_id == open_id)
                    .map(|st| (st.orig_style, st.orig_ex_style))
                    .unwrap_or(fresh_orig);
                registry_upsert(tab.clone(), hwnd_raw, orig, orig_ex);
                if prev_state.is_none() {
                    *lock_recover(active_tab_path()) = target_s.clone();
                }
                persist_tabs(&app);
            }
            let e = "Jendela Excel asli tertutup/tidak terlihat sesaat setelah dibuka di dalam Lokana. Pastikan Microsoft Excel terpasang dan tidak ada dialog Excel (recovery/macro/aktivasi) yang menunggu.";
            rollback_failed_open(&app, open_id, prev_state.clone(), e);
            return Err(e.into());
        }
        // Target visible terverifikasi: BARU sekarang tab
        // lama disembunyikan (satu sentuhan SW_HIDE).
        if prev_hide_hwnd != 0 && prev_hide_hwnd != hwnd_raw {
            embed_win::show(prev_hide_hwnd, false);
        }
        // Reset watchdog Fresh + Reopen; monitor registry
        // menolak spawn ganda per hwnd (Reopen memakai
        // monitor lama, atau spawn bila sudah mati).
        // Tab SUDAH terdaftar + persisten sejak completion
        // sebelum glue (veto2 V3); di sini ditegaskan lagi
        // sesudah verify dan opening baru dimatikan.
        {
            let mut guard = lock_recover(embed_state());
            if let Some(st) = guard.as_mut() {
                if st.open_id == open_id {
                    st.opening = false;
                }
            }
            let (orig, orig_ex) = guard
                .as_ref()
                .map(|st| (st.orig_style, st.orig_ex_style))
                .unwrap_or((0, 0));
            drop(guard);
            registry_upsert(tab.clone(), hwnd_raw, orig, orig_ex);
            *lock_recover(active_tab_path()) = target_s.clone();
            persist_tabs(&app);
        }
        ribbon_watchdog_reset();
        if spawn_monitor {
            embed_monitor(app.clone(), hwnd_raw);
        }
        if focus_hwnd != 0 {
            let still_visible = lock_recover(embed_state())
                .as_ref().map(|st| st.visible && st.open_id == open_id).unwrap_or(false);
            if still_visible {
                embed_win::focus(focus_hwnd);
            }
        }
        audit(&app, &ws.name, "excel_embed_open", &rel,
              "Microsoft Excel asli ditempel di pane tengah Lokana (free-native tanpa owner/strip + COM)");
        Ok(embed_status_of(&lock_recover(embed_state()).clone()))
    }
}

#[tauri::command]
pub async fn xl_excel_embed_resize(rect: EmbedRect, visible: bool) -> ExcelEmbedStatus {
    // Veto ronde 2 blocker 3: COM/Win32 sinkron di thread
    // blocking khusus (spawn_blocking), bukan thread async.
    tauri::async_runtime::spawn_blocking(move || xl_excel_embed_resize_sync(rect, visible))
        .await
        .unwrap_or_else(|e| ExcelEmbedStatus {
            embedded: false,
            visible: false,
            path: String::new(),
            detail: layperson_detail("Excel belum bisa diperiksa di Lokana. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread Excel gagal: {e}")),
        })
}
fn xl_excel_embed_resize_sync(rect: EmbedRect, visible: bool) -> ExcelEmbedStatus {
    apply_resize(embed_state(), rect, visible);
    embed_status_of(&lock_recover(embed_state()).clone())
}

#[tauri::command]
pub async fn xl_excel_embed_hide() -> ExcelEmbedStatus {
    // Veto ronde 2 blocker 3: COM/Win32 sinkron di thread
    // blocking khusus (spawn_blocking), bukan thread async.
    tauri::async_runtime::spawn_blocking(move || xl_excel_embed_hide_sync())
        .await
        .unwrap_or_else(|e| ExcelEmbedStatus {
            embedded: false,
            visible: false,
            path: String::new(),
            detail: layperson_detail("Excel belum bisa diperiksa di Lokana. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread Excel gagal: {e}")),
        })
}
fn xl_excel_embed_hide_sync() -> ExcelEmbedStatus {
    apply_hide(embed_state());
    embed_status_of(&lock_recover(embed_state()).clone())
}

/// Lepas Excel dari Lokana: kembalikan jadi jendela Excel normal.
/// During a COM open this records cancel=detach on the
/// placeholder; completion leaves the new window normal.
#[tauri::command]
pub async fn xl_excel_embed_detach(app: AppHandle) -> ExcelEmbedStatus {
    // Veto ronde 2 blocker 3: COM/Win32 sinkron di thread
    // blocking khusus (spawn_blocking), bukan thread async.
    tauri::async_runtime::spawn_blocking(move || xl_excel_embed_detach_sync(app))
        .await
        .unwrap_or_else(|e| ExcelEmbedStatus {
            embedded: false,
            visible: false,
            path: String::new(),
            detail: layperson_detail("Excel belum bisa diperiksa di Lokana. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread Excel gagal: {e}")),
        })
}
fn xl_excel_embed_detach_sync(app: AppHandle) -> ExcelEmbedStatus {
    // Audit + restore di luar lock state (blocker 2).
    let opening_path = {
        let mut guard = lock_recover(embed_state());
        match guard.as_mut() {
            Some(st) if st.opening => {
                st.cancel = "detach".into();
                st.visible = false;
                st.gen += 1;
                Some(st.path.clone())
            }
            _ => None,
        }
    };
    if let Some(path) = opening_path {
        audit(&app, "Excel", "excel_embed_detach", &path, "Detach diminta selama Excel dibuka (COM)");
        return embed_status_of(&None);
    }
    let st = lock_recover(embed_state()).take();
    // Multi-workbook: SEMUA tab dilepas jadi jendela Excel
    // normal (tab tersembunyi tidak boleh tertinggal hidden
    // yatim); HWND TETAP disimpan + detached (blocker 2):
    // klik tab re-glue window yang sama (tidak read-only),
    // x menutup workbook lewat COM window itu.
    let count = lock_recover(workbook_registry()).len();
    #[cfg(target_os = "windows")]
    detach_all_windows(&app, None);
    #[cfg(not(target_os = "windows"))]
    persist_tabs(&app);
    if let Some(st) = &st {
        audit(&app, "Excel", "excel_embed_detach", &st.path,
              &format!("Semua tab Excel dilepas jadi jendela normal ({count} workbook), HWND disimpan untuk re-glue/close"));
    }
    embed_status_of(&None)
}

/// Exit normal Lokana (veto PR #27 blocker 7): semua window
/// tab dipulihkan jadi jendela Excel normal SEBELUM proses
/// mati — tab hidden tidak tertinggal yatim memegang lock.
/// Sesi tab persisten tetap, restart berikutnya restore
/// membuka lagi (probe adopsi bila Excel masih hidup).
/// Open yang sedang jalan dibatalkan sebagai detach:
/// completion-nya melepas workbook baru juga.
pub fn restore_workbook_windows_on_exit(app: &AppHandle) {
    // Veto2 V3: tandai DULU sebelum detach/restore apa
    // pun. Glue completion/reassert/verify/monitor yang
    // mendarat sesudah ini tidak menempelkan lagi window
    // yang dipulihkan (cek flag di dalam serializer glue).
    mark_exit_restore_started();
    let opening = {
        let mut guard = lock_recover(embed_state());
        match guard.as_mut() {
            Some(st) if st.opening => {
                st.cancel = "detach".into();
                st.visible = false;
                st.gen += 1;
                true
            }
            _ => {
                *guard = None;
                false
            }
        }
    };
    if opening {
        // Tab existing dipulihkan sekarang; completion open
        // yang menang melepas workbook barunya juga.
        #[cfg(target_os = "windows")]
        detach_all_windows(app, None);
        #[cfg(not(target_os = "windows"))]
        persist_tabs(app);
        return;
    }
    #[cfg(target_os = "windows")]
    detach_all_windows(app, None);
    #[cfg(not(target_os = "windows"))]
    persist_tabs(app);
}

/// Tutup Excel yang ditempel; Excel sendiri bertanya simpan bila kotor.
/// During a COM open this records cancel=close; completion
/// WM_CLOSEs the new window (save dialog on a normal frame if
/// it was never glued, on the glued frame otherwise).
#[tauri::command]
pub async fn xl_excel_embed_close(app: AppHandle) -> ExcelEmbedStatus {
    // Veto ronde 2 blocker 3: COM/Win32 sinkron di thread
    // blocking khusus (spawn_blocking), bukan thread async.
    tauri::async_runtime::spawn_blocking(move || xl_excel_embed_close_sync(app))
        .await
        .unwrap_or_else(|e| ExcelEmbedStatus {
            embedded: false,
            visible: false,
            path: String::new(),
            detail: layperson_detail("Excel belum bisa diperiksa di Lokana. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread Excel gagal: {e}")),
        })
}
fn xl_excel_embed_close_sync(app: AppHandle) -> ExcelEmbedStatus {
    let opening = {
        let mut guard = lock_recover(embed_state());
        match guard.as_mut() {
            Some(st) if st.opening => {
                st.cancel = "close".into();
                st.visible = false;
                st.gen += 1;
                Some((st.path.clone(), guard.clone()))
            }
            _ => None,
        }
    };
    if let Some((path, snapshot)) = opening {
        audit(&app, "Excel", "excel_embed_close", &path, "Close diminta selama Excel dibuka (COM)");
        return embed_status_of(&snapshot);
    }
    let snapshot = lock_recover(embed_state()).clone();
    if let Some(st) = &snapshot {
        // Jalur tab: probe Saved dulu; belum tersimpan tidak
        // ditutup paksa (user memilih lewat × tab).
        match xl_workbook_close_sync(app.clone(), st.path.clone(), None, st.rect) {
            Ok(state) if state.needs_confirm => {
                return ExcelEmbedStatus {
                    embedded: true,
                    visible: st.visible,
                    path: st.path.clone(),
                    detail: format!(
                        "{} ada perubahan belum disimpan. Tutup lewat × pada tab untuk memilih Simpan/Buang/Batal.",
                        state.confirm_name
                    ),
                };
            }
            Ok(_) => return embed_status_of(&lock_recover(embed_state()).clone()),
            Err(e) => {
                return ExcelEmbedStatus {
                    embedded: true,
                    visible: st.visible,
                    path: st.path.clone(),
                    detail: e,
                };
            }
        }
    }
    embed_status_of(&snapshot)
}

#[tauri::command]
pub async fn xl_excel_embed_status() -> ExcelEmbedStatus {
    // Veto ronde 2 blocker 3: COM/Win32 sinkron di thread
    // blocking khusus (spawn_blocking), bukan thread async.
    tauri::async_runtime::spawn_blocking(move || xl_excel_embed_status_sync())
        .await
        .unwrap_or_else(|e| ExcelEmbedStatus {
            embedded: false,
            visible: false,
            path: String::new(),
            detail: layperson_detail("Excel belum bisa diperiksa di Lokana. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread Excel gagal: {e}")),
        })
}
fn xl_excel_embed_status_sync() -> ExcelEmbedStatus {
    #[cfg(target_os = "windows")]
    {
        // alive() Win32 di luar lock state (blocker 2).
        let snapshot = lock_recover(embed_state()).clone();
        if let Some(st) = &snapshot {
            if !st.opening && !embed_win::alive(st.excel_hwnd) {
                let mut guard = lock_recover(embed_state());
                if let Some(cur) = guard.as_ref() {
                    if cur.excel_hwnd == st.excel_hwnd
                        && cur.open_id == st.open_id && !cur.opening
                    {
                        *guard = None;
                        return embed_status_of(&None);
                    }
                }
            }
        }
        return embed_status_of(&snapshot);
    }
    #[cfg(not(target_os = "windows"))]
    embed_status_of(&None)
}

/// Screenshot-able rect diagnostics for Detail teknis (v0.3.6, inset/attempts v0.3.7).
#[tauri::command]
pub async fn xl_excel_embed_diag() -> String {
    // Veto ronde 2 blocker 3: COM/Win32 sinkron di thread
    // blocking khusus (spawn_blocking), bukan thread async.
    tauri::async_runtime::spawn_blocking(xl_excel_embed_diag_sync)
        .await
        .unwrap_or_else(|e| format!("Diag Excel gagal dibaca: {e}"))
}
fn xl_excel_embed_diag_sync() -> String {
    // Snapshot di bawah lock; watchdog diag (EnumWindows,
    // cache 1/dtk) di luar lock state (blocker 2+4).
    let snapshot = lock_recover(embed_state()).clone();
    let tabs_line = {
        let state = tabs_state("");
        let names: Vec<String> = state
            .tabs
            .iter()
            .map(|t| {
                format!(
                    "{}{}{}",
                    t.name,
                    if t.active { " (aktif)" } else { "" },
                    if !t.exists { " [file hilang]" } else if !t.open { " [belum dibuka]" } else { "" }
                )
            })
            .collect();
        format!(
            "tab workbook: {} tab [{}] aktif={}",
            state.tabs.len(),
            names.join(", "),
            state.active_path
        )
    };
    #[cfg(target_os = "windows")]
    if let Some(st) = &snapshot {
        if !st.diag.is_empty() {
            return format!("{}\n{}\n{}", tabs_line, st.diag, ribbon_watchdog_diag(st.excel_hwnd));
        }
    }
    match &snapshot {
        Some(st) if !st.diag.is_empty() => format!("{tabs_line}\n{}", st.diag),
        Some(st) if st.opening => format!("Lokana v{} Excel diag seq={} visible={} (membuka Excel via COM…)", env!("CARGO_PKG_VERSION"), st.gen, st.visible),
        Some(_) => format!("Lokana v{} Excel diag: belum ada pengukuran rect.", env!("CARGO_PKG_VERSION")),
        None => format!("Lokana v{} Excel diag: Excel belum ditempel.", env!("CARGO_PKG_VERSION")),
    }
}

/// Daftar tab workbook + sesi tersimpan (restore saat start:
/// tab pending ditandai exists/open, file hilang tidak
/// dibuang diam-diam).
#[tauri::command]
pub async fn xl_workbook_tabs(app: AppHandle) -> WorkbookTabsState {
    tauri::async_runtime::spawn_blocking(move || {
        ensure_tabs_session_loaded(&app);
        tabs_state("")
    })
    .await
    .unwrap_or_else(|e| tabs_state(&layperson_detail("Tab Excel belum bisa diperiksa. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread tab Excel gagal: {e}"))))
}

/// Aktifkan tab: window workbook-nya ditempel ke pane,
/// tab lain disembunyikan tanpa ditutup. Tab pending
/// (sesi restore/detach) dibuka dulu lewat jalur open yang
/// sama (dedupe + ribbon reassert per workbook).
#[tauri::command]
pub async fn xl_workbook_activate(
    app: AppHandle, path: String, rect: EmbedRect,
) -> Result<WorkbookTabsState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        xl_workbook_activate_sync(app, path, rect)
    })
    .await
    .unwrap_or_else(|e| Err(layperson_detail("Tab Excel belum bisa dibuka atau ditutup. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread tab Excel gagal: {e}"))))
}
fn xl_workbook_activate_sync(
    app: AppHandle, path: String, rect: EmbedRect,
) -> Result<WorkbookTabsState, String> {
    ensure_tabs_session_loaded(&app);
    let open_wb = registry_get(&path)
        .ok_or("Tab workbook tidak ditemukan.".to_string())?;
    if !Path::new(&open_wb.tab.path).is_file() {
        return Err(format!(
            "File tab '{}' tidak ditemukan di {} (mungkin dipindah/dihapus). Tutup tab dengan × bila tidak dipakai lagi.",
            open_wb.tab.name, open_wb.tab.path
        ));
    }
    xl_excel_embed_open_sync(
        app.clone(), open_wb.tab.ws_id.clone(), open_wb.tab.rel.clone(), rect,
    )?;
    Ok(tabs_state(&format!("Tab {} aktif.", open_wb.tab.name)))
}

/// Tutup tab workbook. save=None: probe Workbook.Saved
/// dulu — belum tersimpan = needs_confirm (UI bertanya
/// Simpan/Buang/Batal), tersimpan = langsung tutup.
/// save=Some(true/false): Workbook.Close(SaveChanges).
/// Tab terakhir ditutup = state kosong; tab aktif ditutup
/// = tetangga diaktifkan.
#[tauri::command]
pub async fn xl_workbook_close(
    app: AppHandle, path: String, save: Option<bool>, rect: EmbedRect,
) -> Result<WorkbookTabsState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        xl_workbook_close_sync(app, path, save, rect)
    })
    .await
    .unwrap_or_else(|e| Err(layperson_detail("Tab Excel belum bisa dibuka atau ditutup. Coba lagi; bila tetap gagal, buka Detail teknis.", &format!("Thread tab Excel gagal: {e}"))))
}
fn xl_workbook_close_sync(
    app: AppHandle, path: String, save: Option<bool>, rect: EmbedRect,
) -> Result<WorkbookTabsState, String> {
    ensure_tabs_session_loaded(&app);
    let Some(open_wb) = registry_get(&path) else {
        return Ok(tabs_state("Tab sudah tertutup."));
    };
    let active_now = lock_recover(active_tab_path()).clone();
    let was_active = workbook_path_key(&active_now) == workbook_path_key(&path);
    let embed_snapshot = lock_recover(embed_state()).clone();
    let was_embedded = embed_snapshot.is_some();
    let was_visible = embed_snapshot
        .as_ref()
        .map(|st| st.visible)
        .unwrap_or(false);
    // Kandidat tetangga kanan->kiri file-ada (blocker 6),
    // dihitung murni sebelum COM; state hanya berubah
    // sesudah Excel mengonfirmasi tutup.
    let candidates = {
        let pure = WorkbookTabs {
            tabs: lock_recover(workbook_registry())
                .iter()
                .map(|o| o.tab.clone())
                .collect(),
            active_path: lock_recover(active_tab_path()).clone(),
        };
        pure.neighbour_candidates(&path, |p| Path::new(p).is_file())
    };
    #[cfg(target_os = "windows")]
    {
        // HWND tab mati/pending tapi workbook yatim masih
        // hidup (crash/detached belum terdaftar): probe +
        // adopsi dulu, x benar-benar menutup workbook-nya
        // (blocker 2+7), bukan cuma menghapus tab sesi
        // sementara lock tertinggal.
        let mut close_hwnd = open_wb.hwnd;
        if close_hwnd == 0 || !embed_win::alive(close_hwnd) {
            match excel_com_probe_workbook(&open_wb.tab.path) {
                Ok(Some((hwnd, _, _))) => {
                    close_hwnd = hwnd;
                    registry_set_hwnd(&path, hwnd);
                }
                Ok(None) => {}
                Err(e) => {
                    return Err(format!(
                        "Deteksi workbook yatim gagal sebelum menutup tab {}: {e} Tab tetap tercatat; coba × lagi.",
                        open_wb.tab.name
                    ));
                }
            }
        }
        if close_hwnd != 0 && embed_win::alive(close_hwnd) {
            let mode = match save {
                None => "probe",
                Some(true) => "save",
                Some(false) => "discard",
            };
            let out =
                excel_com_close_workbook(close_hwnd, &open_wb.tab.path, mode)?;
            if save.is_none() && out.contains("saved=False") {
                let mut state = tabs_state(&format!(
                    "{} ada perubahan belum disimpan.",
                    open_wb.tab.name
                ));
                state.needs_confirm = true;
                state.confirm_path = open_wb.tab.path.clone();
                state.confirm_name = open_wb.tab.name.clone();
                return Ok(state);
            }
            let out = if save.is_none() {
                // Saved=True: tidak ada perubahan, tutup tanpa simpan.
                excel_com_close_workbook(
                    close_hwnd,
                    &open_wb.tab.path,
                    "discard",
                )?
            } else {
                out
            };
            if !out.contains("closed=1") {
                return Err(format!(
                    "Excel belum menutup {} ({out}). Tab tetap terbuka.",
                    open_wb.tab.name
                ));
            }
            embed_win::forget(close_hwnd);
        }
    }
    registry_remove(&path);
    {
        let mut guard = lock_recover(embed_state());
        if guard
            .as_ref()
            .map(|st| workbook_path_key(&st.path) == workbook_path_key(&path))
            .unwrap_or(false)
        {
            *guard = None;
        }
    }
    if was_active {
        *lock_recover(active_tab_path()) = candidates
            .first()
            .map(|t| t.path.clone())
            .unwrap_or_default();
    }
    persist_tabs(&app);
    audit(&app, "Excel", "excel_workbook_close", &open_wb.tab.rel,
          &format!("Tab workbook ditutup (save={save:?})"));
    let mut detail = format!("Tab {} ditutup.", open_wb.tab.name);
    if was_active && was_embedded {
        // Tetangga dibuka berurutan kanan->kiri sampai ada
        // yang berhasil (blocker 1 pola tutup-tetangga):
        // tetangga pertama gagal tidak mengunci UI di tab
        // aktif mati; semua gagal = aktif tetap kandidat
        // pertama dan klik tab aktif mencoba lagi.
        let mut opened = false;
        let mut last_err = String::new();
        for next_tab in &candidates {
            match xl_excel_embed_open_sync(
                app.clone(), next_tab.ws_id.clone(), next_tab.rel.clone(), rect,
            ) {
                Ok(_) => {
                    if !was_visible {
                        apply_hide(embed_state());
                    }
                    detail = format!("{detail} Tab {} aktif.", next_tab.name);
                    opened = true;
                    break;
                }
                Err(e) => {
                    last_err = format!("{}: {e}", next_tab.name);
                }
            }
        }
        if !opened {
            if let Some(first) = candidates.first() {
                detail = layperson_detail(
                    &format!(
                        "{detail} Tab tetangga belum bisa dibuka. Klik tab {} untuk mencoba lagi.",
                        first.name
                    ),
                    &last_err,
                );
            }
        }
    } else if was_active {
        // Detached/pending: x tidak tiba-tiba menempelkan
        // tetangga ke pane; aktif pindah saja, klik tab
        // yang menempelkan (blocker 2).
        if let Some(next_tab) = candidates.first() {
            detail = format!(
                "{detail} Tab {} jadi aktif (klik tab untuk menempelkan).",
                next_tab.name
            );
        }
    }
    Ok(tabs_state(&detail))
}

#[cfg(test)]
mod embed_tests {
    use super::*;
    #[test]
    fn workbook_tabs_session_serde_roundtrip() {
        let saved = WorkbookTabs {
            tabs: vec![WorkbookTab {
                ws_id: "ws1".into(),
                rel: "Stok.xlsx".into(),
                path: r"D:\Data\Stok.xlsx".into(),
                name: "Stok.xlsx".into(),
            }],
            active_path: r"D:\Data\Stok.xlsx".into(),
        };
        let json = serde_json::to_string(&saved).unwrap();
        let back: WorkbookTabs = serde_json::from_str(&json).unwrap();
        assert_eq!(back, saved);
        // Sesi lama/rusak parsial: default, bukan panic.
        let empty: WorkbookTabs = serde_json::from_str("{}").unwrap();
        assert!(empty.tabs.is_empty() && empty.active_path.is_empty());
    }

    #[test]
    fn veto2_marker_error_registration_decisions() {
        // V1 parse marker workbook: hanya marker |wb
        // sesudah Open yang boleh didaftarkan tab; marker
        // pra-Open instance/attach tidak pernah.
        assert_eq!(parse_com_marker_workbook("4242|1|wb"), Some(4242));
        assert_eq!(parse_com_marker_workbook("4242|0|wb"), Some(4242));
        assert_eq!(parse_com_marker_workbook("4242|1"), None,
            "marker pra-Open bukan window workbook target");
        assert_eq!(parse_com_marker_workbook("0|1|wb"), None);
        assert_eq!(parse_com_marker_workbook(""), None);
        assert_eq!(parse_com_marker_workbook("abc|1|wb"), None);
        // Alerts parse lama tetap jalan dengan field wb.
        assert_eq!(parse_com_marker("4242|1|wb"), (4242, Some(true)));
        // Propagasi lewat error: token khas saja, hwnd=
        // diag/cleanup lain tidak salah dibaca.
        assert_eq!(
            com_error_workbook_hwnd("timeout cleanup hwnd=111 lokanaWbHwnd=4242"),
            Some(4242)
        );
        assert_eq!(
            com_error_workbook_hwnd("gagal (lokanaWbHwnd=4242). lokanaFreshOpenError=1"),
            Some(4242)
        );
        assert_eq!(com_error_workbook_hwnd("timeout hwnd=111"), None);
        assert_eq!(com_error_workbook_hwnd("lokanaWbHwnd=0"), None);
        // Keputusan registrasi jalur error.
        assert_eq!(error_registration_action(4242, true, ""), "register-hide");
        assert_eq!(error_registration_action(4242, true, "detach"), "register-detach");
        assert_eq!(error_registration_action(4242, true, "close"), "register-hide");
        assert_eq!(error_registration_action(4242, false, ""), "none");
        assert_eq!(error_registration_action(0, true, ""), "none");
        // V3 keputusan glue exit.
        assert!(crate::embed_glue::glue_allowed_during_exit(false));
        assert!(!crate::embed_glue::glue_allowed_during_exit(true),
            "sesudah exit-restore glue tidak menempelkan lagi");
    }

    #[test]
    fn veto_pr27_blocker_decisions() {
        // Blocker 4: timeout close/orphan — hidden unsaved
        // tidak pernah WM_CLOSE, visible boleh sesudah
        // alerts pulih, hwnd tertempel/PID sama tidak disentuh.
        assert_eq!(
            orphan_timeout_action(111, 222, "XLMAIN", 10, 20, true, true, Some(true)),
            OrphanTimeoutAction::CloseVisible
        );
        assert_eq!(
            orphan_timeout_action(111, 222, "XLMAIN", 10, 20, false, false, Some(true)),
            OrphanTimeoutAction::ShowHidden,
            "hidden unsaved: tampilkan, jangan WM_CLOSE bypass dialog"
        );
        assert_eq!(
            orphan_timeout_action(222, 222, "XLMAIN", 10, 20, false, true, Some(true)),
            OrphanTimeoutAction::Leave
        );
        assert_eq!(
            orphan_timeout_action(111, 222, "XLMAIN", 20, 20, false, true, Some(true)),
            OrphanTimeoutAction::Leave,
            "instance tab yang sama tidak ditutup"
        );
        // Blocker 7: probe yatim parse.
        assert_eq!(
            parse_probe_output(
                "probeFound=1 wbWindowHwnd=4242 readOnly=False visible=False candidates=2 checked=1"
            ),
            Some((4242, false, false)),
            "tab hidden yatim terdeteksi sebelum glue"
        );
        assert_eq!(
            parse_probe_output(
                "probeFound=1 wbWindowHwnd=4242 readOnly=True visible=True candidates=1"
            ),
            Some((4242, true, true))
        );
        assert_eq!(parse_probe_output("probeFound=0 candidates=2"), None);
        assert_eq!(
            parse_probe_output("probeFound=1 wbWindowHwnd=0 readOnly=False"),
            None
        );
        // Blocker 3: Fresh attach instance tab existing,
        // aktif didahulukan; tanpa tab hidup = New-Object.
        let tabs = vec![
            (r"D:\A.xlsx".to_string(), 111, true),
            (r"D:\B.xlsx".to_string(), 222, true),
            (r"D:\C.xlsx".to_string(), 333, false),
        ];
        assert_eq!(fresh_attach_target(&tabs, r"D:\B.xlsx"), Some(222));
        assert_eq!(fresh_attach_target(&tabs, r"D:\C.xlsx"), Some(111),
            "aktif mati: tab hidup lain pemilik instance");
        assert_eq!(fresh_attach_target(&[], ""), None);
        assert_eq!(
            fresh_attach_target(&[(r"D:\A.xlsx".into(), 0, false)], ""),
            None,
            "belum ada instance: barulah New-Object pertama"
        );
        // Blocker 2: detached HWND hidup = re-glue/close COM,
        // bukan Fresh read-only / hapus tab saja.
        assert_eq!(detached_tab_action(true, 111, true), "re-glue");
        assert_eq!(detached_tab_action(false, 111, true), "switch");
        assert_eq!(detached_tab_action(true, 111, false), "fresh");
        assert_eq!(detached_tab_action(true, 0, false), "fresh");
    }

    #[test]
    fn embed_status_fallback_is_honest() {
        let s = embed_status_of(&None);
        assert!(!s.embedded && s.detail.contains("coba lagi"));
        // Teks Jessica: status awam + detail sesudah separator.
        let (lay, detail) = s.detail.split_once("|||LOKANA_DETAIL|||").unwrap();
        assert!(lay.contains("Excel belum tampil di dalam Lokana"));
        assert!(!lay.contains("embedded="));
        assert!(detail.contains("embedded=false"));
    }
}

/// Pratinjau diff edit file (save=false lokana_excel_edit):
/// baca saja, file tidak diubah, tanpa backup.
pub fn preview_edits_file(
    path: &Path,
    sheet_name: &str,
    edits: &[CellEdit],
) -> Result<Vec<CellDiff>, String> {
    diff_edits(path, sheet_name, edits)
}

/// Alasan file workbook dianggap SEDANG TERBUKA (edit file
/// di disk tidak aman): tab hidup di registry GUI, tab sesi
/// Lokana (excel-workbook-tabs.json, terlihat proses MCP),
/// atau file kunci pemilik Excel (~$nama.xlsx). Edit file
/// tertutup lewat lokana_excel_edit; workbook terbuka diedit
/// di Excel lalu lokana_excel_save. None = tertutup, aman.
pub fn workbook_open_reason(data_dir: &Path, target: &Path) -> Option<String> {
    let key = workbook_path_key(&target.to_string_lossy());
    let in_registry = lock_recover(workbook_registry())
        .iter()
        .any(|o| o.hwnd != 0 && workbook_path_key(&o.tab.path) == key);
    if in_registry {
        return Some("workbook sedang terbuka sebagai tab Lokana".into());
    }
    if let Ok(text) = std::fs::read_to_string(data_dir.join("excel-workbook-tabs.json")) {
        if let Ok(saved) = serde_json::from_str::<WorkbookTabs>(&text) {
            if saved.tabs.iter().any(|t| workbook_path_key(&t.path) == key) {
                return Some("workbook terdaftar sebagai tab sesi Lokana".into());
            }
        }
    }
    if let (Some(parent), Some(name)) = (target.parent(), target.file_name()) {
        let lock = parent.join(format!("~${}", name.to_string_lossy()));
        if lock.is_file() {
            return Some("file terkunci Excel (file pemilik ~$ ada, workbook terbuka di Excel)".into());
        }
    }
    None
}

/// Tolak tulis file (apply/restore/cleaning) bila workbook
/// sedang terbuka: menulis di bawah Excel hidup = perubahan
/// user di Excel menimpa/hilang senyap.
fn reject_if_workbook_open(app: &AppHandle, target: &Path) -> Result<(), String> {
    let Some(dir) = data_dir_of(app) else {
        return Err("app data dir tidak tersedia".into());
    };
    if let Some(reason) = workbook_open_reason(&dir, target) {
        return Err(format!(
            "Ditolak: {reason}. Tutup tab/workbook dulu, atau edit di Excel lalu simpan dari Excel."));
    }
    Ok(())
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
    reject_if_workbook_open(&app, &target)?;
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
    reject_if_workbook_open(&app, &target)?;
    let backup = backup_dir(&app, &ws.id)?.join(&backup_name);
    if !backup.is_file() {
        return Err("Backup tidak ditemukan.".into());
    }
    // Backup file saat ini dulu sebelum restore, supaya restore bisa dibatalkan.
    let backups = backup_dir(&app, &ws.id)?;
    let base = target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "workbook.xlsx".into());
    let pre_restore = backups.join(format!("{}__pre-restore__{}", now_ms(), base));
    std::fs::copy(&target, &pre_restore)
        .map_err(|e| format!("Restore dibatalkan: backup kondisi file saat ini gagal dibuat: {e}"))?;
    let parent = target.parent().ok_or("Folder file Excel tidak valid.")?;
    let tmp = parent.join(format!(".lokana-restore-{}-{base}", now_ms()));
    if let Err(e) = std::fs::copy(&backup, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Restore gagal menyiapkan file sementara: {e}"));
    }
    if let Err(e) = replace_file(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Restore gagal; file tujuan lama tetap dipertahankan: {e}"));
    }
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
    reject_if_workbook_open(&app, &target)?;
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
    if let Err(e) = reject_if_workbook_open(app, &target) {
        return format!("ERROR: {e}");
    }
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
    fn excel_range_cell_count_is_bounded_and_validated() {
        assert_eq!(excel_range_cell_count("A1"), Some(1));
        assert_eq!(excel_range_cell_count("$B$2:D4"), Some(9));
        assert_eq!(excel_range_cell_count("A1:Z20"), Some(520));
        assert_eq!(excel_range_cell_count("a1:b2"), Some(4));
        assert_eq!(excel_range_cell_count("XFD1048576"), Some(1));
        assert_eq!(excel_range_cell_count("D4:B2"), None);
        assert_eq!(excel_range_cell_count("A0"), None);
        assert_eq!(excel_range_cell_count("A1:B0"), None);
        assert_eq!(excel_range_cell_count("A1:B501"), Some(1002));
        assert_eq!(excel_range_cell_count("A1:B2:C3"), None);
        assert_eq!(excel_range_cell_count("A1:bad!"), None);
        assert_eq!(excel_range_cell_count("A1:1048577"), None);
        assert_eq!(excel_range_cell_count("A1:ZZZZZZZZZZZZZZZZZZZZ1"), None);
    }

    #[test]
    fn active_excel_range_enforces_exact_500_cell_limit() {
        assert_eq!(validate_excel_active_range("A1:J50").unwrap(), 500);
        assert!(validate_excel_active_range("A1:J51").unwrap_err().contains("500 cell"));
        assert!(validate_excel_active_range("").is_err());
        assert!(validate_excel_active_range("A1,Sheet2!B2").is_err());
        assert!(validate_excel_active_range("A1:ZZZZZZZZZZZZZZZZZZZZ1").is_err());
    }

    #[test]
    fn replace_file_replaces_existing_destination_without_delete_gap() {
        let dir = temp_dir("replace-existing");
        let src = dir.join("replacement.tmp");
        let dest = dir.join("workbook.xlsx");
        std::fs::write(&src, b"new contents").unwrap();
        std::fs::write(&dest, b"old contents").unwrap();

        replace_file(&src, &dest).expect("replace existing destination");

        assert_eq!(std::fs::read(&dest).unwrap(), b"new contents");
        assert!(!src.exists(), "temporary source should be moved");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_file_failure_preserves_existing_destination() {
        let dir = temp_dir("replace-failure");
        let missing = dir.join("missing.tmp");
        let dest = dir.join("workbook.xlsx");
        std::fs::write(&dest, b"old contents").unwrap();

        assert!(replace_file(&missing, &dest).is_err());
        assert_eq!(std::fs::read(&dest).unwrap(), b"old contents");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_store_fail_closed_quarantine() {
        let dir = temp_dir("corrupt-store");
        std::fs::write(dir.join("workspaces.json"), "{rusak").unwrap();
        let store = load_store_at(&dir);
        assert!(store.stopped, "store rusak = STOP aktif, bukan default kosong");
        assert!(store.workspaces.is_empty());
        let quarantined: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt-"))
            .collect();
        assert_eq!(quarantined.len(), 1, "data rusak dikarantina, tidak dihapus");
        assert_eq!(std::fs::read_to_string(quarantined[0].path()).unwrap(), "{rusak");
        // Load berikutnya (file aktif hilang, marker lebih baru)
        // tetap fail-closed sampai save sehat.
        assert!(load_store_at(&dir).stopped);
        save_store_at(&dir, &Store::default()).unwrap();
        // Marker kini lebih lama dari file aktif sehat.
        std::thread::sleep(std::time::Duration::from_millis(5));
        save_store_at(&dir, &Store::default()).unwrap();
        assert!(!load_store_at(&dir).stopped);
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
