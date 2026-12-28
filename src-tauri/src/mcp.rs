// Lokana MCP Server dasar (stdio, JSON-RPC 2.0).
//
// Keamanan:
// - Default MATI. User menyalakan dari Muse side panel.
// - Client wajib mengirim env LOKANA_MCP_TOKEN yang cocok dengan token
//   lokal di app data dir. Token bisa dirotasi dari panel.
// - Tool baca + draft bebas token saja. Tool tulis (workspace_create_file,
//   excel_apply_edit, workspace_delete_file ke trash) wajib izin folder
//   per operasi + STOP mati + token + audit + consent eksplisit user di
//   GUI untuk SETIAP panggilan. MCP stdio adalah proses terpisah dari
//   GUI, jadi consent lewat antrean file di data_dir/mcp-consent/:
//   MCP menulis request JSON lalu poll decision maks 120 detik
//   (override test: env LOKANA_MCP_CONSENT_TIMEOUT_MS). Timeout/deny =
//   tidak dieksekusi. Request sekali pakai, decision terikat id+hash
//   args, yang kedaluwarsa ditolak. Tidak ada kirim pesan/bypass login.
// - stdout khusus protokol; log/diagnostik ke stderr.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

pub const MODERN_VERSION: &str = "2026-07-28";
pub const LEGACY_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
pub const PROTOCOL_VERSIONS: [&str; 5] = [MODERN_VERSION, "2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_NOTIFICATIONS: usize = 50;
const MAX_TEXT: usize = 12_000;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct McpConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub token: String,
}

pub fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join("mcp.json")
}

pub fn load_config(data_dir: &Path) -> McpConfig {
    let path = config_path(data_dir);
    match std::fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<McpConfig>(&text) {
            Ok(cfg) => cfg,
            Err(_) => {
                // Rusak = MCP mati (fail-closed) + karantina,
                // token lama tidak tertimpa senyap.
                crate::workspace::quarantine_corrupt(&path);
                McpConfig::default()
            }
        },
        Err(_) => McpConfig::default(),
    }
}

pub fn save_config(data_dir: &Path, cfg: &McpConfig) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let tmp = data_dir.join("mcp.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    { let dest = config_path(data_dir); if dest.exists() { let _ = std::fs::remove_file(&dest); } std::fs::rename(&tmp, &dest).map_err(|e| e.to_string()) }
}

pub fn new_token() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = Sha256::new();
    h.update(nanos.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.update(b"lokana-mcp-v1");
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn ensure_token(data_dir: &Path) -> Result<McpConfig, String> {
    let mut cfg = load_config(data_dir);
    if cfg.token.trim().is_empty() {
        cfg.token = new_token();
        save_config(data_dir, &cfg)?;
    }
    Ok(cfg)
}

/// App data dir tanpa Tauri AppHandle (proses MCP stdio terpisah).
/// Urutan: LOKANA_DATA_DIR, lalu folder identifier Tauri per OS.
pub fn resolve_data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("LOKANA_DATA_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(d);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("id.lokana.desktop");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library/Application Support/id.lokana.desktop");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("id.lokana.desktop");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/id.lokana.desktop");
    }
    PathBuf::from(".lokana-data")
}

fn authorized(data_dir: &Path, env_token: Option<&str>) -> Result<(), String> {
    let cfg = load_config(data_dir);
    if !cfg.enabled {
        return Err("MCP Lokana mati. Nyalakan dulu di Muse side panel Lokana.".into());
    }
    let supplied = env_token.unwrap_or("");
    if cfg.token.is_empty() || supplied.is_empty() || supplied != cfg.token {
        return Err("Token MCP tidak cocok. Salin konfigurasi terbaru dari Muse side panel.".into());
    }
    Ok(())
}

// ---------------- Consent GUI file-based untuk tool tulis ----------------
//
// Protokol antrean di data_dir/mcp-consent/:
// - req-<id>.json      ditulis MCP: ConsentRequest status "pending".
// - decision-<id>.json ditulis GUI (decide_consent): {id, args_hash,
//                      approve, decided_ms}.
// MCP poll decision sampai expires_ms. Sekali pakai: MCP menghapus
// kedua file setelah decision dibaca / timeout / STOP. Decision yang
// id atau args_hash-nya tidak cocok ditolak (anti replay/tamper);
// eksekusi memakai args asli di memori MCP, bukan args dari file.

pub const DEFAULT_CONSENT_TIMEOUT_MS: u64 = 120_000;
const MAX_CREATE_CONTENT_BYTES: usize = 256 * 1024;
const MAX_EXCEL_EDITS: usize = 100;
const MAX_CELL_VALUE_CHARS: usize = 2_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConsentRequest {
    pub id: String,
    pub tool: String,
    /// Ringkasan eksak yang ditampilkan GUI ke user sebelum approve.
    pub summary: String,
    pub args: Value,
    /// SHA-256 hex dari tool + args kanonik; decision terikat ke ini.
    pub args_hash: String,
    pub created_ms: u64,
    pub expires_ms: u64,
    pub status: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ConsentDecision {
    id: String,
    args_hash: String,
    approve: bool,
    decided_ms: u64,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn consent_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("mcp-consent")
}

/// Timeout consent: default 120 detik, override env untuk test
/// (LOKANA_MCP_CONSENT_TIMEOUT_MS, dijepit 100 ms..10 menit).
pub fn consent_timeout_ms() -> u64 {
    std::env::var("LOKANA_MCP_CONSENT_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|v| v.clamp(100, 600_000))
        .unwrap_or(DEFAULT_CONSENT_TIMEOUT_MS)
}

fn valid_consent_id(id: &str) -> bool {
    id.len() == 64 && id.chars().all(|c| c.is_ascii_hexdigit())
}

fn consent_request_path(data_dir: &Path, id: &str) -> PathBuf {
    consent_dir(data_dir).join(format!("req-{id}.json"))
}

fn consent_decision_path(data_dir: &Path, id: &str) -> PathBuf {
    consent_dir(data_dir).join(format!("decision-{id}.json"))
}

fn args_hash(tool: &str, args: &Value) -> String {
    // serde_json Map tanpa preserve_order = BTreeMap (kunci terurut),
    // jadi serialisasi ini kanonik untuk args yang sama.
    let canonical = serde_json::to_string(args).unwrap_or_default();
    let mut h = Sha256::new();
    h.update(tool.as_bytes());
    h.update(b"\n");
    h.update(canonical.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn new_consent_id(hash: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = Sha256::new();
    h.update(nanos.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.update(COUNTER.fetch_add(1, Ordering::SeqCst).to_le_bytes());
    h.update(hash.as_bytes());
    h.update(b"lokana-mcp-consent-v1");
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Tulis JSON atomik + create-new: file tujuan tidak boleh sudah ada
/// (hard_link gagal bila ada), jadi decision tidak bisa ditimpa/replay.
fn atomic_write_new_json(path: &Path, value: &Value) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().ok_or("Folder consent tidak valid.")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(
        ".tmp-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let linked = std::fs::hard_link(&tmp, path);
    let _ = std::fs::remove_file(&tmp);
    linked.map_err(|e| format!("Gagal menulis {}: {e}", path.display()))
}

fn read_consent_request(path: &Path) -> Option<ConsentRequest> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

/// API GUI: daftar consent yang menunggu keputusan user (pending,
/// belum kedaluwarsa, belum ada decision), urut terlama dulu.
/// GUI poll ini (mis. tiap 1 detik) lalu tampilkan `summary`.
pub fn list_pending_consents(data_dir: &Path) -> Vec<ConsentRequest> {
    let now = now_ms();
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(consent_dir(data_dir)) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("req-") || !name.ends_with(".json") {
                continue;
            }
            if let Some(req) = read_consent_request(&entry.path()) {
                if req.status == "pending"
                    && req.expires_ms > now
                    && valid_consent_id(&req.id)
                    && !consent_decision_path(data_dir, &req.id).exists()
                {
                    out.push(req);
                }
            }
        }
    }
    out.sort_by_key(|r| r.created_ms);
    out
}

/// API GUI: catat keputusan user untuk satu consent. Menolak id tidak
/// dikenal, request kedaluwarsa, atau yang sudah diputuskan (sekali
/// pakai). Decision terikat id + args_hash dari request.
pub fn decide_consent(data_dir: &Path, id: &str, approve: bool) -> Result<(), String> {
    if !valid_consent_id(id) {
        return Err("ID consent tidak valid.".into());
    }
    let req_path = consent_request_path(data_dir, id);
    let req = read_consent_request(&req_path)
        .ok_or("Request consent tidak ditemukan (sudah selesai/kedaluwarsa).")?;
    if req.id != id || req.status != "pending" {
        return Err("Request consent tidak valid.".into());
    }
    if req.expires_ms <= now_ms() {
        let _ = std::fs::remove_file(&req_path);
        crate::workspace::audit_at(
            data_dir,
            "MCP",
            &format!("consent:{}", req.tool),
            &req.id[..8],
            "expired",
        );
        return Err("Request consent sudah kedaluwarsa; minta client mengulang panggilan.".into());
    }
    let decision = ConsentDecision {
        id: id.to_string(),
        args_hash: req.args_hash.clone(),
        approve,
        decided_ms: now_ms(),
    };
    atomic_write_new_json(
        &consent_decision_path(data_dir, id),
        &serde_json::to_value(&decision).map_err(|e| e.to_string())?,
    )
    .map_err(|_| "Consent ini sudah diputuskan.".to_string())?;
    crate::workspace::audit_at(
        data_dir,
        "MCP",
        &format!("consent:{}", req.tool),
        &req.id[..8],
        if approve { "approved" } else { "denied" },
    );
    Ok(())
}

/// API GUI/maintenance: hapus request kedaluwarsa (+ decision-nya)
/// dan decision yatim tanpa request. Mengembalikan jumlah file
/// request yang dibersihkan. Aman dipanggil berkala dari GUI.
pub fn cleanup_expired_consents(data_dir: &Path) -> usize {
    let now = now_ms();
    let dir = consent_dir(data_dir);
    let mut removed = 0;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("req-") && name.ends_with(".json") {
                let expired = read_consent_request(&entry.path())
                    .map(|r| r.expires_ms <= now || r.status != "pending")
                    .unwrap_or(true);
                if expired {
                    if let Some(id) = name
                        .strip_prefix("req-")
                        .and_then(|s| s.strip_suffix(".json"))
                    {
                        let _ = std::fs::remove_file(consent_decision_path(data_dir, id));
                    }
                    if std::fs::remove_file(entry.path()).is_ok() {
                        removed += 1;
                    }
                }
            }
        }
    }
    // Decision yatim (request sudah dikonsumsi MCP / race timeout).
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(id) = name
                .strip_prefix("decision-")
                .and_then(|s| s.strip_suffix(".json"))
            {
                if !consent_request_path(data_dir, id).exists() {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
    removed
}

/// Minta consent: tulis request, poll decision sampai timeout.
/// Ok(id) hanya bila user approve sebelum kedaluwarsa dan STOP tidak
/// aktif. Deny/timeout/STOP/hash tidak cocok = Err, tidak dieksekusi.
fn request_consent(
    data_dir: &Path,
    tool: &str,
    summary: &str,
    args: &Value,
    audit_target: &str,
    timeout_ms: u64,
) -> Result<String, String> {
    // STOP workspace + STOP AI dicek sebelum consent diminta.
    if crate::ai_control::stop_active(data_dir)
        && crate::ai_control::stop_blocks(tool, true) {
        crate::workspace::audit_at(data_dir, "MCP", &format!("consent:{tool}"), audit_target, "ai-stop");
        return Err("STOP AI aktif: tidak dieksekusi. Resume manual dari panel AI Lokana.".into());
    }
    if crate::workspace::load_store_at(data_dir).stopped {
        crate::workspace::audit_at(data_dir, "MCP", &format!("consent:{tool}"), audit_target, "stop");
        return Err("STOP aktif: semua akses workspace dihentikan. Tekan Lanjutkan untuk membuka lagi.".into());
    }
    let hash = args_hash(tool, args);
    let id = new_consent_id(&hash);
    let created = now_ms();
    let req = ConsentRequest {
        id: id.clone(),
        tool: tool.to_string(),
        summary: summary.to_string(),
        args: args.clone(),
        args_hash: hash.clone(),
        created_ms: created,
        expires_ms: created + timeout_ms,
        status: "pending".into(),
    };
    atomic_write_new_json(
        &consent_request_path(data_dir, &id),
        &serde_json::to_value(&req).map_err(|e| e.to_string())?,
    )?;
    crate::workspace::audit_at(
        data_dir,
        "MCP",
        &format!("consent:{tool}"),
        audit_target,
        &format!("requested {}", &id[..8]),
    );

    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
    let decision_path = consent_decision_path(data_dir, &id);
    let request_path = consent_request_path(data_dir, &id);
    loop {
        if let Ok(raw) = std::fs::read_to_string(&decision_path) {
            if let Ok(decision) = serde_json::from_str::<ConsentDecision>(&raw) {
                // Sekali pakai: kedua file dihapus apa pun hasilnya.
                let _ = std::fs::remove_file(&decision_path);
                let _ = std::fs::remove_file(&request_path);
                if decision.id != id || decision.args_hash != hash {
                    crate::workspace::audit_at(data_dir, "MCP", &format!("consent:{tool}"), audit_target, "hash-mismatch");
                    return Err("Decision consent tidak cocok dengan request (id/hash); dibatalkan demi keamanan.".into());
                }
                if now_ms() > req.expires_ms {
                    crate::workspace::audit_at(data_dir, "MCP", &format!("consent:{tool}"), audit_target, "expired");
                    return Err("Consent kedaluwarsa sebelum dieksekusi; tidak dieksekusi.".into());
                }
                if decision.approve {
                    // STOP yang dinyalakan sesudah approve tidak
                    // boleh kalah oleh consent yang sudah keluar.
                    if crate::ai_control::stop_blocks(tool, crate::ai_control::stop_active(data_dir)) {
                        crate::workspace::audit_at(data_dir, "MCP", &format!("consent:{tool}"), audit_target, "ai-stop-after-approve");
                        return Err("STOP AI aktif sesudah consent; tidak dieksekusi.".into());
                    }
                    crate::workspace::audit_at(data_dir, "MCP", &format!("consent:{tool}"), audit_target, &format!("approved {}", &id[..8]));
                    return Ok(id);
                }
                crate::workspace::audit_at(data_dir, "MCP", &format!("consent:{tool}"), audit_target, &format!("denied {}", &id[..8]));
                return Err("Consent ditolak user di GUI Lokana; tidak dieksekusi.".into());
            }
            // Decision belum terbaca utuh: lanjut poll sampai timeout.
        }
        if crate::ai_control::stop_blocks(tool, crate::ai_control::stop_active(data_dir)) {
            let _ = std::fs::remove_file(&request_path);
            crate::workspace::audit_at(data_dir, "MCP", &format!("consent:{tool}"), audit_target, "ai-stop");
            return Err("STOP AI aktif saat menunggu consent; tidak dieksekusi.".into());
        }
        if crate::workspace::load_store_at(data_dir).stopped {
            let _ = std::fs::remove_file(&request_path);
            crate::workspace::audit_at(data_dir, "MCP", &format!("consent:{tool}"), audit_target, "stop");
            return Err("STOP aktif saat menunggu consent; tidak dieksekusi.".into());
        }
        if std::time::Instant::now() >= deadline {
            let _ = std::fs::remove_file(&request_path);
            crate::workspace::audit_at(data_dir, "MCP", &format!("consent:{tool}"), audit_target, &format!("timeout {}", &id[..8]));
            return Err(format!(
                "Consent timeout ({} detik) tanpa keputusan user di GUI Lokana; tidak dieksekusi.",
                timeout_ms / 1000
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Tool MCP lama (non-parity) yang diiklankan tools/list.
pub const LEGACY_TOOLS: [&str; 10] = [
    "notifications_list", "workspace_list", "workspace_list_files",
    "excel_read_range", "excel_summarize", "reply_draft",
    "token_estimate", "workspace_create_file", "excel_apply_edit",
    "workspace_delete_file",
];
/// Whitelist tools/call = persis tools/list: legacy di atas +
/// registry parity lokana_* yang sama dengan yang diiklankan.
/// (Dulu known-list tools/call tidak memuat lokana_* sama
/// sekali: parity terdaftar tapi setiap call ditolak; alias
/// tersembunyi excel_audit sebaliknya bisa dipanggil tanpa
/// terdaftar.)
pub fn is_listed_tool(name: &str) -> bool {
    LEGACY_TOOLS.contains(&name) || crate::ai_control::tool_def(name).is_some()
}

pub fn tools_list() -> Value {
    let mut tools = json!([
        {"name":"notifications_list","description":"Baca notifikasi terbaru yang tercatat Lokana. Read-only, maks 50.","inputSchema":{"type":"object","properties":{"limit":{"type":"integer","minimum":1,"maximum":50},"service_id":{"type":"string"}},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"workspace_list","description":"Daftar workspace berizin dan izin CRUD-nya. Path folder tidak diekspos.","inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"workspace_list_files","description":"Daftar file di workspace berizin read.","inputSchema":{"type":"object","properties":{"workspace_id":{"type":"string"},"subdir":{"type":"string"}},"required":["workspace_id"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"excel_read_range","description":"Baca range Excel .xlsx di workspace berizin read. Maks 100 baris x 30 kolom.","inputSchema":{"type":"object","properties":{"workspace_id":{"type":"string"},"path":{"type":"string"},"sheet":{"type":"string"},"range":{"type":"string"}},"required":["workspace_id","path"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"excel_summarize","description":"Ringkasan lokal Excel dan analisis admin kongsi dasar.","inputSchema":{"type":"object","properties":{"workspace_id":{"type":"string"},"path":{"type":"string"}},"required":["workspace_id","path"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"reply_draft","description":"Buat draft balasan saja. Tidak mengirim pesan; user wajib meninjau dan mengonfirmasi di Lokana.","inputSchema":{"type":"object","properties":{"service":{"type":"string"},"contact":{"type":"string"},"context":{"type":"string"},"tone":{"type":"string","enum":["ramah","singkat","formal"]}},"required":["service","contact","context"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"token_estimate","description":"Estimasi kasar token teks untuk perencanaan budget.","inputSchema":{"type":"object","properties":{"text":{"type":"string"}},"required":["text"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"workspace_create_file","description":"Buat file teks baru di workspace berizin create. WAJIB consent eksplisit user di GUI Lokana per panggilan (timeout 120 detik = batal). Tidak menimpa file lama.","inputSchema":{"type":"object","properties":{"workspace_id":{"type":"string"},"path":{"type":"string"},"content":{"type":"string"}},"required":["workspace_id","path","content"],"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":false,"idempotentHint":false,"openWorldHint":false}},
        {"name":"excel_apply_edit","description":"Edit cell file Excel .xlsx TERTUTUP di workspace berizin edit (backup otomatis). save=true/absen tulis+save file, save=false pratinjau diff saja. Workbook terbuka di Excel/Lokana ditolak. WAJIB consent eksplisit user di GUI Lokana per panggilan (timeout 120 detik = batal).","inputSchema":{"type":"object","properties":{"workspace_id":{"type":"string"},"path":{"type":"string"},"sheet":{"type":"string"},"save":{"type":"boolean"},"edits":{"type":"array","minItems":1,"maxItems":100,"items":{"type":"object","properties":{"cell":{"type":"string"},"value":{"type":"string"}},"required":["cell","value"],"additionalProperties":false}}},"required":["workspace_id","path","sheet","edits"],"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":true,"idempotentHint":false,"openWorldHint":false}},
        {"name":"workspace_delete_file","description":"Pindah file ke trash Lokana (bisa dipulihkan, bukan hapus permanen) di workspace berizin delete. WAJIB consent eksplisit user di GUI Lokana per panggilan (timeout 120 detik = batal).","inputSchema":{"type":"object","properties":{"workspace_id":{"type":"string"},"path":{"type":"string"}},"required":["workspace_id","path"],"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":true,"idempotentHint":false,"openWorldHint":false}}
    ]);
    if let Some(arr) = tools.as_array_mut() {
        arr.extend(crate::ai_control::mcp_tools());
    }
    tools
}

fn result(id: Value, value: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":value})
}
fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
fn text_result(id: Value, text: String, is_error: bool) -> Value {
    let text: String = text.chars().take(MAX_TEXT).collect();
    result(id, json!({"content":[{"type":"text","text":text}],"isError":is_error}))
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty())
}

fn notifications(data_dir: &Path, args: &Value) -> String {
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(20)
        .clamp(1, MAX_NOTIFICATIONS as u64) as usize;
    let service = arg_str(args, "service_id");
    let raw = std::fs::read_to_string(data_dir.join("notifications.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
        .unwrap_or_default();
    let mut items: Vec<Value> = raw
        .into_iter()
        .rev()
        .filter(|n| {
            service.is_none()
                || n.get("service_id").and_then(|v| v.as_str()) == service
        })
        .take(limit)
        .map(|n| {
            json!({
                "service_id": n.get("service_id").cloned().unwrap_or(Value::Null),
                "title": n.get("title").cloned().unwrap_or(Value::Null),
                "body": n.get("body").cloned().unwrap_or(Value::Null),
                "at_ms": n.get("at_ms").cloned().unwrap_or(Value::Null)
            })
        })
        .collect();
    items.reverse();
    serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
}

fn reply_draft(args: &Value) -> Result<String, String> {
    let service = arg_str(args, "service").ok_or("service wajib diisi")?;
    let contact = arg_str(args, "contact").ok_or("contact wajib diisi")?;
    let context = arg_str(args, "context").ok_or("context wajib diisi")?;
    let tone = arg_str(args, "tone").unwrap_or("ramah");
    let opener = match tone {
        "singkat" => format!("Halo {contact},"),
        "formal" => format!("Selamat pagi/siang Bapak/Ibu {contact},"),
        _ => format!("Halo {contact}, terima kasih sudah menghubungi kami."),
    };
    Ok(format!(
        "DRAFT — BELUM DIKIRIM\nLayanan: {service}\nTujuan: {contact}\n\n{opener}\nTerkait pesan Anda: \"{}\"\nKami cek dulu ya, nanti kami kabari lagi secepatnya.\n\nCatatan safeguard: periksa label akun, nama kontak, dan isi draft di Lokana sebelum mengirim.",
        context.chars().take(500).collect::<String>()
    ))
}

// ---------------- Tool tulis (consent wajib) ----------------

fn truncate_chars(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        out.push('…');
    }
    out
}

fn parse_create_args(args: &Value) -> Result<(String, String, String), String> {
    let id = arg_str(args, "workspace_id").ok_or("workspace_id wajib diisi")?.to_string();
    let path = arg_str(args, "path").ok_or("path wajib diisi")?.to_string();
    let content = args
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or("content wajib string (boleh kosong)")?
        .to_string();
    if content.len() > MAX_CREATE_CONTENT_BYTES {
        return Err(format!(
            "content terlalu besar: {} byte (maks {} byte).",
            content.len(),
            MAX_CREATE_CONTENT_BYTES
        ));
    }
    Ok((id, path, content))
}

fn parse_delete_args(args: &Value) -> Result<(String, String), String> {
    let id = arg_str(args, "workspace_id").ok_or("workspace_id wajib diisi")?.to_string();
    let path = arg_str(args, "path").ok_or("path wajib diisi")?.to_string();
    Ok((id, path))
}

fn parse_excel_args(
    args: &Value,
) -> Result<(String, String, String, Vec<crate::workspace::CellEdit>), String> {
    let id = arg_str(args, "workspace_id").ok_or("workspace_id wajib diisi")?.to_string();
    let path = arg_str(args, "path").ok_or("path wajib diisi")?.to_string();
    let sheet = arg_str(args, "sheet").ok_or("sheet wajib diisi")?.to_string();
    let raw = args
        .get("edits")
        .and_then(|v| v.as_array())
        .ok_or("edits wajib array {cell, value}")?;
    if raw.is_empty() || raw.len() > MAX_EXCEL_EDITS {
        return Err(format!("edits harus 1..={MAX_EXCEL_EDITS} cell per panggilan."));
    }
    let mut edits = Vec::new();
    for item in raw {
        let cell = item
            .get("cell")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or("setiap edit wajib cell string")?;
        crate::workspace::parse_cell_ref(cell)?;
        let value = item
            .get("value")
            .and_then(|v| v.as_str())
            .ok_or("setiap edit wajib value string")?;
        if value.chars().count() > MAX_CELL_VALUE_CHARS {
            return Err(format!("value cell {cell} terlalu panjang (maks {MAX_CELL_VALUE_CHARS} karakter)."));
        }
        edits.push(crate::workspace::CellEdit {
            cell: cell.trim().to_uppercase(),
            value: value.to_string(),
        });
    }
    Ok((id, path, sheet, edits))
}

/// Validasi pra-consent (izin folder + STOP + anti-traversal + target
/// masuk akal) dan susun summary eksak untuk GUI. Panggilan tidak
/// valid tidak pernah memunculkan prompt consent.
fn validate_write(data_dir: &Path, name: &str, args: &Value) -> Result<String, String> {
    match name {
        "workspace_create_file" => {
            let (id, path, content) = parse_create_args(args)?;
            let ws = crate::workspace::get_workspace_at(data_dir, &id, "create")?;
            let target = crate::workspace::resolve_in_root(Path::new(&ws.path), &path)?;
            if target.exists() {
                return Err("File sudah ada; create tidak menimpa file lama.".into());
            }
            Ok(format!(
                "Buat file baru\nTool: workspace_create_file\nWorkspace: {} ({})\nPath: {}\nUkuran konten: {} byte\nPreview konten:\n{}",
                ws.name,
                ws.id,
                path,
                content.len(),
                truncate_chars(&content, 500)
            ))
        }
        "excel_apply_edit" => {
            let (id, path, sheet, edits) = parse_excel_args(args)?;
            let ws = crate::workspace::get_workspace_at(data_dir, &id, "edit")?;
            let target = crate::workspace::resolve_in_root(Path::new(&ws.path), &path)?;
            if !target.is_file() {
                return Err("File Excel tidak ditemukan di workspace.".into());
            }
            if !path.to_lowercase().ends_with(".xlsx") {
                return Err("excel_apply_edit hanya untuk file .xlsx.".into());
            }
            let save = args.get("save").and_then(|v| v.as_bool()).unwrap_or(true);
            if save {
                if let Some(reason) = crate::workspace::workbook_open_reason(data_dir, &target) {
                    return Err(format!(
                        "Edit file ditolak: {reason}. lokana_excel_edit hanya untuk file tertutup; tutup tab/workbook dulu, atau edit di Excel lalu lokana_excel_save. save=false tetap boleh untuk pratinjau diff."));
                }
            }
            let mut summary = format!(
                "Edit Excel file tertutup ({})\nTool: excel_apply_edit\nWorkspace: {} ({})\nPath: {}\nSheet: {}\n{} cell diubah:",
                if save { "backup otomatis, lalu tulis+save file" } else { "save=false, pratinjau diff saja, file tidak diubah" },
                ws.name,
                ws.id,
                path,
                sheet,
                edits.len()
            );
            for edit in &edits {
                summary.push_str(&format!(
                    "\n  {} = {}",
                    edit.cell,
                    truncate_chars(&edit.value, 80)
                ));
            }
            Ok(summary)
        }
        "workspace_delete_file" => {
            let (id, path) = parse_delete_args(args)?;
            let ws = crate::workspace::get_workspace_at(data_dir, &id, "delete")?;
            let target = crate::workspace::resolve_in_root(Path::new(&ws.path), &path)?;
            if !target.is_file() {
                return Err("Hanya file yang bisa dihapus ke trash (bukan folder / tidak ditemukan).".into());
            }
            let size = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
            Ok(format!(
                "Hapus file ke trash Lokana (bisa dipulihkan, BUKAN hapus permanen)\nTool: workspace_delete_file\nWorkspace: {} ({})\nPath: {}\nUkuran: {} byte",
                ws.name, ws.id, path, size
            ))
        }
        _ => Err(format!("Tool tulis tidak dikenal: {name}")),
    }
}

fn write_audit_target(name: &str, args: &Value) -> String {
    let id = arg_str(args, "workspace_id").unwrap_or("?");
    let path = arg_str(args, "path").unwrap_or("?");
    format!("{name} {id}:{path}")
}

/// Eksekusi setelah consent approve. Izin/STOP/path dicek ULANG di
/// sini (kondisi bisa berubah selama menunggu consent). Layout
/// trash/backup sama persis GUI: data_dir/trash/<ws_id> dan
/// data_dir/excel-backups/<ws_id>, jadi restore/list GUI tetap jalan.
fn execute_write(
    data_dir: &Path,
    name: &str,
    args: &Value,
    consent_id: &str,
) -> Result<String, String> {
    let short = &consent_id[..8.min(consent_id.len())];
    match name {
        "workspace_create_file" => {
            let (id, path, content) = parse_create_args(args)?;
            let ws = crate::workspace::get_workspace_at(data_dir, &id, "create")?;
            let target = crate::workspace::resolve_in_root(Path::new(&ws.path), &path)?;
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            // create_new: tidak pernah menimpa, termasuk race.
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
                .map_err(|e| format!("Gagal membuat file (sudah ada?): {e}"))?;
            file.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
            crate::workspace::audit_at(data_dir, &ws.name, "mcp_create_file", &path, &format!("dibuat, consent {short}"));
            Ok(json!({"ok": true, "tool": name, "workspace_id": id, "path": path,
                      "bytes": content.len(), "consent_id": consent_id}).to_string())
        }
        "excel_apply_edit" => {
            let (id, path, sheet, edits) = parse_excel_args(args)?;
            let ws = crate::workspace::get_workspace_at(data_dir, &id, "edit")?;
            let target = crate::workspace::resolve_in_root(Path::new(&ws.path), &path)?;
            if !target.is_file() {
                return Err("File Excel tidak ditemukan di workspace.".into());
            }
            let save = args.get("save").and_then(|v| v.as_bool()).unwrap_or(true);
            if !save {
                // Pratinjau saja: diff tanpa backup/tulis.
                let diff = crate::workspace::preview_edits_file(&target, &sheet, &edits)?;
                crate::workspace::audit_at(
                    data_dir, &ws.name, "mcp_excel_preview_edit", &path,
                    &format!("sheet {sheet}, {} cell, save=false pratinjau, consent {short}", diff.len()),
                );
                return Ok(json!({"ok": true, "tool": name, "workspace_id": id, "path": path,
                          "sheet": sheet, "diff": diff, "saved": false,
                          "note": "save=false: pratinjau diff saja, file tidak diubah.",
                          "consent_id": consent_id}).to_string());
            }
            // Cek ulang sesudah consent: workbook bisa saja
            // baru dibuka selama user mempertimbangkan.
            if let Some(reason) = crate::workspace::workbook_open_reason(data_dir, &target) {
                return Err(format!(
                    "Edit file ditolak: {reason}. Tutup tab/workbook dulu, atau edit di Excel lalu lokana_excel_save."));
            }
            let backups = data_dir.join("excel-backups").join(&ws.id);
            let (diff, backup_name) =
                crate::workspace::apply_edits_to_file(&target, &sheet, &edits, &backups)?;
            crate::workspace::audit_at(
                data_dir,
                &ws.name,
                "mcp_excel_apply_edit",
                &path,
                &format!("sheet {sheet}, {} cell, backup {backup_name}, consent {short}", diff.len()),
            );
            Ok(json!({"ok": true, "tool": name, "workspace_id": id, "path": path,
                      "sheet": sheet, "diff": diff, "backup_name": backup_name,
                      "saved": true,
                      "consent_id": consent_id}).to_string())
        }
        "workspace_delete_file" => {
            let (id, path) = parse_delete_args(args)?;
            let ws = crate::workspace::get_workspace_at(data_dir, &id, "delete")?;
            let target = crate::workspace::resolve_in_root(Path::new(&ws.path), &path)?;
            if !target.is_file() {
                return Err("Hanya file yang bisa dihapus ke trash (bukan folder / tidak ditemukan).".into());
            }
            let dir = data_dir.join("trash").join(&ws.id);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let base = target
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into());
            let mut trash_name = format!("{}__{}", now_ms(), base);
            let mut n = 1;
            while dir.join(&trash_name).exists() {
                n += 1;
                trash_name = format!("{}__{}__{}", now_ms(), n, base);
            }
            let dest = dir.join(&trash_name);
            if std::fs::rename(&target, &dest).is_err() {
                // Beda drive/volume: salin lalu hapus sumber.
                std::fs::copy(&target, &dest)
                    .map_err(|e| format!("Gagal memindah ke trash: {e}"))?;
                std::fs::remove_file(&target)
                    .map_err(|e| format!("Sudah tersalin ke trash tapi gagal menghapus sumber: {e}"))?;
            }
            crate::workspace::invalidate_excel_cache(&target);
            let _ = std::fs::write(dir.join(format!("{trash_name}.origin")), &path);
            crate::workspace::audit_at(data_dir, &ws.name, "mcp_delete_to_trash", &path, &format!("{trash_name}, consent {short}"));
            Ok(json!({"ok": true, "tool": name, "workspace_id": id, "path": path,
                      "trash_name": trash_name, "consent_id": consent_id,
                      "note": "Dipindah ke trash Lokana, bisa dipulihkan dari panel Excel/Workspace."}).to_string())
        }
        _ => Err(format!("Tool tulis tidak dikenal: {name}")),
    }
}

fn call_write_tool(
    data_dir: &Path,
    name: &str,
    args: &Value,
    timeout_ms: u64,
) -> Result<String, String> {
    let summary = validate_write(data_dir, name, args)?;
    let consent_id = request_consent(
        data_dir,
        name,
        &summary,
        args,
        &write_audit_target(name, args),
        timeout_ms,
    )?;
    // STOP + izin dicek lagi di execute_write sebelum menyentuh file.
    match execute_write(data_dir, name, args, &consent_id) {
        Ok(out) => Ok(out),
        Err(e) => {
            crate::workspace::audit_at(
                data_dir,
                "MCP",
                &format!("consent:{name}"),
                &write_audit_target(name, args),
                &format!("execute-error {}", &consent_id[..8]),
            );
            Err(e)
        }
    }
}

/// Tool parity lokana_* dari Muse (MCP): validasi +
/// STOP + consent GUI untuk Confirm + antrean executor GUI
/// (backend langsung untuk excel file/stop/audit). Mode
/// Muse tidak pernah di-route ke API-key agent.
fn call_ai_tool(data_dir: &Path, name: &str, args: &Value) -> Result<String, String> {
    use crate::ai_control as ai;
    let def = ai::validate(name, args)?;
    if ai::stop_blocks(name, ai::stop_active(data_dir)) {
        ai::audit(data_dir, "mcp", name, args, "blocked-stop");
        return Err("STOP AI aktif. Resume manual dari panel AI Lokana.".into());
    }
    if name == "lokana_send_chat"
        && !ai::send_rate_ok(&ai::send_history(data_dir), ai::now_ms())
    {
        ai::audit(data_dir, "mcp", name, args, "blocked-rate-limit");
        return Err("Rate-limit kirim chat: maks 1 per 10 detik, 20 per jam.".into());
    }
    if name == "lokana_send_chat" {
        // Draft harus ada+terikat sebelum consent diminta,
        // supaya consent menampilkan tujuan+isi persisnya.
        let draft_id = arg_str(args, "draft_id").unwrap_or("");
        if ai::get_draft(data_dir, draft_id).is_none() {
            ai::audit(data_dir, "mcp", name, args, "blocked-draft-missing");
            return Err("Draft tidak ditemukan/kedaluwarsa. Buat draft baru dengan lokana_draft_chat.".into());
        }
    }
    if name == "lokana_excel_edit" {
        // Validasi pra-consent (izin/path/workbook terbuka)
        // + summary target/cell persis, sama seperti tool
        // tulis lama; panggilan tidak valid tidak memunculkan
        // prompt consent.
        let summary = validate_write(data_dir, "excel_apply_edit", args)?;
        request_consent(data_dir, name, &summary, args, name, consent_timeout_ms())?;
    } else if ai::needs_confirm(name) {
        let summary = format!(
            "Muse (MCP) meminta izin:\n{}",
            ai::consent_summary(Some(data_dir), name, args));
        request_consent(data_dir, name, &summary, args, name, consent_timeout_ms())?;
    }
    // STOP recheck sesudah consent, sebelum eksekusi apa pun.
    if ai::stop_blocks(name, ai::stop_active(data_dir)) {
        ai::audit(data_dir, "mcp", name, args, "blocked-stop-after-consent");
        return Err("STOP AI aktif. Resume manual dari panel AI Lokana.".into());
    }
    let out = if def.backend {
        match name {
            "lokana_stop" => {
                ai::set_stop(data_dir, true, "mcp")?;
                let purged = ai::purge_queue(data_dir, true);
                Ok(json!({"stopped": true, "queue_purged": purged, "note": "Resume hanya manual dari UI Lokana."}).to_string())
            }
            "lokana_audit_list" => Ok(ai::audit_list(
                data_dir,
                args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize,
            ).to_string()),
            "lokana_excel_read" => {
                let id = arg_str(args, "workspace_id").ok_or("workspace_id wajib")?;
                let path = arg_str(args, "path").ok_or("path wajib")?;
                Ok(crate::workspace::mcp_read_excel(data_dir, id, path,
                    arg_str(args, "sheet"), arg_str(args, "range")))
            }
            "lokana_excel_edit" => {
                // Backup+audit+izin di workspace::execute path
                // yang sama dengan excel_apply_edit.
                let consent_id = format!("ai-{}", ai::args_hash(name, args));
                execute_write(data_dir, "excel_apply_edit", args, &consent_id)
            }
            _ => Err(format!("Tool backend tidak dikenal: {name}")),
        }
    } else {
        let cmd = ai::enqueue(data_dir, "mcp", name, args)?;
        ai::wait_result(data_dir, &cmd.id, 60_000)
    };
    match &out {
        Ok(_) => {
            if name == "lokana_send_chat" { ai::record_send(data_dir); }
            ai::audit(data_dir, "mcp", name, args, "ok");
        }
        Err(e) => ai::audit(data_dir, "mcp", name, args, &format!("error: {e}")),
    }
    out
}

/// Edit Excel backend untuk API-key agent (konfirmasi user
/// sudah di ask_confirmation agent): backup+audit+izin sama
/// dengan excel_apply_edit MCP.
pub fn ai_excel_edit(data_dir: &Path, args: &Value) -> Result<String, String> {
    let consent_id = format!("ai-{}", crate::ai_control::args_hash("lokana_excel_edit", args));
    execute_write(data_dir, "excel_apply_edit", args, &consent_id)
}

fn call_tool(data_dir: &Path, name: &str, args: &Value) -> Result<String, String> {
    if !is_listed_tool(name) {
        return Err(format!("Tool tidak dikenal: {name}"));
    }
    match name {
        "notifications_list" => Ok(notifications(data_dir, args)),
        "workspace_list" => Ok(crate::workspace::mcp_list_workspaces(data_dir)),
        "workspace_list_files" => {
            let id = arg_str(args, "workspace_id").ok_or("workspace_id wajib diisi")?;
            Ok(crate::workspace::mcp_list_files(
                data_dir,
                id,
                arg_str(args, "subdir").unwrap_or(""),
            ))
        }
        "excel_read_range" => {
            let id = arg_str(args, "workspace_id").ok_or("workspace_id wajib diisi")?;
            let path = arg_str(args, "path").ok_or("path wajib diisi")?;
            Ok(crate::workspace::mcp_read_excel(
                data_dir,
                id,
                path,
                arg_str(args, "sheet"),
                arg_str(args, "range"),
            ))
        }
        "excel_summarize" => {
            let id = arg_str(args, "workspace_id").ok_or("workspace_id wajib diisi")?;
            let path = arg_str(args, "path").ok_or("path wajib diisi")?;
            Ok(crate::workspace::mcp_summarize_excel(data_dir, id, path))
        }
        "reply_draft" => reply_draft(args),
        "token_estimate" => {
            let text = arg_str(args, "text").ok_or("text wajib diisi")?;
            Ok(json!({"estimated_tokens": crate::agent::estimate_tokens(text),
                      "chars": text.chars().count(),
                      "note":"Estimasi kasar ~4 karakter/token; tokenizer model bisa berbeda."})
            .to_string())
        }
        "workspace_create_file" | "excel_apply_edit" | "workspace_delete_file" => {
            call_write_tool(data_dir, name, args, consent_timeout_ms())
        }
        n if n.starts_with("lokana_") => call_ai_tool(data_dir, n, args),
        _ => Err(format!("Tool tidak dikenal: {name}")),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Era { Undecided, Legacy, Modern }

/// Sesi MCP per proses stdio. Era dikunci pesan pertama supaya client
/// legacy (initialize) dan modern (stateless _meta) sama-sama jalan.
pub struct Session { era: Era }
impl Default for Session { fn default() -> Self { Self { era: Era::Undecided } } }

fn modern_meta(req: &Value) -> Option<Result<(), (i64, String)>> {
    let meta = req.pointer("/params/_meta")?;
    let version = meta.get("io.modelcontextprotocol/protocolVersion").and_then(|v| v.as_str());
    let caps_ok = meta.get("io.modelcontextprotocol/clientCapabilities").map(|v| v.is_object()).unwrap_or(false);
    match version {
        None => Some(Err((-32602, "Modern MCP wajib _meta io.modelcontextprotocol/protocolVersion".into()))),
        Some(v) if v != MODERN_VERSION => Some(Err((-32022, format!("UnsupportedProtocolVersion: {v}; supported: {MODERN_VERSION}")))),
        Some(_) if !caps_ok => Some(Err((-32602, "Modern MCP wajib _meta io.modelcontextprotocol/clientCapabilities object".into()))),
        Some(_) => Some(Ok(())),
    }
}

fn shape_result(id: Value, mut value: Value, era: Era, cacheable: bool) -> Value {
    if era == Era::Modern {
        if let Some(obj) = value.as_object_mut() {
            obj.insert("resultType".into(), json!("complete"));
            if cacheable {
                obj.insert("ttlMs".into(), json!(0));
                obj.insert("cacheScope".into(), json!("private"));
            }
        }
    }
    result(id, value)
}

/// Satu request JSON-RPC -> respons opsional (notifikasi tidak dibalas).
pub fn handle_request(req: &Value, data_dir: &Path, env_token: Option<&str>) -> Option<Value> {
    Session::default().handle(req, data_dir, env_token)
}

impl Session {
pub fn handle(&mut self, req: &Value, data_dir: &Path, env_token: Option<&str>) -> Option<Value> {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    if method.starts_with("notifications/") {
        return None;
    }
    // Era locking + modern _meta validation.
    match method {
        "initialize" => {
            if self.era == Era::Modern {
                return Some(error(id, -32022, "initialize tidak dipakai di era modern; gunakan server/discover"));
            }
            self.era = Era::Legacy;
        }
        "server/discover" => {
            if self.era == Era::Legacy {
                return Some(error(id, -32601, "server/discover tidak tersedia setelah initialize legacy"));
            }
            if let Some(Err((code, msg))) = modern_meta(req) {
                return Some(error(id, code, &msg));
            }
            self.era = Era::Modern;
        }
        "tools/list" | "tools/call" => {
            if let Some(meta_result) = modern_meta(req) {
                if self.era == Era::Legacy {
                    return Some(error(id, -32602, "Client legacy tidak boleh mencampur _meta modern"));
                }
                if let Err((code, msg)) = meta_result {
                    return Some(error(id, code, &msg));
                }
                self.era = Era::Modern;
            } else if self.era == Era::Undecided {
                return Some(error(id, -32602, "Kirim initialize (legacy) atau _meta modern sebelum tools/*"));
            } else if self.era == Era::Modern {
                return Some(error(id, -32602, "Modern MCP wajib _meta di setiap request"));
            }
        }
        _ => {}
    }
    let era = self.era;
    match method {
        "initialize" => {
            let requested = req.pointer("/params/protocolVersion").and_then(|v| v.as_str()).unwrap_or(LEGACY_VERSIONS[0]);
            let version = if LEGACY_VERSIONS.contains(&requested) { requested } else { LEGACY_VERSIONS[0] };
            Some(result(id, json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "lokana", "title": "Lokana", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Tool Lokana read-only + draft; tool tulis workspace/Excel hanya folder berizin user dan wajib consent eksplisit user di GUI per panggilan. Kirim pesan tidak tersedia lewat MCP."
            })))
        }
        "server/discover" => Some(shape_result(id, json!({
            "supportedVersions": [MODERN_VERSION],
            "capabilities": {"tools": {"listChanged": false}},
            "instructions": "Tool Lokana read-only + draft; tool tulis workspace/Excel hanya folder berizin user dan wajib consent eksplisit user di GUI per panggilan.",
            "_meta": {"io.modelcontextprotocol/serverInfo": {"name": "lokana", "title": "Lokana", "version": env!("CARGO_PKG_VERSION")}}
        }), era, true)),
        "ping" => {
            if era == Era::Modern { Some(error(id, -32601, "ping dihapus di MCP modern")) }
            else { Some(result(id, json!({}))) }
        }
        "tools/list" => match authorized(data_dir, env_token) {
            Ok(()) => Some(shape_result(id, json!({"tools": tools_list()}), era, true)),
            Err(e) => Some(error(id, -32001, &e)),
        },
        "tools/call" => {
            if let Err(e) = authorized(data_dir, env_token) {
                return Some(error(id, -32001, &e));
            }
            let name = req.pointer("/params/name").and_then(|v| v.as_str()).unwrap_or("");
            if !is_listed_tool(name) {
                return Some(error(id, -32602, &format!("Tool tidak dikenal: {name}")));
            }
            let args = req.pointer("/params/arguments").cloned().unwrap_or_else(|| json!({}));
            if !args.is_object() {
                return Some(error(id, -32602, "arguments wajib object"));
            }
            match call_tool(data_dir, name, &args) {
                Ok(text) => {
                    let is_error = text.starts_with("ERROR:");
                    crate::workspace::audit_at(data_dir, "MCP", name, "", if is_error { "error" } else { "ok" });
                    let mut value = json!({"content":[{"type":"text","text":text.chars().take(MAX_TEXT).collect::<String>()}],"isError":is_error});
                    if era == Era::Modern {
                        value["resultType"] = json!("complete");
                    }
                    Some(result(id, value))
                }
                Err(e) => {
                    crate::workspace::audit_at(data_dir, "MCP", name, "", "error");
                    Some(text_result(id, format!("ERROR: {e}"), true))
                }
            }
        }
        _ => Some(error(id, -32601, &format!("Method tidak dikenal: {method}"))),
    }
}
}

pub fn run_stdio() -> i32 {
    let data_dir = resolve_data_dir();
    let token = std::env::var("LOKANA_MCP_TOKEN").ok();
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    let mut session = Session::default();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.len() > 4 * 1024 * 1024 {
            eprintln!("lokana mcp: baris terlalu besar, diabaikan");
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(req) => session.handle(&req, &data_dir, token.as_deref()),
            Err(e) => Some(error(Value::Null, -32700, &format!("Parse error: {e}"))),
        };
        if let Some(resp) = response {
            if writeln!(stdout, "{}", resp).is_err() || stdout.flush().is_err() {
                return 1;
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lokana-mcp-test-{}-{}",
            tag,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn initialize_and_discover() {
        let dir = temp_dir("init");
        let r = handle_request(
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}),
            &dir,
            None,
        )
        .unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(r["result"]["serverInfo"]["name"], "lokana");
        let d = handle_request(
            &json!({"jsonrpc":"2.0","id":2,"method":"server/discover"}),
            &dir,
            None,
        )
        .unwrap();
        assert!(d["result"]["supportedVersions"].is_array());
    }

    #[test]
    fn tools_require_enabled_and_token() {
        let dir = temp_dir("auth");
        let req = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
        let mut sess = Session::default();
        let _ = sess.handle(&json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}), &dir, None);
        assert!(sess.handle(&req, &dir, Some("x")).unwrap()["error"].is_object());
        save_config(
            &dir,
            &McpConfig { enabled: true, token: "secret-test".into() },
        )
        .unwrap();
        assert!(sess.handle(&req, &dir, Some("salah")).unwrap()["error"].is_object());
        let ok = sess.handle(&req, &dir, Some("secret-test")).unwrap();
        let tools = ok["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 10 + crate::ai_control::TOOLS.len(),
            "10 tool MCP lama + registry parity lokana_*");
        assert!(tools.iter().any(|t| t["name"] == "lokana_context"));
        assert!(tools.iter().any(|t| t["name"] == "lokana_send_chat"));
    }

    #[test]
    fn tools_call_whitelist_exactly_tools_list() {
        // Setiap nama tools/list boleh dipanggil; nama lain
        // (termasuk alias tersembunyi excel_audit dan lokana_*
        // karangan) ditolak.
        let listed: Vec<String> = tools_list().as_array().unwrap().iter()
            .map(|t| t["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(listed.len(), LEGACY_TOOLS.len() + crate::ai_control::TOOLS.len());
        for name in &listed {
            assert!(is_listed_tool(name), "{name} terdaftar tapi tidak whitelist");
        }
        for name in ["excel_audit", "lokana_evil", "lokana_", "shell", ""] {
            assert!(!is_listed_tool(name), "{name} tidak terdaftar tapi whitelist");
        }
        // Call parity nyata lewat handle: lokana_audit_list
        // (backend, tanpa GUI) harus jalan, bukan -32602.
        let dir = temp_dir("parity-call");
        save_config(&dir, &McpConfig { enabled: true, token: "t".into() }).unwrap();
        let mut sess = Session::default();
        let _ = sess.handle(&json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}), &dir, None);
        let ok = sess.handle(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"lokana_audit_list","arguments":{"limit":5}}}),
            &dir, Some("t")).unwrap();
        assert!(ok.get("error").is_none(), "parity call ditolak: {ok}");
        assert!(ok["result"]["content"][0]["text"].as_str().unwrap().contains("audit"));
        for bad in ["excel_audit", "lokana_evil"] {
            let r = sess.handle(
                &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":bad,"arguments":{}}}),
                &dir, Some("t")).unwrap();
            assert!(r["error"].is_object(), "{bad} wajib ditolak: {r}");
        }
    }

    #[test]
    fn draft_and_notifications_are_bounded() {
        let dir = temp_dir("tools");
        save_config(
            &dir,
            &McpConfig { enabled: true, token: "t".into() },
        )
        .unwrap();
        std::fs::write(
            dir.join("notifications.json"),
            json!([{"service_id":"wa-1","title":"Halo","body":"Isi","at_ms":1}]).to_string(),
        )
        .unwrap();
        let mut sess = Session::default();
        let _ = sess.handle(&json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}), &dir, None);
        let r = sess.handle(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"notifications_list","arguments":{"limit":999}}}),
            &dir,
            Some("t"),
        )
        .unwrap();
        assert!(r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Halo"));
        let d = sess.handle(
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"reply_draft","arguments":{"service":"WA Toko","contact":"Budi","context":"Harga berapa?"}}}),
            &dir,
            Some("t"),
        )
        .unwrap();
        assert!(d["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("BELUM DIKIRIM"));
    }
    #[test]
    fn modern_discover_and_tools() {
        let dir = temp_dir("modern");
        save_config(&dir, &McpConfig { enabled: true, token: "t".into() }).unwrap();
        let mut sess = Session::default();
        let meta = json!({"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}});
        let d = sess.handle(&json!({"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":meta}}), &dir, Some("t")).unwrap();
        assert_eq!(d["result"]["resultType"], "complete");
        assert_eq!(d["result"]["cacheScope"], "private");
        let meta2 = json!({"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}});
        let l = sess.handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta":meta2}}), &dir, Some("t")).unwrap();
        assert_eq!(l["result"]["ttlMs"], 0);
    }

    // ---- Consent tool tulis ----
    fn setup_workspace(tag: &str, stopped: bool) -> (PathBuf, PathBuf) {
        let data = temp_dir(&format!("{tag}-data"));
        let root = temp_dir(&format!("{tag}-root"));
        std::fs::write(
            data.join("workspaces.json"),
            json!({
                "workspaces": [{
                    "id": "ws1", "name": "Uji", "path": root.to_string_lossy(),
                    "permissions": {"create": true, "read": true, "edit": true, "delete": true}
                }],
                "audit": [], "stopped": stopped
            })
            .to_string(),
        )
        .unwrap();
        (data, root)
    }

    fn decide_when_pending(data: PathBuf, approve: bool) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            for _ in 0..2000 {
                let pending = list_pending_consents(&data);
                if let Some(req) = pending.first() {
                    assert!(req.summary.contains("workspace_create_file"), "{}", req.summary);
                    assert!(req.summary.contains("catatan.txt"), "{}", req.summary);
                    decide_consent(&data, &req.id, approve).unwrap();
                    return req.id.clone();
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("consent tidak pernah pending");
        })
    }

    #[test]
    fn consent_approve_create_executes_once() {
        let (data, root) = setup_workspace("approve", false);
        let handle = decide_when_pending(data.clone(), true);
        let out = call_write_tool(
            &data,
            "workspace_create_file",
            &json!({"workspace_id": "ws1", "path": "catatan.txt", "content": "halo consent"}),
            10_000,
        )
        .unwrap();
        let consent_id = handle.join().unwrap();
        assert!(out.contains(&consent_id), "{out}");
        assert_eq!(
            std::fs::read_to_string(root.join("catatan.txt")).unwrap(),
            "halo consent"
        );
        // Sekali pakai: antrean bersih, replay decision ditolak.
        assert!(list_pending_consents(&data).is_empty());
        assert!(decide_consent(&data, &consent_id, true).is_err());
    }

    #[test]
    fn consent_deny_does_not_execute() {
        let (data, root) = setup_workspace("deny", false);
        let handle = decide_when_pending(data.clone(), false);
        let err = call_write_tool(
            &data,
            "workspace_create_file",
            &json!({"workspace_id": "ws1", "path": "catatan.txt", "content": "x"}),
            10_000,
        )
        .unwrap_err();
        handle.join().unwrap();
        assert!(err.contains("ditolak"), "{err}");
        assert!(!root.join("catatan.txt").exists());
        assert!(list_pending_consents(&data).is_empty());
    }

    #[test]
    fn consent_timeout_does_not_execute() {
        let (data, root) = setup_workspace("timeout", false);
        let err = call_write_tool(
            &data,
            "workspace_create_file",
            &json!({"workspace_id": "ws1", "path": "catatan.txt", "content": "x"}),
            300,
        )
        .unwrap_err();
        assert!(err.contains("timeout"), "{err}");
        assert!(!root.join("catatan.txt").exists());
        assert!(list_pending_consents(&data).is_empty());
    }

    #[test]
    fn consent_stop_and_expired_blocked() {
        // STOP: ditolak sebelum request consent dibuat.
        let (data, root) = setup_workspace("stop", true);
        let err = call_write_tool(
            &data,
            "workspace_create_file",
            &json!({"workspace_id": "ws1", "path": "catatan.txt", "content": "x"}),
            1_000,
        )
        .unwrap_err();
        assert!(err.contains("STOP"), "{err}");
        assert!(!root.join("catatan.txt").exists());
        assert!(list_pending_consents(&data).is_empty());

        // Expired: decide ditolak dan cleanup membersihkan.
        let (data2, _root2) = setup_workspace("expired", false);
        let args = json!({"workspace_id": "ws1", "path": "a.txt", "content": "x"});
        let hash = args_hash("workspace_create_file", &args);
        let id = new_consent_id(&hash);
        let req = ConsentRequest {
            id: id.clone(),
            tool: "workspace_create_file".into(),
            summary: "uji".into(),
            args,
            args_hash: hash,
            created_ms: now_ms() - 10_000,
            expires_ms: now_ms() - 1,
            status: "pending".into(),
        };
        atomic_write_new_json(
            &consent_request_path(&data2, &id),
            &serde_json::to_value(&req).unwrap(),
        )
        .unwrap();
        assert!(list_pending_consents(&data2).is_empty());
        assert!(decide_consent(&data2, &id, true).is_err());
        assert_eq!(cleanup_expired_consents(&data2), 0); // sudah dibersihkan decide
    }

    #[test]
    fn consent_delete_goes_to_trash() {
        let (data, root) = setup_workspace("trash", false);
        std::fs::write(root.join("hapus.txt"), "isi").unwrap();
        let data2 = data.clone();
        let handle = std::thread::spawn(move || {
            for _ in 0..2000 {
                if let Some(req) = list_pending_consents(&data2).first() {
                    assert!(req.summary.contains("trash"), "{}", req.summary);
                    assert!(req.summary.contains("BUKAN hapus permanen"), "{}", req.summary);
                    decide_consent(&data2, &req.id, true).unwrap();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("consent tidak pernah pending");
        });
        let out = call_write_tool(
            &data,
            "workspace_delete_file",
            &json!({"workspace_id": "ws1", "path": "hapus.txt"}),
            10_000,
        )
        .unwrap();
        handle.join().unwrap();
        assert!(!root.join("hapus.txt").exists());
        let parsed: Value = serde_json::from_str(&out).unwrap();
        let trash_name = parsed["trash_name"].as_str().unwrap();
        assert!(data.join("trash").join("ws1").join(trash_name).is_file());
        assert_eq!(
            std::fs::read_to_string(
                data.join("trash").join("ws1").join(format!("{trash_name}.origin"))
            )
            .unwrap(),
            "hapus.txt"
        );
    }
}
