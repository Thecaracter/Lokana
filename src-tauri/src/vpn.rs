// Lokana VPN (v0.3.19-21): integrasi WireGuard resmi.
//
// Keputusan keamanan: Lokana TIDAK membundel driver/kernel VPN
// sendiri dan TIDAK berpura-pura menjadi VPN. Engine-nya adalah
// WireGuard for Windows resmi yang terpasang di PC user
// (open source, driver WireGuardNT). Lokana hanya:
//   1. mengimpor file .conf WireGuard (mis. Proton VPN Free
//      server Eropa) lewat dialog file,
//   2. memvalidasi config (full-tunnel + DNS wajib, script
//      PreUp/PostUp dkk. ditolak),
//   3. menyimpannya terenkripsi DPAPI format .conf.dpapi resmi
//      WireGuard (CryptProtectData LocalMachine, deskripsi =
//      nama tunnel) — private key tidak pernah tampil di UI,
//      tidak pernah masuk log/config export,
//   4. menyalakan/mematikan tunnel service resmi lewat UAC
//      (wireguard /installtunnelservice | /uninstalltunnelservice).
//
// Kill switch: config wajib AllowedIPs 0.0.0.0/0 + ::/0. Dengan
// satu peer /0, WireGuard for Windows memasang firewall rules
// yang memblokir trafik di luar tunnel selama tunnel hidup.
// DNS wajib ada di config supaya resolver ikut tunnel.
// Klaim jujur: belum terbukti aman sebelum tes IP/DNS leak di
// PC user; UI menyediakannya, bukan mengklaimnya.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::Manager;

pub const TUNNEL_NAME: &str = "lokana-vpn";
const SERVICE_NAME: &str = "WireGuardTunnel$lokana-vpn";
const MAX_CONF_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VpnMeta {
    pub label: String,
    pub endpoint: String,
    pub dns: String,
    pub country_hint: String,
    pub public_key_fingerprint: String,
    pub imported_at: u64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct VpnStatus {
    pub wireguard_installed: bool,
    pub wireguard_path: String,
    pub config_imported: bool,
    pub connected: bool,
    pub service_state: String,
    pub label: String,
    pub endpoint: String,
    pub dns: String,
    pub country_hint: String,
    pub public_key_fingerprint: String,
    pub latest_handshake: String,
    pub transfer: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct VpnIpCheck {
    pub ip: String,
    pub country: String,
    pub country_code: String,
    pub city: String,
    pub org: String,
}

fn vpn_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("vpn");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn conf_dpapi_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(vpn_dir(app)?.join(format!("{TUNNEL_NAME}.conf.dpapi")))
}

fn meta_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(vpn_dir(app)?.join("vpn-meta.json"))
}

fn read_meta(app: &tauri::AppHandle) -> Option<VpnMeta> {
    let text = std::fs::read_to_string(meta_path(app).ok()?).ok()?;
    serde_json::from_str(&text).ok()
}

fn wireguard_exe() -> Option<PathBuf> {
    for var in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(var) {
            let p = PathBuf::from(base).join("WireGuard").join("wireguard.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn wg_exe() -> Option<PathBuf> {
    wireguard_exe().and_then(|p| {
        let wg = p.with_file_name("wg.exe");
        if wg.is_file() { Some(wg) } else { None }
    })
}

pub struct ValidatedConf {
    pub canonical: String,
    pub endpoint: String,
    pub dns: String,
    pub public_key_fingerprint: String,
}

/// Validasi config WireGuard full-tunnel lalu serialisasi ulang
/// kanonik dari field whitelist saja. File asli TIDAK pernah
/// diteruskan ke tunnel service SYSTEM.
pub fn validate_conf(text: &str) -> Result<ValidatedConf, String> {
    if text.len() > MAX_CONF_BYTES {
        return Err("File config terlalu besar (maks 64 KB).".into());
    }
    let mut section = String::new();
    let mut interfaces = 0usize;
    let mut peers = 0usize;
    let mut private_key = String::new();
    let mut address = String::new();
    let mut dns = String::new();
    let mut public_key = String::new();
    let mut endpoint = String::new();
    let mut allowed = String::new();
    let mut preshared_key = String::new();
    let mut mtu = String::new();
    let mut keepalive = String::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            match section.as_str() {
                "interface" => interfaces += 1,
                "peer" => peers += 1,
                other => return Err(format!("Section [{other}] tidak dikenal.")),
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err("Baris config tidak valid (tanpa '=').".into());
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim().to_string();
        if !seen.insert(format!("{section}.{key}")) {
            return Err(format!("Kunci '{key}' ganda — ditolak."));
        }
        // Script hook = eksekusi perintah sebagai SYSTEM oleh
        // tunnel service. Selalu tolak, tanpa pengecualian.
        if matches!(
            key.as_str(),
            "preup" | "postup" | "predown" | "postdown" | "table" | "saveconfig"
            | "listenport"
        ) {
            return Err(format!(
                "Config memuat '{key}' (script/route manual) — ditolak demi keamanan."
            ));
        }
        match (section.as_str(), key.as_str()) {
            ("interface", "privatekey") => private_key = val,
            ("interface", "address") => address = val,
            ("interface", "dns") => dns = val,
            ("interface", "mtu") => mtu = val,
            ("peer", "publickey") => public_key = val,
            ("peer", "presharedkey") => preshared_key = val,
            ("peer", "endpoint") => endpoint = val,
            ("peer", "allowedips") => allowed = val,
            ("peer", "persistentkeepalive") => keepalive = val,
            _ => {
                return Err(format!(
                    "Kunci '{key}' di section [{section}] tidak dikenal — ditolak."
                ))
            }
        }
    }
    if interfaces != 1 {
        return Err("Config harus punya tepat satu [Interface].".into());
    }
    if peers != 1 {
        return Err("Config harus punya tepat satu [Peer] (full-tunnel satu server).".into());
    }
    if !valid_wg_key(&private_key) {
        return Err("PrivateKey tidak valid.".into());
    }
    if !valid_wg_key(&public_key) {
        return Err("PublicKey server tidak valid.".into());
    }
    if !valid_address_list(&address) {
        return Err("Address tunnel tidak valid.".into());
    }
    if !preshared_key.is_empty() && !valid_wg_key(&preshared_key) {
        return Err("PresharedKey tidak valid.".into());
    }
    if !mtu.is_empty()
        && !mtu.parse::<u16>().map(|m| (576..=9000).contains(&m)).unwrap_or(false)
    {
        return Err("MTU tidak valid.".into());
    }
    if !keepalive.is_empty()
        && !keepalive.parse::<u16>().map(|k| k <= 3600).unwrap_or(false)
    {
        return Err("PersistentKeepalive tidak valid.".into());
    }
    if !valid_tunnel_dns(&dns) {
        return Err(
            "DNS harus alamat privat di dalam tunnel (Proton: 10.2.0.1) — DNS publik/luar tunnel ditolak.".into(),
        );
    }
    let allowed_set: Vec<&str> = allowed.split(',').map(|s| s.trim()).collect();
    if !allowed_set.contains(&"0.0.0.0/0") || !allowed_set.contains(&"::/0") {
        return Err(
            "AllowedIPs harus 0.0.0.0/0 dan ::/0 (full-tunnel + kill switch).".into(),
        );
    }
    if !valid_endpoint(&endpoint) {
        return Err("Endpoint server tidak valid.".into());
    }
    let mut canonical = format!(
        "[Interface]\nPrivateKey = {private_key}\nAddress = {address}\nDNS = {dns}\n"
    );
    if !mtu.is_empty() {
        canonical.push_str(&format!("MTU = {mtu}\n"));
    }
    canonical.push_str(&format!(
        "\n[Peer]\nPublicKey = {public_key}\n"
    ));
    if !preshared_key.is_empty() {
        canonical.push_str(&format!("PresharedKey = {preshared_key}\n"));
    }
    canonical.push_str(&format!(
        "AllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = {endpoint}\n"
    ));
    if !keepalive.is_empty() {
        canonical.push_str(&format!("PersistentKeepalive = {keepalive}\n"));
    }
    Ok(ValidatedConf {
        canonical,
        endpoint,
        dns,
        public_key_fingerprint: fingerprint(&public_key),
    })
}

fn fingerprint(public_key: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(public_key.as_bytes());
    hash[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn valid_address_list(s: &str) -> bool {
    !s.is_empty()
        && s.split(',').all(|part| {
            let part = part.trim();
            let Some((ip, prefix)) = part.rsplit_once('/') else {
                return false;
            };
            let Ok(prefix) = prefix.parse::<u8>() else {
                return false;
            };
            match ip.parse::<std::net::IpAddr>() {
                Ok(std::net::IpAddr::V4(_)) => prefix <= 32,
                Ok(std::net::IpAddr::V6(_)) => prefix <= 128,
                Err(_) => false,
            }
        })
}

fn valid_tunnel_dns(s: &str) -> bool {
    !s.is_empty()
        && s.split(',').all(|part| {
            match part.trim().parse::<std::net::IpAddr>() {
                Ok(std::net::IpAddr::V4(ip)) => ip.is_private(),
                Ok(std::net::IpAddr::V6(ip)) => {
                    ip.is_unique_local() || ip.is_unicast_link_local()
                }
                Err(_) => false,
            }
        })
}

fn valid_wg_key(s: &str) -> bool {
    // Kunci WireGuard: 32 byte base64 = 44 karakter, padding '='.
    s.len() == 44
        && s.ends_with('=')
        && crate::b64_decode(s).map(|b| b.len() == 32).unwrap_or(false)
}

fn valid_endpoint(s: &str) -> bool {
    let Some((host, port)) = s.rsplit_once(':') else {
        return false;
    };
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'))
        && port.trim().parse::<u16>().map(|p| p > 0).unwrap_or(false)
}

/// Tebak negara dari nama file Proton, mis.
/// "protonvpn-nl-free-12.conf" -> "NL (Belanda)".
pub fn country_hint_from_name(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    for (code, label) in [
        ("nl", "NL — Belanda"),
        ("ro", "RO — Rumania"),
        ("pl", "PL — Polandia"),
        ("no", "NO — Norwegia"),
        ("ch", "CH — Swiss"),
        ("de", "DE — Jerman"),
        ("fr", "FR — Prancis"),
        ("se", "SE — Swedia"),
        ("es", "ES — Spanyol"),
        ("it", "IT — Italia"),
        ("gb", "GB — Inggris"),
        ("uk", "UK — Inggris"),
        ("us", "US — Amerika Serikat"),
        ("jp", "JP — Jepang"),
        ("sg", "SG — Singapura"),
        ("ca", "CA — Kanada"),
        ("mx", "MX — Meksiko"),
    ] {
        let needle1 = format!("-{code}-");
        let needle2 = format!("-{code}.");
        let needle3 = format!("_{code}_");
        if lower.contains(&needle1) || lower.contains(&needle2) || lower.contains(&needle3) {
            return label.to_string();
        }
    }
    String::new()
}

/// Enkripsi format .conf.dpapi resmi WireGuard:
/// CryptProtectData(bytes, "lokana-vpn") scope LocalMachine,
/// supaya tunnel service (Local System) bisa membacanya.
#[cfg(windows)]
fn dpapi_protect_wireguard(data: &[u8]) -> Result<Vec<u8>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_LOCAL_MACHINE, CRYPTPROTECT_UI_FORBIDDEN,
        CRYPT_INTEGER_BLOB,
    };
    let descr: Vec<u16> = TUNNEL_NAME.encode_utf16().chain([0]).collect();
    unsafe {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        CryptProtectData(
            &in_blob,
            PCWSTR(descr.as_ptr()),
            None,
            None,
            None,
            CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| e.to_string())?;
        let out =
            std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out_blob.pbData as *mut core::ffi::c_void)));
        Ok(out)
    }
}

#[cfg(not(windows))]
fn dpapi_protect_wireguard(_data: &[u8]) -> Result<Vec<u8>, String> {
    Err("VPN WireGuard Lokana hanya untuk Windows.".into())
}

fn service_state() -> String {
    #[cfg(windows)]
    {
        if let Ok(out) = crate::hidden_cmd::hidden_command("sc.exe")
            .args(["query", SERVICE_NAME])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let t = line.trim();
                if t.starts_with("STATE") {
                    if t.contains("RUNNING") {
                        return "RUNNING".into();
                    }
                    if t.contains("STOPPED") {
                        return "STOPPED".into();
                    }
                    if t.contains("START_PENDING") {
                        return "START_PENDING".into();
                    }
                    if t.contains("STOP_PENDING") {
                        return "STOP_PENDING".into();
                    }
                    return t.to_string();
                }
            }
        }
    }
    "NOT_INSTALLED".into()
}

fn wg_show_field(field: &str) -> String {
    let Some(wg) = wg_exe() else {
        return String::new();
    };
    let Ok(out) = crate::hidden_cmd::hidden_command(wg)
        .args(["show", TUNNEL_NAME])
        .output()
    else {
        return String::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix(field) {
            return rest.trim().trim_start_matches(':').trim().to_string();
        }
    }
    String::new()
}

fn other_tunnel_running() -> bool {
    #[cfg(windows)]
    {
        if let Ok(out) = crate::hidden_cmd::hidden_command("sc.exe")
            .args(["query", "type=", "service", "state=", "all"])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut current = String::new();
            for line in text.lines() {
                let t = line.trim();
                if let Some(name) = t.strip_prefix("SERVICE_NAME:") {
                    current = name.trim().to_string();
                } else if t.starts_with("STATE") && t.contains("RUNNING") {
                    if current.starts_with("WireGuardTunnel$")
                        && current != SERVICE_NAME
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[tauri::command]
pub fn vpn_status(app: tauri::AppHandle) -> VpnStatus {
    let exe = wireguard_exe();
    let meta = read_meta(&app);
    let imported = conf_dpapi_path(&app).map(|p| p.is_file()).unwrap_or(false);
    let state = service_state();
    let connected = state == "RUNNING";
    VpnStatus {
        wireguard_installed: exe.is_some(),
        wireguard_path: exe.map(|p| p.display().to_string()).unwrap_or_default(),
        config_imported: imported,
        connected,
        service_state: state,
        label: meta.as_ref().map(|m| m.label.clone()).unwrap_or_default(),
        endpoint: meta.as_ref().map(|m| m.endpoint.clone()).unwrap_or_default(),
        dns: meta.as_ref().map(|m| m.dns.clone()).unwrap_or_default(),
        country_hint: meta
            .as_ref()
            .map(|m| m.country_hint.clone())
            .unwrap_or_default(),
        public_key_fingerprint: meta
            .as_ref()
            .map(|m| m.public_key_fingerprint.clone())
            .unwrap_or_default(),
        latest_handshake: if connected {
            wg_show_field("latest handshake")
        } else {
            String::new()
        },
        transfer: if connected {
            wg_show_field("transfer")
        } else {
            String::new()
        },
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VpnCandidate {
    pub file_name: String,
    pub country_hint: String,
    pub endpoint: String,
    pub public_key_fingerprint: String,
    pub modified_at: u64,
}

/// Cari file .conf valid di folder Downloads (hanya level atas).
/// Dipanggil hanya saat user klik tombol cari otomatis; isi
/// file divalidasi di Rust, private key tidak ke UI.
#[tauri::command]
pub fn vpn_find_downloads(app: tauri::AppHandle) -> Result<Vec<VpnCandidate>, String> {
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let entries = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file()
            || path.extension().and_then(|e| e.to_str()).map(|e| !e.eq_ignore_ascii_case("conf")).unwrap_or(true)
        {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        if bytes.len() > MAX_CONF_BYTES { continue; }
        let Ok(text) = String::from_utf8(bytes) else { continue };
        let Ok(validated) = validate_conf(&text) else { continue };
        let file_name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let modified_at = entry.metadata().and_then(|m| m.modified()).ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs()).unwrap_or(0);
        out.push(VpnCandidate {
            country_hint: country_hint_from_name(&file_name),
            file_name,
            endpoint: validated.endpoint,
            public_key_fingerprint: validated.public_key_fingerprint,
            modified_at,
        });
    }
    out.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    out.truncate(10);
    Ok(out)
}

#[tauri::command]
pub fn vpn_import_download(app: tauri::AppHandle, file_name: String) -> Result<VpnStatus, String> {
    // Hanya nama file polos di Downloads, bukan path bebas.
    if file_name.contains(['/', '\\']) || !file_name.to_ascii_lowercase().ends_with(".conf") {
        return Err("Nama file config tidak valid.".into());
    }
    let path = app.path().download_dir().map_err(|e| e.to_string())?.join(&file_name);
    import_conf_path(&app, &path)
}

#[tauri::command]
pub fn vpn_import_config(app: tauri::AppHandle) -> Result<Option<VpnStatus>, String> {
    if service_state() != "NOT_INSTALLED" {
        return Err("Putuskan VPN dulu sebelum mengganti config.".into());
    }
    let Some(path) = rfd::FileDialog::new()
        .add_filter("WireGuard config", &["conf"])
        .pick_file()
    else {
        return Ok(None);
    };
    Ok(Some(import_conf_path(&app, &path)?))
}

fn import_conf_path(app: &tauri::AppHandle, path: &std::path::Path) -> Result<VpnStatus, String> {
    if service_state() != "NOT_INSTALLED" {
        return Err("Putuskan VPN dulu sebelum mengganti config.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_CONF_BYTES {
        return Err("File config terlalu besar (maks 64 KB).".into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "File config bukan teks UTF-8.".to_string())?;
    let validated = validate_conf(&text)?;
    let endpoint = validated.endpoint.clone();
    let dns = validated.dns.clone();
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "config.conf".into());
    let encrypted = dpapi_protect_wireguard(validated.canonical.as_bytes())?;
    let dest = conf_dpapi_path(app)?;
    let tmp = dest.with_extension("dpapi.tmp");
    std::fs::write(&tmp, &encrypted).map_err(|e| e.to_string())?;
    // Windows: rename menimpa tujuan bisa gagal; hapus dulu.
    let _ = std::fs::remove_file(&dest);
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    let meta = VpnMeta {
        label: file_name.clone(),
        endpoint,
        dns,
        country_hint: country_hint_from_name(&file_name),
        public_key_fingerprint: validated.public_key_fingerprint.clone(),
        imported_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };
    let meta_text = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
    std::fs::write(meta_path(app)?, meta_text).map_err(|e| e.to_string())?;
    Ok(vpn_status(app.clone()))
}

fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Jalankan wireguard.exe elevated (UAC) dan tunggu selesai.
/// Argumen hanya path tetap dari Lokana, bukan input bebas.
fn run_wireguard_elevated(args: &[String]) -> Result<(), String> {
    let exe = wireguard_exe().ok_or(
        "WireGuard resmi belum terpasang. Pasang dulu dari wireguard.com/install.".to_string(),
    )?;
    let arg_list = args
        .iter()
        .map(|a| ps_single_quote(a))
        .collect::<Vec<_>>()
        .join(",");
    let script = format!(
        "$ErrorActionPreference='Stop'; $sig = Get-AuthenticodeSignature -FilePath {}; if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'WireGuard') {{ exit 1260 }}; try {{ $p = Start-Process -FilePath {} -ArgumentList @({}) -Verb RunAs -WindowStyle Hidden -Wait -PassThru; exit $p.ExitCode }} catch {{ exit 1223 }}",
        ps_single_quote(&exe.display().to_string()),
        ps_single_quote(&exe.display().to_string()),
        arg_list
    );
    let out = crate::hidden_cmd::hidden_command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .output()
        .map_err(|e| e.to_string())?;
    let code = out.status.code().unwrap_or(-1);
    if code == 1260 {
        return Err("Tanda tangan digital wireguard.exe tidak valid/bukan WireGuard — dibatalkan.".into());
    }
    if code == 1223 {
        return Err("UAC dibatalkan — VPN tidak diubah.".into());
    }
    if code != 0 {
        return Err(format!(
            "WireGuard gagal (exit code {code}). Pastikan WireGuard resmi terpasang dan config valid."
        ));
    }
    Ok(())
}

#[tauri::command]
pub fn vpn_connect(app: tauri::AppHandle) -> Result<VpnStatus, String> {
    let conf = conf_dpapi_path(&app)?;
    if !conf.is_file() {
        return Err("Belum ada config VPN. Impor file .conf Proton dulu.".into());
    }
    if read_meta(&app).is_none() {
        return Err("Metadata config VPN tidak ada — impor ulang config.".into());
    }
    if service_state() == "RUNNING" {
        return Ok(vpn_status(app));
    }
    if other_tunnel_running() {
        return Err("Tunnel WireGuard lain sedang aktif. Putuskan dulu supaya route/kill switch tidak bentrok.".into());
    }
    // Service lama (stopped) dibersihkan dulu supaya config
    // terbaru yang dipakai; keduanya dalam satu UAC bila perlu.
    if service_state() != "NOT_INSTALLED" {
        run_wireguard_elevated(&[
            "/uninstalltunnelservice".into(),
            TUNNEL_NAME.into(),
        ])?;
    }
    run_wireguard_elevated(&[
        "/installtunnelservice".into(),
        conf.display().to_string(),
    ])?;
    // Beri service waktu naik sebelum status dibaca UI.
    for _ in 0..20 {
        if service_state() == "RUNNING" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let status = vpn_status(app);
    if !status.connected {
        return Err(
            "Tunnel service belum RUNNING. Cek aplikasi WireGuard untuk error config/server."
                .into(),
        );
    }
    Ok(status)
}

#[tauri::command]
pub fn vpn_disconnect(app: tauri::AppHandle) -> Result<VpnStatus, String> {
    if service_state() != "NOT_INSTALLED" && read_meta(&app).is_none() {
        return Err("Service lokana-vpn ada tetapi bukan tercatat milik Lokana — tidak dihapus demi keamanan.".into());
    }
    if service_state() == "NOT_INSTALLED" {
        return Ok(vpn_status(app));
    }
    run_wireguard_elevated(&["/uninstalltunnelservice".into(), TUNNEL_NAME.into()])?;
    for _ in 0..20 {
        if service_state() == "NOT_INSTALLED" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Ok(vpn_status(app))
}

#[tauri::command]
pub fn vpn_delete_config(app: tauri::AppHandle) -> Result<VpnStatus, String> {
    if service_state() != "NOT_INSTALLED" {
        return Err("Putuskan VPN dulu sebelum menghapus config.".into());
    }
    let _ = std::fs::remove_file(conf_dpapi_path(&app)?);
    let _ = std::fs::remove_file(meta_path(&app)?);
    Ok(vpn_status(app))
}

/// Cek IP publik + negara lewat ipapi.co. HANYA saat user klik
/// tombolnya; request-nya sendiri lewat tunnel bila VPN hidup,
/// jadi hasilnya bukti negara keluar yang sebenarnya.
#[tauri::command]
pub fn vpn_check_ip() -> Result<VpnIpCheck, String> {
    let script = "$ErrorActionPreference='Stop'; $r = Invoke-RestMethod -Uri 'https://ipapi.co/json/' -TimeoutSec 12; [pscustomobject]@{ip=$r.ip;country=$r.country_name;country_code=$r.country_code;city=$r.city;org=$r.org} | ConvertTo-Json -Compress";
    let out = crate::hidden_cmd::hidden_command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Gagal cek IP publik — periksa koneksi/VPN lalu coba lagi.".into());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let v: serde_json::Value =
        serde_json::from_str(text.trim()).map_err(|_| "Respons cek IP tidak valid.".to_string())?;
    let get = |k: &str| {
        v.get(k)
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string()
    };
    Ok(VpnIpCheck {
        ip: get("ip"),
        country: get("country"),
        country_code: get("country_code"),
        city: get("city"),
        org: get("org"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good_conf() -> String {
        // Kunci contoh 32 byte nol base64 — bukan kunci asli.
        let key = crate::b64_encode(&[7u8; 32]);
        format!(
            "[Interface]\nPrivateKey = {key}\nAddress = 10.2.0.2/32\nDNS = 10.2.0.1\n\n[Peer]\nPublicKey = {key}\nAllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = nl-free-01.protonvpn.net:51820\nPersistentKeepalive = 25\n"
        )
    }

    #[test]
    fn conf_proton_full_tunnel_valid() {
        let v = validate_conf(&good_conf()).unwrap();
        assert!(v.endpoint.contains("protonvpn"));
        assert_eq!(v.dns, "10.2.0.1");
        assert!(v.canonical.contains("AllowedIPs = 0.0.0.0/0, ::/0"));
        assert!(!v.public_key_fingerprint.is_empty());
    }

    #[test]
    fn conf_script_ditolak() {
        let bad = good_conf().replace(
            "DNS = 10.2.0.1",
            "DNS = 10.2.0.1\nPostUp = calc.exe",
        );
        assert!(validate_conf(&bad).is_err());
    }

    #[test]
    fn conf_tanpa_dns_ditolak() {
        let bad = good_conf().replace("DNS = 10.2.0.1\n", "");
        assert!(validate_conf(&bad).is_err());
    }

    #[test]
    fn conf_split_tunnel_ditolak() {
        let bad = good_conf().replace("0.0.0.0/0, ::/0", "10.0.0.0/8");
        assert!(validate_conf(&bad).is_err());
    }

    #[test]
    fn conf_kunci_rusak_ditolak() {
        let bad = good_conf().replace("PrivateKey = ", "PrivateKey = rusak");
        assert!(validate_conf(&bad).is_err());
    }

    #[test]
    fn negara_dari_nama_file() {
        assert!(country_hint_from_name("protonvpn-nl-free-12.conf").contains("Belanda"));
        assert!(country_hint_from_name("protonvpn-ch-free-3.conf").contains("Swiss"));
        assert_eq!(country_hint_from_name("config.conf"), "");
    }

    #[test]
    fn endpoint_validasi() {
        assert!(valid_endpoint("nl-free-01.protonvpn.net:51820"));
        assert!(!valid_endpoint("tanpa-port"));
        assert!(!valid_endpoint("host:0"));
        assert!(!valid_endpoint("host jahat:51820"));
    }
}
