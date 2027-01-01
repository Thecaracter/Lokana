// Lokana AI parity (v0.3.17): SATU registry tool untuk dua
// permukaan AI — Muse (MCP lokal, proses terpisah) dan
// API-key agent (in-process). Keduanya mengontrol hal yang
// sama lewat executor GUI yang sama (antrean perintah file +
// event untuk agent), dengan izin/backup/audit/STOP yang
// sama. Mode Muse TIDAK pernah di-route ke API-key agent:
// panel Muse adalah webview muse.ai resmi; kontrolnya
// lewat MCP registry ini, bukan chat agent API key.
//
// Keamanan:
// - Tool tulis/kirim wajib konfirmasi user per panggilan
//   (consent GUI MCP / ask_confirmation agent).
// - Kirim chat: hanya dari draft (draft_id) yang terikat
//   teks+hash+chat tujuan di draft store backend; executor
//   memverifikasi composer+chat masih persis sebelum kirim
//   dan draft tidak pernah menimpa composer berisi diam-diam.
//   Satu penerima, rate-limit, tanpa blast/auto-reply.
// - STOP (ai-stop.json) memblokir semua tool kecuali
//   context/audit/stop; resume hanya manual dari UI.
// - Audit jsonl: tool, sumber, hash argumen, hasil ringkas.
//   Isi teks chat/cell tidak ditulis ke audit.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Risk {
    Read,
    Ui,
    Confirm,
    Draft,
}

pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    pub risk: Risk,
    /// true = dieksekusi backend langsung (workspace/Excel
    /// file), false = executor GUI (antrean perintah).
    pub backend: bool,
    pub properties: &'static str,
    pub required: &'static [&'static str],
}

const SVC: &str = r#"{"service_id":{"type":"string"}}"#;

pub const TOOLS: &[ToolDef] = &[
    ToolDef { name: "lokana_context", description: "Konteks aktif Lokana: layanan, pane/layout, zoom, tab workbook Excel, mode AI, terkunci/STOP.", risk: Risk::Read, backend: false, properties: "{}", required: &[] },
    ToolDef { name: "lokana_list_services", description: "Daftar layanan + status aktif/pane.", risk: Risk::Read, backend: false, properties: "{}", required: &[] },
    ToolDef { name: "lokana_switch_service", description: "Pindah ke layanan (tab service). Excel move-hide, ribbon utuh saat kembali.", risk: Risk::Ui, backend: false, properties: SVC, required: &["service_id"] },
    ToolDef { name: "lokana_read_page", description: "Baca teks halaman layanan (DOM, bukan screenshot).", risk: Risk::Read, backend: false, properties: r#"{"service_id":{"type":"string"},"selector":{"type":"string"}}"#, required: &["service_id"] },
    ToolDef { name: "lokana_click", description: "Klik elemen halaman. Wajib konfirmasi user.", risk: Risk::Confirm, backend: false, properties: r#"{"service_id":{"type":"string"},"selector":{"type":"string"},"description":{"type":"string"}}"#, required: &["service_id", "selector"] },
    ToolDef { name: "lokana_type_text", description: "Ketik ke input/composer tanpa mengirim. Wajib konfirmasi user. Composer berisi teks lain ditolak kecuali replace=true (dinyatakan di consent).", risk: Risk::Confirm, backend: false, properties: r#"{"service_id":{"type":"string"},"selector":{"type":"string"},"text":{"type":"string"},"replace":{"type":"boolean"}}"#, required: &["service_id", "selector", "text"] },
    ToolDef { name: "lokana_navigate", description: "Navigasi layanan ke URL satu domain.", risk: Risk::Ui, backend: false, properties: r#"{"service_id":{"type":"string"},"url":{"type":"string"}}"#, required: &["service_id", "url"] },
    ToolDef { name: "lokana_nav_action", description: "Back/forward/reload layanan aktif.", risk: Risk::Ui, backend: false, properties: r#"{"action":{"type":"string","enum":["back","forward","reload"]}}"#, required: &["action"] },
    ToolDef { name: "lokana_zoom", description: "Zoom pane terlihat (0.5-2.0), berlaku semua pane mode 2/4.", risk: Risk::Ui, backend: false, properties: r#"{"scale":{"type":"number","minimum":0.5,"maximum":2.0}}"#, required: &["scale"] },
    ToolDef { name: "lokana_layout", description: "Layout pane 1/2/4.", risk: Risk::Ui, backend: false, properties: r#"{"mode":{"type":"integer","enum":[1,2,4]}}"#, required: &["mode"] },
    ToolDef { name: "lokana_pane_assign", description: "Isi/kosongkan pane pendamping/grid (slot companion|2|3).", risk: Risk::Ui, backend: false, properties: r#"{"slot":{"type":"string","enum":["companion","2","3"]},"service_id":{"type":["string","null"]}}"#, required: &["slot"] },
    ToolDef { name: "lokana_panel", description: "Buka/tutup panel ai|inbox|downloads|settings|excel|none.", risk: Risk::Ui, backend: false, properties: r#"{"panel":{"type":"string","enum":["ai","inbox","downloads","settings","excel","none"]}}"#, required: &["panel"] },
    ToolDef { name: "lokana_workbook_list", description: "Tab workbook Excel terbuka + aktif.", risk: Risk::Read, backend: false, properties: "{}", required: &[] },
    ToolDef { name: "lokana_workbook_activate", description: "Aktifkan tab workbook (path).", risk: Risk::Ui, backend: false, properties: r#"{"path":{"type":"string"}}"#, required: &["path"] },
    ToolDef { name: "lokana_workbook_close", description: "Tutup tab workbook. save=true simpan dulu, false buang, kosong=tolak bila kotor. Wajib konfirmasi.", risk: Risk::Confirm, backend: false, properties: r#"{"path":{"type":"string"},"save":{"type":"boolean"}}"#, required: &["path"] },
    ToolDef { name: "lokana_file_open", description: "Buka file Excel dari workspace berizin (workspace_id+rel) ke pane Excel.", risk: Risk::Ui, backend: false, properties: r#"{"workspace_id":{"type":"string"},"rel":{"type":"string"}}"#, required: &["workspace_id", "rel"] },
    ToolDef { name: "lokana_excel_read", description: "Baca range Excel workspace berizin read.", risk: Risk::Read, backend: true, properties: r#"{"workspace_id":{"type":"string"},"path":{"type":"string"},"sheet":{"type":"string"},"range":{"type":"string"}}"#, required: &["workspace_id", "path"] },
    ToolDef { name: "lokana_excel_read_active", description: "Baca nilai dan formula range terbatas dari workbook yang sedang aktif/terbuka di Excel asli. path wajib persis dari lokana_workbook_list; sheet dan range wajib. Hanya workspace berizin read, maksimal 500 cell.", risk: Risk::Read, backend: false, properties: r#"{"path":{"type":"string"},"sheet":{"type":"string"},"range":{"type":"string"}}"#, required: &["path", "sheet", "range"] },
    ToolDef { name: "lokana_excel_edit", description: "Edit cell file .xlsx TERTUTUP di workspace berizin edit (backup+audit, wajib konfirmasi). save=true atau absen: tulis dan simpan file di disk. save=false: pratinjau diff saja, file tidak diubah. Ini BUKAN edit workbook yang sedang terbuka di Excel/Lokana: file yang terbuka sebagai tab atau terkunci Excel ditolak (tutup tab dulu, atau edit di Excel lalu lokana_excel_save).", risk: Risk::Confirm, backend: true, properties: r#"{"workspace_id":{"type":"string"},"path":{"type":"string"},"sheet":{"type":"string"},"save":{"type":"boolean"},"edits":{"type":"array","minItems":1,"maxItems":100,"items":{"type":"object","properties":{"cell":{"type":"string"},"value":{"type":"string"}},"required":["cell","value"],"additionalProperties":false}}}"#, required: &["workspace_id", "path", "sheet", "edits"] },
    ToolDef { name: "lokana_excel_save", description: "Simpan workbook yang SEDANG TERBUKA lewat Excel asli (COM calculate+save, backup+audit). path wajib = path tab aktif persis (cek lokana_workbook_list); executor menolak bila tab aktif berbeda. Wajib konfirmasi.", risk: Risk::Confirm, backend: false, properties: r#"{"path":{"type":"string"}}"#, required: &["path"] },
    ToolDef { name: "lokana_draft_chat", description: "Buat draft chat: ketik ke composer TANPA kirim, kembalikan draft_id terikat teks+hash+chat tujuan. Composer yang sudah berisi teks lain ditolak, tidak ditimpa diam-diam. User meninjau dulu.", risk: Risk::Draft, backend: false, properties: r#"{"service_id":{"type":"string"},"selector":{"type":"string"},"text":{"type":"string"},"send_selector":{"type":"string"}}"#, required: &["service_id", "selector", "text"] },
    ToolDef { name: "lokana_send_chat", description: "Kirim SATU draft yang sudah dibuat, hanya bila composer+chat tujuan masih persis sama dengan draft terikat. Wajib konfirmasi user (consent menampilkan tujuan+isi draft), rate-limit, tanpa blast/auto-reply.", risk: Risk::Confirm, backend: false, properties: r#"{"draft_id":{"type":"string"}}"#, required: &["draft_id"] },
    ToolDef { name: "lokana_stop", description: "Aktifkan STOP AI (blokir semua tool AI). Resume hanya manual dari UI Lokana.", risk: Risk::Ui, backend: true, properties: "{}", required: &[] },
    ToolDef { name: "lokana_audit_list", description: "Audit tool AI terakhir (tanpa isi teks).", risk: Risk::Read, backend: true, properties: r#"{"limit":{"type":"integer","minimum":1,"maximum":100}}"#, required: &[] },
];

pub fn tool_def(name: &str) -> Option<&'static ToolDef> {
    TOOLS.iter().find(|t| t.name == name)
}
pub fn needs_confirm(name: &str) -> bool {
    tool_def(name).map(|t| t.risk == Risk::Confirm).unwrap_or(false)
}

pub fn schema(def: &ToolDef) -> Value {
    json!({
        "type": "object",
        "properties": serde_json::from_str::<Value>(def.properties).unwrap_or(json!({})),
        "required": def.required,
        "additionalProperties": false,
    })
}

/// Skema MCP (tools/list).
pub fn mcp_tools() -> Vec<Value> {
    TOOLS.iter().map(|d| json!({
        "name": d.name,
        "description": d.description,
        "inputSchema": schema(d),
        "annotations": {
            "readOnlyHint": d.risk == Risk::Read,
            "destructiveHint": d.risk == Risk::Confirm,
            "idempotentHint": d.risk == Risk::Read,
            "openWorldHint": false,
        },
    })).collect()
}

/// Skema function-calling API-key agent: registry yang sama.
pub fn agent_tools() -> Vec<Value> {
    TOOLS.iter().map(|d| json!({
        "type": "function",
        "function": {
            "name": d.name,
            "description": d.description,
            "parameters": schema(d),
        },
    })).collect()
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty())
}

/// Validasi sebelum antrean/eksekusi (murni): tool dikenal,
/// required ada, anti-blast, batas zoom/layout, draft-only
/// send, teks tidak kosong/terlalu panjang.
pub fn validate(name: &str, args: &Value) -> Result<&'static ToolDef, String> {
    let def = tool_def(name).ok_or_else(|| format!("Tool AI tidak dikenal: {name}"))?;
    if !args.is_object() {
        return Err("Argumen tool harus object.".into());
    }
    for key in ["recipients", "contacts", "broadcast", "blast", "auto_reply", "autoReply"] {
        if args.get(key).is_some() {
            return Err("Blast/auto-reply dilarang: satu draft, satu penerima, konfirmasi user.".into());
        }
    }
    // Skema lurus: kunci di luar properties ditolak di sini
    // juga (bukan hanya additionalProperties di JSON schema),
    // jadi argumen hantu seperti save pada skema lama tidak
    // pernah lolos diam-diam.
    if let Ok(props) = serde_json::from_str::<Value>(def.properties) {
        if let Some(obj) = props.as_object() {
            for key in args.as_object().unwrap().keys() {
                if !obj.contains_key(key) {
                    return Err(format!("Argumen tidak dikenal untuk {name}: {key}"));
                }
            }
        }
    }
    for bool_key in ["save", "replace"] {
        if let Some(v) = args.get(bool_key) {
            if !v.is_boolean() {
                return Err(format!("Argumen {bool_key} harus boolean."));
            }
        }
    }
    for req in def.required {
        let ok = match args.get(*req) {
            Some(Value::String(s)) => !s.trim().is_empty(),
            Some(Value::Number(_)) => true,
            Some(Value::Array(a)) => !a.is_empty(),
            Some(_) => true,
            None => false,
        };
        if !ok {
            return Err(format!("Argumen wajib kosong: {req}"));
        }
    }
    match name {
        "lokana_zoom" => {
            let z = args.get("scale").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if !(0.5..=2.0).contains(&z) {
                return Err("Zoom harus 0.5-2.0.".into());
            }
        }
        "lokana_layout" => {
            let m = args.get("mode").and_then(|v| v.as_i64()).unwrap_or(0);
            if ![1, 2, 4].contains(&m) {
                return Err("Layout harus 1, 2, atau 4.".into());
            }
        }
        "lokana_draft_chat" | "lokana_type_text" => {
            let text = arg_str(args, "text").unwrap_or("");
            if text.chars().count() > 4000 {
                return Err("Teks terlalu panjang (maks 4000 karakter).".into());
            }
        }
        "lokana_send_chat" => {
            if arg_str(args, "draft_id").is_none() {
                return Err("Kirim hanya dari draft_id hasil lokana_draft_chat.".into());
            }
        }
        "lokana_excel_edit" => {
            let n = args.get("edits").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
            if n == 0 || n > 100 {
                return Err("Edit Excel 1-100 cell per panggilan.".into());
            }
        }
        _ => {}
    }
    Ok(def)
}

// ---------------- STOP + audit + rate limit ----------------

pub fn stop_path(data_dir: &Path) -> PathBuf {
    data_dir.join("ai-stop.json")
}
pub fn stop_active(data_dir: &Path) -> bool {
    let path = stop_path(data_dir);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let parsed = serde_json::from_str::<Value>(&text).ok()
                .and_then(|v| v.get("stopped").and_then(|b| b.as_bool()));
            match parsed {
                Some(stopped) => stopped,
                None => {
                    // File STOP rusak BUKAN berarti STOP mati:
                    // karantina + tulis STOP aktif baru
                    // (fail-closed, resume tetap manual dari UI).
                    crate::workspace::quarantine_corrupt(&path);
                    let _ = set_stop(data_dir, true, "corrupt-quarantine");
                    true
                }
            }
        }
        Err(_) => crate::workspace::corrupt_marker_newer(&path),
    }
}
/// Gerbang STOP untuk tool agent NON-parity (legacy): semua
/// tool diblokir saat STOP, tanpa kecuali.
pub fn agent_legacy_stop_blocks(_name: &str, stopped: bool) -> bool {
    stopped
}
pub fn set_stop(data_dir: &Path, stopped: bool, source: &str) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let body = json!({"stopped": stopped, "source": source, "at_ms": now_ms()});
    std::fs::write(stop_path(data_dir), body.to_string()).map_err(|e| e.to_string())
}
/// STOP memblokir semua kecuali context/audit/stop sendiri.
pub fn stop_blocks(name: &str, stopped: bool) -> bool {
    stopped && !matches!(name, "lokana_context" | "lokana_audit_list" | "lokana_stop")
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn args_hash(name: &str, args: &Value) -> String {
    let mut h = Sha256::new();
    h.update(name.as_bytes());
    h.update(args.to_string().as_bytes());
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

pub fn audit(data_dir: &Path, source: &str, name: &str, args: &Value, outcome: &str) {
    let _ = std::fs::create_dir_all(data_dir);
    let line = json!({
        "at_ms": now_ms(), "source": source, "tool": name,
        "args_hash": args_hash(name, args),
        "outcome": outcome.chars().take(160).collect::<String>(),
    });
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true).append(true)
        .open(data_dir.join("ai-audit.jsonl"))
    {
        let _ = writeln!(f, "{line}");
    }
}

pub fn audit_list(data_dir: &Path, limit: usize) -> Value {
    let text = std::fs::read_to_string(data_dir.join("ai-audit.jsonl")).unwrap_or_default();
    let rows: Vec<Value> = text.lines().rev().take(limit.min(100))
        .filter_map(|l| serde_json::from_str(l).ok()).collect();
    json!({"audit": rows})
}

/// Rate-limit kirim chat (murni): maks 1 per 10 detik,
/// maks 20 per jam. Riwayat timestamp dari audit file
/// khusus send (ai-send-log.jsonl, tanpa isi).
pub fn send_rate_ok(history_ms: &[u64], now: u64) -> bool {
    if history_ms.iter().any(|t| now.saturating_sub(*t) < 10_000) {
        return false;
    }
    history_ms.iter().filter(|t| now.saturating_sub(**t) < 3_600_000).count() < 20
}
pub fn send_history(data_dir: &Path) -> Vec<u64> {
    std::fs::read_to_string(data_dir.join("ai-send-log.jsonl"))
        .unwrap_or_default().lines()
        .filter_map(|l| l.trim().parse::<u64>().ok()).collect()
}
pub fn record_send(data_dir: &Path) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(data_dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true)
        .open(data_dir.join("ai-send-log.jsonl"))
    {
        let _ = writeln!(f, "{}", now_ms());
    }
}

// ---------------- Antrean perintah GUI ----------------

#[derive(Clone, Serialize, Deserialize)]
pub struct AiCommand {
    pub id: String,
    pub tool: String,
    pub args: Value,
    pub source: String,
    pub at_ms: u64,
}

pub fn queue_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("ai-commands")
}
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
pub fn new_command_id(name: &str, args: &Value) -> String {
    format!("ai-{}-{}", now_ms(), args_hash(name, args))
}
pub fn enqueue(data_dir: &Path, source: &str, name: &str, args: &Value) -> Result<AiCommand, String> {
    validate(name, args)?;
    if stop_blocks(name, stop_active(data_dir)) {
        return Err("STOP AI aktif. Resume manual dari panel AI Lokana.".into());
    }
    let cmd = AiCommand {
        id: new_command_id(name, args),
        tool: name.to_string(),
        args: args.clone(),
        source: source.to_string(),
        at_ms: now_ms(),
    };
    let dir = queue_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(
        dir.join(format!("cmd-{}.json", cmd.id)),
        serde_json::to_string(&cmd).map_err(|e| e.to_string())?,
    ).map_err(|e| e.to_string())?;
    Ok(cmd)
}
/// Perintah pending untuk executor GUI (maks 5, urut waktu,
/// kedaluwarsa 120 detik dibuang).
pub fn pending(data_dir: &Path) -> Vec<AiCommand> {
    let dir = queue_dir(data_dir);
    let mut out: Vec<AiCommand> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with("cmd-") || !name.ends_with(".json") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(e.path()) {
                if let Ok(cmd) = serde_json::from_str::<AiCommand>(&text) {
                    if valid_id(&cmd.id)
                        && now_ms().saturating_sub(cmd.at_ms) < 120_000
                        && !dir.join(format!("result-{}.json", cmd.id)).exists()
                    {
                        out.push(cmd);
                    }
                }
            }
        }
    }
    out.sort_by_key(|c| c.at_ms);
    out.truncate(5);
    out
}
pub fn write_result(data_dir: &Path, id: &str, ok: bool, result: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("ID perintah AI tidak valid.".into());
    }
    let dir = queue_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let body = json!({"id": id, "ok": ok, "result": result.chars().take(12_000).collect::<String>()});
    std::fs::write(dir.join(format!("result-{id}.json")), body.to_string())
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(dir.join(format!("cmd-{id}.json")));
    Ok(())
}
/// Tunggu hasil executor GUI (MCP/agent). Timeout jujur:
/// GUI Lokana tidak jalan/terkunci = error, bukan sukses.
pub fn wait_result(data_dir: &Path, id: &str, timeout_ms: u64) -> Result<String, String> {
    let path = queue_dir(data_dir).join(format!("result-{id}.json"));
    let start = std::time::Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                let _ = std::fs::remove_file(&path);
                let result = v.get("result").and_then(|r| r.as_str()).unwrap_or("").to_string();
                return if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
                    Ok(result)
                } else {
                    Err(result)
                };
            }
        }
        if start.elapsed().as_millis() as u64 >= timeout_ms {
            let _ = std::fs::remove_file(queue_dir(data_dir).join(format!("cmd-{id}.json")));
            return Err("Executor GUI Lokana tidak menjawab (aplikasi tertutup/terkunci?). Perintah dibatalkan.".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
}

// ---------------- Consent summary (target + isi ringkas) ----------------

fn trunc(s: &str, max: usize) -> String {
    let t: String = s.chars().take(max).collect();
    if s.chars().count() > max { format!("{t}…") } else { t }
}
fn a_str<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(|v| v.as_str()).unwrap_or("-")
}

/// Ringkasan consent untuk SEMUA tool: target + isi ringkas
/// yang akan dieksekusi, bukan hanya nama+deskripsi generik.
/// Dipakai consent GUI MCP dan ask_confirmation agent supaya
/// user menyetujui aksi persisnya. Teks panjang dipotong;
/// audit tetap hanya hash (isi tidak masuk audit).
pub fn consent_summary(data_dir: Option<&Path>, name: &str, args: &Value) -> String {
    let head = format!("Tool: {name}");
    let body = match name {
        "lokana_context" => "Baca konteks aktif Lokana (layanan, pane, tab workbook, STOP).".into(),
        "lokana_list_services" => "Baca daftar layanan + status aktif/pane.".into(),
        "lokana_switch_service" => format!("Pindah ke layanan: {}", a_str(args, "service_id")),
        "lokana_read_page" => format!(
            "Baca teks halaman layanan {} (selector: {})",
            a_str(args, "service_id"),
            args.get("selector").and_then(|v| v.as_str()).unwrap_or("seluruh halaman")),
        "lokana_click" => format!(
            "Klik di layanan {}\nSelector: {}\nKeterangan AI: {}",
            a_str(args, "service_id"), a_str(args, "selector"),
            trunc(args.get("description").and_then(|v| v.as_str()).unwrap_or("-"), 200)),
        "lokana_type_text" => format!(
            "Ketik TANPA kirim di layanan {}\nSelector: {}\nIsi: \"{}\"\nMenimpa isi composer lama: {}",
            a_str(args, "service_id"), a_str(args, "selector"),
            trunc(a_str(args, "text"), 500),
            if args.get("replace").and_then(|v| v.as_bool()).unwrap_or(false) {
                "YA (replace=true)"
            } else { "tidak, ditolak bila composer berisi teks lain" }),
        "lokana_navigate" => format!(
            "Navigasi layanan {} ke URL: {}",
            a_str(args, "service_id"), trunc(a_str(args, "url"), 300)),
        "lokana_nav_action" => format!("Aksi navigasi {} pada layanan aktif.", a_str(args, "action")),
        "lokana_zoom" => format!("Zoom pane terlihat ke {}x.",
            args.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0)),
        "lokana_layout" => format!("Ubah layout pane menjadi {} pane.",
            args.get("mode").and_then(|v| v.as_i64()).unwrap_or(1)),
        "lokana_pane_assign" => format!(
            "Pane slot {} diisi layanan: {}",
            a_str(args, "slot"),
            args.get("service_id").and_then(|v| v.as_str()).unwrap_or("(dikosongkan)")),
        "lokana_panel" => format!("Buka/tutup panel: {}", a_str(args, "panel")),
        "lokana_workbook_list" => "Baca tab workbook Excel terbuka + aktif.".into(),
        "lokana_workbook_activate" => format!("Aktifkan tab workbook: {}", a_str(args, "path")),
        "lokana_workbook_close" => format!(
            "Tutup tab workbook: {}\nSimpan dulu: {}",
            a_str(args, "path"),
            match args.get("save").and_then(|v| v.as_bool()) {
                Some(true) => "ya",
                Some(false) => "tidak, perubahan dibuang",
                None => "tidak dinyatakan (ditolak bila kotor)",
            }),
        "lokana_file_open" => format!(
            "Buka file Excel workspace {}: {}",
            a_str(args, "workspace_id"), a_str(args, "rel")),
        "lokana_excel_read_active" => format!(
            "Baca workbook Excel AKTIF {}\nSheet: {}\nRange: {} (maks. 500 cell; nilai dan formula)",
            a_str(args, "path"), a_str(args, "sheet"), a_str(args, "range")),
        "lokana_excel_read" => format!(
            "Baca Excel workspace {} file {} sheet {} range {}",
            a_str(args, "workspace_id"), a_str(args, "path"),
            args.get("sheet").and_then(|v| v.as_str()).unwrap_or("(sheet aktif)"),
            args.get("range").and_then(|v| v.as_str()).unwrap_or("(ringkasan)")),
        "lokana_excel_edit" => {
            let edits = args.get("edits").and_then(|v| v.as_array())
                .cloned().unwrap_or_default();
            let mut lines = format!(
                "Edit file Excel TERTUTUP workspace {}: {}\nSheet: {}\n{} cell:\n",
                a_str(args, "workspace_id"), a_str(args, "path"),
                a_str(args, "sheet"), edits.len());
            for e in edits.iter().take(20) {
                lines.push_str(&format!("  {} = {}\n",
                    e.get("cell").and_then(|v| v.as_str()).unwrap_or("?"),
                    trunc(e.get("value").and_then(|v| v.as_str()).unwrap_or(""), 80)));
            }
            if edits.len() > 20 {
                lines.push_str(&format!("  …dan {} cell lain\n", edits.len() - 20));
            }
            lines.push_str(if args.get("save").and_then(|v| v.as_bool()).unwrap_or(true) {
                "save=true: backup dibuat lalu file di disk ditulis+disimpan. Workbook yang sedang terbuka di Excel/Lokana ditolak."
            } else {
                "save=false: PRATINJAU diff saja, file tidak diubah."
            });
            lines
        }
        "lokana_excel_save" => format!(
            "Simpan workbook TERBUKA lewat Excel asli (calculate+save): {}\nExecutor menolak bila tab aktif bukan file ini.",
            a_str(args, "path")),
        "lokana_draft_chat" => format!(
            "Buat draft TANPA kirim di layanan {}\nSelector composer: {}\nIsi draft: \"{}\"\nComposer berisi teks lain akan ditolak, tidak ditimpa.",
            a_str(args, "service_id"), a_str(args, "selector"),
            trunc(a_str(args, "text"), 500)),
        "lokana_send_chat" => {
            let draft_id = a_str(args, "draft_id");
            match data_dir.and_then(|d| get_draft(d, draft_id)) {
                Some(d) => format!(
                    "KIRIM satu draft chat\nLayanan: {}\nChat tujuan: {}\nURL: {}\nIsi persis: \"{}\"\nHash teks: {}\nExecutor memverifikasi composer+chat masih persis sebelum kirim; beda = batal.",
                    d.service_id,
                    if d.target_label.is_empty() { "(tidak terdeteksi)" } else { &d.target_label },
                    if d.target_url.is_empty() { "-" } else { &d.target_url },
                    trunc(&d.text, 500),
                    &d.text_hash[..16.min(d.text_hash.len())]),
                None => format!(
                    "KIRIM draft {draft_id}: draft TIDAK DITEMUKAN/kedaluwarsa di draft store. Setujui pun executor akan menolak; buat draft baru."),
            }
        }
        "lokana_stop" => "Aktifkan STOP AI: semua tool AI diblokir, antrean lama dibatalkan. Resume hanya manual dari UI.".into(),
        "lokana_audit_list" => format!("Baca audit tool AI terakhir (maks {} baris, tanpa isi teks).",
            args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20)),
        _ => format!("Tool tidak dikenal: {name}"),
    };
    format!("{head}\n{body}")
}

// ---------------- Draft store terikat ----------------

/// Draft chat terikat: teks persis + hash + chat tujuan
/// (label header + URL saat draft dibuat) + selector.
/// Disimpan backend (ai-drafts.json, kedaluwarsa 10 menit,
/// dihapus sesudah kirim) supaya consent MCP/agent bisa
/// menampilkan tujuan+isi dan executor memverifikasi ulang
/// sebelum kirim. Isi draft tidak masuk audit.
#[derive(Clone, Serialize, Deserialize)]
pub struct AiDraft {
    pub id: String,
    pub service_id: String,
    pub selector: String,
    pub send_selector: Option<String>,
    pub text: String,
    pub text_hash: String,
    pub target_label: String,
    pub target_url: String,
    pub at_ms: u64,
    pub expires_ms: u64,
}

pub fn text_hash(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn drafts_path(data_dir: &Path) -> PathBuf {
    data_dir.join("ai-drafts.json")
}
fn load_drafts(data_dir: &Path) -> Vec<AiDraft> {
    let now = now_ms();
    std::fs::read_to_string(drafts_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<AiDraft>>(&s).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|d| d.expires_ms > now && valid_id(&d.id))
        .collect()
}
fn store_drafts(data_dir: &Path, drafts: &[AiDraft]) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let tmp = data_dir.join("ai-drafts.json.tmp");
    std::fs::write(&tmp, serde_json::to_string(drafts).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let dest = drafts_path(data_dir);
    if dest.exists() { let _ = std::fs::remove_file(&dest); }
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())
}
/// Daftarkan draft dari executor GUI sesudah teks benar-benar
/// masuk composer. Hash dihitung backend dari teks persis.
pub fn save_draft(
    data_dir: &Path,
    id: &str,
    service_id: &str,
    selector: &str,
    send_selector: Option<&str>,
    text: &str,
    target_label: &str,
    target_url: &str,
) -> Result<AiDraft, String> {
    if !valid_id(id) {
        return Err("ID draft tidak valid.".into());
    }
    if text.trim().is_empty() || text.chars().count() > 4000 {
        return Err("Teks draft kosong/terlalu panjang.".into());
    }
    // Label + URL chat tujuan wajib terdeteksi: draft tanpa
    // ikatan tujuan tidak pernah boleh terkirim, jadi ditolak
    // sejak register (verifikasi kirim juga kosong = batal).
    if target_label.trim().is_empty() || target_url.trim().is_empty() {
        return Err("Chat tujuan draft tidak terdeteksi (label/URL kosong); draft tidak didaftarkan.".into());
    }
    let now = now_ms();
    let draft = AiDraft {
        id: id.to_string(),
        service_id: service_id.to_string(),
        selector: selector.to_string(),
        send_selector: send_selector.map(|s| s.to_string()),
        text: text.to_string(),
        text_hash: text_hash(text),
        target_label: trunc(target_label, 200),
        target_url: trunc(target_url, 500),
        at_ms: now,
        expires_ms: now + 10 * 60 * 1000,
    };
    let mut drafts: Vec<AiDraft> = load_drafts(data_dir)
        .into_iter().filter(|d| d.id != id).collect();
    drafts.push(draft.clone());
    if drafts.len() > 20 {
        drafts.drain(..drafts.len() - 20);
    }
    store_drafts(data_dir, &drafts)?;
    Ok(draft)
}
pub fn get_draft(data_dir: &Path, id: &str) -> Option<AiDraft> {
    if !valid_id(id) {
        return None;
    }
    load_drafts(data_dir).into_iter().find(|d| d.id == id)
        .filter(|d| d.text_hash == text_hash(&d.text))
}
pub fn delete_draft(data_dir: &Path, id: &str) {
    let drafts: Vec<AiDraft> = load_drafts(data_dir)
        .into_iter().filter(|d| d.id != id).collect();
    let _ = store_drafts(data_dir, &drafts);
}

// ---------------- Purge antrean saat STOP ----------------

/// Batalkan perintah GUI yang masih antre (STOP dinyalakan):
/// setiap waiter menerima hasil error STOP seketika, bukan
/// menunggu timeout, dan perintah lama tidak pernah jalan.
/// except_context=true menyisakan lokana_context (tetap
/// boleh saat STOP). Return jumlah yang dibatalkan.
pub fn purge_queue(data_dir: &Path, except_context: bool) -> usize {
    let dir = queue_dir(data_dir);
    let mut n = 0;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with("cmd-") || !name.ends_with(".json") {
                continue;
            }
            let cmd: Option<AiCommand> = std::fs::read_to_string(e.path())
                .ok().and_then(|t| serde_json::from_str(&t).ok());
            if let Some(cmd) = cmd {
                if except_context && cmd.tool == "lokana_context" {
                    continue;
                }
                if write_result(data_dir, &cmd.id, false,
                    "STOP AI aktif: perintah antrean lama dibatalkan, tidak dieksekusi.").is_ok() {
                    n += 1;
                }
            }
        }
    }
    n
}

// ---------------- Signature poll (cache/event) ----------------

/// Signature metadata (nama+ukuran+mtime) file yang memengaruhi
/// ai_poll: consent MCP, antrean perintah, STOP, config MCP.
/// Hanya stat metadata, TIDAK membaca isi file — watcher
/// backend membandingkan signature ini dan meng-emit event
/// wake hanya bila berubah; ai_poll meng-cache hasil per
/// signature. Poll 1 detik membaca disk tiap kali dihapus.
pub fn poll_signature(data_dir: &Path) -> String {
    fn meta_sig(path: &Path, out: &mut String) {
        match std::fs::metadata(path) {
            Ok(m) => {
                let mt = m.modified().ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos()).unwrap_or(0);
                out.push_str(&format!("{}:{}:{};", path.display(), m.len(), mt));
            }
            Err(_) => out.push_str(&format!("{}:absent;", path.display())),
        }
    }
    let mut sig = String::new();
    for dir in [data_dir.join("mcp-consent"), queue_dir(data_dir)] {
        let mut names: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|es| es.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        names.sort();
        for p in names {
            meta_sig(&p, &mut sig);
        }
        sig.push('|');
    }
    meta_sig(&stop_path(data_dir), &mut sig);
    meta_sig(&data_dir.join("mcp.json"), &mut sig);
    meta_sig(&drafts_path(data_dir), &mut sig);
    let mut h = Sha256::new();
    h.update(sig.as_bytes());
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parity_registry_same_for_mcp_and_agent() {
        let mcp: Vec<String> = mcp_tools().iter()
            .map(|t| t["name"].as_str().unwrap().to_string()).collect();
        let agent: Vec<String> = agent_tools().iter()
            .map(|t| t["function"]["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(mcp, agent, "Muse MCP dan API-key agent: tool sama persis");
        for must in ["lokana_context", "lokana_switch_service", "lokana_read_page",
                     "lokana_click", "lokana_type_text", "lokana_navigate",
                     "lokana_zoom", "lokana_layout", "lokana_pane_assign",
                      "lokana_workbook_activate", "lokana_workbook_close",
                      "lokana_file_open", "lokana_excel_edit", "lokana_excel_save",
                      "lokana_excel_read_active",
                     "lokana_draft_chat", "lokana_send_chat", "lokana_stop"] {
            assert!(mcp.iter().any(|n| n == must), "tool parity hilang: {must}");
        }
        assert!(needs_confirm("lokana_send_chat"));
        assert!(needs_confirm("lokana_excel_edit"));
        assert!(needs_confirm("lokana_click"));
        assert!(!needs_confirm("lokana_context"));
        assert!(!needs_confirm("lokana_draft_chat"), "draft saja, kirim yang konfirmasi");
        assert!(!needs_confirm("lokana_excel_read_active"), "read aktif tidak minta consent tulis");
        assert!(!stop_blocks("lokana_excel_read_active", true), "STOP tetap mengizinkan read-only");
    }

    #[test]
    fn validate_anti_blast_and_bounds() {
        assert!(validate("lokana_send_chat", &json!({"draft_id": "d1"})).is_ok());
        assert!(validate("lokana_send_chat", &json!({"text": "halo"})).is_err(),
            "kirim tanpa draft ditolak");
        assert!(validate("lokana_send_chat",
            &json!({"draft_id": "d1", "recipients": ["a", "b"]})).is_err(), "blast ditolak");
        assert!(validate("lokana_draft_chat",
            &json!({"service_id": "wa", "selector": "x", "text": "hi", "auto_reply": true})).is_err());
        assert!(validate("lokana_zoom", &json!({"scale": 3.0})).is_err());
        assert!(validate("lokana_layout", &json!({"mode": 3})).is_err());
        assert!(validate("lokana_layout", &json!({"mode": 4})).is_ok());
        assert!(validate("tidak_ada", &json!({})).is_err());
        assert!(validate("lokana_switch_service", &json!({})).is_err());
    }

    #[test]
    fn stop_blocks_and_send_rate() {
        assert!(stop_blocks("lokana_click", true));
        assert!(!stop_blocks("lokana_context", true));
        assert!(!stop_blocks("lokana_click", false));
        assert!(send_rate_ok(&[], 100_000));
        assert!(!send_rate_ok(&[95_000], 100_000), "1 per 10 detik");
        assert!(send_rate_ok(&[80_000], 100_000));
        let many: Vec<u64> = (0..20).map(|i| 100_000 + i * 11_000).collect();
        assert!(!send_rate_ok(&many, 100_000 + 20 * 11_000), "maks 20/jam");
    }

    #[test]
    fn stop_corrupt_fail_closed_quarantine() {
        let dir = std::env::temp_dir().join(format!(
            "lokana-stop-corrupt-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(stop_path(&dir), "{rusak").unwrap();
        assert!(stop_active(&dir), "STOP rusak = aktif, bukan mati");
        // Data rusak utuh di karantina, file STOP baru valid aktif.
        let quarantined: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt-"))
            .collect();
        assert_eq!(quarantined.len(), 1);
        assert_eq!(std::fs::read_to_string(quarantined[0].path()).unwrap(), "{rusak");
        assert!(stop_active(&dir));
        // Resume manual tetap bisa.
        set_stop(&dir, false, "ui-manual").unwrap();
        assert!(!stop_active(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_agent_tools_all_blocked_by_stop() {
        for name in ["scrape_text", "click", "write_file", "read_csv",
                     "remember", "capture_screenshot", "excel_apply_edit"] {
            assert!(agent_legacy_stop_blocks(name, true), "{name} wajib terblokir STOP");
            assert!(!agent_legacy_stop_blocks(name, false));
        }
    }

    #[test]
    fn queue_roundtrip_and_stop_gate() {
        let dir = std::env::temp_dir().join(format!("lokana-ai-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cmd = enqueue(&dir, "mcp", "lokana_layout", &json!({"mode": 2})).unwrap();
        assert_eq!(pending(&dir).len(), 1);
        write_result(&dir, &cmd.id, true, "{\"ok\":true}").unwrap();
        assert_eq!(wait_result(&dir, &cmd.id, 1000).unwrap(), "{\"ok\":true}");
        assert!(pending(&dir).is_empty());
        set_stop(&dir, true, "test").unwrap();
        assert!(enqueue(&dir, "agent", "lokana_layout", &json!({"mode": 1})).is_err(),
            "STOP memblokir antrean");
        assert!(enqueue(&dir, "agent", "lokana_context", &json!({})).is_ok(),
            "context tetap boleh saat STOP");
        audit(&dir, "mcp", "lokana_layout", &json!({"mode": 2}), "ok");
        assert_eq!(audit_list(&dir, 5)["audit"].as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn consent_summary_target_and_content_all_tools() {
        // Setiap tool: summary menyebut tool + target/isi
        // persisnya, bukan deskripsi generik saja.
        let cases: Vec<(&str, Value, &str)> = vec![
            ("lokana_click", json!({"service_id":"wa1","selector":"#kirim","description":"tombol kirim"}), "#kirim"),
            ("lokana_type_text", json!({"service_id":"wa1","selector":"#box","text":"halo pelanggan"}), "halo pelanggan"),
            ("lokana_navigate", json!({"service_id":"wa1","url":"https://web.whatsapp.com/"}), "web.whatsapp.com"),
            ("lokana_workbook_close", json!({"path":"D:/data.xlsx","save":false}), "D:/data.xlsx"),
            ("lokana_excel_edit", json!({"workspace_id":"ws1","path":"data.xlsx","sheet":"Sheet1","save":false,"edits":[{"cell":"A1","value":"123"}]}), "A1 = 123"),
            ("lokana_excel_save", json!({"path":"D:/data.xlsx"}), "D:/data.xlsx"),
            ("lokana_excel_read_active", json!({"path":"D:/data.xlsx","sheet":"Piutang","range":"A1:D20"}), "A1:D20"),
            ("lokana_draft_chat", json!({"service_id":"wa1","selector":"#box","text":"draft isi"}), "draft isi"),
            ("lokana_switch_service", json!({"service_id":"excel"}), "excel"),
            ("lokana_file_open", json!({"workspace_id":"ws1","rel":"laporan.xlsx"}), "laporan.xlsx"),
        ];
        for (name, args, needle) in cases {
            let sum = consent_summary(None, name, &args);
            assert!(sum.contains(name) && sum.contains(needle),
                "summary {name} harus berisi target/isi {needle}: {sum}");
        }
        // Semua tool terdaftar punya summary non-generik.
        for def in TOOLS {
            let sum = consent_summary(None, def.name, &json!({}));
            assert!(sum.lines().count() >= 2, "summary {} dua baris+", def.name);
        }
        // save=false dinyatakan pratinjau; save absen = tulis.
        let dry = consent_summary(None, "lokana_excel_edit",
            &json!({"workspace_id":"w","path":"a.xlsx","sheet":"S","save":false,"edits":[{"cell":"B2","value":"x"}]}));
        assert!(dry.contains("PRATINJAU"), "{dry}");
        let wet = consent_summary(None, "lokana_excel_edit",
            &json!({"workspace_id":"w","path":"a.xlsx","sheet":"S","edits":[{"cell":"B2","value":"x"}]}));
        assert!(wet.contains("save=true"), "{wet}");
    }

    #[test]
    fn schema_save_straight_and_unknown_args_rejected() {
        let def = tool_def("lokana_excel_edit").unwrap();
        let schema = schema(def);
        assert_eq!(schema["properties"]["save"]["type"], "boolean",
            "save ada di skema excel_edit");
        assert!(validate("lokana_excel_edit", &json!({
            "workspace_id":"w","path":"a.xlsx","sheet":"S","save":false,
            "edits":[{"cell":"A1","value":"1"}]})).is_ok());
        assert!(validate("lokana_excel_edit", &json!({
            "workspace_id":"w","path":"a.xlsx","sheet":"S","save":"ya",
            "edits":[{"cell":"A1","value":"1"}]})).is_err(), "save non-boolean ditolak");
        assert!(validate("lokana_context", &json!({"hantu":1})).is_err(),
            "argumen di luar skema ditolak");
        assert!(validate("lokana_excel_save", &json!({})).is_err(),
            "excel_save wajib path target");
        assert!(validate("lokana_excel_save", &json!({"path":"D:/a.xlsx"})).is_ok());
    }

    #[test]
    fn active_excel_read_schema_requires_explicit_bounded_range_inputs() {
        let def = tool_def("lokana_excel_read_active").expect("tool terdaftar");
        let schema = schema(def);
        assert_eq!(schema["required"], json!(["path", "sheet", "range"]));
        assert_eq!(schema["properties"]["path"]["type"], "string");
        assert_eq!(schema["properties"]["sheet"]["type"], "string");
        assert_eq!(schema["properties"]["range"]["type"], "string");
        assert!(validate("lokana_excel_read_active", &json!({
            "path":"C:/data/piutang.xlsx", "sheet":"Piutang", "range":"A1:D20"
        })).is_ok());
        for args in [
            json!({"path":"C:/data/piutang.xlsx", "sheet":"Piutang"}),
            json!({"path":"C:/data/piutang.xlsx", "range":"A1:D20"}),
            json!({"sheet":"Piutang", "range":"A1:D20"}),
            json!({"path":"C:/data/piutang.xlsx", "sheet":"Piutang", "range":"A1:D20", "write":true}),
        ] {
            assert!(validate("lokana_excel_read_active", &args).is_err(),
                "read aktif menolak argumen kurang/di luar skema: {args}");
        }
    }

    #[test]
    fn draft_bound_text_hash_target_and_purge_stop() {
        let dir = std::env::temp_dir().join(format!("lokana-ai-draft-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let d = save_draft(&dir, "draft-abc-1", "wa1", "#box", Some("#send"),
            "Halo, stok masih ada.", "Budi Pelanggan", "https://web.whatsapp.com/")
            .unwrap();
        assert_eq!(d.text_hash, text_hash("Halo, stok masih ada."));
        let got = get_draft(&dir, "draft-abc-1").unwrap();
        assert_eq!(got.target_label, "Budi Pelanggan");
        // Consent kirim menampilkan tujuan + isi persis draft.
        let sum = consent_summary(Some(&dir), "lokana_send_chat",
            &json!({"draft_id":"draft-abc-1"}));
        assert!(sum.contains("Budi Pelanggan") && sum.contains("stok masih ada"), "{sum}");
        delete_draft(&dir, "draft-abc-1");
        assert!(get_draft(&dir, "draft-abc-1").is_none());
        // Label/URL tujuan kosong (termasuk whitespace saja)
        // ditolak sejak register: tidak ada draft tanpa ikatan.
        assert!(save_draft(&dir, "draft-kosong-1", "wa1", "#box", None,
            "Halo.", "", "https://web.whatsapp.com/").is_err(),
            "label kosong ditolak");
        assert!(save_draft(&dir, "draft-kosong-2", "wa1", "#box", None,
            "Halo.", "Budi Pelanggan", "  ").is_err(),
            "URL kosong ditolak");
        // Purge STOP: antrean lama dibatalkan dengan hasil
        // error, context disisakan.
        let c1 = enqueue(&dir, "mcp", "lokana_layout", &json!({"mode":2})).unwrap();
        let c2 = enqueue(&dir, "mcp", "lokana_context", &json!({})).unwrap();
        assert_eq!(purge_queue(&dir, true), 1);
        let err = wait_result(&dir, &c1.id, 1000).unwrap_err();
        assert!(err.contains("STOP"), "{err}");
        let pending_ids: Vec<String> = pending(&dir).iter().map(|c| c.id.clone()).collect();
        assert_eq!(pending_ids, vec![c2.id]);
        // Signature berubah saat file antrean/STOP berubah.
        let sig1 = poll_signature(&dir);
        set_stop(&dir, true, "test").unwrap();
        assert_ne!(sig1, poll_signature(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
