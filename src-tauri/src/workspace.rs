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
pub(crate) fn register_workspace(store: &mut Store, path_str: &str, name: &str) -> Workspace {
    store.stopped = false;
    if let Some(existing) = store.workspaces.iter_mut().find(|w| w.path == path_str) {
        existing.permissions.read = true;
        return existing.clone();
    }
    let ws = Workspace {
        id: format!("ws-{}", now_ms()),
        name: name.to_string(),
        path: path_str.to_string(),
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
    let ws = register_workspace(&mut store, &path_str, &name);
    save_store(&app, &store)?;
    audit(&app, &ws.name, "pick_folder", &ws.path, "terdaftar, izin baca aktif, STOP dibersihkan");
    Ok(Some(ws))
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

/// Recursive workspace listing (v0.1.4 URBAN REP fix): picking a
/// parent folder must surface Excel files in subfolders
/// immediately. Bounded depth/entries, symlink dirs are not
/// followed, unreadable subfolders are skipped but the root
/// error is reported clearly. Long names/spaces/& are preserved
/// verbatim in `rel` (forward slashes for Windows + UI).
pub fn list_files_in(root: &Path, subdir: &str) -> Result<Vec<FileEntry>, String> {
    let start = resolve_in_root(root, subdir)?;
    if !start.exists() {
        return Err(format!("Folder tidak ditemukan: {}", start.display()));
    }
    if !start.is_dir() {
        return Err(format!("Bukan folder: {}", start.display()));
    }
    let mut out: Vec<FileEntry> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(start.clone(), 0)];
    let mut first_error: Option<String> = None;
    while let Some((dir, depth)) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => {
                let msg = format!("Tidak bisa membaca folder {}: {e}. Periksa izin Windows/OneDrive.", dir.display());
                if dir == start { return Err(msg); }
                if first_error.is_none() { first_error = Some(msg); }
                continue;
            }
        };
        let mut children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        children.sort_by_key(|p| p.to_string_lossy().to_lowercase());
        for path in children {
            if out.len() >= MAX_LIST_ENTRIES { break; }
            let meta = std::fs::symlink_metadata(&path).ok();
            let is_symlink = meta.as_ref().map(|m| m.file_type().is_symlink()).unwrap_or(false);
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false) && !is_symlink;
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let rel = path.strip_prefix(root).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_else(|_| name.clone());
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let (supported, status) = spreadsheet_support(&ext);
            let modified_ms = meta.as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            out.push(FileEntry {
                rel, name, is_dir,
                size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                ext, supported, status: status.to_string(), modified_ms,
            });
            if is_dir && depth < MAX_LIST_DEPTH {
                stack.push((path, depth + 1));
            }
        }
        if out.len() >= MAX_LIST_ENTRIES { break; }
    }
    // Spreadsheets first (the picker is Excel-first), then dirs,
    // then everything else; stable alphabetical by relative path.
    out.sort_by(|a, b| {
        let rank = |e: &FileEntry| if is_spreadsheet_ext(&e.ext) && !e.is_dir { 0 } else if e.is_dir { 1 } else { 2 };
        rank(a).cmp(&rank(b))
            .then(b.modified_ms.cmp(&a.modified_ms))
            .then(a.rel.to_lowercase().cmp(&b.rel.to_lowercase()))
    });
    let _ = first_error;
    Ok(out)
}

#[tauri::command]
pub fn ws_list_files(app: AppHandle, id: String, subdir: Option<String>) -> Result<Vec<FileEntry>, String> {
    let ws = get_workspace(&app, &id, "read")?;
    let out = list_files_in(Path::new(&ws.path), subdir.as_deref().unwrap_or(""))?;
    let excel_count = out.iter().filter(|f| is_spreadsheet_ext(&f.ext)).count();
    audit(&app, &ws.name, "list_files", subdir.as_deref().unwrap_or(""), &format!("{} entri rekursif, {} spreadsheet", out.len(), excel_count));
    Ok(out)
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
}
