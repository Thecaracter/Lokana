// Lokana MCP Server dasar (stdio, JSON-RPC 2.0).
//
// Keamanan:
// - Default MATI. User menyalakan dari Muse side panel.
// - Client wajib mengirim env LOKANA_MCP_TOKEN yang cocok dengan token
//   lokal di app data dir. Token bisa dirotasi dari panel.
// - Tool hanya baca + draft. Tidak ada kirim pesan, edit, delete, atau
//   bypass login. Workspace/Excel tetap memakai izin per folder,
//   STOP, anti-traversal, dan audit log yang sama dengan panel Excel.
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
    std::fs::read_to_string(config_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(data_dir: &Path, cfg: &McpConfig) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let tmp = data_dir.join("mcp.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, config_path(data_dir)).map_err(|e| e.to_string())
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

pub fn tools_list() -> Value {
    json!([
        {"name":"notifications_list","description":"Baca notifikasi terbaru yang tercatat Lokana. Read-only, maks 50.","inputSchema":{"type":"object","properties":{"limit":{"type":"integer","minimum":1,"maximum":50},"service_id":{"type":"string"}},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"workspace_list","description":"Daftar workspace berizin dan izin CRUD-nya. Path folder tidak diekspos.","inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"workspace_list_files","description":"Daftar file di workspace berizin read.","inputSchema":{"type":"object","properties":{"workspace_id":{"type":"string"},"subdir":{"type":"string"}},"required":["workspace_id"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"excel_read_range","description":"Baca range Excel .xlsx di workspace berizin read. Maks 100 baris x 30 kolom.","inputSchema":{"type":"object","properties":{"workspace_id":{"type":"string"},"path":{"type":"string"},"sheet":{"type":"string"},"range":{"type":"string"}},"required":["workspace_id","path"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"excel_summarize","description":"Ringkasan lokal Excel dan analisis admin kongsi dasar.","inputSchema":{"type":"object","properties":{"workspace_id":{"type":"string"},"path":{"type":"string"}},"required":["workspace_id","path"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"reply_draft","description":"Buat draft balasan saja. Tidak mengirim pesan; user wajib meninjau dan mengonfirmasi di Lokana.","inputSchema":{"type":"object","properties":{"service":{"type":"string"},"contact":{"type":"string"},"context":{"type":"string"},"tone":{"type":"string","enum":["ramah","singkat","formal"]}},"required":["service","contact","context"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"token_estimate","description":"Estimasi kasar token teks untuk perencanaan budget.","inputSchema":{"type":"object","properties":{"text":{"type":"string"}},"required":["text"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}}
    ])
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

fn call_tool(data_dir: &Path, name: &str, args: &Value) -> Result<String, String> {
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
        "excel_summarize" | "excel_audit" => {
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
                "instructions": "Tool Lokana read-only + draft. Workspace/Excel hanya folder berizin user; kirim/edit/hapus tidak tersedia lewat MCP."
            })))
        }
        "server/discover" => Some(shape_result(id, json!({
            "supportedVersions": [MODERN_VERSION],
            "capabilities": {"tools": {"listChanged": false}},
            "instructions": "Tool Lokana read-only + draft; workspace/Excel hanya folder berizin user.",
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
            let known = ["notifications_list","workspace_list","workspace_list_files","excel_read_range","excel_summarize","excel_audit","reply_draft","token_estimate"];
            if !known.contains(&name) {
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
        assert_eq!(ok["result"]["tools"].as_array().unwrap().len(), 7);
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

}
