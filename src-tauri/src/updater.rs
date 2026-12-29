//! In-app updater (v0.1.6): official Tauri updater plugin,
//! driven only from Rust commands. The webview can trigger
//! check/download/install but can never supply a URL,
//! signature, endpoint, or bytes — Rust owns the state
//! machine and the plugin verifies the minisign signature
//! against the public key compiled into tauri.conf.json
//! before any installer runs.

use serde::Serialize;
use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Clone, Serialize)]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub version: String,
    pub body: String,
    pub date: String,
    pub target: String,
    pub arch: String,
}

#[derive(Clone, Serialize)]
struct Progress {
    phase: String,
    downloaded: u64,
    total: u64,
    percent: f64,
    speed_bps: u64,
    eta_secs: u64,
    message: String,
}

struct Pending {
    update: Arc<Update>,
    bytes: Option<Vec<u8>>,
}

struct Inner {
    pending: Option<Pending>,
    downloading: bool,
    // Naik tiap download mulai / cancel: completion task lama
    // tidak boleh menimpa state sesudah cancel/check baru.
    generation: u64,
    paused: bool,
    abort: Option<tauri::async_runtime::JoinHandle<()>>,
    last_error: String,
    log: Vec<String>,
}

fn inner() -> &'static Mutex<Inner> {
    static INNER: OnceLock<Mutex<Inner>> = OnceLock::new();
    INNER.get_or_init(|| {
        Mutex::new(Inner {
            pending: None,
            downloading: false,
            generation: 0,
            paused: false,
            abort: None,
            last_error: String::new(),
            log: Vec::new(),
        })
    })
}

fn arch_token() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86" => "x86",
        _ => "x64",
    }
}

fn log_line(app: &AppHandle, line: &str) {
    {
        let mut g = inner().lock().unwrap();
        g.log.push(line.to_string());
        if g.log.len() > 80 {
            let excess = g.log.len() - 80;
            g.log.drain(0..excess);
        }
    }
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("update.log"))
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

fn emit(app: &AppHandle, phase: &str, downloaded: u64, total: u64, speed: u64, message: &str) {
    let percent = if total > 0 {
        (downloaded as f64 / total as f64 * 100.0).min(100.0)
    } else {
        0.0
    };
    let eta = if speed > 0 && total > downloaded {
        (total - downloaded) / speed
    } else {
        0
    };
    let _ = app.emit_to(
        crate::UI_LABEL,
        "update-progress",
        Progress {
            phase: phase.to_string(),
            downloaded,
            total,
            percent,
            speed_bps: speed,
            eta_secs: eta,
            message: message.to_string(),
        },
    );
}

/// Asset arch must match this build; wrong-arch installers
/// are refused in update_check. Byte integrity is the
/// plugin's minisign signature verification (download/install).
pub fn arch_matches(asset_name: &str, arch: &str) -> bool {
    let n = asset_name.to_lowercase();
    n.contains(&format!("_{arch}-setup"))
}


#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<UpdateInfo, String> {
    // Cek baru saat download berjalan dulu menimpa pending
    // (bytes=None) lalu completion menimpa balik: state akhir
    // tergantung balapan. Tolak; UI memakai hasil cek terakhir.
    if inner().lock().unwrap().downloading {
        return Err("Unduhan update sedang berjalan.".into());
    }
    let current = app.package_info().version.to_string();
    log_line(&app, &format!("check from v{current}"));
    let updater = app
        .updater_builder()
        .restart_after_install(true)
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|_| "Pemeriksa update tidak bisa disiapkan. Coba lagi.".to_string())?;
    // latest.json bisa sesaat tidak tersedia (rilis sedang
    // disiapkan) atau koneksi putus: coba 3x sebelum gagal.
    let mut check_result = updater.check().await;
    for attempt in 1..3 {
        if check_result.is_ok() { break; }
        log_line(&app, &format!("check retry {attempt}"));
        let _ = tauri::async_runtime::spawn_blocking(|| {
            std::thread::sleep(std::time::Duration::from_secs(2));
        }).await;
        check_result = updater.check().await;
    }
    match check_result {
        Ok(Some(update)) => {
            if !arch_matches(update.download_url.path(), arch_token()) {
                let msg = format!("Update ditolak: installer bukan untuk arsitektur {}.", arch_token());
                log_line(&app, &msg);
                inner().lock().unwrap().last_error = msg.clone();
                return Err(msg);
            }
            let info = UpdateInfo {
                available: true,
                current_version: current,
                version: update.version.clone(),
                body: update.body.clone().unwrap_or_default(),
                date: update
                    .date
                    .map(|d| d.to_string())
                    .unwrap_or_default(),
                target: update.target.clone(),
                arch: arch_token().to_string(),
            };
            log_line(&app, &format!("available v{} target {}", info.version, info.target));
            let mut g = inner().lock().unwrap();
            g.pending = Some(Pending { update: Arc::new(update), bytes: None });
            g.paused = false;
            g.last_error.clear();
            Ok(info)
        }
        Ok(None) => {
            log_line(&app, "already latest");
            Ok(UpdateInfo {
                available: false,
                current_version: current.clone(),
                version: current,
                body: String::new(),
                date: String::new(),
                target: String::new(),
                arch: arch_token().to_string(),
            })
        }
        Err(e) => {
            // Detail teknis hanya ke log; pengguna membaca
            // bahasa manusia.
            log_line(&app, &format!("check failed: {e}"));
            let msg = "Tidak bisa memeriksa update sekarang. Periksa koneksi internet/VPN, lalu tekan Cek update lagi.".to_string();
            inner().lock().unwrap().last_error = msg.clone();
            Err(msg)
        }
    }
}

#[tauri::command]
pub fn update_download(app: AppHandle) -> Result<(), String> {
    let pending = {
        let mut g = inner().lock().unwrap();
        if g.downloading {
            return Err("Unduhan update sudah berjalan.".into());
        }
        let update = match g.pending.as_mut() {
            Some(p) => {
                p.bytes = None;
                p.update.clone()
            }
            None => return Err("Update belum terkonfirmasi. Tekan Cek update dulu, lalu coba lagi.".into()),
        };
        g.downloading = true;
        g.paused = false;
        g.generation += 1;
        (update, g.generation)
    };
    let (pending, generation) = pending;
    let update = pending;
    let version = update.version.clone();
    log_line(&app, &format!("download v{version} started"));
    emit(&app, "downloading", 0, 0, 0, "Mengunduh update di latar belakang…");
    let app2 = app.clone();
    let handle = tauri::async_runtime::spawn(async move {
        let started = Instant::now();
        let mut downloaded: u64 = 0;
        let mut last_emit = Instant::now();
        let app_cb = app2.clone();
        let result = update
            .download(
                move |chunk, total| {
                    downloaded += chunk as u64;
                    if last_emit.elapsed().as_millis() >= 200 {
                        last_emit = Instant::now();
                        let secs = started.elapsed().as_secs_f64().max(0.001);
                        let speed = (downloaded as f64 / secs) as u64;
                        emit(
                            &app_cb,
                            "downloading",
                            downloaded,
                            total.unwrap_or(0),
                            speed,
                            "Mengunduh update di latar belakang…",
                        );
                    }
                },
                || {},
            )
            .await;
        match result {
            Ok(bytes) => {
                // download() Ok = signature verified by plugin.
                let size = bytes.len() as u64;
                log_line(&app2, &format!("download v{version} verified {size} bytes"));
                let mut g = inner().lock().unwrap();
                if g.generation != generation {
                    // Sudah di-cancel / diganti download baru:
                    // hasil lama tidak boleh menghidupkan ready.
                    return;
                }
                g.downloading = false;
                g.abort = None;
                g.pending = Some(Pending { update, bytes: Some(bytes) });
                drop(g);
                emit(&app2, "ready", size, size, 0,
                     "Update terunduh dan tanda tangannya terverifikasi. Siap dipasang.");
            }
            Err(e) => {
                {
                    let g = inner().lock().unwrap();
                    if g.generation != generation {
                        return;
                    }
                }
                let paused = inner().lock().unwrap().paused;
                if !paused { log_line(&app2, &format!("download failed: {e}")); }
                let msg = if paused {
                    "Unduhan dijeda. Lanjutkan untuk mengunduh ulang dari awal.".to_string()
                } else {
                    "Unduhan update gagal. Periksa koneksi lalu coba lagi; versi lama tetap dipakai.".to_string()
                };
                log_line(&app2, &msg);
                let mut g = inner().lock().unwrap();
                g.downloading = false;
                g.abort = None;
                g.last_error = msg.clone();
                // Keep the Update so retry/continue works.
                g.pending = Some(Pending { update, bytes: None });
                drop(g);
                emit(&app2, if paused { "paused" } else { "error" }, 0, 0, 0, &msg);
            }
        }
    });
    inner().lock().unwrap().abort = Some(handle);
    Ok(())
}

#[tauri::command]
pub fn update_cancel(app: AppHandle, pause: bool) -> Result<(), String> {
    let mut g = inner().lock().unwrap();
    if !g.downloading {
        return Err("Tidak ada unduhan update yang berjalan.".into());
    }
    g.paused = pause;
    g.downloading = false;
    g.generation += 1;
    if let Some(p) = g.pending.as_mut() {
        p.bytes = None;
    }
    if let Some(handle) = g.abort.take() {
        handle.abort();
    }
    drop(g);
    log_line(&app, if pause { "download paused by user" } else { "download cancelled by user" });
    emit(&app, if pause { "paused" } else { "cancelled" }, 0, 0, 0,
         if pause { "Unduhan dijeda." } else { "Unduhan dibatalkan. Versi lama tetap dipakai." });
    Ok(())
}

fn backup_user_data(app: &AppHandle) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dest = dir.join(format!("update-backup-{stamp}"));
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    for name in ["config.json", "workspaces.json", "notifications.json"] {
        let src = dir.join(name);
        if src.is_file() {
            // Error copy tidak boleh ditelan lalu log mengklaim
            // backup sukses.
            std::fs::copy(&src, dest.join(name))
                .map_err(|e| format!("backup {name} gagal: {e}"))?;
        }
    }
    Ok(dest.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn update_install(app: AppHandle) -> Result<(), String> {
    let pending = {
        let mut g = inner().lock().unwrap();
        if g.downloading {
            return Err("Tunggu unduhan selesai dulu.".into());
        }
        g.pending.take()
    };
    let (update, bytes) = match pending {
        Some(Pending { update, bytes: Some(bytes) }) => (update, bytes),
        other => {
            // Install tanpa download terverifikasi ditolak, tapi
            // pending dikembalikan supaya tombol Unduh tetap bisa
            // memakai hasil cek yang sama.
            if let Some(p) = other {
                inner().lock().unwrap().pending = Some(p);
            }
            return Err("Update belum terunduh/terverifikasi. Unduh dulu.".into());
        }
    };
    // Re-verify immediately before install (bytes could only
    // come from the plugin, but the check is cheap).
    if let Err(e) = update.verify(&bytes) {
        let msg = format!("Verifikasi tanda tangan gagal: {e}. Update tidak dipasang.");
        log_line(&app, &msg);
        let mut g = inner().lock().unwrap();
        g.last_error = msg.clone();
        // Kembalikan pending: dulu take() membuangnya sehingga
        // satu verify gagal memaksa unduh ulang dari nol.
        g.pending = Some(Pending { update, bytes: Some(bytes) });
        drop(g);
        emit(&app, "error", 0, 0, 0, &msg);
        return Err(msg);
    }
    match backup_user_data(&app) {
        Ok(path) => log_line(&app, &format!("pre-update backup: {path}")),
        Err(e) => log_line(&app, &format!("pre-update backup failed: {e}")),
    }
    if let Some(window) = app.get_window("main") {
        crate::save_window_state(&app, &window);
    }
    log_line(&app, &format!("install v{} (passive, restart after)", update.version));
    emit(&app, "installing", bytes.len() as u64, bytes.len() as u64, 0,
         "Memasang update… Lokana akan tertutup lalu terbuka lagi otomatis.");
    // Windows: spawns NSIS passive installer, exits this
    // process, installer relaunches the new version. Data,
    // logins, workspace and settings live in app-data and
    // are untouched (no uninstall step).
    match update.install(&bytes) {
        Ok(()) => Ok(()),
        Err(e) => {
            let msg = format!("Pemasangan gagal: {e}. Versi lama tetap dipakai.");
            log_line(&app, &msg);
            let mut g = inner().lock().unwrap();
            g.last_error = msg.clone();
            g.pending = Some(Pending { update, bytes: Some(bytes) });
            drop(g);
            emit(&app, "error", 0, 0, 0, &msg);
            Err(msg)
        }
    }
}

#[tauri::command]
pub fn update_status() -> serde_json::Value {
    let g = inner().lock().unwrap();
    serde_json::json!({
        "downloading": g.downloading,
        "paused": g.paused,
        "ready": g.pending.as_ref().map(|p| p.bytes.is_some()).unwrap_or(false),
        "version": g.pending.as_ref().map(|p| p.update.version.clone()).unwrap_or_default(),
        "last_error": g.last_error,
        "log": g.log,
        "arch": arch_token(),
    })
}

#[cfg(test)]
mod tests {
    use super::arch_matches;

    #[test]
    fn wrong_arch_asset_refused() {
        assert!(arch_matches("Lokana_0.1.6_x64-setup.exe", "x64"));
        assert!(!arch_matches("Lokana_0.1.6_arm64-setup.exe", "x64"));
        assert!(!arch_matches("Lokana_0.1.6_x86-setup.exe", "arm64"));
    }

}
