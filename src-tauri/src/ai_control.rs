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
// - Kirim chat: hanya dari draft (draft_id), satu penerima,
//   rate-limit, tidak ada blast/auto-reply. Argumen bulk
//   ditolak validasi sebelum antrean.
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
    ToolDef { name: "lokana_type_text", description: "Ketik ke input/composer tanpa mengirim. Wajib konfirmasi user.", risk: Risk::Confirm, backend: false, properties: r#"{"service_id":{"type":"string"},"selector":{"type":"string"},"text":{"type":"string"}}"#, required: &["service_id", "selector", "text"] },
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
    ToolDef { name: "lokana_excel_edit", description: "Edit cell Excel workspace berizin edit: backup+audit, wajib konfirmasi. save=true simpan via file apply.", risk: Risk::Confirm, backend: true, properties: r#"{"workspace_id":{"type":"string"},"path":{"type":"string"},"sheet":{"type":"string"},"edits":{"type":"array","minItems":1,"maxItems":100,"items":{"type":"object","properties":{"cell":{"type":"string"},"value":{"type":"string"}},"required":["cell","value"]}}}"#, required: &["workspace_id", "path", "sheet", "edits"] },
    ToolDef { name: "lokana_excel_save", description: "Simpan workbook aktif lewat Excel asli (COM calculate+save, backup+audit). Wajib konfirmasi.", risk: Risk::Confirm, backend: false, properties: "{}", required: &[] },
    ToolDef { name: "lokana_draft_chat", description: "Buat draft chat: ketik ke composer TANPA kirim, kembalikan draft_id. User meninjau dulu.", risk: Risk::Draft, backend: false, properties: r#"{"service_id":{"type":"string"},"selector":{"type":"string"},"text":{"type":"string"},"send_selector":{"type":"string"}}"#, required: &["service_id", "selector", "text"] },
    ToolDef { name: "lokana_send_chat", description: "Kirim SATU draft yang sudah dibuat. Wajib konfirmasi user, rate-limit, tanpa blast/auto-reply.", risk: Risk::Confirm, backend: false, properties: r#"{"draft_id":{"type":"string"}}"#, required: &["draft_id"] },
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
    std::fs::read_to_string(stop_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("stopped").and_then(|b| b.as_bool()))
        .unwrap_or(false)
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
                     "lokana_draft_chat", "lokana_send_chat", "lokana_stop"] {
            assert!(mcp.iter().any(|n| n == must), "tool parity hilang: {must}");
        }
        assert!(needs_confirm("lokana_send_chat"));
        assert!(needs_confirm("lokana_excel_edit"));
        assert!(needs_confirm("lokana_click"));
        assert!(!needs_confirm("lokana_context"));
        assert!(!needs_confirm("lokana_draft_chat"), "draft saja, kirim yang konfirmasi");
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
}
