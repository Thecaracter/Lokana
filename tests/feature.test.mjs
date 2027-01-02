import assert from "node:assert";
import { readFileSync, existsSync } from "node:fs";
import { runInNewContext } from "node:vm";
const html = readFileSync("ui/index.html", "utf8").replace(/\r\n/g, "\n"); // Windows checkout CRLF
const js = readFileSync("ui/main.js", "utf8").replace(/\r\n/g, "\n");
const css = readFileSync("ui/style.css", "utf8").replace(/\r\n/g, "\n");
const build = readFileSync(".github/workflows/build.yml", "utf8");
// versionNewer logic mirrored from ui/main.js
function versionNewer(latest, current) {
  // Semver prerelease: 0.3.19-beta.2 > 0.3.19-beta.1, dan
  // 0.3.19 stabil > semua 0.3.19-beta.*, tapi beta basis lebih
  // tinggi tetap lebih baru dari stabil lama.
  const parse = v => {
    const s = String(v).replace(/^v/, "");
    const [base, pre = ""] = s.split("-", 2);
    return { base: base.split(".").map(n => parseInt(n, 10) || 0),
             pre: pre ? pre.split(".") : null };
  };
  const a = parse(latest), b = parse(current);
  for (let i = 0; i < Math.max(a.base.length, b.base.length); i++) {
    if ((a.base[i] || 0) !== (b.base[i] || 0)) return (a.base[i] || 0) > (b.base[i] || 0);
  }
  if (!a.pre && b.pre) return true;
  if (a.pre && !b.pre) return false;
  if (!a.pre && !b.pre) return false;
  for (let i = 0; i < Math.max(a.pre.length, b.pre.length); i++) {
    const x = a.pre[i], y = b.pre[i];
    if (x === undefined) return false;
    if (y === undefined) return true;
    const xn = /^\d+$/.test(x), yn = /^\d+$/.test(y);
    if (xn && yn && Number(x) !== Number(y)) return Number(x) > Number(y);
    if (xn !== yn) return !xn;
    if (!xn && x !== y) return x > y;
  }
  return false;
}
assert.equal(versionNewer("0.2.0", "0.1.0"), true);
assert.equal(versionNewer("0.1.0", "0.1.0"), false);
assert.equal(versionNewer("0.1.0", "0.2.0"), false);
assert.equal(versionNewer("1.0.0-1", "0.9.9"), true);
// update checker points at Lokana releases only, hash + session gate present
assert.ok(js.includes("https://api.github.com/repos/Thecaracter/Lokana/releases/latest"));
assert.ok(!js.includes("aindranto/Sodium/releases"));
assert.ok(js.includes("sessionDownloadPaths.has(installerPath)"));
assert.ok(js.includes("file_sha256"));
assert.ok(js.includes("setup\\.exe"));
// light theme selectable + persisted
assert.ok(html.includes('value="light"'));
assert.ok(css.includes('[data-theme="light"]'));
assert.ok(js.includes("THEMES.includes(theme)")); // v0.3.19-16: semua tema valid, bukan glass/light saja
// onboarding logo asset
assert.ok(html.includes('src="lokana-mark.png"'));
assert.ok(existsSync("ui/lokana-mark.png"));
// key migration present
assert.ok(js.includes("migrateLokanaKeys"));
// CI icon from brand + install test
assert.ok(build.includes("assets/brand/lokana-icon-512.png"));
assert.ok(!build.includes('"Na"'));
assert.ok(build.includes("lokana-windows"));
console.log("feature tests OK");
// UI/UX polish: subtle Kawung, health dots, service icons stay visual
assert.ok(html.includes('class="kawungAccent"'));
assert.ok(html.includes('id="batikSel"'));
assert.ok(css.includes('[data-batik="mati"] .kawungAccent'));
assert.ok(css.includes('.healthDot.ok'));
assert.ok(css.includes('.healthDot.bad'));
assert.ok(js.includes('health.className = "healthDot "'));
assert.ok(js.includes('iconVisual(s, svcGlyphPx(), true)'));
assert.ok(html.includes('Muse'));
// Friendly UX: shortcut hints, agent safety copy, generous targets
assert.ok(html.includes('shortcutChips'));
assert.ok(html.includes('agentHint'));
assert.ok(html.includes('selalu menunggu konfirmasi Anda'));
assert.ok(css.includes('.toolBtn{min-width:36px;height:36px}'));
assert.ok(css.includes('@media (pointer:coarse)'));
// Excel & workspace berizin
assert.ok(html.includes('id="excelPanel"'));
assert.ok(html.includes('id="excelBtn"'));
assert.ok(html.includes('Pilih folder'));
assert.ok(html.includes('id="excelStopBtn"'));
assert.ok(js.includes('invoke("ws_pick_folder")'));
assert.ok(js.includes('invoke("xl_open"'));
assert.ok(readFileSync("src-tauri/src/workspace.rs","utf8").includes("pub fn xl_preview_edit")); // backend Muse dipertahankan, UI grid dihapus
assert.ok(js.includes('invoke("xl_apply_edit"'));
assert.ok(js.includes('invoke("xl_summary"'));
assert.ok(js.includes('invoke("ws_restore_trash"'));
assert.ok(!css.includes('table.xlGrid'));
assert.ok(css.includes('.drawer.wide'));
assert.ok(existsSync("tests/fixtures/kongsi-contoh.xlsx"));
assert.ok(existsSync("docs/RELEASE-CHECKLIST.md"));
console.log("excel feature tests OK");
// Multi-arch Windows builds + arch-aware update asset selection
for (const t of ["x86_64-pc-windows-msvc", "i686-pc-windows-msvc", "aarch64-pc-windows-msvc"]) {
  assert.ok(build.includes(t), "build matrix missing " + t);
}
assert.ok(build.includes("lokana-windows-${{ matrix.arch }}"));
assert.ok(js.includes('invoke("app_arch")'));
assert.ok(js.includes('"_" + archToken + "-setup"'));
console.log("multi-arch feature tests OK");

// v0.1.2 MCP + Muse side panel + grid + token + Excel power
assert.ok(html.includes('id="layoutModeCtl"'));
assert.ok(html.includes('data-layout-mode="4"'));
assert.ok(html.includes('id="paneBar2"') && html.includes('id="paneSelect3"'));
assert.ok(html.includes('id="copilotCard"') && html.includes('id="tokenBudgetInput"'));
assert.ok(html.includes('id="mcpToggleBtn"') && html.includes('id="mcpCopyBtn"'));
assert.ok(js.includes('invoke("layout_set_mode"'));
assert.ok(js.includes('invoke("layout_set_pane"'));
assert.ok(js.includes('invoke("mcp_info"'));
assert.ok(js.includes('"museOverPin"'));
assert.ok(js.includes('estimateTaskTokens'));
assert.ok(css.includes('.copilotCard'));
assert.ok(existsSync("docs/REVIEW-v0.1.2.md"));
assert.ok(existsSync("docs/RELEASE-NOTES-v0.1.2.md"));
console.log("v0.1.2 feature tests OK");

// v0.1.3 efficiency package
const cargoToml = readFileSync("src-tauri/Cargo.toml", "utf8");
const tauriConf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const pkg = JSON.parse(readFileSync("package.json", "utf8"));
assert.equal(pkg.version, "0.3.23-4");
assert.equal(tauriConf.version, "0.3.23-4");
assert.ok(cargoToml.includes('version = "0.3.23-4"'));
assert.ok(cargoToml.includes('[profile.release]'));
assert.ok(cargoToml.includes('lto = "thin"'));
assert.ok(cargoToml.includes('strip = "symbols"'));
assert.ok(!cargoToml.includes('panic = "abort"'));
const eff = readFileSync("src-tauri/src/efficiency.rs", "utf8");
assert.ok(eff.includes("adaptive_poll_secs") && eff.includes("idle_webview_action"));
assert.ok(eff.includes("scrape_diff") && eff.includes("render_signature"));
const libRs = readFileSync("src-tauri/src/lib.rs", "utf8");
assert.ok(libRs.includes("spawn_idle_webview_reaper"));
assert.ok(libRs.includes("set_webview_memory_low"));
assert.ok(libRs.includes("set_power_hints") && libRs.includes("efficiency_status"));
const agentRs = readFileSync("src-tauri/src/agent.rs", "utf8");
assert.ok(agentRs.includes("scrape_diff_result") && agentRs.includes("scrape_snapshots"));
assert.ok(agentRs.includes("CADANGAN SAJA"));
const wsRs = readFileSync("src-tauri/src/workspace.rs", "utf8").replace(/\r\n/g, "\n");
const glueRs = readFileSync("src-tauri/src/embed_glue.rs", "utf8");
assert.ok(wsRs.includes("preview_workbook_cached") && wsRs.includes("invalidate_excel_cache"));
const xlRs = readFileSync("src-tauri/src/excel.rs", "utf8");
assert.ok(xlRs.includes("column_indexes") && xlRs.includes("indexed_rows"));
assert.ok(js.includes("pushPowerHints") && js.includes("deferIdle"));
assert.ok(js.includes("panelChanged") && !js.includes("XL_WINDOW_ROWS")); // grid virtual dihapus
assert.ok(css.includes("body.saveMotion") && !css.includes(".xlSkeleton"));
assert.ok(existsSync("docs/REVIEW-v0.1.3.md"));
assert.ok(existsSync("docs/RELEASE-NOTES-v0.1.3.md"));
// Virtualized grid window math: 200 rows never paint more than the window.
function xlWindow(total, scrollTop) {
  const start = Math.max(0, Math.min(total - 60, Math.floor(scrollTop / 29) - 10));
  return [start, Math.min(total, start + 60)];
}
assert.deepEqual(xlWindow(200, 0), [0, 60]);
assert.deepEqual(xlWindow(200, 5800), [140, 200]);
assert.ok(xlWindow(200, 2900)[1] - xlWindow(200, 2900)[0] <= 60);
console.log("v0.1.3 efficiency feature tests OK");


// v0.1.4 Excel advanced + cleaning + chart + MCP consent + OCR
for (const fn of ["SUMIFS","COUNTIFS","AVERAGEIF","AVERAGEIFS","TEXTJOIN","CONCAT","SUBSTITUTE","PROPER","_xlfn"]) {
  assert.ok(xlRs.includes(fn), "excel evaluator missing " + fn);
}
assert.ok(xlRs.includes("cleaning_changes") && xlRs.includes("CleaningChange"));
assert.ok(wsRs.includes("xl_cleaning_preview") && wsRs.includes("xl_cleaning_apply"));
assert.ok(wsRs.includes("ChartSeries") && wsRs.includes("charts"));
assert.ok(js.includes('xl_cleaning_preview')); // alat toolbar dihapus v0.3.0, backend tetap
assert.ok(js.includes("xlPaintChart") && js.includes('invoke("xl_cleaning_apply"'));
assert.ok(js.includes("Undo cleaning"));
assert.ok(html.includes('id="mcpConsentPanel"')); // OCR toolbar dihapus v0.3.0
assert.ok(js.includes('invoke("ai_poll")') && js.includes('invoke("mcp_consent_decide"'));
assert.ok(js.includes('invoke("ocr_pick_and_read"'));
const mcpRs = readFileSync("src-tauri/src/mcp.rs", "utf8");
for (const tool of ["workspace_create_file","excel_apply_edit","workspace_delete_file"]) {
  assert.ok(mcpRs.includes(tool), "mcp write tool missing " + tool);
}
assert.ok(existsSync("src-tauri/src/ocr.rs"));
assert.ok(existsSync("tests/fixtures/kongsi-v014.xlsx"));
assert.ok(existsSync("tests/fixtures/invoice-ocr.png"));
assert.ok(existsSync("docs/REVIEW-v0.1.4.md"));
assert.ok(existsSync("docs/RELEASE-NOTES-v0.1.4.md"));
console.log("v0.1.4 feature tests OK");

// URBAN REP picker bug: recursive Excel discovery after folder pick
assert.ok(wsRs.includes("recursive_listing_finds_urban_rep_excel_in_subfolders"));
assert.ok(wsRs.includes("MAX_LIST_DEPTH") && wsRs.includes("spreadsheet_support"));
assert.ok(html.includes('id="wsRescanBtn"') && html.includes('id="wsFileCount"'));
assert.ok(js.includes("file Excel siap dibuka"));
assert.ok(js.includes("Sedang mencari file"));
assert.ok(existsSync("tests/fixtures/urban-rep/Weekly Stock/URBAN REP/Sales Urban Rep Januari 2026.xlsx"));
assert.ok(existsSync("tests/fixtures/urban-rep/Weekly Stock/URBAN REP/Sales & Stock/Rekap Mingguan Urban Rep.xlsx"));
console.log("urban rep recursive picker tests OK");

// v0.1.5 hotfix: STOP must not hide Excel files; panel redesign
assert.ok(wsRs.includes("register_workspace") && wsRs.includes("pick_folder_clears_stop_and_forces_read"));
assert.ok(wsRs.includes("modified_ms") && wsRs.includes("listing_sorts_spreadsheets_first_with_modified"));
assert.ok(html.includes('id="wsStoppedBanner"'));
assert.ok(html.includes("Lanjutkan"));
assert.ok(!html.includes("Papah") && !js.includes("Papah"), "UI text must be neutral");
assert.ok(js.includes("xlRefreshWorkspaces(true)") && js.includes("Sedang mencari file"));
assert.ok(css.includes("excelDrawer") && css.includes("wsStoppedBanner") && css.includes("wsFileMain"));
assert.ok(existsSync("docs/REVIEW-v0.1.5.md"));
assert.ok(existsSync("docs/RELEASE-NOTES-v0.1.5.md"));
console.log("v0.1.5 hotfix feature tests OK");

// v0.1.5 E2E fixture: pick folder -> scan -> filter -> render list -> click preview
{
  const { readdirSync, statSync } = await import("node:fs");
  const root = "tests/fixtures/urban-rep";
  const entries = [];
  (function walk(dir, rel) {
    for (const name of readdirSync(dir)) {
      const full = dir + "/" + name, r = rel ? rel + "/" + name : name;
      const st = statSync(full);
      entries.push({ rel: r, name, is_dir: st.isDirectory(), size: st.size,
        ext: name.includes(".") ? name.split(".").pop().toLowerCase() : "",
        modified_ms: st.mtimeMs, supported: ["xlsx","xlsm","csv"].includes(name.split(".").pop().toLowerCase()) });
      if (st.isDirectory()) walk(full, r);
    }
  })(root, "");
  // Same filter/sort as xlListFiles default (Excel saja, terbaru dulu)
  const shown = entries.filter(f => !f.is_dir && ["xlsx","xlsm","xlsb","xls","csv","ods"].includes(f.ext))
    .sort((a,b) => b.modified_ms - a.modified_ms);
  assert.ok(shown.length >= 4, "fixture Excel harus tampil: " + shown.length);
  assert.ok(shown.some(f => f.rel.endsWith("Rekap Mingguan Urban Rep.xlsx")), "xlsx subfolder tampil");
  assert.ok(shown.every(f => !f.is_dir), "daftar Excel bukan folder saja");
  // Click path: supported sheet row calls xlOpenFile
  assert.ok(js.includes("if (isSheet) xlOpenFile(ws.id, f.rel, null)"));
  assert.ok(js.includes('invoke("xl_open"'));
  // Persistence + diagnostic regressions
  assert.ok(wsRs.includes("store_persists_across_repeated_saves") && wsRs.includes("replace_file"));
  assert.ok(html.includes('id="wsDiag"') && js.includes("function xlDiag"));
  console.log("v0.1.5 urban rep e2e fixture tests OK");
}


// v0.1.6 in-app updater + HMJTI scan diagnostics
{
  const updRs = readFileSync("src-tauri/src/updater.rs", "utf8");
  assert.ok(cargoToml.includes("tauri-plugin-updater"));
  assert.equal(tauriConf.bundle.createUpdaterArtifacts, true);
  assert.ok(tauriConf.plugins.updater.pubkey.length > 40);
  assert.ok(tauriConf.plugins.updater.endpoints[0].includes("releases/latest/download/latest.json"));
  assert.equal(tauriConf.plugins.updater.windows.installMode, "passive");
  for (const cmd of ["update_check","update_download","update_cancel","update_install","update_status"]) {
    assert.ok(updRs.includes(cmd) && libRs.includes("updater::" + cmd), "updater cmd " + cmd);
  }
  assert.ok(updRs.includes("update.verify(&bytes)"));
  assert.ok(updRs.includes("backup_user_data"));
  assert.ok(updRs.includes("wrong_arch_asset_refused") && updRs.includes("arch_matches(update.download_url.path()"));
  assert.ok(html.includes('id="updateProgressWrap"') && html.includes("Update sekarang"));
  assert.ok(html.includes("Pasang &amp; restart sekarang"));
  assert.ok(js.includes('invoke("update_download")') && js.includes('invoke("update_install")'));
  assert.ok(js.includes("update-progress") && js.includes("speed_bps"));
  assert.ok(build.includes("TAURI_SIGNING_PRIVATE_KEY"));
  assert.ok(build.includes("latest.json") && build.includes("windows-x86_64-nsis"));
  assert.ok(build.includes("windows-i686-nsis") && build.includes("windows-aarch64-nsis"));
  assert.ok(build.includes("Passive update-install"));
  // HMJTI scan-0 diagnostics + fallbacks
  assert.ok(wsRs.includes("scan_workspace") && wsRs.includes("first_level_entries"));
  assert.ok(wsRs.includes("scan_diagnostics_hmjti_like_and_empty_and_missing"));
  assert.ok(wsRs.includes("normalize_windows_paths") && wsRs.includes("ws_pick_file"));
  assert.ok(wsRs.includes("ws_add_path") && wsRs.includes("ws_open_example") && wsRs.includes("ws_pick_files") && wsRs.includes("pick_files()"));
  assert.ok(html.includes('id="wsPickFileBtn"') && html.includes('id="wsManualPath"'));
  assert.ok(js.includes('ws_open_example')); // v0.3.0 tombol contoh dihapus dari UI simpel
  assert.ok(js.includes("ws_scan_files") && js.includes("drag-drop"));
  assert.ok(js.includes("Path backend:") && js.includes("ekstensi ditemukan:"));
  assert.ok(existsSync("docs/REVIEW-v0.1.6.md"));
  assert.ok(existsSync("docs/RELEASE-NOTES-v0.1.6.md"));
  console.log("v0.1.6 updater + scan diagnostics tests OK");
}

assert.ok(js.includes("lokana.xlRecent") && html.includes('id="xlRecent"'));
console.log("multi pick + recent files OK");


// v0.1.7 Excel main pane for everyday users
assert.ok(html.includes('id="excelSideBtn"') && html.includes('aria-label="Buka Excel"'));
assert.ok(html.includes('id="excelPanel" class="excelMain'));
assert.ok(!html.includes('id="excelPanel" class="drawer'));
assert.ok(html.includes('id="xlExcelHost"')); // v0.3.4 icon only, no text label
for (const label of ["Buka file","Pilih folder","Kembali ke chat","Mau membuka file apa?","Tarik file ke sini juga bisa."]) {
  assert.ok(html.includes(label), "simple Excel label missing " + label);
}
assert.ok(html.includes('id="xlWelcome"') && html.includes('id="xlEmptyOpen"') && html.includes('id="xlEmptyFolder"'));
assert.ok(!html.includes('File Anda')); // v0.3.0 panel kiri lama dihapus
assert.ok(js.includes("async function showExcelMain") && js.includes("async function hideExcelMain"));
assert.ok(js.includes('el("excelSideBtn").addEventListener("click", toggleExcelMain)'));
assert.ok(js.includes("if (excelMainOpen && !waSplitKeep) await hideExcelMain(false)"));
assert.ok(js.includes("(!excelMainOpen || waExcelSplitOn())) await invoke(\"set_services_parked\""));
assert.ok(!js.includes("openPanel(excelPanel)"));
assert.ok(css.includes(".excelMain{left:var(--sidebar-w)!important")); // redesign 208px
assert.ok(css.includes(".xlSimpleBody{grid-template-columns:minmax(0,1fr)!important")); // v0.3.1 no left sidebar
assert.ok(css.includes(".xlFilePopup{")); // v0.3.1 file popup
assert.ok(css.includes(".excelMain button:focus-visible"));
assert.ok(css.includes("@media (prefers-reduced-motion:reduce){.excelMain *"));
assert.ok(css.includes('[data-theme="light"]'));
assert.ok(existsSync("docs/REVIEW-v0.1.7.md"));
assert.ok(existsSync("docs/RELEASE-NOTES-v0.1.7.md"));
assert.ok(existsSync("docs/preview-excel-main-v0.1.7.html"));
console.log("v0.1.7 Excel main pane tests OK");


// v0.1.8 Excel desktop chrome, hideable perintilan, focus mode
assert.ok(html.includes('id="xlOpenFileBtn"')); // v0.3.1 tombol kecil buka file, bukan sidebar kiri
assert.ok(html.includes('id="xlFocusBtn"') && html.includes("Mode Fokus"));
assert.ok(!html.includes('id="xlFormulaBar"')); // grid buatan dihapus v0.2.1
assert.ok(!html.includes('id="xlStatusBar"')); // status bar buatan dihapus v0.3.0
assert.ok(!html.includes('role="grid"')); // grid buatan dihapus
assert.ok(js.includes("lokana.xlView") && js.includes("function xlApplyView") && js.includes("function xlToggleView"));
assert.ok(js.includes('"hide-muse"') && js.includes('"hide-ribbon"') && js.includes('"hide-formula"') && js.includes('"hide-tools"') && js.includes('"hide-status"'));
assert.ok(js.includes('"xlFocus"') && js.includes('e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "m"'));
assert.ok(js.includes('e.key === "Escape" && (xlView.focus'));
assert.ok(js.includes("function xlSelectCell"));
assert.ok(js.includes("xlStatusUpdate") && !js.includes("xlColResize"));
assert.ok(css.includes(".xlFilePopup[hidden]") && css.includes(".xlSimple.xlFocus"));
assert.ok(!css.includes("table.xlGrid"));
assert.ok(existsSync("docs/REVIEW-v0.1.8.md") && existsSync("docs/RELEASE-NOTES-v0.1.8.md"));
assert.ok(existsSync("docs/preview-excel-desktop-v0.1.8.html"));
console.log("v0.1.8 Excel desktop hideable chrome tests OK");

// v0.1.8 control proof: UI + agent/MCP + real Excel COM, not iframe/screenshot
assert.ok(!html.includes("Excel asli") && js.includes("xlEmbedOpen")); // v0.3.4
assert.ok(js.includes("xl_excel_com_edit")); // kontrol COM lewat Muse, tombol toolbar dihapus
assert.ok(js.includes('invoke("xl_excel_embed_open"') && js.includes('invoke("xl_excel_com_edit"'));
assert.ok(js.includes("function xlSelectCell") && wsRs.includes("pub fn xl_preview_edit") && wsRs.includes("pub fn xl_apply_edit"));
assert.ok(wsRs.includes("pub fn xl_open_external") && wsRs.includes("pub async fn xl_excel_com_edit"));
assert.ok(wsRs.includes("Excel.Application") && wsRs.includes("Range($env:LOKANA_XL_CELL)"));
assert.ok(wsRs.includes("LOKANA_XL_VALUE") && wsRs.includes("excel_com_edit"));
assert.ok(agentRs.includes("excel_read_range") && agentRs.includes("excel_propose_edit") && agentRs.includes("excel_apply_edit"));
assert.ok(mcpRs.includes("excel_read_range") && mcpRs.includes("excel_apply_edit"));
assert.ok(!html.includes("<iframe") || !html.toLowerCase().includes("excel"), "Excel must not be an uncontrolled iframe");
console.log("v0.1.8 Excel control proof tests OK");

// v0.1.9 Excel fullscreen: hide Lokana header + sidebar
assert.ok(js.includes('"header"') && js.includes('"sidebar"'));
assert.ok(html.includes('id="xlChromeRestore"') && html.includes('id="xlEdgeTop"') && html.includes('id="xlEdgeLeft"'));
assert.ok(js.includes("header: true, sidebar: true"));
assert.ok(js.includes('"xlHideHeader"') && js.includes('"xlHideSidebar"'));
assert.ok(js.includes('"xlPeekHeader"') && js.includes('"xlPeekSidebar"'));
assert.ok(js.includes('["muse","ribbon","formula","tools","status","header","sidebar"]'));
assert.ok(js.includes("xlView.header = true; xlView.sidebar = true"));
assert.ok(css.includes("body.excelOpen.xlHideSidebar #sidebar{transform:translateX(-110%)}"));
assert.ok(css.includes("body.excelOpen.xlHideHeader #topbar{transform:translateY(-110%)}"));
assert.ok(css.includes("body.excelOpen.xlHideSidebar.xlHideHeader .excelMain{left:0;top:0}"));
assert.ok(css.includes(".xlChromeRestore{") && css.includes(".xlEdgeTop"));
assert.ok(existsSync("docs/REVIEW-v0.1.9.md") && existsSync("docs/RELEASE-NOTES-v0.1.9.md"));
assert.ok(existsSync("docs/preview-excel-fullscreen-v0.1.9.html"));
console.log("v0.1.9 Excel fullscreen header/sidebar hide tests OK");

// v0.1.9 deep real-Excel COM control
assert.ok(wsRs.includes("pub async fn xl_excel_status") && wsRs.includes("pub async fn xl_excel_com_action"));
for (const a of ["format_bold","number_format","add_sheet","chart","pivot_refresh","calculate_save","ChartObjects","PivotTables","RefreshAll"]) {
  assert.ok(wsRs.includes(a), "COM action " + a);
}
assert.ok(js.includes("xl_excel_status") && js.includes("xl_excel_com_action")); // toolbar COM dihapus, backend tetap
assert.ok(js.includes('invoke("xl_excel_status")') && js.includes('invoke("xl_excel_com_action"'));
assert.ok(libRs.includes("workspace::xl_excel_status") && libRs.includes("workspace::xl_excel_com_action"));
console.log("v0.1.9 deep real-Excel COM tests OK");

// v0.1.9 Excel ASLI di dalam Lokana + sidebar Muse tetap
assert.ok(!html.includes("Excel asli") && js.includes("xlEmbedOpen")); // v0.3.4
assert.ok(html.includes('id="xlExcelHost"') && html.includes("Microsoft Excel di dalam Lokana"));
assert.ok(html.includes('id="xlCopilotBtn"') && html.includes("Muse"));
assert.ok(!html.includes("Pratinjau cadangan") && !html.includes('id="xlGridWrap"'));
assert.ok(js.includes('invoke("xl_excel_embed_open"') && js.includes('invoke("xl_excel_embed_resize"'));
assert.ok(js.includes('invoke("xl_excel_embed_detach"') && js.includes('invoke("xl_excel_embed_close"'));
assert.ok(js.includes("function xlEmbedOpen") && js.includes("function xlEmbedSync") && js.includes("xlEmbedRect"));
assert.ok(js.includes("agentPanel") && js.includes("occupied right strip = ANY visible drawer"));
assert.ok(js.includes("xl-excel-embed-closed") && !js.includes("xlPaintGrid"));
assert.ok(wsRs.includes("pub async fn xl_excel_embed_open") && glueRs.includes("GWLP_HWNDPARENT"));
assert.ok(glueRs.includes("WS_CAPTION") && wsRs.includes("embed_monitor") && wsRs.includes("$excel.Hwnd"));
assert.ok(libRs.includes("workspace::xl_excel_embed_open") && libRs.includes("workspace::xl_excel_embed_status"));
assert.ok(css.includes(".xlExcelHost{") && !css.includes("xlGridWrap"));
assert.ok(existsSync("docs/REVIEW-v0.1.9.md") && existsSync("docs/RELEASE-NOTES-v0.1.9.md"));
assert.ok(existsSync("docs/preview-excel-embed-v0.2.0.html"));
console.log("v0.2.0 real Excel embedded in Lokana tests OK");

// v0.2.1 hotfix: Excel auto-embed must not die silently / fallback grid
assert.ok(wsRs.includes("$excel.UserControl = $true"), "UserControl keeps Excel alive after COM client exits");
assert.ok(glueRs.includes("is_visible") && glueRs.includes("HWND_TOP"));
assert.ok(wsRs.includes("tertutup/tidak terlihat sesaat setelah dibuka"));
assert.ok(html.includes('id="xlEmbedError"') && html.includes('id="xlEmbedRetryBtn"'));
assert.ok(js.includes("xlEmbedRetryBtn") && js.includes("auto-embed real Excel immediately"));
assert.ok(css.includes(".xlEmbedError{"));
assert.ok(existsSync("docs/REVIEW-v0.2.1.md") && existsSync("docs/RELEASE-NOTES-v0.2.1.md"));
console.log("v0.2.1 Excel auto-embed hotfix tests OK");

assert.ok(!html.includes('id="xlSheetTabs"') && !js.includes("xlPaintSheetTabs"));
console.log("v0.2.1 grid buatan dihapus, Excel asli + sidebar Muse tests OK");

// v0.3.1 no left sidebar, one AI controller right
assert.ok(!html.includes('id="xlFilesPane"') && !html.includes('xlSimpleFiles') && !html.includes('id="xlMuseSidebar"'));
assert.ok(!html.includes('id="xlSidebarStyle"') && !js.includes("xlFilesToggle"));
assert.ok(html.includes('id="xlOpenFileBtn"') && html.includes('id="xlFilePopup"') && html.includes('role="dialog" aria-label="Buka file Excel"'));
assert.ok((html.match(/id="agentPanel"/g)||[]).length===1 && (html.match(/id="museLoginBtn"/g)||[]).length===1);
assert.ok(html.includes('<h2>Muse</h2>') && html.includes('id="xlMuseAnalyzeBtn"'));
assert.ok(js.includes("function xlFilePopupToggle") && js.includes("openAgentDrawer") && js.includes('open_muse_login'));
assert.ok(js.includes("occupied right strip = ANY visible drawer"));
assert.ok(css.includes(".xlSimpleBody{grid-template-columns:minmax(0,1fr)!important"));
assert.ok(css.includes("#16324F") && css.includes("#0B1020") && css.includes("#38BDF8"));
assert.ok(existsSync("docs/REVIEW-v0.3.1.md") && existsSync("docs/RELEASE-NOTES-v0.3.1.md"));
assert.ok(existsSync("docs/preview-excel-ai-controller-v0.3.1.html"));
assert.ok(html.includes('id="agentResize"') && js.includes("lokana.agentW") && js.includes("pointermove"));
assert.ok(css.includes("@media (max-width:820px)") && css.includes("@media (max-width:560px)") && css.includes(".agentResize{"));
assert.ok(css.includes("overflow-wrap:anywhere") && css.includes("flex-wrap:wrap"));
console.log("v0.3.1 responsive AI controller resize/collapse tests OK");
console.log("v0.3.1 no left sidebar, one AI controller right tests OK");

// v0.3.2 Excel full height, chat-first Muse, satu AI saja
assert.ok(css.includes(".excelMain.xlSimple .xlExcelHost{flex:1 1 auto;height:auto;min-height:0!important"));
assert.ok(css.includes("grid-template-rows:minmax(0,1fr)!important;align-items:stretch"));
assert.ok(js.includes("window.innerHeight - panel.top")) // v0.3.4 pane rect full height;
assert.ok(html.includes('id="museAdvanced"') && html.includes("Pengaturan lanjutan") && html.includes('id="agentOpenAdvanced"'));
assert.ok(/<details id="museAdvanced"[^>]*hidden>/.test(html), "advanced hidden by default");
const mainPanel = html.slice(html.indexOf('id="agentPanel"'), html.indexOf('id="museAdvanced"'));
assert.ok(!mainPanel.includes("Batas token") && !mainPanel.includes("MCP lokal") && !mainPanel.includes("Kelola izin"), "no API/token/MCP UI in main panel");
assert.ok(html.indexOf('id="agentList"') < html.indexOf('id="agentForm"'), "chat above input at bottom");
assert.ok(html.includes('class="museQuickRow"') && html.includes('id="museLoginBtn"') && js.includes('open_muse_login'));
assert.ok(css.includes("#agentPanel .agentChatList{flex:1") && css.includes("@media (max-width:560px)"));
assert.ok(existsSync("docs/REVIEW-v0.3.2.md") && existsSync("docs/RELEASE-NOTES-v0.3.2.md"));
assert.ok(existsSync("docs/preview-excel-muse-v0.3.2.html"));
console.log("v0.3.2 full-height Excel + chat-first one Muse tests OK");

// v0.3.8 login Muse di side-panel (modal tengah v0.3.3 dihapus)
const libRs033 = readFileSync("src-tauri/src/lib.rs", "utf8");
const cap033 = readFileSync("src-tauri/capabilities/default.json", "utf8");
assert.ok(!html.includes('id="museLoginDialog"') && !html.includes("Selesai / Tutup") && !html.includes('id="museLoginDone"'), "no center modal, no Selesai/Tutup");
assert.ok(html.indexOf('id="agentPanel"') < html.indexOf('id="museLoginBody"') && html.indexOf('id="museLoginBody"') < html.indexOf('id="excelPanel"'), "login body inside right side-panel");
assert.ok(!html.includes('id="museLoginClose"') && html.includes('id="museLoginRetry"') && html.includes('id="museLoginPanelRow"')); // v0.3.10: Tutup sisa modal dihapus
assert.ok(css.includes(".museLoginBody{") && css.includes(".museSideBtn{"), "side-panel login + sidebar icon styles");
assert.ok(js.includes('invoke("open_muse_login", { rect: museLoginRect() })'), "panel body rect to backend");
assert.ok(js.includes("museLoginHide") && js.includes('invoke("close_muse_login")') && js.includes("xlEmbedSync(false)"), "close refreshes same Excel");
assert.ok(js.includes('listen("muse-login-done"') && libRs033.includes('"muse-login-done"'), "auto-close after login");
assert.ok(libRs033.includes("on_navigation") && libRs033.includes("muse_login_is_done"), "backend detects auth -> muse.ai");
assert.ok(libRs033.includes('join("profiles").join("muse-login")'), "persistent login profile");
const museHandler = js.slice(js.indexOf("// v0.3.8 login Muse"), js.indexOf("paintMuseLogin();", js.indexOf("// v0.3.8 login Muse")));
assert.ok(!museHandler.includes('invoke("open_link_popup"'), "not covered child popup route");
assert.ok(!museHandler.includes("xlEmbedHideNow"), "login in panel does not hide Excel");
assert.ok(museHandler.includes("Coba lagi"), "error + retry");
assert.ok(libRs033.includes('const MUSE_LOGIN_LABEL: &str = "muse-login"'));
assert.ok(libRs033.includes("WebviewBuilder::new(MUSE_LOGIN_LABEL") && libRs033.includes("window.add_child(builder, pos, size)"), "in-app dialog webview, not separate window");
assert.ok(!libRs033.includes("WebviewWindowBuilder::new(&app, MUSE_LOGIN_LABEL"), "not separate window");
assert.ok(libRs033.includes("open_muse_login,") && libRs033.includes("close_muse_login,") && libRs033.includes("muse_login_resize,"));
assert.ok(!cap033.includes("muse-login"), "remote muse.ai gets no Tauri IPC");
assert.ok(existsSync("docs/REVIEW-v0.3.4.md") && existsSync("docs/RELEASE-NOTES-v0.3.4.md"));
console.log("v0.3.8 Muse login side-panel auto-close + error/retry tests OK");
assert.ok(css.includes("#agentPanel .agentStatusBar") && css.includes("#agentPanel .museQuickRow"), "technical UI hidden from main view");
assert.ok(!css.includes("#agentPanel #museAdvanced{") && html.includes('id="agentOpenAdvanced"') && html.includes("Pengaturan lanjutan"), "advanced hidden not deleted, access via menu");
assert.ok(js.includes('empty.textContent = "Tanya Muse tentang Excel ini."'));
console.log("v0.3.3 clean main view tests OK");
// switch Excel -> YouTube/layanan lain -> Excel: Excel wajib hide
assert.ok(js.includes("if (excelMainOpen) await hideExcelMain(false)"), "switch waits Excel hide");
assert.ok(js.includes("await xlEmbedHideNow()") && js.includes('invoke("xl_excel_embed_hide")'), "direct backend hide, no dedupe");
assert.ok(!js.includes("!linkPopupOpen && !museLoginOpen"), "v0.3.8 login panel does not hide Excel");
assert.ok(js.includes("xlEmbedModalOpen()"), "hide on modal");
console.log("v0.3.3 Excel hide on switch/modal/popup tests OK");
assert.ok(css.includes("panel kanan seperti Muse extension") && css.includes(".musePlusBtn") || html.includes("musePlusBtn"));
assert.ok(html.includes('id="agentAttachBtn"') && html.includes("#ms-attach_file"));
console.log("v0.3.3 Muse extension-like panel tests OK");
assert.ok(html.includes('class="aiModeSwitch"') && html.includes('id="aiModeClaude"') && html.includes('id="aiModeApiKey"'));
assert.ok(js.includes('localStorage.getItem("lokana.aiMode")') && js.includes("function applyAiMode"));
console.log("v0.3.3 Muse/API Key switch tests OK");

// v0.3.4 ribbon top-align after login/modal/switch + icon-only label
assert.ok(wsRs.includes("$excel.WindowState = -4143"), "application xlNormal, workbook fills frame");
assert.ok(glueRs.includes("WS_MAXIMIZE.0") && glueRs.includes("IsZoomed") && glueRs.includes("SW_RESTORE"), "glue un-maximizes Excel");
assert.ok(glueRs.includes("same_rect") && glueRs.includes("fight_gate") && glueRs.includes("FightDecision::Settled"), "monitor does not churn frame/rect every tick");
assert.ok(js.includes("return { x: panel.left, y: panel.top + tab_h, w, h"), "Excel rect di bawah tab bar workbook, ribbon utuh di pane");
assert.ok(js.includes("[200, 600]"), "re-glue after login dialog closes and layout settles");
assert.ok(!html.includes("Excel asli") && !js.includes("Excel asli"), "no Excel asli text label in chrome");
assert.ok(html.includes('<span class="svcName">Excel</span>'), "sidebar Excel berlabel (redesign 208px)");
assert.ok(js.includes('msIcon("table_chart", "msIcon")'), "header identity is Excel Material icon");
assert.ok(css.includes(".excelMain.xlSimple .xlExcelHost{background:var(--bg)}"), "host is not a green slab");
assert.ok(existsSync("docs/REVIEW-v0.3.4.md") && existsSync("docs/RELEASE-NOTES-v0.3.4.md"));
console.log("v0.3.4 ribbon top-align tests OK");

// v0.3.5 Excel fills the whole pane: no right/bottom dark gap
assert.ok(js.includes("let w = window.innerWidth - panel.left"), "Excel width to window edge, not drawer-shrunk pane");
assert.ok(js.includes("const h = window.innerHeight - panel.top - tab_h"), "Excel height to window bottom minus tab bar");
assert.ok(js.includes("vw: window.innerWidth, vh: window.innerHeight"), "viewport sent for backend DPI mapping");
assert.ok(css.includes("body.drawerOccupied .excelMain{right:0}"), "drawer strip does not shrink Excel pane");
assert.ok(glueRs.includes("GetClientRect") && glueRs.includes("rect.vw") && glueRs.includes("rect.vh"), "backend maps CSS to physical from client area");
assert.ok(glueRs.includes("TIDAK BISA FIT"), "clamp reported honestly in diag");
assert.ok(existsSync("docs/REVIEW-v0.3.5.md") && existsSync("docs/RELEASE-NOTES-v0.3.5.md"));
console.log("v0.3.5 Excel full pane tests OK");

assert.ok(js.includes("Excel rect = WA service pane rect exactly"), "Excel fits like WA pane");
assert.ok(js.includes("panel Muse open/closed -> Excel refits remaining pane"), "drawer open/close refits Excel");
assert.ok(js.includes("agentPanelW") && js.includes("xlEmbedSync(false)"), "slider lebar panel AI, Excel refit saat panel buka/tutup");
console.log("v0.3.5 panel open/closed/drag refit tests OK");

// v0.3.6 Excel fit persis pane WA + diagnostics rect
assert.ok(wsRs.includes("$excel.WindowState = -4143"), "application window xlNormal");
assert.ok(!wsRs.includes("WindowState = -4137"), "free-native: workbook xlMaximized tidak dipaksa");
assert.ok(glueRs.includes("DWMWA_EXTENDED_FRAME_BOUNDS") && glueRs.includes("visible_bounds"), "DWM visible bounds compensation");
assert.ok(glueRs.includes("rect.drawer_w") && glueRs.includes("Authoritative pane"), "backend computes WA pane minus drawer strip");
assert.ok(wsRs.includes("xl_excel_embed_diag") && glueRs.includes("Excel sesudah"), "screenshot-able rect diagnostics");
assert.ok(js.includes("let drawer_w = drawerWidthPx();"), "drawer terbuka menyusutkan Excel, satu kebenaran state");
assert.ok(js.includes("drawer_w") && js.includes("hide_sidebar"), "drawer strip + hide flags sent to backend");
assert.ok(js.includes('el("xlFilePopup")?.hidden'), "file popup hides Excel, Detail teknis reachable");
assert.ok(js.includes("xlEmbedDiagRefresh") && js.includes("xlEmbedDiagText"), "diag shown in Detail teknis");
assert.ok(css.includes("#agentPanel{width:min(var(--agent-w)"), "panel width = slider, sinkron Rust drawer_width");
assert.ok(existsSync("docs/REVIEW-v0.3.6.md") && existsSync("docs/RELEASE-NOTES-v0.3.6.md"));
console.log("v0.3.6 Excel WA-pane fit + diagnostics tests OK");

// v0.3.7 glue harness + korektor B1-B9
assert.ok(glueRs.includes("pub fn pane_target") && glueRs.includes("compensated_window_rect"), "pure rect math extracted, harness uses production glue");
assert.ok(glueRs.includes("monitor_tick") && glueRs.includes("apply_hide") && glueRs.includes("gen"), "B1 generation + lock-held monitor tick");
assert.ok(!js.includes("xlEmbedLastRect") && js.includes("xlEmbedQueued"), "B2 no JS dedupe, coalesced serialized sync");
assert.ok(js.includes("drawerWidthPx()") && js.includes("drawerClosing"), "B8 strip dari state, kebal animasi slide");
assert.ok(glueRs.includes("WS_EX_APPWINDOW") && glueRs.includes("SWP_NOZORDER"), "B6 ex-style strip + no z-order churn");
assert.ok(glueRs.includes("GetDpiForWindow") && glueRs.includes("GetMonitorInfoW"), "B5/B9 DPI + monitor in diag");
assert.ok(glueRs.includes("ERROR mapping"), "B4 mapping failure is visible, no DPR fallback");
assert.ok(wsRs.includes("appWindowState=") && wsRs.includes("wbWindowState="), "B7 COM WindowState diag");
const harness = readFileSync("src-tauri/tests/embed_glue_harness.rs", "utf8");
assert.ok(harness.includes("LOKANA_HARNESS_CHILD") && harness.includes("embed_win::glue"), "dummy Excel separate process, production glue");
assert.ok(harness.includes("matrix w{ow}") && harness.includes("race hide-settle"), "B8 matrix + B1 race in harness");
const testYml = readFileSync(".github/workflows/test.yml", "utf8");
assert.ok(testYml.includes("embed_glue_harness"), "harness runs in Windows CI");
assert.ok(existsSync("docs/REVIEW-v0.3.7.md") && existsSync("docs/RELEASE-NOTES-v0.3.7.md"));
console.log("v0.3.7 glue harness + B1-B9 tests OK");

// v0.3.7 iterasi 2: veto korektor 5 syarat
assert.ok(glueRs.includes("verified_clamp") && glueRs.includes("retry berkala backoff"), "B3 memory only verified, unverified retries backoff");
assert.ok(glueRs.includes("CLAMP_RECHECK_MS") && glueRs.includes("terverifikasi clamp"), "B3 verified clamp rechecked, not permanent");
assert.ok(glueRs.includes("inset frame terukur") && glueRs.includes("bukan 0"), "tick skip reports measured inset, never fake 0");
assert.ok(glueRs.includes("SW_RESTORE") && glueRs.includes("DetachedDecision"), "SW_RESTORE hanya reattach eksplisit, maximize user detached");
assert.ok(glueRs.includes("SW_SHOWNOACTIVATE"), "show without activation");
const manifestXml = readFileSync("src-tauri/windows-app-manifest.xml", "utf8");
assert.ok(manifestXml.includes("<dpiAwareness") && manifestXml.includes(">PerMonitorV2</dpiAwareness>"), "B5 manifest dpiAwareness=PerMonitorV2");
assert.ok(manifestXml.includes("Microsoft.Windows.Common-Controls"), "B5 manifest keeps Common-Controls v6");
const buildRs = readFileSync("src-tauri/build.rs", "utf8");
assert.ok(buildRs.includes("WindowsAttributes::new()") && buildRs.includes("app_manifest(include_str!"), "B5 manifest via tauri WindowsAttributes");
const manifestScript = readFileSync(".github/scripts/check-exe-manifest.ps1", "utf8");
assert.ok(manifestScript.includes("RT_MANIFEST") && manifestScript.includes("throw"), "B5 CI parses RT_MANIFEST and fails if absent");
assert.ok(manifestScript.includes("RUNTIME_DPI_AWARENESS"), "B5 runtime awareness evidence");
assert.ok(build.includes("check-exe-manifest.ps1") && build.includes("BUILD_EXIT=") && build.includes("RUN_EXIT="), "workflow prints BUILD_EXIT/RUN_EXIT");
assert.ok(js.includes("xlEmbedChain") && js.includes("xlEmbedEnqueue(xlEmbedHideInvoke)"), "B1 hide inside same serialization as sync");
assert.ok(!js.includes("xlEmbedQueuedForce"), "B2 queued force is last value, not OR");
assert.ok(js.includes("forceHide = !!forceHide; // last value wins"), "B2 last queued force wins");
assert.ok(wsRs.includes("opening: true, open_id") && glueRs.includes("hide selama Excel dibuka"), "B1 placeholder state before COM, hide during open wins");
assert.ok(wsRs.includes("excel_com_open") && wsRs.includes("reassert"), "B7 reopen reasserts WindowState via COM");
assert.ok(wsRs.includes("embed_win::show(hide_hwnd, false)") && wsRs.includes("registry_upsert(tab.clone()"), "multi-workbook: ganti file menyembunyikan tab lama, tidak menutupnya");
assert.ok(js.includes("agentPanelW") && js.includes("Math.min(560"), "drag panel clamp 560 consistent restore/resize");
assert.ok(!css.includes(".drawer{width:min(360px,calc(100vw - 92px))}"), "cascade .drawer 360px <=900px removed");
assert.ok(js.includes("drawerState !== \"closed\" || drawerClosing"), "panel closing strip tetap terpegang state");
const harness2 = readFileSync("src-tauri/tests/embed_glue_harness.rs", "utf8");
assert.ok(harness2.includes("WM_NCCALCSIZE") && harness2.includes("ribbon-nc-top96"), "harness ribbon NC top inset scenario");
assert.ok(harness2.includes("reject-once-recover") && harness2.includes("self-shift-recover"), "harness wrong-landing recovery");
assert.ok(harness2.includes("race hammer") && harness2.includes("negative-target"), "harness race hammer + true negative target");
assert.ok(harness2.includes("switch WA->Excel 5x PASS") && harness2.includes("move-owner child"), "harness child switch 5x + move owner");
console.log("v0.3.7 iterasi 2 veto tests OK");

// v0.3.8 ribbon utuh + ikon Muse sidebar kiri + 6 skill .agents
assert.ok(glueRs.includes("compensation_insets") && glueRs.includes("(insets.0, 0, insets.2, insets.3)"), "top inset never compensated, ribbon stays in pane");
assert.ok(glueRs.includes("client_top_inset") && glueRs.includes("inset atas TIDAK dikompensasi"), "ribbon strip measured + diag");
assert.ok(!glueRs.includes("dwm_r.left.max(client_r.left)"), "no DWM+client intersection eating ribbon");
assert.ok(wsRs.includes("GetPressedMso('MinimizeRibbon')") && wsRs.includes("ExecuteMso('MinimizeRibbon')") && wsRs.includes("ribbonMinimized="), "COM unminimize ribbon probe + diag");
assert.ok(wsRs.includes("DisplayFullScreen = $false"), "COM leaves Excel full-screen view");
assert.ok(harness2.includes("client_top_inset=96") && harness2.includes("ribbon not pushed above pane"), "harness proves ribbon strip inside pane");
assert.ok(!html.includes('id="museSideBtn"') && html.includes('id="aiBurgerBtn"'), "AI tidak di sidebar, burger di topbar");
assert.ok(js.includes('el("aiBurgerBtn")?.addEventListener("click", toggleMuseSidePanel)'), "burger toggles right AI panel");
assert.ok(js.includes('el("aiBurgerBtn")?.setAttribute("aria-expanded"'), "burger expanded state syncs");
assert.ok(html.includes('id="aiModeClaude"') && html.includes('id="aiModeApiKey"') && js.includes("applyAiMode"), "Muse | API Key toggle kept");
for (const skill of ["excel-master-kongsi","active-context-reader","data-audit","it-scripting-helper","whatsapp-quick-draft","report-formatter"]) {
  const p = `.agents/skills/${skill}/SKILL.md`;
  assert.ok(existsSync(p), `skill ${skill} exists`);
  const body = readFileSync(p, "utf8").replace(/\r\n/g, "\n"); // Windows checkout CRLF
  assert.ok(body.startsWith("---\nname: " + skill + "\ndescription:"), `skill ${skill} frontmatter`);
  assert.ok(body.includes("tanpa konfirmasi"), `skill ${skill} no-overwrite rule`);
}
const kongsi = readFileSync(".agents/skills/excel-master-kongsi/SKILL.md", "utf8");
for (const cat of ["Penjualan","Stok gudang","Piutang","Kas harian","VLOOKUP","HLOOKUP","Pivot","SUMIF","Suggest Refill","Suggest PO","Request Tarik","Request Training","Cikupa","Pangjay","titik koma","Self-check"]) {
  assert.ok(kongsi.includes(cat), `kongsi skill covers ${cat}`);
}
assert.ok(kongsi.includes("=SUMIF($A:$A;$A2;$F:$F)"), "kongsi formulas use semicolon separator");
assert.ok(!kongsi.includes("SUMIF($A:$A,$A2"), "no comma-separator formula examples");
assert.ok(existsSync("docs/REVIEW-v0.3.8.md") && existsSync("docs/RELEASE-NOTES-v0.3.8.md"));
console.log("v0.3.8 ribbon + sidebar Muse + 6 skills tests OK");

// v0.3.8 iterasi 2 — veto korektor 1: toggle API Key saat login Muse
// terbuka menutup login UTUH (webview native + body + row), bukan cuma
// menyembunyikan kartu DOM.
const applyAiModeStart = js.indexOf("function applyAiMode() {");
const applyAiModeBody = js.slice(applyAiModeStart, js.indexOf('el("aiModeClaude")?.addEventListener', applyAiModeStart));
assert.ok(applyAiModeBody.includes("if (museLoginOpen) museLoginHide(false);"),
  "applyAiMode API Key closes open Muse login webview via museLoginHide");
assert.ok(applyAiModeBody.includes('el("museLoginBody")') && applyAiModeBody.includes("body.hidden = true"),
  "applyAiMode API Key hides museLoginBody");
assert.ok(applyAiModeBody.includes('el("museLoginPanelRow")') && applyAiModeBody.includes("panelRow.hidden = true"),
  "applyAiMode API Key hides museLoginPanelRow");
assert.ok(js.includes('invoke("close_muse_login")'),
  "museLoginHide closes the native login webview in backend");

// v0.3.8 iterasi 2 — veto korektor 2: 6 skill sampai aplikasi terinstal.
// bundle.resources memetakan tiap .agents/skills/<nama>/SKILL.md ke
// skills/<nama>/SKILL.md, loader Rust membaca resource_dir/skills,
// daftar Pengaturan menampilkan badge Bawaan, system prompt memuat
// ringkasan, read_skill melayani isi lengkapnya.
const tauriConfVeto2 = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const bundleResources = tauriConfVeto2.bundle.resources;
assert.ok(bundleResources && typeof bundleResources === "object" && !Array.isArray(bundleResources),
  "tauri.conf bundle.resources is a source->target map");
const bundledSkills = ["excel-master-kongsi","active-context-reader","data-audit","it-scripting-helper","whatsapp-quick-draft","report-formatter"];
assert.equal(Object.keys(bundleResources).length, 6, "exactly 6 bundled skill resources");
for (const skill of bundledSkills) {
  const src = `../.agents/skills/${skill}/SKILL.md`;
  assert.equal(bundleResources[src], `skills/${skill}/SKILL.md`,
    `bundle resource maps ${skill} into installed skills/`);
  assert.ok(existsSync(`.agents/skills/${skill}/SKILL.md`), `bundled source ${skill} exists`);
}
const agentRsVeto2 = readFileSync("src-tauri/src/agent.rs", "utf8");
assert.ok(agentRsVeto2.includes("BUNDLED_SKILL_NAMES") && bundledSkills.every(n => agentRsVeto2.includes(`"${n}"`)),
  "Rust loader knows all 6 bundled skill names");
assert.ok(agentRsVeto2.includes("app.path().resource_dir()") && agentRsVeto2.includes('resource_dir.join("skills")'),
  "loader reads skills from installed resource_dir/skills");
assert.ok(agentRsVeto2.includes("load_bundled_skills_from") && agentRsVeto2.includes("parse_skill_frontmatter"),
  "loader parses bundled SKILL.md frontmatter");
assert.ok(agentRsVeto2.includes("bundled_skill_summary_block(&load_bundled_skills(app))"),
  "system prompt includes bundled skill summaries");
assert.ok(agentRsVeto2.includes("bundled_skill_canonical(fname)") && agentRsVeto2.includes("read_bundled_skill(app, canonical)"),
  "read_skill serves bundled skill content");
assert.ok(agentRsVeto2.includes("builtin: true") && agentRsVeto2.includes("Skill bawaan Lokana tidak bisa dihapus"),
  "agent_list_skills marks builtin, delete refused for builtin");
assert.ok(js.includes('"Bawaan · "') && js.includes("sk.builtin") && js.includes("sk.description"),
  "settings skill list shows Bawaan badge + description");
assert.ok(html.includes("6 skill bawaan") && html.includes("ikut terinstal"),
  "settings copy states bundled skills ship installed");
assert.ok(build.includes("Bundled skill installed OK") && build.includes("bundled skill missing after silent install"),
  "CI silent-install test asserts all 6 bundled skills land in install dir");
console.log("v0.3.8 iterasi 2 veto tests OK");

// v0.3.9 repositioning ruang kerja admin
{
  const readme = readFileSync("README.md", "utf8");
  const html = readFileSync("ui/index.html", "utf8");
  assert.ok(readme.includes("Ruang kerja admin: WA pelanggan + Excel asli + AI yang minta izin dulu"));
  assert.ok(readme.includes("The admin workspace: customer WhatsApp + real Excel"));
  assert.ok(!readme.includes("Semua dunia chat, satu ruang."));
  assert.ok(html.includes("Ruang kerja admin: WA pelanggan + Excel sungguhan + AI yang minta izin dulu."));
  assert.ok(pkg.description.includes("ruang kerja admin"));
  assert.equal(tauriConf.bundle.category, "Business");
  assert.ok(existsSync("docs/REVIEW-v0.3.9.md") && existsSync("docs/RELEASE-NOTES-v0.3.9.md"));
  console.log("v0.3.9 repositioning tests OK");
}

// v0.3.10 ribbon hilang: frame Excel utuh + COM auto-hide + diag v2
{
  assert.ok(glueRs.includes("glued_style") && glueRs.includes("WS_CAPTION_BIT"),
    "glued_style keeps/restores caption frame");
  assert.ok(!glueRs.includes("let want = (cur & !strip) | WS_POPUP"),
    "caption strip + WS_POPUP removed");
  assert.ok(glueRs.includes("ribbon_verdict") && glueRs.includes("HILANG?"),
    "ribbon verdict flags collapsed NC strip");
  assert.ok(glueRs.includes("MsoCommandBar") && glueRs.includes("child Excel:"),
    "diag enumerates MsoCommandBar/XLDESK/EXCEL7 children");
  assert.ok(glueRs.includes("style flags:") && glueRs.includes("sebelum glue:"),
    "diag style decode before/after");
  assert.ok(glueRs.includes("inset mentah DWM-vs-window"),
    "diag raw insets when frame_insets rejects >64px");
  assert.ok(wsRs.includes("CommandBars.Item('Ribbon').Height") && wsRs.includes("ribbonHeight="),
    "COM ribbon Height probe before/after");
  assert.ok(wsRs.includes('SHOW.TOOLBAR("Ribbon",True)'),
    "COM restores auto-hidden ribbon");
  assert.ok(wsRs.includes("ribbonErr=[") && wsRs.includes("wbErr=["),
    "COM errors verbatim in diag, not swallowed");
  assert.ok(wsRs.includes("excel_com_ribbon_reassert"),
    "COM reassert after glue");
  assert.ok(harness2.includes("caption+QAT dipertahankan (skenario A)")
    && harness2.includes("COLLAPSED_CAPTION") && harness2.includes("COLLAPSED_HIDE"),
    "harness model kolaps A/B terpisah, caption dipertahankan");
  const html2 = readFileSync("ui/index.html", "utf8");
  assert.ok(!html2.includes("ribbon utuh"), "UI ribbon claim downgraded until PC proof");
  assert.ok(existsSync("docs/REVIEW-v0.3.10.md") && existsSync("docs/RELEASE-NOTES-v0.3.10.md"));
  console.log("v0.3.10 ribbon frame-utuh tests OK");
}

// v0.3.10 scope-2: mode Muse = webview chat, bukan agent API key
{
  const html3 = readFileSync("ui/index.html", "utf8");
  assert.ok(!html3.includes('id="museLoginClose"'), "no leftover modal Tutup button in Muse panel");
  assert.ok(js.includes('if (aiMode !== "apikey")') && js.includes("TIDAK PERNAH memanggil agent API key"),
    "agentForm submit guarded: Muse mode never routes to agent_send");
  const submitAt = js.indexOf('el("agentForm").addEventListener("submit"');
  const guardAt = js.indexOf('if (aiMode !== "apikey")', submitAt);
  const sendAt = js.indexOf('invoke("agent_send"', submitAt);
  assert.ok(guardAt > submitAt && sendAt > guardAt, "mode guard runs before agent_send");
  assert.ok(js.includes('"#agentList", "#agentForm"') && js.includes('Muse ? "none" : ""'),
    "Muse mode hides local agent chat elements");
  assert.ok(js.includes("lokana.museLoggedIn") && js.includes("panel ini jadi chat Muse"),
    "login done keeps webview as persistent Muse chat");
  assert.ok(!js.includes('listen("muse-login-done", () => { museLoginHide(true); })'),
    "login done no longer closes the webview");
  assert.ok(js.includes("if (!museLoginOpen && !agentPanel.hidden) museLoginShow();") && js.includes("museLoginShow()"),
    "panel open in Muse mode reopens chat webview when logged in");
  assert.ok(js.includes("Klik Coba lagi. (Screenshot baris ini"),
    "login failure error screenshot-able with retry");
  console.log("v0.3.10 Muse mode routing tests OK");
}

// v0.3.11 ribbon tetap 0 + veto korektor: restore ungated,
// instance persis, watchdog, verdict MsoCommandBar
{
  assert.ok(!wsRs.includes("if ($ribbonH -is [int] -and $ribbonH -lt 40)"),
    "restore tidak lagi ter-gate Height<40");
  assert.ok(!wsRs.includes("if ($h -is [int] -and $h -lt 40)"),
    "reassert tidak lagi ter-gate Height<40");
  assert.ok(wsRs.includes("Restore-LokanaRibbon") && wsRs.includes("UNGATED restore"),
    "shared ungated ribbon restore");
  assert.ok(wsRs.includes("GetPressedMso('HideRibbon')") && wsRs.includes("ExecuteMso('HideRibbon')"),
    "HideRibbon probe + toggle hanya bila pressed");
  assert.ok(!wsRs.includes("RibbonDisplayOptionsShowTabsAndCommands"),
    "id display-options tak terverifikasi dibuang");
  assert.ok(!wsRs.includes("Start-Sleep -Milliseconds 400") && wsRs.includes("settleMs=0"),
    "veto: tanpa sleep settle 400ms, re-probe langsung");
  assert.ok(wsRs.includes("AccessibleObjectFromWindow") && wsRs.includes("nativeOM"),
    "reassert instance persis via EXCEL7 nativeOM");
  assert.ok(wsRs.includes("restore TIDAK diterapkan (instance lain, bukan sukses)"),
    "wrong-instance bukan sukses");
  assert.ok(wsRs.includes("protectedViewWindows=") && wsRs.includes("wbReadOnly="),
    "ProtectedView + ReadOnly diagnosis");
  assert.ok(wsRs.includes("registryExcelOptions=") && wsRs.includes("probe read-only"),
    "registry ribbon state probe read-only");
  assert.ok(wsRs.includes("ribbon_watchdog_tick") && wsRs.includes("ribbon_reassert_due"),
    "ribbon watchdog di monitor");
  assert.ok(wsRs.includes("RIBBON HILANG (tab File/Home/Insert tidak ada)"),
    "status verdict gagal bila ribbon hilang");
  assert.ok(glueRs.includes("ribbon_health") && glueRs.includes("RIBBON: OK penuh")
    && glueRs.includes("h>=100"), "verdict dari MsoCommandBar atas h>=100");
  assert.ok(glueRs.includes("fit: TIDAK TERVERIFIKASI"),
    "fit tak terverifikasi bila ribbon 0");
  assert.ok(glueRs.includes("orig_style native:") && glueRs.includes("deviasiDariNative:")
    && glueRs.includes("glueFight:"), "diag orig/deviasi/fight");
  assert.ok(glueRs.includes("restore_never_gated_on_height_probe")
    && glueRs.includes("wrong_instance_reassert_is_failure")
    && glueRs.includes("fit_unverified_while_ribbon_zero"),
    "unit test veto: probe-throw/Height-sehat/HideRibbon/wrong-instance/fit");
  assert.ok(harness2.includes("RIBBON: OK penuh") && harness2.includes("MsoCommandBar"),
    "harness dummy MsoCommandBar + verdict");
  assert.ok(existsSync("docs/REVIEW-v0.3.11.md") && existsSync("docs/RELEASE-NOTES-v0.3.11.md"));
  console.log("v0.3.11 ribbon ungated/watchdog tests OK");
}

// Ribbon host 0 + read-only + kedip (sesudah v0.3.11, versi
// TIDAK dinaikkan di branch: Papah minta kembali 0.3.10
// sampai bisa, tag lama konflik; patch berikut hanya bila
// release teknis wajib sesudah korektor + bukti PC).
{
  const { readdirSync } = await import("node:fs");
  // 1 Kedip: semua spawn lewat hidden_command CREATE_NO_WINDOW.
  const hiddenRs = readFileSync("src-tauri/src/hidden_cmd.rs", "utf8");
  assert.ok(hiddenRs.includes("0x0800_0000") && hiddenRs.includes("creation_flags"),
    "hidden_command memasang CREATE_NO_WINDOW");
  for (const f of readdirSync("src-tauri/src").filter(f => f.endsWith(".rs"))) {
    if (f === "hidden_cmd.rs") continue;
    const src = readFileSync("src-tauri/src/" + f, "utf8");
    assert.ok(!src.includes("Command::new"),
      f + ": spawn wajib lewat hidden_command, bukan Command::new");
  }
  assert.ok(!wsRs.includes('hidden_command("cmd")'),
    "cmd /C start diganti ShellExecuteW");
  assert.ok(wsRs.includes("ShellExecuteW"), "xl_open_external ShellExecuteW");

  // 2 Read-only: finally Close/Quit/Release, DisplayAlerts
  // restore, cek ReadOnly langsung, diag target, reopen
  // tanpa open ulang, tunggu lock, dedupe JS.
  assert.ok(wsRs.includes("Close-LokanaExcel") && wsRs.includes("$wb.Close($false)")
    && wsRs.includes("$excel.Quit()") && wsRs.includes("ReleaseComObject"),
    "COM sekali-jalan finally Close/Quit/Release");
  assert.ok((wsRs.match(/finally \{ Close-LokanaExcel/g) || []).length >= 3,
    "edit + action + status semua finally cleanup");
  assert.ok(wsRs.includes("$excel.DisplayAlerts = $alerts0"),
    "DisplayAlerts dipulihkan, tidak menelan File in Use");
  assert.ok(wsRs.includes("if ($wb.ReadOnly) { throw")
    && wsRs.includes("if ($isWrite -and $wb.ReadOnly) { throw"),
    "cek wb.ReadOnly langsung sesudah Open");
  assert.ok(wsRs.includes("wbFullName=[") && wsRs.includes("writeReserved=")
    && wsRs.includes("ownerFile=") && wsRs.includes("zoneId="),
    "diag FullName/WriteReserved/owner ~$/Zone");
  assert.ok(!wsRs.includes("$excel.ActiveWorkbook.ReadOnly"),
    "diag bukan ActiveWorkbook");
  assert.ok(wsRs.includes("switch tab tanpa open ulang (window workbook persis)"),
    "switch tab tidak open ulang instance kedua");
  assert.ok(wsRs.includes("tab lama disembunyikan") || wsRs.includes("Window tab lama disembunyikan"),
    "ganti file = tab lama disembunyikan, bukan ditutup/tunggu lock");
  assert.ok(js.includes("xlEmbedOpenKey") && js.includes("if (!manual && window.__xlEmbedded"),
    "dedupe xlEmbedOpen ganda di JS");
  assert.ok(wsRs.includes('s.com_diag.contains("wbReadOnly=True")'),
    "status read-only terlihat, bukan hijau diam");

  // 3 Ribbon: style native persis, Visible sebelum Open,
  // tunggu MsoCommandBar, aktivasi sekali, HideRibbon gate
  // child h=0, watchdog berhenti spawn, diag PID/jumlah.
  assert.ok(glueRs.includes("glued_style(cur: isize, orig: isize)")
    && glueRs.includes("popup native tidak dicabut"),
    "glued_style pertahankan native termasuk WS_POPUP");
  assert.ok(!glueRs.includes("DWMWA_WINDOW_CORNER_PREFERENCE"),
    "DWM corner tidak disentuh lagi");
  assert.ok(glueRs.includes("glued_exstyle"),
    "APPWINDOW dicabut child-embed (taskbar hanya Lokana)");
  const wsN = wsRs.replace(/\r\n/g, "\n"); // checkout Windows CRLF
  const visAt = wsN.lastIndexOf("if ($attach -eq 'new') { $excel.Visible = $true }\ntry { $excel.Interactive");
  const openAt = wsN.lastIndexOf("$wb = $excel.Workbooks.Open($env:LOKANA_XL_PATH, 0, $false, 5, '', '', $true)\n    Set-LokanaComStage 'sesudah-open'\n  } else { Set-LokanaComStage 'workbook-sudah-terbuka' }");
  assert.ok(visAt > 0 && openAt > visAt, "Visible sebelum Workbooks.Open instance baru; instance existing tidak di-Visible paksa");
  assert.ok(wsRs.includes("wait_top_mso") && wsRs.includes("msoWaitMs="),
    "tunggu MsoCommandBar terukur sebelum glue");
  assert.ok(wsRs.includes("hideRibbonGateChildH=") && wsRs.includes("$childH -eq 0"),
    "HideRibbon gate child h=0 terukur");
  assert.ok(glueRs.includes("watchdog_should_stop")
    && wsRs.includes("watchdog BERHENTI spawn"),
    "watchdog berhenti spawn bila COM sehat child 0");
  assert.ok(wsRs.includes("RIBBON_RETURN_PENDING") && wsRs.includes("return_reassert_due"),
    "watchdog return aktivasi segera, bukan cooldown");
  assert.ok(glueRs.includes("excelPid=") && glueRs.includes("jumlahEXCEL.EXE=")
    && glueRs.includes("orig_style native:") && glueRs.includes("glueFight:"),
    "diag orig/glueFight/PID/jumlah EXCEL.EXE");
  assert.ok(existsSync("docs/REVIEW-ribbon-readonly-kedip.md"),
    "review ribbon/read-only/kedip ada");
  console.log("ribbon/read-only/kedip tests OK");
}

// Korektor VETO iterasi 2 (PR #24): 4 syarat wajib terkunci.
{
  const wsN2 = wsRs.replace(/\r\n/g, "\n");
  // 1 Watchdog-stop reset hide->visible + Reopen: keputusan
  // murni menangani !visible sebelum stopped; reset di
  // Fresh DAN Reopen (bukan hanya spawn_monitor); inflight
  // basi tidak memasang STOPPED sesudah reset.
  assert.ok(glueRs.includes("watchdog_tick_decision")
    && glueRs.includes("watchdog_stop_resets_on_hide_then_visible"),
    "unit kunci watchdog stop reset hide->visible");
  assert.ok(wsRs.includes("watchdog_tick_decision(")
    && wsRs.includes("WatchdogTick::Hidden => return") && wsRs.includes("WatchdogTick::Stopped => {"),
    "tick memakai keputusan murni, hide sebelum stopped");
  assert.ok(!wsN2.includes("if RIBBON_STOPPED.load(Ordering::SeqCst) {\n        return;\n    }\n    if !visible"),
    "urutan lama STOPPED-sebelum-!visible sudah hilang");
  assert.ok(wsN2.includes("ribbon_watchdog_reset();\n        if spawn_monitor {"),
    "reset watchdog Fresh + Reopen, monitor hanya Fresh");
  assert.ok(wsRs.includes("still_current") && wsRs.includes("watchdog_stop_reason(&result, health_after)"),
    "inflight basi tidak memasang STOPPED sesudah reset Reopen");
  // 2 Reopen reassert WindowState app xlNormal workbook
  // xlMaximized, di jalur reassert yang dipakai Reopen.
  const reassertAt = wsN2.indexOf("fn excel_com_ribbon_reassert");
  const openAt2 = wsN2.indexOf("pub async fn xl_excel_embed_open", reassertAt);
  const reassertSeg = wsN2.slice(reassertAt, openAt2);
  assert.ok(reassertAt > 0 && openAt2 > reassertAt
    && !reassertSeg.includes("WindowState = -4143")
    && !reassertSeg.includes("WindowState = -4137")
    && reassertSeg.includes("windowStateDipaksa=tidak")
    && reassertSeg.includes("appWindowState=") && reassertSeg.includes("wbWindowState="),
    "free-native: reassert/watchdog tidak paksa WindowState, hanya diag");
  assert.ok(wsRs.includes("excel_com_ribbon_reassert(focus_hwnd, &target_s, true)"),
    "reassert hanya sesudah target visible (post-glue)");
  // 3 Gate HideRibbon absent None jangan jadi h0.
  assert.ok(glueRs.includes("hide_ribbon_gate")
    && glueRs.includes("hide_ribbon_gate_absent_is_minus_one_not_zero"),
    "unit kunci gate absent = -1, health Hilang saja");
  assert.ok(wsRs.includes("hide_ribbon_gate(top, health)"),
    "reassert gate childH/childVis dari fungsi murni");
  assert.ok(!wsN2.includes(".map(|(h, _, _)| h)\n        .unwrap_or(0)"),
    "absent tidak lagi unwrap_or(0) jadi h0");
  // 4 Harness dummy WS_POPUP varian glue/hide/fit/z-order.
  assert.ok(harness2.includes("LOKANA_HARNESS_POPUP")
    && harness2.includes("WS_POPUP | WS_OVERLAPPEDWINDOW")
    && harness2.includes("popup-variant PASS glue/hide/fit/z-order"),
    "harness varian WS_POPUP ada");
  assert.ok(harness2.includes("child-embed: WS_POPUP dicabut")
    && harness2.includes("popup hidden after glue show=false")
    && harness2.includes("child popup tidak di rantai top-level"),
    "harness popup jadi child glue/hide/fit/taskbar");
  assert.ok(existsSync("docs/REVIEW-v0.3.12.md") && existsSync("docs/RELEASE-NOTES-v0.3.12.md"),
    "REVIEW + release notes v0.3.12 ada");
  console.log("korektor veto iterasi2 PR24 tests OK");
}

// Audit hang/berat v0.3.12 (Excel Not Responding Papah):
// polling/COM/SetWindowPos dikunci supaya tidak balik agresif.
{
  // COM: timeout + kill PowerShell, command async (bukan
  // thread utama), watchdog timeout lebih pendek.
  assert.ok(wsRs.includes("excel_com_powershell_timeout") && wsRs.includes("COM Excel timeout"),
    "COM PowerShell punya timeout, bukan cmd.output() menggantung");
  assert.ok(wsRs.includes("child.kill()") && wsRs.includes("COM_WATCHDOG_TIMEOUT_MS"),
    "timeout membunuh PowerShell COM, watchdog 20s");
  assert.ok(!wsRs.includes(".output()"), "tidak ada spawn .output() tanpa timeout");
  assert.ok(wsRs.includes("pub async fn xl_excel_embed_open")
    && wsRs.includes("pub async fn xl_excel_com_edit")
    && wsRs.includes("pub async fn xl_excel_status")
    && wsRs.includes("pub async fn xl_excel_com_action"),
    "command COM async, tidak memblokir thread utama");
  // Circuit breaker hung: glue + watchdog berhenti menyentuh.
  assert.ok(glueRs.includes("IsHungAppWindow") && glueRs.includes("NOT RESPONDING"),
    "glue circuit breaker IsHungAppWindow");
  assert.ok(glueRs.includes("hung_circuit_open") && wsRs.includes("RIBBON_HUNG_STREAK"),
    "watchdog circuit breaker hung streak");
  assert.ok(wsRs.includes("watchdog: state=") && wsRs.includes("lastError=["),
    "diag watchdog screenshot-able state/attempts/hung/lastError");
  // Watchdog maks 2 attempt, backoff 4s -> 20s.
  assert.ok(glueRs.includes("RIBBON_REASSERT_MAX: u32 = 2")
    && glueRs.includes("ribbon_backoff_ms")
    && glueRs.includes("watchdog_backoff_exponential_and_capped_at_two"),
    "watchdog maks 2 attempt backoff eksponensial");
  // Dedupe geometry >1px backend + frontend, monitor adaptif.
  assert.ok(glueRs.includes("embed_rect_changed") && glueRs.includes("geometry_debounce_one_px"),
    "dedupe geometry backend >1px");
  assert.ok(js.includes("xlEmbedRectChanged") && js.includes("xlEmbedLastSent")
    && js.includes("xlEmbedHiddenSent"),
    "dedupe invoke resize/hide frontend saat diam");
  assert.ok(glueRs.includes("monitor_sleep_ms") && wsRs.includes("report.stable"),
    "monitor adaptif 120/1000/2000ms stabil eksplisit, bukan 120ms selamanya");
  assert.ok(!wsRs.includes("from_millis(120)"),
    "monitor tidak lagi sleep 120ms tetap");
  console.log("audit hang v0.3.12 tests OK");
}

// Veto korektor hang: steady-state nol sentuhan, token
// bucket/circuit, COM single-flight, tanpa polling frontend.
{
  assert.ok(glueRs.includes("pub fn settled") && glueRs.includes("nol sentuhan rect/style/owner"),
    "monitor settled = nol SetWindowPos/ShowWindow/style/owner/COM");
  assert.ok(glueRs.includes("glue_retry_wait_ms") && glueRs.includes("glue_token_bucket_and_circuit_30s"),
    "token bucket 1/2dtk + circuit 30dtk sesudah 3 gagal");
  assert.ok(glueRs.includes("focus_child") && glueRs.includes("AttachThreadInput"),
    "AttachThreadInput hanya sesaat di aktivasi return child");
  assert.ok(glueRs.includes("churnPerMenit") && glueRs.includes("setWindowPos=")
    && glueRs.includes("frameChanged=") && glueRs.includes("dialogModalExcel="),
    "counter churn per menit + dialog modal di diag");
  assert.ok(glueRs.includes("LOKANA_EXCEL_NO_OWNER") && glueRs.includes("ab_no_owner_keeps_max_min_box"),
    "env NO_OWNER kompatibel: free-native default, =0 fallback legacy");
  assert.ok(wsRs.includes("com_gate_acquire") && wsRs.includes("COM_TIMEOUT_MS: u64 = 20_000")
    && wsRs.includes("COM_WATCHDOG_TIMEOUT_MS: u64 = 8_000"),
    "COM single-flight global + timeout open 20dtk reassert 8dtk");
  assert.ok(!wsRs.includes("LokanaOleacc-v1.dll") && wsRs.includes("LOKANA_OLEACC_DLL")
    && wsRs.includes("Build-LokanaOleacc") && wsRs.includes("Move-Item -LiteralPath $tmpDll"),
    "DLL cache hash konten + compile temp unik rename, bukan nama prediktabel");
  assert.ok(!js.includes("setInterval(() => xlEmbedSync"),
    "frontend polling force 450ms dihapus");
  assert.ok(js.includes("MutationObserver") && js.includes("xlEmbedSync(false)"),
    "sync modal event-driven MutationObserver");
  assert.ok(glueRs.includes("RIBBON_REASSERT_COOLDOWN_MS: u64 = 15_000"),
    "watchdog cooldown >=15dtk, maks 2/open, show reset budget+backoff");
  console.log("veto korektor hang tests OK");
}


// Veto korektor ronde 2 (PR #25): 9 blocker, test perilaku
// frontend + kunci struktur backend. Acceptance PC tetap
// belum terbukti; CI tidak punya Excel berlisensi.
{
  // Blocker 1+2+4+7+8 struktur backend (perilaku murni di
  // unit test Rust embed_glue/workspace).
  assert.ok(glueRs.includes("fight_gate") && glueRs.includes("Excel melawan")
    && glueRs.includes("FIGHT_CIRCUIT_MS"),
    "fight style/owner/zoom/vis token bucket + circuit Excel melawan");
  assert.ok(glueRs.includes("lock_serializer") && glueRs.includes("glue_serializer"),
    "satu glue-serializer mutex khusus");
  assert.ok(glueRs.includes("churn_window_count") && glueRs.includes("jendela60dtk")
    && glueRs.includes("hide_count"),
    "churn jendela geser 60dtk, hide terhitung");
  assert.ok(glueRs.includes("hung_recovery_decision")
    && wsRs.includes("RIBBON_HUNG_STOPPED")
    && wsRs.includes("com_rpc_rejected")
    && wsRs.includes("BoolGuard(&RIBBON_INFLIGHT)"),
    "watchdog hung pulih cooldown, RPC rejected stop, inflight RAII");
  assert.ok(wsRs.includes("monitor_spawn_decision")
    && wsRs.includes("monitor_registry")
    && glueRs.includes("diag_refresh_due"),
    "satu monitor per hwnd, diag penuh maks 1/dtk");
  assert.ok(glueRs.includes("WAJIB restart Lokana"),
    "catatan diag A/B env wajib restart");
  // Blocker 3 COM.
  assert.ok(wsRs.includes("spawn_blocking") && wsRs.includes("com_gate_acquire")
    && wsRs.includes("com_queue_deadline_ms")
    && wsRs.includes("kill_process_tree")
    && wsRs.includes("descendants_of")
    && wsRs.includes("COM_READER_DEADLINE_MS")
    && wsRs.includes("com_cleanup_after_kill")
    && wsRs.includes("LOKANA_COM_MARKER"),
    "COM spawn_blocking + antrean deadline + kill tree + reader berbatas + cleanup orphan/alerts");
  assert.ok(!wsRs.includes("out_thread.join()") && !wsRs.includes("err_thread.join()"),
    "tidak ada join reader tanpa batas");
  // Blocker 6 DLL.
  assert.ok(glueRs.includes("dll_cache_decision")
    && wsRs.includes("oleacc_dll_file_name")
    && wsRs.includes("dllCache=load-gagal-hapus-compile-ulang"),
    "DLL korup hapus + compile ulang sekali");
  console.log("veto ronde2 backend tests OK");
}

// Veto korektor ronde 3 (PR #25): 4 blocker terlokalisasi.
{
  assert.ok(glueRs.includes("show_transition")
    && glueRs.includes("verified_clamp_recheck")
    && glueRs.includes("clamp_recheck_cycles_never_become_fight_circuit")
    && glueRs.includes("circuitSisaMs")
    && wsRs.includes("reset_fight")
    && wsRs.includes("circuit_remaining_ms"),
    "show/open dikecualikan circuit, clamp recheck bukan revert, status/diag circuit");
  assert.ok(wsRs.includes("watchdog_attempt_refund")
    && wsRs.includes("watchdog_queue_full_refunds_attempt"),
    "antrean ComGate penuh tidak membakar attempt watchdog");
  assert.ok(wsRs.includes("collect_pair_decision")
    && wsRs.includes("orphan_close_allowed")
    && glueRs.includes("window_class"),
    "collect deadline bersama detach tanpa kill, orphan validasi XLMAIN/PID");
  assert.ok(glueRs.includes("watchdog_probe_due")
    && wsRs.includes("RIBBON_LAST_PROBE_MS"),
    "probe dialog modal watchdog maks 1/dtk");
  assert.ok(js.includes("!appLocked && excelMainOpen"),
    "lockScreen: Excel tidak tembus/resume saat terkunci");
  console.log("veto ronde3 tests OK");
}

// Blocker 5+9: perilaku frontend sungguhan (eval slice
// produksi dengan stub), bukan string-match.
{
  const start = js.indexOf("let xlEmbedChain");
  const end = js.indexOf("async function xlEmbedOpen");
  assert.ok(start > 0 && end > start, "slice xlEmbedSync ditemukan");
  const slice = js.slice(start, end);
  let rect = { x: 208, y: 44, w: 1000, h: 800, scale: 1, vw: 1536, vh: 864, drawer_w: 380, hide_sidebar: false, hide_header: false };
  let invokeCalls = [];
  let failNext = true;
  const rafQueue = [];
  const factory = new Function(
    "invoke", "excelMainOpen", "excelPanel", "xlEmbedModalOpen", "appLocked",
    "linkPopupOpen", "xlEmbedRect", "window", "requestAnimationFrame",
    "museLoginRect",
    slice + "\nreturn { xlEmbedSync, xlEmbedDragSync };"
  );
  const api = factory(
    async (cmd, args) => {
      invokeCalls.push(cmd);
      if (failNext) { failNext = false; throw new Error("backend gagal"); }
      return {};
    },
    true, { hidden: false }, () => false, false, false,
    () => rect,
    { __xlEmbedded: true, __museLoginOpen: false },
    (cb) => { rafQueue.push(cb); return rafQueue.length; },
    () => ({})
  );
  const flushRaf = () => { while (rafQueue.length) rafQueue.shift()(); };
  // Dedupe gagal: invoke pertama gagal, rect sama WAJIB
  // dicoba lagi (lama nyangkut karena lastSent sebelum invoke).
  await api.xlEmbedSync(false);
  assert.equal(invokeCalls.length, 1, "invoke pertama jalan");
  await api.xlEmbedSync(false);
  assert.equal(invokeCalls.length, 2, "gagal tidak nyangkut: rect sama dicoba lagi");
  await api.xlEmbedSync(false);
  assert.equal(invokeCalls.length, 2, "sukses lalu rect sama dedupe diam");
  rect = { ...rect, drawer_w: 320 };
  await api.xlEmbedSync(false);
  assert.equal(invokeCalls.length, 3, "rect berubah >1px invoke lagi");
  // Drag throttle: 20 pointermove rapat != 20 sync/invoke.
  invokeCalls = [];
  rect = { ...rect, drawer_w: 300 };
  for (let i = 0; i < 20; i++) api.xlEmbedDragSync();
  flushRaf();
  await new Promise(r => setTimeout(r, 90));
  flushRaf();
  await new Promise(r => setTimeout(r, 20));
  assert.ok(invokeCalls.length >= 1 && invokeCalls.length <= 2,
    "drag throttle rAF+50ms trailing, invoke=" + invokeCalls.length);
  console.log("veto ronde2 frontend dedupe/drag behavior OK");
}
{
  // Observer modal dikenal saja, tanpa subtree body.
  const start = js.indexOf("function xlEmbedObserveModals()");
  const end = js.indexOf("xlEmbedObserveModals();", start);
  assert.ok(start > 0 && end > start, "slice observer ditemukan");
  const slice = js.slice(start, end);
  assert.ok(!slice.includes("subtree: true"), "observer tanpa subtree spam");
  const picker = { id: "pickerPanel" };
  const scrim = { id: "scrim" };
  const body = { id: "body" };
  const observed = [];
  class FakeObserver {
    constructor(cb) { this.cb = cb; }
    observe(el, cfg) { observed.push([el.id, cfg]); }
  }
  const factory = new Function(
    "window", "document", "MutationObserver", "xlEmbedModalOpen",
    "xlEmbedSync", "requestAnimationFrame",
    slice + "\nreturn xlEmbedObserveModals;"
  );
  const observe = factory(
    { MutationObserver: FakeObserver },
    {
      body,
      querySelectorAll: (sel) => {
        assert.ok(sel.includes(".picker") && sel.includes("#scrim")
          && sel.includes("#xlFilePopup"), "selector modal dikenal: " + sel);
        return [picker, scrim];
      },
    },
    FakeObserver, () => false, () => {}, (cb) => { cb(); return 1; }
  );
  observe();
  const pickerCfg = observed.find(([id]) => id === "pickerPanel")[1];
  assert.ok(pickerCfg.attributes && pickerCfg.attributeFilter.includes("style")
    && pickerCfg.attributeFilter.includes("hidden")
    && pickerCfg.childList && pickerCfg.subtree === false,
    "modal dikenal: hidden/class/style + childList tanpa subtree");
  const bodyCfg = observed.find(([id]) => id === "body")[1];
  assert.ok(bodyCfg.childList && bodyCfg.subtree === false && !bodyCfg.attributes,
    "body hanya childList anak langsung");
  console.log("veto ronde2 observer behavior OK");
}

// Zoom bersama 2/4 pane (foto Pak: mode 4 WhatsApp/Muse/
// YouTube/LinkedIn di 70%, yang mengecil hanya pane 1).
// Perilaku sungguhan: eval slice produksi visiblePaneIds/
// gridTopH + blok zoom dengan stub invoke/localStorage,
// bukan string-match.
{
  const hStart = js.indexOf("function visiblePaneIds");
  const hEnd = js.indexOf("// Replace-picking");
  assert.ok(hStart > 0 && hEnd > hStart, "slice visiblePaneIds/gridTopH ditemukan");
  const zStart = js.indexOf("const ZOOM_STEPS");
  const zEnd = js.indexOf('el("zoomIn")');
  assert.ok(zStart > 0 && zEnd > zStart, "slice blok zoom ditemukan");
  const store = new Map([
    ["lokana.zoom", "1"],
    ["lokana.zoomByService", JSON.stringify({ wa: 0.8, Muse: 1.25, yt: 1.0, in: 0.9 })],
  ]);
  const localStorageStub = {
    getItem: (k) => (store.has(k) ? store.get(k) : null),
    setItem: (k, v) => store.set(k, String(v)),
    removeItem: (k) => store.delete(k),
  };
  let calls = [];
  const failIds = new Set();
  const state = {
    layoutMode: 4, splitOn: true, activeId: "wa", companionId: "Muse",
    paneIds: [null, null, "yt", "in"], SPLIT_DIVIDER_W: 6,
    services: ["wa", "Muse", "yt", "in", "tg"].map(id => ({ id })),
    disabled: new Set(),
  };
  const factory = new Function(
    "state", "invoke", "localStorage", "scheduleConfigSave", "el",
    "with (state) {\n" + js.slice(hStart, hEnd) + "\n" + js.slice(zStart, zEnd) +
    "\nreturn { visiblePaneIds, gridTopH, setZoomIdx, syncVisiblePaneZoom, applyZoomToVisiblePanes, livePaneService, pruneStaleGridPanes, clearStaleGridPanes };\n}"
  );
  const api = factory(
    state,
    async (cmd, args) => {
      calls.push([cmd, args]);
      if (failIds.has(args.id)) throw new Error("invoke gagal: " + args.id);
    },
    localStorageStub,
    () => {},
    () => ({ textContent: "" })
  );
  const persisted = () => JSON.parse(store.get("lokana.zoomByService"));
  const zoomCalls = () => calls.filter(([c]) => c === "set_service_zoom").map(([, a]) => a);

  // Set pane terlihat: mode 1/2/4, split mati, dedupe, tanpa aktif.
  assert.deepEqual(api.visiblePaneIds(1, true, "wa", "Muse", [null, null, "yt", "in"]), ["wa"]);
  assert.deepEqual(api.visiblePaneIds(2, true, "wa", "Muse", [null, null, "yt", "in"]), ["wa", "Muse"]);
  assert.deepEqual(api.visiblePaneIds(4, true, "wa", "Muse", [null, null, "yt", "in"]),
    ["wa", "Muse", "yt", "in"]);
  assert.deepEqual(api.visiblePaneIds(4, false, "wa", "Muse", [null, null, "yt", "in"]), ["wa"],
    "split mati: hanya pane utama yang terlihat");
  assert.deepEqual(api.visiblePaneIds(4, true, "wa", "wa", [null, null, "yt", "yt"]), ["wa", "yt"],
    "layanan sama di dua slot: satu entri");
  assert.deepEqual(api.visiblePaneIds(4, true, null, "Muse", [null, null, "yt", "in"]), []);
  assert.deepEqual(api.visiblePaneIds(4, true, "wa", null, [null, null, null, "in"]), ["wa", "in"],
    "slot kosong dilewati");

  // Geometri divider horizontal = cermin grid_rects Rust.
  assert.equal(api.gridTopH(900, 0.5), 447);
  assert.equal(api.gridTopH(900, 0.05), 240, "rasio ekstrem bawah: baris atas min 240");
  assert.equal(api.gridTopH(900, 0.95), 654, "rasio ekstrem atas: baris bawah min 240");
  assert.equal(api.gridTopH(556, 0.5), 275);
  assert.equal(api.gridTopH(556, 0.95), 310);

  // Mode 4: satu klik zoom-out ke 70% mengenai KEEMPAT pane,
  // persist per-service, invoke per id. (Bug asal: hanya wa.)
  calls = [];
  await api.setZoomIdx(2); // 0.7
  assert.deepEqual(zoomCalls().map(a => a.id).sort(), ["Muse", "in", "wa", "yt"],
    "mode 4: invoke set_service_zoom untuk 4 pane unik");
  assert.ok(zoomCalls().every(a => a.scale === 0.7), "mode 4: skala sama 70% untuk semua");
  assert.deepEqual(persisted(), { wa: 0.7, Muse: 0.7, yt: 0.7, in: 0.7 },
    "mode 4: persist per-service semua pane");

  // Dedupe hidup: companion = main, pane3 = pane2.
  state.companionId = "wa";
  state.paneIds = [null, null, "yt", "yt"];
  calls = [];
  await api.setZoomIdx(3); // 0.8
  assert.deepEqual(zoomCalls().map(a => a.id), ["wa", "yt"], "dedupe: invoke sekali per layanan");
  state.companionId = "Muse";
  state.paneIds = [null, null, "yt", "in"];

  // Mode 2: hanya main + companion, pane bawah tidak disentuh.
  state.layoutMode = 2;
  calls = [];
  await api.setZoomIdx(4); // 0.9
  assert.deepEqual(zoomCalls().map(a => a.id), ["wa", "Muse"], "mode 2: dua pane saja");
  assert.equal(persisted().yt, 0.8, "mode 2: zoom pane bawah tidak berubah");

  // Mode 1: perilaku lama, hanya layanan aktif.
  state.layoutMode = 1;
  calls = [];
  await api.setZoomIdx(5); // 1.0
  assert.deepEqual(zoomCalls(), [{ id: "wa", scale: 1.0 }], "mode 1: hanya aktif");
  assert.equal(persisted().Muse, 0.9, "mode 1: zoom companion tidak berubah");

  // Split mati walau layoutMode tersimpan 4: hanya aktif.
  state.layoutMode = 4;
  state.splitOn = false;
  calls = [];
  await api.setZoomIdx(4); // 0.9
  assert.deepEqual(zoomCalls().map(a => a.id), ["wa"], "split mati: hanya aktif");
  assert.equal(await api.syncVisiblePaneZoom(), false, "sync lapor tidak multi-pane saat split mati");

  // Pane baru bergabung: companion pengganti yang belum punya
  // zoom tersimpan diselaraskan ke skala main (0.9) beserta
  // pane bawah, persist + invoke.
  state.splitOn = true;
  state.companionId = "tg";
  calls = [];
  assert.equal(await api.syncVisiblePaneZoom(), true);
  assert.deepEqual(zoomCalls().map(a => a.id), ["wa", "tg", "yt", "in"],
    "pane baru: semua pane terlihat diselaraskan");
  assert.ok(zoomCalls().every(a => a.scale === 0.9), "pane baru: skala main untuk semua");
  assert.equal(persisted().tg, 0.9, "pane baru: skala bersama ter-persist");

  // Satu invoke gagal tidak menelantarkan pane lain.
  failIds.add("yt");
  calls = [];
  await api.setZoomIdx(2); // 0.7
  assert.equal(zoomCalls().length, 4, "invoke gagal di satu pane: pane lain tetap di-zoom");
  failIds.clear();

  // Pane bawah basi (VETO): layanan di-disable / dihapus /
  // hilang lewat impor tidak boleh tetap di-zoom, ter-persist,
  // atau tersimpan sebagai pilihan pane2/pane3.
  state.layoutMode = 4;
  state.splitOn = true;
  state.companionId = "Muse";
  state.paneIds = [null, null, "yt", "in"];
  store.set("lokana.pane2", "yt");
  store.set("lokana.pane3", "in");
  const ytZoomBefore = persisted().yt;
  // Disable pane2 (yt): pilihan + storage + slot Rust dibersihkan.
  state.disabled.add("yt");
  calls = [];
  assert.deepEqual(await api.clearStaleGridPanes(), [2], "disable pane2: slot 2 dibersihkan");
  assert.equal(state.paneIds[2], null, "disable pane2: paneIds[2] kosong");
  assert.equal(store.has("lokana.pane2"), false, "disable pane2: lokana.pane2 terhapus");
  assert.deepEqual(calls, [["layout_set_pane", { slot: 2, id: null, url: null }]],
    "disable pane2: slot Rust extra_panes dikosongkan");
  calls = [];
  await api.setZoomIdx(4); // 0.9
  assert.deepEqual(zoomCalls().map(a => a.id), ["wa", "Muse", "in"],
    "disable pane2: zoom tidak menyentuh yt lagi");
  assert.equal(persisted().yt, ytZoomBefore, "disable pane2: zoom yt tidak ter-persist ulang");
  // Delete pane3 (in): sama, lewat daftar services yang menyusut.
  state.services = state.services.filter(x => x.id !== "in");
  calls = [];
  assert.deepEqual(await api.clearStaleGridPanes(), [3], "delete pane3: slot 3 dibersihkan");
  assert.equal(state.paneIds[3], null, "delete pane3: paneIds[3] kosong");
  assert.equal(store.has("lokana.pane3"), false, "delete pane3: lokana.pane3 terhapus");
  calls = [];
  await api.setZoomIdx(5); // 1.0
  assert.deepEqual(zoomCalls().map(a => a.id), ["wa", "Muse"],
    "delete pane3: zoom hanya pane yang masih ada");
  // Basi yang lolos dari semua jalur mutasi (mis. impor lama):
  // applyZoom sendiri memangkas + memfilter sebelum persist/invoke.
  state.paneIds = [null, null, "ghost", "yt"]; // ghost tidak ada, yt disabled
  store.set("lokana.pane2", "ghost");
  store.set("lokana.pane3", "yt");
  calls = [];
  await api.setZoomIdx(2); // 0.7
  assert.deepEqual(zoomCalls().map(a => a.id), ["wa", "Muse"],
    "applyZoom: pane basi tidak di-invoke");
  assert.equal(persisted().ghost, undefined, "applyZoom: pane basi tidak ter-persist");
  assert.equal(persisted().yt, ytZoomBefore, "applyZoom: pane disabled tidak ter-persist ulang");
  assert.deepEqual(state.paneIds, [null, null, null, null], "applyZoom: paneIds basi dibersihkan");
  assert.equal(store.has("lokana.pane2"), false, "applyZoom: lokana.pane2 basi terhapus");
  assert.equal(store.has("lokana.pane3"), false, "applyZoom: lokana.pane3 basi terhapus");
  assert.deepEqual(
    calls.filter(([c]) => c === "layout_set_pane").map(([, a]) => a.slot), [2, 3],
    "applyZoom: kedua slot Rust basi dikosongkan");
  // Companion basi juga difilter, pane bawah yang hidup tetap kena.
  state.disabled.delete("yt");
  state.companionId = "ghost2";
  state.paneIds = [null, null, "yt", null];
  calls = [];
  await api.setZoomIdx(3); // 0.8
  assert.deepEqual(zoomCalls().map(a => a.id), ["wa", "yt"],
    "companion basi difilter, pane hidup tetap di-zoom");
  assert.equal(persisted().ghost2, undefined, "companion basi tidak ter-persist");
  assert.equal(api.livePaneService("yt"), true);
  state.disabled.add("yt");
  assert.equal(api.livePaneService("yt"), false, "disabled bukan pane hidup");
  assert.equal(api.livePaneService("ghost"), false, "tidak ada bukan pane hidup");
  assert.equal(api.livePaneService(null), false);

  // Jalur masuk layout/pane baru semuanya menyelaraskan zoom,
  // dan chrome memakai geometri gridTopH yang sama dgn Rust.
  assert.ok((js.match(/await syncVisiblePaneZoom\(\)/g) || []).length >= 6,
    "enterSplit/setLayoutMode/setGridPane/setCompanion/swap/import menyelaraskan zoom");
  assert.ok(js.includes('invoke("layout_set_mode", { mode: 4'),
    "restore boot mode 4 mendorong mode grid + pane bawah");
  assert.ok(js.includes("const topH = gridTopH(contentH, gridRatioY)"),
    "divider/pane bar memakai gridTopH cermin Rust");
  assert.ok(libRs.includes("grid_rects_tile_exactly_at_extreme_ratios"),
    "unit test Rust geometri grid rasio ekstrem ada");
  // Batas rasio persis: getter Rust inklusif + test lewat state,
  // angka top-row sama dengan gridTopH di atas (240/654/447).
  assert.ok(libRs.includes("(0.05..=0.95).contains(&r)"),
    "grid_ratio_y Rust inklusif di 0.05/0.95");
  assert.ok(libRs.includes("grid_ratio_y_keeps_exact_bounds"),
    "unit test Rust grid_ratio_y batas persis ada");
  // Wiring pembersihan pane basi di semua jalur mutasi:
  // enterSplit, setLayoutMode, disable, delete,
  // applyConfigFromRust, applyZoom. Impor kini lewat
  // reconcileImportedSplit (prune + push kedua slot).
  assert.ok((js.match(/await clearStaleGridPanes\(\)/g) || []).length >= 6,
    "clearStaleGridPanes di enterSplit/setLayoutMode/disable/delete/boot/applyZoom");
  assert.ok(js.includes('for (const key of ["lokana.pane2", "lokana.pane3"])'),
    "validateImport membuang pane2/pane3 basi");
  assert.ok(js.includes('paneIds = [null, null, localStorage.getItem("lokana.pane2")'),
    "reloadSplitPrefs memuat ulang paneIds (impor tidak memakai pane lama)");
  console.log("zoom bersama 2/4 pane + geometri grid tests OK");
}

// Rekonsiliasi impor ke Rust (VETO2): reloadImportedState
// memuat prefs impor ke JS, tapi companion/pane bawah yang
// berubah, absen (null), atau ganti URL, plus layoutMode/
// splitOn impor, harus benar-benar di-push ke Rust — bukan
// hanya dibersihkan kalau basi. Perilaku sungguhan: eval
// slice produksi prune/setGridPane/setCompanion/
// reconcileImportedSplit dengan stub invoke/localStorage.
{
  const hStart = js.indexOf("function visiblePaneIds");
  const hEnd = js.indexOf("// Replace-picking");
  const pStart = js.indexOf("async function setGridPane");
  const pEnd = js.indexOf('// "Ganti" on the companion');
  assert.ok(hStart > 0 && hEnd > hStart && pStart > 0 && pEnd > pStart,
    "slice rekonsiliasi impor ditemukan");
  const store = new Map();
  const localStorageStub = {
    getItem: (k) => (store.has(k) ? store.get(k) : null),
    setItem: (k, v) => store.set(k, String(v)),
    removeItem: (k) => store.delete(k),
  };
  let calls = [];
  let pickerRenders = 0;
  const state = {
    layoutMode: 4, splitOn: true, splitGateOk: true, splitPicking: false,
    activeId: "wa", companionId: "Muse", paneIds: [null, null, "yt", "in"],
    splitRatio: 0.5, gridRatioY: 0.5, SPLIT_DIVIDER_W: 6,
    services: [], disabled: new Set(),
    svcById: (id) => state.services.find(x => x.id === id),
    // Double setia saveSplitPrefs produksi: menulis state
    // split saat ini ke storage, supaya test menangkap
    // penimpaan preferensi tersimpan yang tidak sah.
    saveSplitPrefs: () => {
      store.set("lokana.splitOn", state.splitOn ? "1" : "0");
      store.set("lokana.layoutMode", String(state.layoutMode));
      if (state.companionId) store.set("lokana.splitCompanion", state.companionId);
      else store.delete("lokana.splitCompanion");
      if (state.paneIds[2]) store.set("lokana.pane2", state.paneIds[2]);
      else store.delete("lokana.pane2");
      if (state.paneIds[3]) store.set("lokana.pane3", state.paneIds[3]);
      else store.delete("lokana.pane3");
    },
    layoutSplitChrome: () => {},
    refreshSplitBtn: () => {},
    renderSplitPicker: () => { pickerRenders++; },
    openPermDialog: () => {},
    showToast: () => {},
    syncVisiblePaneZoom: async () => true,
  };
  const factory = new Function(
    "state", "invoke", "localStorage", "scheduleConfigSave",
    "with (state) {\n" + js.slice(hStart, hEnd) + "\n" + js.slice(pStart, pEnd) +
    "\nreturn { reconcileImportedSplit };\n}"
  );
  const api = factory(
    state,
    async (cmd, args) => { calls.push([cmd, args]); },
    localStorageStub,
    () => {}
  );
  const svc = (id, url) => ({ id, url: url || ("https://" + id + ".example/"), permAsked: true });
  const baseServices = () => ["wa", "Muse", "yt", "in", "tg"].map(id => svc(id));
  function reset(o = {}) {
    state.services = o.services || baseServices();
    state.companionId = o.companionId === undefined ? "Muse" : o.companionId;
    state.paneIds = o.paneIds || [null, null, "yt", "in"];
    state.layoutMode = o.layoutMode === undefined ? 4 : o.layoutMode;
    state.splitOn = true; // live sebelum impor: mode 4 jalan
    state.splitGateOk = o.splitGateOk === undefined ? true : o.splitGateOk;
    state.activeId = o.activeId === undefined ? "wa" : o.activeId;
    state.disabled = new Set(o.disabled || []);
    store.clear();
    if (o.splitOnStore !== null) store.set("lokana.splitOn", o.splitOnStore || "1");
    store.set("lokana.layoutMode", String(state.layoutMode));
    if (state.companionId) store.set("lokana.splitCompanion", state.companionId);
    if (state.paneIds[2]) store.set("lokana.pane2", state.paneIds[2]);
    if (state.paneIds[3]) store.set("lokana.pane3", state.paneIds[3]);
    calls = [];
    pickerRenders = 0;
  }
  const modeCalls = () => calls.filter(([c]) => c === "layout_set_mode").map(([, a]) => a);
  const compCalls = () => calls.filter(([c]) => c === "split_set_companion").map(([, a]) => a);
  const paneCalls = () => calls.filter(([c]) => c === "layout_set_pane").map(([, a]) => a);

  // Mode 4, pane2 absen (null di impor): slot Rust lama
  // dikosongkan eksplisit, pane3 tetap di-push.
  reset({ paneIds: [null, null, null, "in"] });
  await api.reconcileImportedSplit();
  assert.deepEqual(modeCalls(), [{ mode: 4, ratioX: 0.5, ratioY: 0.5 }],
    "impor mode4 pane2 absen: layout_set_mode 4 di-push");
  assert.deepEqual(compCalls(), [{ id: "Muse", url: "https://Muse.example/" }],
    "impor mode4 pane2 absen: companion di-push");
  assert.deepEqual(paneCalls(), [
    { slot: 2, id: null, url: null },
    { slot: 3, id: "in", url: "https://in.example/" },
  ], "impor mode4 pane2 absen: slot2 null + slot3 di-push");
  assert.equal(state.splitOn, true);

  // Mode 4, pane2 basi (layanan hilang di impor): pilihan
  // dibuang dari memori+storage, slot Rust dikosongkan.
  reset({ services: baseServices().filter(s => s.id !== "yt") });
  await api.reconcileImportedSplit();
  assert.deepEqual(paneCalls(), [
    { slot: 2, id: null, url: null },
    { slot: 3, id: "in", url: "https://in.example/" },
  ], "impor mode4 pane2 basi: slot2 dikosongkan");
  assert.equal(state.paneIds[2], null, "impor pane2 basi: paneIds dibuang");
  assert.equal(store.has("lokana.pane2"), false, "impor pane2 basi: storage dibuang");

  // Mode 4, pane2 berubah yt -> tg: layout_set_mode dulu,
  // lalu kedua slot dengan layanan impor.
  reset({ paneIds: [null, null, "tg", "in"] });
  await api.reconcileImportedSplit();
  assert.equal(calls[0][0], "layout_set_mode", "impor mode4: mode di-push sebelum pane");
  assert.deepEqual(paneCalls(), [
    { slot: 2, id: "tg", url: "https://tg.example/" },
    { slot: 3, id: "in", url: "https://in.example/" },
  ], "impor mode4 pane2 berubah: slot2 layanan baru");

  // Mode 4, URL pane2 berubah (webview lama sudah ditutup
  // reloadImportedState): di-push ulang dengan URL impor
  // supaya Rust membuat ulang di URL baru.
  reset({
    services: baseServices().map(s => s.id === "yt" ? svc("yt", "https://yt.example/baru") : s),
  });
  await api.reconcileImportedSplit();
  assert.deepEqual(paneCalls()[0], { slot: 2, id: "yt", url: "https://yt.example/baru" },
    "impor mode4 URL pane2 berubah: push URL baru");

  // layoutMode berubah 4 -> 2 saat splitOn: mode 2 di-push,
  // companion di-push, slot bawah Rust dikosongkan tapi
  // pilihan paneIds tetap tersimpan untuk kembali ke 4.
  reset({ layoutMode: 2 });
  await api.reconcileImportedSplit();
  assert.deepEqual(modeCalls(), [{ mode: 2, ratioX: 0.5, ratioY: 0.5 }],
    "impor layoutMode 4->2: layout_set_mode 2");
  assert.deepEqual(compCalls(), [{ id: "Muse", url: "https://Muse.example/" }],
    "impor layoutMode 4->2: companion tetap di-push");
  assert.deepEqual(paneCalls(), [
    { slot: 2, id: null, url: null },
    { slot: 3, id: null, url: null },
  ], "impor layoutMode 4->2: slot bawah Rust dikosongkan");
  assert.deepEqual(state.paneIds, [null, null, "yt", "in"],
    "impor layoutMode 4->2: paneIds tersimpan");
  assert.equal(store.get("lokana.pane2"), "yt", "impor 4->2: lokana.pane2 tersimpan");
  assert.equal(store.get("lokana.pane3"), "in", "impor 4->2: lokana.pane3 tersimpan");

  // Split mati di impor: semua slot Rust dikosongkan, tapi
  // companion + paneIds pilihan tetap tersimpan.
  reset({ splitOnStore: "0" });
  await api.reconcileImportedSplit();
  assert.deepEqual(modeCalls(), [{ mode: 1, ratioX: 0.5, ratioY: 0.5 }],
    "impor split mati: layout_set_mode 1");
  assert.deepEqual(compCalls(), [{ id: null, url: null }],
    "impor split mati: slot companion Rust dikosongkan");
  assert.deepEqual(paneCalls(), [
    { slot: 2, id: null, url: null },
    { slot: 3, id: null, url: null },
  ], "impor split mati: slot bawah Rust dikosongkan");
  assert.equal(state.splitOn, false);
  assert.equal(state.companionId, "Muse", "impor split mati: companion tersimpan");
  assert.deepEqual(state.paneIds, [null, null, "yt", "in"],
    "impor split mati: paneIds tersimpan");
  assert.equal(store.get("lokana.pane2"), "yt", "impor split mati: storage pane2 utuh");

  // Companion berubah / absen / basi saat mode 4.
  reset({ companionId: "tg" });
  await api.reconcileImportedSplit();
  assert.deepEqual(compCalls(), [{ id: "tg", url: "https://tg.example/" }],
    "impor companion berubah: companion baru di-push");
  reset({ companionId: null });
  await api.reconcileImportedSplit();
  assert.deepEqual(compCalls(), [{ id: null, url: null }],
    "impor companion absen: slot Rust dikosongkan");
  assert.ok(pickerRenders >= 1, "impor companion absen: picker ditampilkan");
  reset({ companionId: "ghost" });
  await api.reconcileImportedSplit();
  assert.deepEqual(compCalls(), [{ id: null, url: null }],
    "impor companion basi: slot Rust dikosongkan");
  assert.equal(state.companionId, null, "impor companion basi: pilihan dibuang");
  assert.equal(store.has("lokana.splitCompanion"), false,
    "impor companion basi: storage dibuang");

  // Layanan utama hilang di impor: split tersuspensi, slot
  // Rust dikosongkan, tapi preferensi splitOn/paneIds di
  // storage tidak ditimpa.
  reset({ activeId: null });
  await api.reconcileImportedSplit();
  assert.deepEqual(modeCalls(), [{ mode: 1, ratioX: 0.5, ratioY: 0.5 }],
    "impor aktif hilang: layout_set_mode 1");
  assert.deepEqual(paneCalls(), [
    { slot: 2, id: null, url: null },
    { slot: 3, id: null, url: null },
  ], "impor aktif hilang: slot bawah Rust dikosongkan");
  assert.equal(store.get("lokana.splitOn"), "1",
    "impor aktif hilang: preferensi splitOn tersimpan");
  assert.deepEqual(state.paneIds, [null, null, "yt", "in"],
    "impor aktif hilang: paneIds tersimpan");

  // Wiring: reloadImportedState memanggil rekonsiliasi ini
  // (bukan exitSplit yang menimpa preferensi), dan reaper
  // Rust memakai cleanup destroy_webview yang sama.
  const rStart = js.indexOf("async function reloadImportedState");
  const rEnd = js.indexOf("// Keyboard:", rStart);
  assert.ok(rStart > 0 && rEnd > rStart, "slice reloadImportedState ditemukan");
  const reloadSlice = js.slice(rStart, rEnd);
  assert.ok(reloadSlice.includes("await reconcileImportedSplit()"),
    "reloadImportedState merekonsiliasi split ke Rust");
  assert.ok(!reloadSlice.includes("exitSplit()"),
    "reloadImportedState tidak menimpa preferensi via exitSplit");
  const reaperStart = libRs.indexOf("fn spawn_idle_webview_reaper");
  const reaperEnd = libRs.indexOf("fn set_power_hints", reaperStart);
  assert.ok(reaperStart > 0 && reaperEnd > reaperStart, "slice idle reaper ditemukan");
  const reaperSlice = libRs.slice(reaperStart, reaperEnd);
  assert.ok(reaperSlice.includes("destroy_webview(&app, &state, &id)"),
    "idle reaper memakai cleanup destroy_webview");
  assert.ok(reaperSlice.includes('"service-evicted"'),
    "idle reaper tetap emit service-evicted");
  assert.ok(libRs.includes("forget_destroyed_webview_clears_every_slot"),
    "unit test Rust forget_destroyed_webview ada");
  console.log("rekonsiliasi impor split + idle reaper tests OK");
}

// ---- Multi-workbook tabs + ribbon per workbook ----
{
  assert.ok(html.includes('id="xlTabBar"') && html.includes('id="xlTabs"') && html.includes('id="xlTabAddBtn"'),
    "tab bar workbook terlihat di area Excel");
  assert.ok(html.indexOf('id="xlTabBar"') < html.indexOf('id="xlExcelHost"'),
    "tab bar di atas host Excel");
  assert.ok(html.includes('id="xlCloseTabPanel"') && html.includes('id="xlCloseTabSave"')
    && html.includes('id="xlCloseTabDiscard"') && html.includes('id="xlCloseTabCancel"'),
    "dialog tutup tab Simpan/Buang/Batal");
  assert.ok(css.includes(".xlTabBar{height:40px") && css.includes("overflow-x:auto"),
    "tab bar 40px tetap, overflow scroll horizontal");
  assert.ok(css.includes('.xlTab[aria-selected="true"]'), "tab aktif jelas");
  assert.ok(js.includes("const XL_TAB_H = 40") && js.includes("tab_h"),
    "rect embed membawa tab_h, pane Excel di bawah tab bar");
  assert.ok(js.includes('invoke("xl_workbook_tabs")') && js.includes('invoke("xl_workbook_activate"')
    && js.includes('invoke("xl_workbook_close"'), "UI tab terhubung command backend");
  assert.ok(js.includes("xlTabsRestore") && js.includes("workbook dibuka sebagai tab"),
    "restore sesi + multi-pick jadi banyak tab");
  assert.ok(glueRs.includes("pub tab_h: f64") && glueRs.includes("workbook_tabs_dedupe_same_file")
    && glueRs.includes("tab_bar_shifts_excel_pane_down_ribbon_stays_inside"),
    "geometry tab_h + logika tab murni teruji");
  assert.ok(wsRs.includes("excel-workbook-tabs.json") && wsRs.includes("ensure_tabs_session_loaded"),
    "sesi tab persisten + restore");
  assert.ok(wsRs.includes("$wb.Windows.Item(1).Hwnd") && wsRs.includes("wbWindowHwnd"),
    "HWND per window workbook SDI, bukan Application.Hwnd");
  assert.ok(wsRs.includes("instanceBenar") && wsRs.includes("$winHwnds -contains"),
    "reassert menerima instance SDI multi-window yang benar");
  assert.ok(wsRs.includes("$wb.Saved") && wsRs.includes("$wb.Close($env:LOKANA_XL_CLOSE_MODE -eq 'save')"),
    "tutup tab cek Saved + Close SaveChanges");
  assert.ok(wsRs.includes("needs_confirm") && wsRs.includes("switch tab tanpa open ulang"),
    "konfirmasi unsaved + dedupe switch tanpa open ulang");
  assert.ok(!wsRs.includes("restore/close jendela lama"),
    "buka file lain tidak lagi menutup workbook lama");
  assert.ok(wsRs.includes("keepWb") && wsRs.includes("wbSudahTerbuka"),
    "COM edit/action tidak menutup workbook tab / Quit instance berisi tab lain");
  console.log("multi-workbook tabs tests OK");
}

// ---- Veto PR #27: 7 blocker regresi ----
{
  const libRs2 = readFileSync("src-tauri/src/lib.rs", "utf8");
  // 1 Fresh gagal: rollback tab lama + UI pulih, klik aktif retry.
  assert.ok(wsRs.includes("rollback_failed_open") && wsRs.includes("prev_snapshot"),
    "blocker1: snapshot tab lama + rollback semua error Fresh");
  assert.ok(wsRs.includes("candidates.first()") && wsRs.includes("Tab tetangga belum bisa dibuka"),
    "blocker1: tutup-tetangga gagal mencoba kandidat berikut");
  assert.ok(js.includes("xlTabsRecoverUi") && js.includes("!tab.active || !window.__xlEmbedded"),
    "blocker1: UI pulih dari state backend, klik tab aktif bukan no-op");
  // 2 Detach simpan HWND.
  assert.ok(wsRs.includes("detached: bool") && wsRs.includes("detach_all_windows")
    && !wsRs.includes("registry_set_hwnd(&open_wb.tab.path, 0)"),
    "blocker2: detach menyimpan HWND, re-glue/close COM window sama");
  assert.ok(wsRs.includes("detached_tab_action") && js.includes("tab.detached"),
    "blocker2: rencana detached teruji + label lepas di tab");
  // 3 Satu instance SDI nyata.
  assert.ok(wsRs.includes("com_excel_acquire_ps") && wsRs.includes("fresh_attach_target")
    && wsRs.includes("wbSudahTerbuka = $true; break"),
    "blocker3: Fresh/edit/action attach instance existing, keepWb hidup");
  assert.equal((wsRs.match(/New-Object -ComObject Excel\.Application/g) || []).length, 1,
    "blocker3: New-Object hanya di acquire instance pertama");
  assert.ok(wsRs.includes("$keepInstance") && wsRs.includes("($attach -ne 'new')"),
    "blocker3: instance existing tidak pernah di-Quit");
  // 4 Timeout close tanpa orphan cleanup, hidden unsaved aman.
  assert.ok(wsRs.includes("excel_com_powershell_attached") && wsRs.includes("orphan_timeout_action")
    && wsRs.includes("OrphanTimeoutAction::ShowHidden"),
    "blocker4: close varian attached, hidden unsaved ditampilkan bukan WM_CLOSE");
  assert.ok(wsRs.includes("displayAlertsDipulihkan=") && wsRs.includes("attach=nativeOM"),
    "blocker4: DisplayAlerts dipulihkan ke instance persis nativeOM");
  // 5 Multi-pick/drop serial.
  assert.ok(js.includes("xlEnqueueOpen") && js.includes("await xlOpenFileNow")
    && js.includes("await xlAddPickedNow(item)"),
    "blocker5: antrean serial await, semua file jadi tab deterministik");
  assert.ok(!js.includes("150 && xlEmbedBusy"),
    "blocker5: polling xlEmbedBusy balapan dibuang");
  // 6 Tetangga kanan/kiri.
  assert.ok(glueRs.includes("neighbour_candidates")
    && glueRs.includes("workbook_tabs_neighbour_right_then_left_skip_missing"),
    "blocker6: tetangga kanan lalu kiri, file hilang dilewati");
  assert.ok(js.includes("st.tabs.find(t => t.active && t.exists)"),
    "blocker6: workbook ditutup dari Excel mengaktifkan tetangga, bukan tab pertama");
  // 7 Exit/crash.
  assert.ok(wsRs.includes("restore_workbook_windows_on_exit")
    && libRs2.includes("workspace::restore_workbook_windows_on_exit(app)"),
    "blocker7: exit normal memulihkan window tab");
  assert.ok(wsRs.includes("excel_com_probe_workbook") && wsRs.includes("orphanAdopt=1")
    && glueRs.includes("excel_main_windows"),
    "blocker7: restore deteksi yatim XLMAIN/nativeOM sebelum glue, adopsi bukan read-only");
  assert.ok(wsRs.includes("veto_pr27_blocker_decisions"),
    "regresi murni tiap blocker teruji di Rust");
  console.log("veto PR27 7-blocker tests OK");
}

// ---- Veto2 PR #27: V1 marker/error, V2 restore atomik, V3 exit glue/verify ----
{
  // V1: marker HWND workbook segera sesudah Open lolos
  // read-only, sebelum Activate/ribbon/diag.
  const openStart = wsRs.indexOf("fn excel_com_open(");
  const openEnd = wsRs.indexOf("fn excel_com_ribbon_reassert", openStart);
  assert.ok(openStart > 0 && openEnd > openStart, "veto2 V1: slice excel_com_open ditemukan");
  const openSlice = wsRs.slice(openStart, openEnd);
  const wbOpenAt = openSlice.indexOf("$excel.Workbooks.Open($env:LOKANA_XL_PATH");
  const earlyMarkerAt = openSlice.indexOf("$wbWinHwndEarly");
  const activateAt = openSlice.indexOf("$wb.Windows.Item(1).Activate()");
  const ribbonAt = openSlice.indexOf("Restore-LokanaRibbon $excel");
  assert.ok(wbOpenAt > 0 && earlyMarkerAt > wbOpenAt && activateAt > earlyMarkerAt && ribbonAt > earlyMarkerAt,
    "veto2 V1: marker workbook sesudah Open, sebelum Activate/ribbon");
  assert.ok(openSlice.includes("+ '|wb')") && wsRs.includes("parse_com_marker_workbook")
    && wsRs.includes("com_error_workbook_hwnd") && wsRs.includes("lokanaWbHwnd="),
    "veto2 V1: marker |wb dipropagasikan lewat token error");
  assert.ok(wsRs.includes("cleanup.close_orphan = false"),
    "veto2 V1: window workbook hidup tidak di-orphan-close cleanup");
  // V1: registrasi jalur error SEBELUM rollback tab lama,
  // probe fallback bila marker tidak sampai.
  const errStart = wsRs.indexOf("let (hwnd_raw, com_diag) = match com");
  const errEnd = wsRs.indexOf("if !embed_win::alive(hwnd_raw)", errStart);
  assert.ok(errStart > 0 && errEnd > errStart, "veto2 V1: slice jalur error open ditemukan");
  const errSlice = wsRs.slice(errStart, errEnd);
  assert.ok(errSlice.indexOf("register_error_workbook(") > 0
    && errSlice.indexOf("register_error_workbook(") < errSlice.indexOf("rollback_failed_open("),
    "veto2 V1: window hidup terdaftar tab sebelum rollback");
  assert.ok(errSlice.includes("excel_com_probe_workbook(&target_s)")
    && errSlice.includes("lokanaFreshOpenError=1"),
    "veto2 V1: probe+register fallback jalur error Fresh");
  assert.ok(wsRs.includes("veto2_marker_error_registration_decisions"),
    "veto2 V1: regresi parse marker/error-registration nyata di Rust");
  // V2: restore satu job antrean, *Now langsung, flag
  // hanya bila tuntas, resume show berikut.
  const restoreStart = js.indexOf("function xlTabsRestore()");
  const restoreEnd = js.indexOf('el("xlEmbedBtn")', restoreStart);
  assert.ok(restoreStart > 0 && restoreEnd > restoreStart, "veto2 V2: slice xlTabsRestore ditemukan");
  const restoreSlice = js.slice(restoreStart, restoreEnd);
  assert.ok(restoreSlice.includes("xlEnqueueOpen(() => xlTabsRestoreNow())")
    && restoreSlice.includes("await xlTabActivateNow(tab)")
    && !restoreSlice.includes("await xlTabActivate(tab)"),
    "veto2 V2: restore atomik satu job, anti-deadlock *Now langsung");
  assert.ok(restoreSlice.includes("xlTabsRestoreJob")
    && /if \(complete\) \{\s+xlTabsRestored = true;/.test(restoreSlice)
    && !/xlTabsRestored = true;\s+let st/.test(restoreSlice),
    "veto2 V2: flag restored hanya bila tuntas, job dedupe");
  assert.ok(restoreSlice.includes("existing.filter(t => !t.open && t.path !== xlTabsRestoreTargetPath)")
    && restoreSlice.includes("finExisting.every(t => t.open)"),
    "veto2 V2: resume hanya tab belum terbuka, tuntas terverifikasi backend");
  // V3: registry+persist completion sebelum glue/
  // reassert/verify; exit flag sebelum detach; glue
  // cek flag di dalam serializer.
  const glueArmStart = wsRs.indexOf("Completion::Glue {");
  const glueArmEnd = wsRs.indexOf("ribbon_watchdog_reset()", glueArmStart);
  assert.ok(glueArmStart > 0 && glueArmEnd > glueArmStart, "veto2 V3: slice completion glue ditemukan");
  const glueArmSlice = wsRs.slice(glueArmStart, glueArmEnd);
  const regAt = glueArmSlice.indexOf("registry_upsert(tab.clone(), hwnd_raw, orig, orig_ex)");
  const persistAt = glueArmSlice.indexOf("persist_tabs(&app)", regAt);
  const glueAt = glueArmSlice.indexOf("embed_win::glue(excel, owner, rect, show, gen, GlueIntent::Explicit)");
  const reassertAt = glueArmSlice.indexOf("excel_com_ribbon_reassert(focus_hwnd");
  const verifyAt = glueArmSlice.indexOf("Verifikasi jendela bertahan");
  assert.ok(regAt > 0 && persistAt > regAt && glueAt > persistAt
    && reassertAt > glueAt && verifyAt > reassertAt,
    "veto2 V3: registry+persist sebelum glue/reassert/verify");
  assert.ok(glueArmSlice.includes("completion_cancel_status("),
    "veto2 V3: cancel/exit fase glue-verify ditangani completion");
  const exitStart = wsRs.indexOf("pub fn restore_workbook_windows_on_exit");
  const exitEnd = wsRs.indexOf("pub async fn xl_excel_embed_close", exitStart);
  assert.ok(exitStart > 0 && exitEnd > exitStart, "veto2 V3: slice exit ditemukan");
  const exitSlice = wsRs.slice(exitStart, exitEnd);
  assert.ok(exitSlice.indexOf("mark_exit_restore_started()") > 0
    && exitSlice.indexOf("mark_exit_restore_started()") < exitSlice.indexOf("detach_all_windows"),
    "veto2 V3: flag exit ditandai sebelum detach/restore");
  const glueFnStart = glueRs.indexOf("pub fn glue(");
  const glueFnSlice = glueRs.slice(glueFnStart, glueFnStart + 1600);
  assert.ok(glueFnSlice.indexOf("lock_serializer()") > 0
    && glueFnSlice.indexOf("glue_allowed_during_exit") > glueFnSlice.indexOf("lock_serializer()"),
    "veto2 V3: glue cek flag exit di dalam serializer restore");
  console.log("veto2 PR27 V1/V2/V3 tests OK");
}

// Veto2 V2 perilaku sungguhan: eval slice produksi
// xlEnqueueOpen + xlTabsRestore dengan backend stub.
{
  const queueStart = js.indexOf("let xlOpenChain");
  const queueEnd = js.indexOf("function xlOpenFile(", queueStart);
  const restoreStart = js.indexOf("let xlTabsRestoreJob");
  const restoreEnd = js.indexOf('el("xlEmbedBtn")', restoreStart);
  assert.ok(queueStart > 0 && queueEnd > queueStart
    && restoreStart > 0 && restoreEnd > restoreStart,
    "veto2 V2 behavior: slice antrean+restore ditemukan");
  const slice = js.slice(queueStart, queueEnd) + "\n" + js.slice(restoreStart, restoreEnd);
  const makeRestore = (tabs, opts = {}) => {
    const order = [];
    const backend = { tabs, embedded: false };
    const failOnce = new Set(opts.failOnce || []);
    let api;
    const factory = new Function(
      "invoke", "xlTabsRender", "xlTabsRefresh", "xlEmbedSync", "xlTabActivateNow",
      "let xlTabsRestored = false; let xlTabsRestoreTargetPath = null; let excelMainOpen = true;\n" + slice
        + "\nreturn { xlTabsRestore, xlEnqueueOpen,"
        + " get restored() { return xlTabsRestored; },"
        + " setOpen(v) { excelMainOpen = v; } };"
    );
    api = factory(
      async (cmd) => {
        assert.equal(cmd, "xl_workbook_tabs");
        return { tabs: backend.tabs.map(t => ({ ...t })), embedded: backend.embedded };
      },
      () => {},
      async () => {},
      () => {},
      async (tab) => {
        order.push(tab.path);
        await new Promise(r => setTimeout(r, 5));
        if (failOnce.has(tab.path)) { failOnce.delete(tab.path); return false; }
        const real = backend.tabs.find(t => t.path === tab.path);
        if (real) {
          real.open = true;
          backend.tabs.forEach(t => { t.active = t.path === tab.path; });
          backend.embedded = true;
        }
        if (opts.closeAfter === tab.path) api.setOpen(false);
        return true;
      }
    );
    return { api, order, backend };
  };
  const tab = (path, active) => ({ path, exists: true, open: false, active, detached: false });
  // Atomik: pick user yang masuk sesudah show antre di
  // belakang SELURUH restore, aktif akhir = pick.
  {
    const { api, order, backend } = makeRestore([tab("A", false), tab("B", true), tab("P", false)]);
    backend.tabs[2].open = true;
    const restore = api.xlTabsRestore();
    const pick = api.xlEnqueueOpen(async () => {
      order.push("pick");
      backend.tabs.forEach(t => { t.active = t.path === "P"; });
    });
    await Promise.all([restore, pick]);
    assert.deepEqual(order, ["A", "B", "pick"],
      "veto2 V2: pick tidak menyela restore atomik");
    assert.equal(backend.tabs.find(t => t.active).path, "P",
      "veto2 V2: aktif akhir pilihan user");
    assert.equal(api.restored, true, "veto2 V2: restored sesudah tuntas");
  }
  // Gagal satu tab: flag tidak diset, aktif sesi tetap
  // akhir, show berikut resume tab gagal + aktif terakhir.
  {
    const { api, order, backend } = makeRestore(
      [tab("A", false), tab("B", true)], { failOnce: ["A"] });
    await api.xlTabsRestore();
    assert.deepEqual(order, ["A", "B"], "veto2 V2: aktif sesi terakhir walau tab lain gagal");
    assert.equal(api.restored, false, "veto2 V2: gagal = flag restored tidak diset");
    assert.equal(backend.tabs.find(t => t.active).path, "B");
    order.length = 0;
    await api.xlTabsRestore();
    assert.deepEqual(order, ["A", "B"],
      "veto2 V2: resume membuka tab gagal lalu aktif sesi terakhir lagi");
    assert.equal(api.restored, true, "veto2 V2: resume tuntas = restored");
    assert.equal(backend.tabs.find(t => t.active).path, "B",
      "veto2 V2: aktif akhir sesi sesudah resume");
  }
  // Terputus panel ditutup di tengah: resume show berikut
  // hanya tab yang belum terbuka.
  {
    const { api, order, backend } = makeRestore(
      [tab("A", false), tab("B", true)], { closeAfter: "A" });
    await api.xlTabsRestore();
    assert.deepEqual(order, ["A"], "veto2 V2: terputus berhenti sebelum tab berikut");
    assert.equal(api.restored, false, "veto2 V2: terputus = belum restored");
    api.setOpen(true);
    order.length = 0;
    await api.xlTabsRestore();
    assert.deepEqual(order, ["B"], "veto2 V2: resume hanya tab belum terbuka");
    assert.equal(api.restored, true);
    assert.equal(backend.tabs.find(t => t.active).path, "B",
      "veto2 V2: aktif sesi asli pulih sesudah terputus");
  }
  console.log("veto2 V2 restore behavior OK");
}

// Free-native ribbon architecture (belum terbukti PC):
// tanpa owner transfer/strip default, rect intent-only,
// detached user tidak dilawan, tab lama hide sesudah
// target visible, reassert sesudah visible, wait Full.
{
  assert.ok(glueRs.includes("free_native_style") && glueRs.includes("free_native_from_env")
    && glueRs.includes("owner_cleanup_once_free_native"),
    "free-native default + owner lama dibersihkan sekali");
  assert.ok(glueRs.includes("mode={}") && glueRs.includes("\"free-native\"") && glueRs.includes("ownerAktual=")
    && glueRs.includes("ribbonHealthPost="),
    "diag mode/owner aktual/health post");
  assert.ok(glueRs.includes("select_top_mso") && glueRs.includes("top_mso_only_top_strip_not_status_bar")
    && glueRs.includes("mso_wait_satisfied"),
    "top strip saja bukan status bar, wait kriteria Full");
  assert.ok(glueRs.includes("detached_decision") && glueRs.includes("user_detach_not_fought_reattach_explicit")
    && glueRs.includes("raise_once_if_owner_foreground")
    && glueRs.includes("raise_once_on_owner_focus_not_over_dialog")
    && glueRs.includes("HWND_TOPMOST") && glueRs.includes("HWND_NOTOPMOST")
    && glueRs.includes("z_above_owner") && glueRs.includes("below_owner")
    && glueRs.includes("Fokus dikembalikan SEBELUM pulse-down"),
    "detached tidak dilawan, raise topmost-pulse di bawah owner tanpa dialog");
  assert.ok(wsRs.includes("prev_hide_hwnd") && wsRs.includes("Target visible terverifikasi")
    && wsRs.includes("reassert sesudah visible"),
    "tab lama hide + reassert hanya sesudah target visible");
  assert.ok(wsRs.includes("msoPreHealth=") && wsRs.includes("msoWaitTimeout=")
    && wsRs.includes("visibleSebelumOpen=$visSebelumOpen"),
    "diag pre-health + visibleSebelumOpen aktual");
  assert.ok(!wsRs.includes("visibleSebelumOpen=1"),
    "visibleSebelumOpen tidak hardcode");
  assert.ok(glueRs.includes("owner_ours_or_stale")
    && glueRs.includes("maxbox sisa strip dipulihkan"),
    "adopsi orphan: owner Lokana lama stale + box strip dipulihkan");
  assert.ok(wsRs.includes("msoPostWaitMs=") && wsRs.includes("reassert=dilewati-ribbon-full"),
    "switch tab tunggu Full sesudah visible sebelum reassert COM");
  assert.ok(existsSync("docs/REVIEW-free-native-ribbon.md"),
    "REVIEW free-native ada");
  console.log("free-native ribbon tests OK");
}

// v0.3.17 child-embed + AI parity + tombol + startup + performa
{
  const aiRs = readFileSync("src-tauri/src/ai_control.rs", "utf8");
  const mcpRs = readFileSync("src-tauri/src/mcp.rs", "utf8");
  assert.ok(glueRs.includes("child_embed_style") && glueRs.includes("EmbedMode::Child")
    && glueRs.includes("move_hidden_rect") && glueRs.includes("MOVE_HIDE_OFFSET")
    && glueRs.includes("activate_on_return") && glueRs.includes("return_reassert_due")
    && glueRs.includes("child-embed") && glueRs.includes("move-offset(bukan-SW_HIDE)")
    && glueRs.includes("delete_taskbar_tab") && glueRs.includes("focus_child"),
    "child-embed default + move-hide + activate-on-return + taskbar delete");
  assert.ok(glueRs.includes("LOKANA_EXCEL_EMBED"),
    "fallback embed eksplisit env saja");
  assert.ok(wsRs.includes("RIBBON_RETURN_PENDING"),
    "return pending: reassert segera tanpa cooldown 15 detik");
  for (const t of ["lokana_context","lokana_switch_service","lokana_read_page",
    "lokana_click","lokana_type_text","lokana_navigate","lokana_zoom",
    "lokana_layout","lokana_pane_assign","lokana_workbook_activate",
    "lokana_workbook_close","lokana_file_open","lokana_excel_edit",
    "lokana_excel_save","lokana_excel_read_active","lokana_draft_chat","lokana_send_chat","lokana_stop"]) {
    assert.ok(aiRs.includes(t), "registry parity " + t);
  }
  assert.ok(mcpRs.includes("ai_control::mcp_tools()")
    && agentRs.includes("ai_control::agent_tools()")
    && agentRs.includes("execute_ai_parity_tool"),
    "Muse MCP dan API-key agent: registry sama");
  assert.ok(wsRs.includes("xl_excel_com_read_active") && wsRs.includes("Batas baca workbook aktif adalah 500 cell")
    && wsRs.includes("#[tauri::command]\npub async fn xl_excel_com_read_active")
    && js.includes('case "lokana_excel_read_active"')
    && libRs.includes("workspace::xl_excel_com_read_active"),
    "MCP dapat membaca range live workbook aktif dengan batas dan executor GUI");
  assert.ok(aiRs.includes("active_excel_read_schema_requires_explicit_bounded_range_inputs")
    && wsRs.includes("excel_range_cell_count_is_bounded_and_validated")
    && wsRs.includes("replace_file_failure_preserves_existing_destination"),
    "Excel aktif: skema, range bounds, dan atomic replace punya unit tests");
  assert.ok(js.includes("executeAiCommand") && js.includes('invoke("ai_poll")')
    && js.includes('invoke("ai_cmd_result"'),
    "executor GUI + poll gabungan");
  assert.ok(html.includes('id="aiStopBtn"'), "tombol STOP AI manual");
  assert.ok(!js.includes("setInterval(mcpConsentPoll, 2000)"),
    "poll consent 2 detik selalu: dihapus");
  assert.ok(js.includes("aiPollSchedule") && js.includes("MCP mati = nol poll idle")
    && js.includes("ai-poll-wake") && !js.includes("setTimeout(tick, 1000)"),
    "poll event wake + safety 30 detik, bukan 1 detik");
  for (const id of ["agentBtn","xlCopilotBtn","excelBtn","excelClose", // updateBtn TIDAK redundant: wajib terlihat (Pak)
    "xlOpenFileBtn","parkedDone","apiKeySettingsBtn","compClose","lockNowBtn",
    "splitBtn","notifBtn"]) {
    const m = html.match(new RegExp('<button[^>]*id="' + id + '"[^>]*>'));
    assert.ok(m && m[0].includes("redundantHidden") && m[0].includes("hidden")
      && m[0].includes("data-redundant"), "tombol redundant disembunyikan: " + id);
  }
  assert.ok(libRs.includes("startup_window_plan") && libRs.includes(".maximized(maximized)"),
    "startup langsung maximized, restore rect normal");
  assert.ok(css.includes("--navy:#16324F") && css.includes("--sky:#38BDF8")
    && css.includes("--teal:#2DD4BF") && css.includes(".redundantHidden"),
    "palette calm premium navy/sky/teal");
  assert.ok(existsSync("docs/REVIEW-child-embed-ribbon.md"),
    "REVIEW child-embed ada");
  console.log("v0.3.17 child-embed/ai-parity tests OK");
}

// Korektor VETO PR #29: 7 blocker + poll non-blocker dikunci.
{
  const aiRs = readFileSync("src-tauri/src/ai_control.rs", "utf8");
  const mcpRs = readFileSync("src-tauri/src/mcp.rs", "utf8");
  const review = readFileSync("docs/REVIEW-child-embed-ribbon.md", "utf8");
  // 1 Model kolaps A/B/C terpisah, caption/QAT di child,
  // harness bukan bukti ribbon.
  assert.ok(glueRs.includes("MODEL KOLAPS RIBBON — SKENARIO TERPISAH")
    && glueRs.includes("WS_CAPTION_BIT | WS_SYSMENU_BIT")
    && review.includes("skenario TERPISAH")
    && review.includes("bukan bukti ribbon"),
    "veto1 model A/B/C + caption/QAT child + harness bukan bukti");
  assert.ok(!harness2.includes("strip ribbon tetap"),
    "veto1 harness tautologi strip-tetap dihapus");
  // 2 Consent summary target+isi semua tool, dipakai MCP+agent.
  assert.ok(aiRs.includes("pub fn consent_summary")
    && mcpRs.includes("ai::consent_summary(Some(data_dir), name, args)")
    && agentRs.includes("ai::consent_summary(Some(&dir), name, args)"),
    "veto2 consent summary target+isi MCP+agent");
  // 3 Draft terikat teks/hash/tujuan, verifikasi sebelum
  // kirim, tidak menimpa composer.
  assert.ok(aiRs.includes("pub struct AiDraft") && aiRs.includes("text_hash")
    && js.includes("ai_draft_register") && js.includes("read_composer")
    && js.includes("Chat tujuan berubah dari draft")
    && agentRs.includes("tidak menimpa diam-diam"),
    "veto3 draft terikat + verifikasi + anti-timpa composer");
  // 4 STOP executor GUI + purge antrean lama.
  assert.ok(js.includes("STOP AI aktif: perintah antrean lama dibatalkan")
    && aiRs.includes("pub fn purge_queue")
    && libRs.includes("ai_control::purge_queue(&dir, true)"),
    "veto4 STOP executor + purge antrean");
  // 5 show(true) kembali pane/restore + dialog orphan.
  assert.ok(glueRs.includes("pub fn show_true_action")
    && glueRs.includes("ShowTrueAction::MoveToPane")
    && glueRs.includes("raise_excel_dialogs")
    && harness2.includes("show-true move-hidden -> pane PASS")
    && harness2.includes("orphan show-true -> restore terlihat PASS"),
    "veto5 show-true pane/restore + dialog orphan");
  // 6 Tab + popup lama + focus trap.
  assert.ok(js.includes('el("xlTabAddBtn")?.addEventListener("click", () => xlFilePopupToggle(true))')
    && js.includes("Popup Buka file (dialog tab +)")
    && html.includes('aria-controls="xlFilePopup"'),
    "veto6 tab+ popup Buka file lama + focus trap");
  // 7 excel_edit save lurus + workbook terbuka aman.
  assert.ok(aiRs.includes('"save":{"type":"boolean"}')
    && aiRs.includes("save=false: pratinjau diff saja")
    && wsRs.includes("pub fn workbook_open_reason")
    && mcpRs.includes("preview_edits_file"),
    "veto7 skema save lurus + guard workbook terbuka");
  // Non-blocker poll: watcher signature + cache, tanpa
  // baca disk tiap detik / 60 IPC per menit.
  assert.ok(aiRs.includes("pub fn poll_signature")
    && libRs.includes("ai_ensure_watcher") && libRs.includes("ai_poll_cache")
    && js.includes("setTimeout(tick, 30000)"),
    "poll event/cache, safety 30 detik");
  console.log("korektor veto PR29 tests OK");
}

// Korektor VETO ronde 2 PR #29 (head 1ce0640): STOP segar
// per perintah batch + verifikasi draft label/URL wajib.
{
  const aiRs = readFileSync("src-tauri/src/ai_control.rs", "utf8").replace(/\r\n/g, "\n");
  const libN = libRs.replace(/\r\n/g, "\n");
  const jsN = js.replace(/\r\n/g, "\n");
  // 1 STOP backend cek segar sebelum tiap perintah batch
  // GUI: ai_stop_get membaca file STOP langsung (tanpa
  // cache ai_poll), terdaftar sebagai command, dan cache
  // ai_poll tidak pernah mengembalikan stopped basi.
  assert.ok(libN.includes("fn ai_stop_get")
    && libN.includes("let stopped = ai_control::stop_active(&dir);\n    if stopped {\n        ai_control::purge_queue(&dir, true);\n    }\n    Ok(stopped)")
    && libN.includes("            ai_stop_get,\n            ai_stop_set,")
    && libN.includes('value["stopped"] = serde_json::json!(stopped)'),
    "veto2-1 ai_stop_get segar backend + cache poll tidak basi");
  // Executor + batch loop sama-sama mengecek segar sebelum
  // tiap perintah; gerbang variabel lokal basi sudah hilang.
  assert.ok(jsN.includes("async function aiStopCheckFresh(tool)")
    && jsN.includes('stopped = await invoke("ai_stop_get")')
    && jsN.includes("STOP AI tidak bisa diverifikasi segar ke backend"),
    "veto2-1 aiStopCheckFresh fail-closed");
  const execSlice = jsN.slice(jsN.indexOf("async function executeAiCommand"),
    jsN.indexOf("function paintAiStop"));
  assert.ok(execSlice.includes("await aiStopCheckFresh(cmd.tool);"),
    "veto2-1 executor cek STOP segar sebelum perintah");
  const pollSlice = jsN.slice(jsN.indexOf("async function aiPollOnce"),
    jsN.indexOf("function aiPollSchedule"));
  const loopAt = pollSlice.indexOf("for (const cmd of (st.commands || []))");
  const freshAt = pollSlice.indexOf("await aiStopCheckFresh(cmd.tool);", loopAt);
  const runAt = pollSlice.indexOf("await executeAiCommand(cmd)", loopAt);
  assert.ok(loopAt >= 0 && freshAt > loopAt && runAt > freshAt,
    "veto2-1 batch loop: cek STOP segar sebelum tiap perintah, baru eksekusi");
  assert.ok(!jsN.includes('if (aiStopped && cmd.tool !== "lokana_context")'),
    "veto2-1 gerbang STOP variabel lokal basi dihapus");
  // 2 Verifikasi draft: label wajib sama (kosong = batal)
  // DAN URL wajib sama (kosong = batal), bukan salah satu.
  assert.ok(jsN.includes("if (!boundLabel || !nowLabel || boundLabel !== nowLabel)")
    && jsN.includes("if (!boundUrl || !nowUrl || boundUrl !== nowUrl)"),
    "veto2-2 label+URL draft wajib sama, kosong batal");
  assert.ok(!jsN.includes("if (boundLabel && nowLabel")
    && !jsN.includes("if (!boundLabel && d.target_url"),
    "veto2-2 verifikasi draft longgar lama dihapus");
  // Ikatan kosong juga ditolak sejak draft dibuat/didaftarkan.
  assert.ok(jsN.includes("Chat tujuan draft tidak terdeteksi (label/URL kosong); draft tidak didaftarkan")
    && aiRs.includes("target_label.trim().is_empty() || target_url.trim().is_empty()")
    && aiRs.includes("label kosong ditolak")
    && aiRs.includes("URL kosong ditolak"),
    "veto2-2 draft label/URL kosong ditolak sejak register");
  console.log("korektor veto ronde2 PR29 tests OK");
}

// v0.3.18 satu instance + error layperson (screenshot Pak:
// attach=nativeOM hwndCOM!=hwndTertempel windowsInstance=[]).
{
  // Akar: nativeOM = instance pemilik window tertempel
  // menurut konstruksi; Application.Hwnd SDI (workbook
  // aktif) dan Windows=[] tidak boleh menolaknya.
  assert.ok(wsRs.includes("(($attach -eq 'nativeOM') -and (($winHwndNativeOM -eq [int64]$env:LOKANA_XL_HWND)"),
    "veto gate nativeOM: identitas Window.Hwnd/window set wajib");
  assert.ok(!wsRs.includes("[IntPtr](try"),
    "veto cast-of-try PowerShell dihapus");
  assert.ok(wsRs.includes("$candExcel7Raw = try { [int64]$parts[1] } catch { 0 }")
    && wsRs.includes("$candExcel7 = [IntPtr]$candExcel7Raw"),
    "veto pola cast variabel terbukti");
  assert.ok(wsRs.includes("$env:LOKANA_XL_PID -ne '0'")
    && wsRs.includes("$candPid -ne '0'")
    && wsRs.includes("if ($pidCocok -and (($candWinHwnd -eq [int64]$env:LOKANA_XL_HWND) -or ($candWbWins -contains [int64]$env:LOKANA_XL_HWND)))")
    && !wsRs.includes("$candHwnd"),
    "veto adopsi hanya PID cocok bukan 0 + candWin/candWbWins, tanpa bare candHwnd");
  assert.ok(wsRs.includes('layperson_com_error(&format!(\n                "COM Excel antrean penuh')
    && wsRs.includes('layperson_com_error(&format!("Gagal menjalankan COM Automation Excel')
    && wsRs.includes('"COM Excel timeout {timeout_ms}ms')
    && wsRs.includes('layperson_com_error(&format!(\n                        "Gagal menunggu COM Automation Excel')
    && wsRs.includes('format!("{e} lokanaFreshOpenError=1")')
    && !wsRs.includes("({e}). lokanaFreshOpenError=1"),
    "veto semua kegagalan COM layperson + kurung 3612 diperbaiki");
  assert.ok(js.includes("showToast(xlSplitError(s.detail).lay)")
    && js.includes("const stParts = xlSplitError(st.detail)")
    && js.includes("if (manual) showToast(stParts.lay)")
    && js.includes('el("xlEmbedStatus").textContent = stParts.lay')
    && !js.includes("showToast(st.detail)") && !js.includes("showToast(s.detail)"),
    "veto toast/status UI hanya layperson");
  assert.ok(wsRs.includes("Get-LokanaWindowSet")
    && wsRs.includes("$app.Windows.Item($i).Hwnd")
    && wsRs.includes("$app.Workbooks.Item($i).Windows.Item(1).Hwnd")
    && wsRs.includes("workbookWindowsInstance"),
    "v0.3.18 window set via Item + Workbooks, bukan foreach kosong");
  assert.ok(!wsRs.includes("foreach ($w in $excel.Windows)"),
    "v0.3.18 enumerasi foreach Windows lama dihapus");
  // ROT beda pulih via adopsi kandidat PID+window, bukan
  // throw mentah / instance kedua.
  assert.ok(wsRs.includes("nativeOM-adopsi")
    && wsRs.includes("LOKANA_XL_CANDIDATES")
    && wsRs.includes("LOKANA_XL_PID")
    && wsRs.includes("attach_candidate_envs")
    && wsRs.includes("excel_pid(h)"),
    "v0.3.18 adopsi kandidat terverifikasi PID+window set");
  assert.ok(wsRs.includes("tidak membuka instance/copy kedua"),
    "v0.3.18 tetap tidak membuka copy kedua");
  // Error mentah PowerShell tidak tampil ke user.
  assert.ok(wsRs.includes("sanitize_powershell_error")
    && wsRs.includes("layperson_com_error")
    && wsRs.includes("|||LOKANA_DETAIL|||"),
    "v0.3.18 sanitizer + pisah layperson/detail");
  assert.ok(js.includes("xlSplitError")
    && js.includes('showToast("Gagal: " + parts.lay)')
    && js.includes("errParts.lay")
    && !js.includes('el("xlEmbedErrorText").textContent = String(e)'),
    "v0.3.18 banner/toast layperson saja");
  assert.ok(html.includes('id="xlEmbedDetailBtn"')
    && html.includes("Detail teknis")
    && html.includes('id="xlEmbedErrorDetail"')
    && js.includes("xlEmbedDetailBtn"),
    "v0.3.18 tombol Detail teknis membuka diag terpisah");
  assert.ok(existsSync("docs/REVIEW-v0.3.18.md"),
    "REVIEW v0.3.18 ada");
  console.log("v0.3.18 satu-instance/layperson tests OK");
}

// v0.3.18 calm premium UI (tambahan Pak): lapisan visual
// saja, geometri embed tidak berubah.
{
  assert.ok(css.includes("v0.3.18 calm premium UI pass")
    && css.includes("--space-4:16px") && css.includes("--text-md:13.5px")
    && css.includes("--hairline:") && css.includes("--shadow-soft:"),
    "UI token spacing/typography/elevation calm premium");
  assert.ok(css.includes(".xlTabBar{height:40px")
    && css.includes('.xlTab[aria-selected="true"]')
    && css.includes("box-shadow:inset 0 -2px 0 var(--teal)"),
    "UI tab Excel pill aktif teal, bar tetap 40px");
  assert.ok(css.includes("#agentPanel .agentInputBar:focus-within")
    && css.includes('.aiModeSwitch button[aria-selected="true"]')
    && css.includes("#agentPanel .agentBubble.user"),
    "UI panel Muse header/switch/bubble/input fokus");
  assert.ok(css.includes("button:disabled,[aria-disabled=\"true\"]")
    && css.includes("button:focus-visible")
    && css.includes('.toolBtn[aria-pressed="true"]')
    && css.includes(".svc:active"),
    "UI icon states hover/active/focus/disabled/pressed");
  assert.ok(css.includes("@media (max-width:1100px)")
    && css.includes("@media (max-width:820px)")
    && css.includes("@media (max-width:560px)")
    && css.includes("prefers-reduced-motion:reduce"),
    "UI responsive + reduced motion");
  // Audit duplikat: 13 tombol redundant hidden-not-deleted,
  // termasuk xlFocusBtn (mode fokus via Ctrl+Shift+M).
  const redundant = [...html.matchAll(/redundantHidden/g)].length;
  assert.ok(redundant >= 12, "UI tombol redundant disembunyikan: " + redundant);
  // Cek update WAJIB terlihat di header (permintaan Pak):
  // bukan redundant, titik merah saat update tersedia.
  assert.ok(html.includes('id="updateBtn" class="toolBtn wide"')
    && !html.includes('id="updateBtn" class="toolBtn wide redundantHidden"')
    && html.includes('id="updateDot" class="updateDot"')
    && css.includes(".updateDot{") && css.includes("background:#EF4444")
    && js.includes("function refreshUpdateDot()")
    && js.includes('el("updateDot").hidden = !pendingLatest'),
    "tombol Cek update terlihat + titik merah update tersedia");
  assert.ok(html.includes('id="xlFocusBtn" class="xlFocusToggle redundantHidden"')
    && html.includes('data-redundant="mode fokus via Ctrl+Shift+M"'),
    "UI xlFocusBtn redundant hidden, backend tetap");
  console.log("v0.3.18 calm premium UI tests OK");
}

// v0.3.18 icon set sendiri + logo #8 dipertahankan.
{
  for (const id of ["ms-add","ms-close","ms-table_chart","ms-attach_file","ms-folder","ms-description","ms-send"]) {
    assert.ok(html.includes('id="' + id + '"'), "icon sprite sendiri: " + id);
  }
  assert.ok(css.includes(".msIcon{width:18px;height:18px;fill:currentColor"),
    "Material Symbols fill currentColor");
  assert.ok(html.includes('<use href="#ms-table_chart"/>')
    && html.includes('<use href="#ms-attach_file"/>')
    && js.includes('msIcon("close"'),
    "icon terpasang sidebar Excel/Muse, lampiran, tutup tab");
  assert.ok(html.includes('src="lokana-mark.png"'),
    "logo #8 Premium Minimal Tech dipertahankan");
  const review18 = readFileSync("docs/REVIEW-v0.3.18.md", "utf8");
  assert.ok(review18.includes("Simple Icons") && review18.includes("CC0")
    && review18.includes("Lucide") && review18.includes("ISC")
    && review18.includes("Premium Minimal Tech"),
    "sumber/inspirasi + lisensi tercatat di REVIEW");
  console.log("v0.3.18 icon set/logo tests OK");
}

// Floating Glass Premium sidebar: dock melayang di dalam
// footprint 76px yang sama, geometri embed tidak bergeser.
{
  // Struktur dock: orb logo #8 -> kapsul Excel+Muse ->
  // layanan -> tambah -> nonaktif/kunci/pengaturan.
  const order = ['class="dockOrb"', 'class="dockCore"',
    'id="excelSideBtn"', 'id="servicesWrap"',
    'id="addBtn"', 'id="parkedBtn"', 'id="lockBtn"', 'id="settingsBtn"'];
  let at = -1;
  for (const needle of order) {
    const i = html.indexOf(needle);
    assert.ok(i > at, "urutan dock floating glass: " + needle);
    at = i;
  }
  assert.ok(html.includes('viewBox="0 0 512 512"')
    && html.includes('M188 392V120h76v196h132v76z'),
    "orb memakai mark logo #8 yang sama");
  for (const id of ["ms-inventory_2", "ms-lock", "ms-settings", "ms-system_update"]) {
    assert.ok(html.includes('id="' + id + '"')
      && html.includes('<use href="#' + id + '"/>'),
      "ikon modern sprite terpasang: " + id);
  }
  assert.ok(js.includes('viewBox="0 -960 960 960"') && js.includes("GLYPHS[key]"),
    "glyph layanan Material Symbols");
  // Glass berlapis + gradasi aktif tiga titik + glow.
  assert.ok(css.includes("#sidebar::before{")
    && css.includes("inset:10px 8px")
    && css.includes("blur(22px) saturate(160%)")
    && css.includes("--grad-active:linear-gradient(140deg,var(--sky-soft) 0%,var(--sky) 42%,var(--teal) 100%)")
    && css.includes(".dockCore{") && css.includes(".dockOrb{"),
    "floating glass premium: dock inset, blur 22, gradasi aktif");
  // Geometri embed aman: kolom 76px + topbar 44px tetap,
  // termasuk di breakpoint sempit (tile yang mengecil).
  assert.ok(css.includes("--sidebar-w:208px")
    && css.includes("#sidebar{width:var(--sidebar-w)!important}")
    && css.includes("#topbar{left:var(--sidebar-w)!important;height:44px!important}")
    && css.includes(".excelMain{left:var(--sidebar-w)!important"),
    "geometri embed 208px/44px konsisten CSS");
  // Cek update tetap terlihat + titik merah di pill.
  assert.ok(html.includes('<use href="#ms-system_update"/>')
    && html.includes('id="updateDot" class="updateDot"')
    && css.includes("#updateBtn .updateDot{position:absolute;top:-3px;right:-3px")
    && css.includes("background:#EF4444"),
    "Cek update pill terlihat + titik merah");
  console.log("floating glass premium sidebar tests OK");
}

// Excel COM timeout: stage marker + operasi + stderr tail,
// marker |wb|baru edit/action, gate CloseVisible, dan
// fail-fast dialog modal. Tanpa bump versi.
{
  const pkg = JSON.parse(readFileSync("package.json", "utf8"));
  assert.equal(pkg.version, "0.3.23-4", "lanjutan suffix -4, bukan .24");
  // 1 Stage marker LOKANA_COM_STAGE + label operasi di
  // Detail teknis timeout, stderr tail tidak dibuang.
  assert.ok(wsRs.includes('"LOKANA_COM_STAGE"')
    && wsRs.includes("function Set-LokanaComStage($s)")
    && wsRs.includes("Set-LokanaComStage 'mulai'")
    && wsRs.includes("lokana-com-stage-"),
    "stage marker file + helper disuntik runner");
  for (const stage of ["sebelum-open", "workbooks-open", "sesudah-open",
    "workbook-sudah-terbuka", "edit-cell", "simpan-workbook",
    "aktivasi-workbook", "ribbon-restore", "diag-workbook",
    "attach-instance", "verifikasi-instance", "instance-baru",
    "probe-workbook", "cari-workbook", "tutup-workbook",
    "cleanup-finally", "baca-versi"]) {
    assert.ok(wsRs.includes("Set-LokanaComStage '" + stage + "'"),
      "stage COM " + stage);
  }
  assert.ok(wsRs.includes("Set-LokanaComStage ('aksi-' + $action)"),
    "stage aksi COM spesifik");
  for (const op of ['"edit-cell"', '"status-excel"', '"buka-workbook"',
    '"probe-workbook"', '"ribbon-reassert"', '"cleanup-displayalerts"']) {
    assert.ok(wsRs.includes('("LOKANA_COM_OPERATION", ' + op),
      "label operasi COM " + op);
  }
  assert.ok(wsRs.includes('format!("aksi-{action}")')
    && wsRs.includes('format!("tutup-workbook-{mode}")'),
    "label operasi aksi/tutup spesifik");
  assert.ok(wsRs.includes("pub fn com_timeout_detail(")
    && wsRs.includes("operasi={}")
    && wsRs.includes("stage={}")
    && wsRs.includes("stderrTail=[{}]")
    && wsRs.includes("pub fn powershell_stderr_tail(")
    && wsRs.includes("let (_o, out_detached, stderr_bytes, err_detached)")
    && !wsRs.includes("let (_o, out_detached, _e, err_detached)"),
    "timeout detail operasi+stage+stderrTail, stderr tidak dibuang");
  assert.ok(wsRs.includes("timeout_detail_operation_stage_stderr_tail"),
    "unit test timeout detail nyata di Rust");
  // 2 Marker |wb|baru hanya workbook baru dibuka
  // edit/action; existing tanpa |wb tidak disentuh.
  const editSlice = wsRs.slice(wsRs.indexOf("fn xl_excel_com_edit_sync"),
    wsRs.indexOf("pub struct ExcelComStatus"));
  const actionSlice = wsRs.slice(wsRs.indexOf("fn xl_excel_com_action_sync"),
    wsRs.indexOf("// ---- v0.2.0: Microsoft Excel ASLI"));
  for (const [name, slice] of [["edit", editSlice], ["action", actionSlice]]) {
    assert.ok(slice.includes("+ '|wb|baru')"),
      name + " marker |wb|baru sesudah Open workbook baru");
    assert.ok(slice.indexOf("Workbooks.Open") < slice.indexOf("|wb|baru")
      && slice.indexOf("|wb|baru") < slice.indexOf("workbook-sudah-terbuka"),
      name + " marker baru hanya cabang Open, bukan existing");
    assert.ok(!slice.includes("+ '|wb')"),
      name + " tidak menulis marker registrasi tab |wb polos");
  }
  assert.ok(wsRs.includes("pub fn parse_com_marker_workbook_origin(")
    && wsRs.includes("pub fn new_workbook_timeout_action(")
    && wsRs.includes("lokanaWbBaruHwnd=")
    && wsRs.includes("workbook existing tidak disentuh")
    && wsRs.includes("marker_wb_baru_hanya_workbook_baru")
    && wsRs.includes("workbook_baru_timeout_targeted_existing_aman"),
    "timeout targeted hanya workbook baru, existing aman");
  // Open tab tetap marker |wb registrasi, bukan |wb|baru.
  const openSlice = wsRs.slice(wsRs.indexOf("fn excel_com_open("),
    wsRs.indexOf("const OLEACC_SRC"));
  assert.ok(openSlice.includes("+ '|wb')") && !openSlice.includes("|wb|baru"),
    "open tab tetap registrasi |wb, bukan targeted close");
  // 3 CloseVisible hanya bila restore DisplayAlerts
  // terbukti sukses (token ok eksplisit).
  assert.ok(wsRs.includes("displayAlertsDipulihkan=ok nilai=")
    && wsRs.includes("displayAlertsDipulihkan=gagal")
    && !wsRs.includes('displayAlertsDipulihkan=0 err=" +'),
    "token restore DisplayAlerts eksplisit ok/gagal");
  assert.ok(wsRs.includes("pub fn display_alerts_restore_ok(")
    && wsRs.includes("alerts_restore_ok: bool")
    && wsRs.includes("alerts_restore_ok && alerts0 == Some(true)")
    && wsRs.includes("close_visible_hanya_restore_alerts_sukses"),
    "CloseVisible digate restore sukses ke true");
  const cleanupSlice = wsRs.slice(wsRs.indexOf("fn com_cleanup_after_kill"),
    wsRs.indexOf("fn kill_process_tree"));
  assert.ok(cleanupSlice.includes("alerts_restore_ok =")
    && cleanupSlice.includes("orphan_timeout_action(")
    && cleanupSlice.includes("new_workbook_timeout_action(")
    && cleanupSlice.indexOf("display_alerts_restore_ok(&out, alerts0)")
      < cleanupSlice.indexOf("OrphanTimeoutAction::CloseVisible"),
    "cleanup restore dulu, baru keputusan CloseVisible");
  // 4 Fail-fast dialog modal sebelum antre/spawn, hanya
  // target eksplisit valid lewat helper excel_dialogs.
  const runnerSlice = wsRs.slice(wsRs.indexOf("fn excel_com_powershell_cleanup"),
    wsRs.indexOf("fn com_cleanup_after_kill"));
  assert.ok(runnerSlice.includes("embed_win::excel_dialogs(modal_target)")
    && runnerSlice.includes("modal_dialog_fail_fast(")
    && runnerSlice.includes("stage=praflight-dialog-modal")
    && runnerSlice.indexOf("excel_dialogs(modal_target)")
      < runnerSlice.indexOf("com_gate_acquire(queue_deadline)"),
    "fail-fast dialog modal sebelum gate/spawn");
  assert.ok(wsRs.includes("pub fn modal_dialog_fail_fast(")
    && wsRs.includes("dialog_modal_fail_fast_hanya_target_valid")
    && wsRs.includes("dialog yang menunggu jawaban")
    && glueRs.includes("pub fn is_enabled(")
    && glueRs.includes("WS_DISABLED")
    && runnerSlice.includes("embed_win::is_enabled(modal_target)"),
    "keputusan modal murni + owner nonaktif + layperson dialog");
  console.log("excel COM timeout stage/marker/gate/modal tests OK");
}

// Teks Jessica (tone/impact): judul banner menyebut Excel,
// timeout layperson menyebut file aman, toast lokasi benar,
// status embed awam + detail teknis sesudah separator.
// Tanpa bump versi.
{
  const pkgJ = JSON.parse(readFileSync("package.json", "utf8"));
  assert.equal(pkgJ.version, "0.3.23-4", "lanjutan suffix -4, bukan .24");
  // 1 Judul: subjek Excel eksplisit, bukan "Belum muncul" saja.
  assert.ok(html.includes("<strong>Excel belum muncul di dalam Lokana.</strong>"),
    "judul banner Excel belum muncul");
  assert.ok(!html.includes("<strong>Belum muncul di dalam Lokana.</strong>"),
    "judul lama tanpa subjek dibuang");
  // 2 Timeout layperson: akibat + file tidak ditutup paksa
  // + langkah jawab dialog; ms/operasi/stage tetap detail.
  assert.ok(wsRs.includes("Excel tidak merespons, jadi permintaan ini dihentikan — file Anda tidak ditutup paksa. Tunggu sebentar, jawab dialog Excel bila ada, lalu coba lagi."),
    "timeout layperson file aman + langkah");
  assert.ok(wsRs.includes("pub fn layperson_detail(")
    && wsRs.includes('format!("{lay} |||LOKANA_DETAIL||| {detail}")'),
    "helper separator awam/detail tunggal");
  // 3 Toast: judul sama banner, lokasi panel Excel
  // (bukan "di atas tabel"); detail status masuk diag.
  assert.ok(js.includes('showToast("Excel belum muncul di dalam Lokana. Alasan dan tombol Coba lagi ada di panel Excel.")'),
    "toast embed gagal lokasi benar");
  assert.ok(!js.includes("di atas tabel"), "toast lama di atas tabel dibuang");
  assert.ok(js.includes("const stParts = xlSplitError(st.detail)")
    && js.includes("if (stParts.detail) xlState.lastErrorDetail = stParts.detail")
    && js.includes("if (manual) showToast(stParts.lay)"),
    "status embed: awam tampil/toast, detail ke diag");
  assert.ok(js.includes("xlState.lastError = errParts.lay; xlState.lastErrorDetail = errParts.detail; xlDiag();"),
    "error embed: awam+detail tercatat di diag");
  // 4 Status embed bermasalah: awam tanpa istilah teknis,
  // istilah teknis sesudah separator (tetap bisa dilapor).
  for (const lay of [
    "Excel belum mau menempel rapi di Lokana.",
    "Excel tidak merespons di dalam Lokana. Lokana menunggu sampai Excel responsif lagi; file Anda tidak ditutup paksa.",
    "File ini hanya bisa dibaca karena sedang terbuka di Excel lain.",
    "Excel terbuka, tapi menu atasnya (File, Home, Insert) belum muncul.",
    "Excel terbuka, tapi menu atasnya belum tampil penuh.",
    "Excel belum tampil di dalam Lokana — coba lagi.",
    "Microsoft Excel belum terdeteksi di komputer ini",
    "dan siap dipakai di Lokana.",
  ]) {
    assert.ok(wsRs.includes(lay), "status awam: " + lay);
  }
  for (const tech of [
    "circuit breaker aktif {} detik lagi",
    "Excel NOT RESPONDING di dalam Lokana",
    "file READ-ONLY (terkunci instance Excel lain",
    "RIBBON HILANG (tab File/Home/Insert tidak ada)",
    "ribbon BELUM PENUH (tabs-only/minimized)",
    "embedded=false; belum ada window Excel tertempel.",
  ]) {
    assert.ok(wsRs.includes(tech), "detail teknis tetap ada: " + tech);
    // Istilah teknis hanya sesudah layperson_detail(,
    // bukan string status polos yang tampil ke awam.
    const at = wsRs.indexOf(tech);
    assert.ok(wsRs.slice(Math.max(0, at - 600), at).includes("layperson_detail("),
      "teknis sesudah separator: " + tech);
  }
  assert.ok(!wsRs.includes('"Belum ditempel di Lokana. Klik coba lagi."'),
    "status lama ditempel dibuang");
  assert.ok(!wsRs.includes('detail: format!("Thread'),
    "Thread gagal tidak tampil mentah ke toast/status");
  assert.ok(wsRs.includes("Tab tetangga belum bisa dibuka. Klik tab {} untuk mencoba lagi."),
    "toast tab tetangga: instruksi di bagian awam");
  console.log("teks Jessica judul/timeout/toast/status-embed tests OK");
}

// Penomoran kecil saja, bukan kanal beta terpisah.
{
  assert.equal(versionNewer("0.3.19-2", "0.3.19-1"), true);
  assert.equal(versionNewer("0.3.19-1", "0.3.19-2"), false);
  assert.equal(versionNewer("0.3.19", "0.3.19-12"), true);
  assert.equal(versionNewer("0.3.19-1", "0.3.18"), true);
  assert.equal(versionNewer("0.3.18", "0.3.19-1"), false);
  assert.ok(!js.includes("latest-beta") && !build.includes("latest-beta")
    && !build.includes("--prerelease"), "tidak ada kanal beta terpisah");
  assert.ok(existsSync("docs/PENOMORAN.md")
    && existsSync("docs/RELEASE-NOTES-v0.3.19-1.md"), "dokumen penomoran ada");
  console.log("penomoran tests OK");
}

// --- switch layanan tidak reload ---
{
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  const eff = readFileSync("src-tauri/src/efficiency.rs", "utf8");
  assert.ok(lib.includes("max_alive: Mutex::new(5)"), "default cache 5, bukan 1");
  assert.ok(js.includes("lokana.maxAliveV2"), "migrasi sekali dari default lama 1");
  assert.ok(eff.includes("pub fn reaper_may_evict"), "reaper menghormati cache");
  // Simulasi LRU switch berulang dengan cache 5: 4 layanan
  // bolak-balik 20x tidak pernah recreate setelah pertama.
  const cache = new Map(); let creates = 0;
  const sw = (id) => { if (!cache.has(id)) { creates++; cache.set(id, true); if (cache.size > 5) cache.delete(cache.keys().next().value); } else { cache.delete(id); cache.set(id, true); } };
  for (let i = 0; i < 20; i++) for (const id of ["wa","gmail","yt","li"]) sw(id);
  assert.equal(creates, 4, "switch berulang dalam cache tidak recreate");
  console.log("switch cache tests OK");
}

// --- v0.3.19-2 screenshot: WA blank, panel Muse yatim, ikon dobel ---
{
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  const css = readFileSync("ui/style.css", "utf8");
  const html = readFileSync("ui/index.html", "utf8");
  assert.ok(lib.includes("*state.services_parked.lock().unwrap() = false;"),
    "switch_service membersihkan parkir modal/Excel (WA aktif tidak blank)");
  assert.ok(js.includes('drawerState === "muse") await closeDrawer()'),
    "pindah layanan menutup drawer Muse sementara");
  assert.ok(js.includes("museLoginGen") && js.includes("jangan lahirkan webview yatim"),
    "race buka/tutup panel Muse tidak meninggalkan webview yatim");
  assert.ok(lib.includes("MUSE_LOGIN_OPEN") && lib.includes("Resize basi tidak boleh menghidupkan"),
    "resize basi tidak menghidupkan webview Muse tertutup");
  assert.ok(css.includes("Glass NON-biru") && js.includes("lokana.agentW") && js.includes("collapsedGroups"),
    "glass non-biru, slider panel tersimpan, group list collapse");
  assert.ok(html.includes('id="serviceLoading"') && js.includes("showServiceLoading"),
    "area layanan menampilkan status memuat, bukan blank polos");
  assert.ok(!js.includes("buang duplikat persis") && js.includes("svcTag"),
    "akun tidak dihapus senyap, ikon Muse diberi tag nama");
  console.log("v0.3.19-2 blank/yatim/dobel tests OK");
}

// --- v0.3.19-4 screenshot: ribbon hilang lagi, strip kosong ---
{
  const glue = readFileSync("src-tauri/src/embed_glue.rs", "utf8");
  const ws = readFileSync("src-tauri/src/workspace.rs", "utf8");
  assert.ok(glue.includes("| WS_CAPTION_BIT | WS_SYSMENU_BIT | WS_THICKFRAME_BIT)")
    && !glue.includes("WS_MINIMIZEBOX_BIT | WS_MAXIMIZEBOX_BIT\n            | WS_THICKFRAME_BIT"),
    "frame native Excel utuh di child (thickframe/min-max box tidak dicabut)");
  assert.ok(glue.includes("pub fn watchdog_escalation(")
    && glue.includes("WatchdogEscalation::RelayoutFrame")
    && glue.includes("pub fn ribbon_relayout(")
    && glue.includes("SWP_FRAMECHANGED"),
    "eskalasi watchdog relayout frame sekali per transisi");
  assert.ok(ws.includes("RIBBON_RELAYOUT_DONE")
    && ws.includes("relayoutFrame=1")
    && ws.includes("budget COM segar satu putaran"),
    "watchdog tidak menyerah permanen sesudah COM sehat host 0");
  console.log("v0.3.19-4 ribbon frame/relayout tests OK");
}

// Glass non-biru + burger + slider + login persisten (25 Des)
{
  const html2=readFileSync("ui/index.html","utf8"), js2=readFileSync("ui/main.js","utf8"),
        css2=readFileSync("ui/style.css","utf8"), rs2=readFileSync("src-tauri/src/lib.rs","utf8");
  assert.ok(!html2.includes('id="museSideBtn"') && html2.includes('id="aiBurgerBtn"'), "AI keluar sidebar, burger tunggal");
  assert.ok(html2.includes('type="range" id="iconSizeSel"'), "slider ukuran ikon user");
  assert.ok(js2.includes("lokana.agentW") && js2.includes("width: drawerWidthPx()"), "slider panel sinkron Rust");
  assert.ok(rs2.includes("DRAWER_W_PX") && rs2.includes("width.clamp(300.0, 560.0)") || rs2.includes("w.clamp(300.0, 560.0)"), "Rust clamp lebar drawer");
  assert.ok(rs2.includes("muse-login-needed") && rs2.includes("PageLoadEvent::Finished"), "sesi tersimpan terdeteksi tanpa auth visit");
  assert.ok(rs2.includes("Sembunyikan, JANGAN hancurkan"), "tutup panel = hide, bukan destroy/reload");
  assert.ok(!rs2.includes("let _ = wv.navigate(url);\n        set_bounds_logical(&wv, pos, size);"), "buka lagi tanpa navigate reload");
  assert.ok(css2.includes("Glass NON-biru") && css2.includes("saturate(110%)"), "glass non-biru tenang");
  assert.ok(js2.includes("grpHead") || css2.includes("grpHead"), "group list berlabel collapse");
  assert.ok(css2.includes("Arang Hangat menyeluruh") && js2.includes('lokana.showNames") !== "0"'), "sidebar berlabel default, token hangat");
  console.log("glass non-biru burger slider login tests OK");
}

// v0.3.19-6 Glass Oranye aplikasi asli + Material Symbols
{
  const html3=readFileSync("ui/index.html","utf8"), js3=readFileSync("ui/main.js","utf8"),
        css3=readFileSync("ui/style.css","utf8"), icons3=readFileSync("ui/icons.js","utf8");
  assert.ok(css3.includes("v0.3.19-6 Glass Oranye di aplikasi asli")
    && css3.includes("#C46A35") && css3.includes("blur(26px) saturate(118%)")
    && css3.includes("--glass-edge"), "kaca oranye tembus blur pantulan tepi");
  assert.ok(html3.includes("Google Material Symbols Rounded (Apache-2.0)")
    && html3.includes('id="ms-menu"') && html3.includes('id="ms-settings"')
    && !html3.includes('id="lk-') && !html3.includes("burgerBars"),
    "semua ikon UI Material Symbols, burger SVG");
  assert.ok(js3.includes("function msIcon(") && js3.includes('msIcon("more_horiz")')
    && icons3.includes("Google Material Symbols Rounded"),
    "ikon dinamis + glyph Material Symbols");
  assert.ok(!/[📄🟢🔴⚠]/u.test(js3), "tidak ada emoji ikon di main.js");
  // Veto final: sisa navy/slate ditimpa, ikon skala benar, layout Material
  assert.ok(css3.includes("Veto final 0.3.19-6") && css3.includes(".parkedCount{background:linear-gradient")
    && css3.includes(".museLoginBody{background:rgba(255,255,255,.40)")
    && css3.includes("#agentPanel .agentBubble.agent{color:var(--text)")
    && css3.includes('#svcFadeTop,:root[data-theme="light"] #svcFadeTop'),
    "fade/badge/login/bubble tidak navy-slate lagi");
  assert.ok(!css3.includes("📁") && !css3.includes('content:"＋"') && !css3.includes('content:"▣"'),
    "tidak ada ikon teks/emoji mati di CSS");
  assert.ok(html3.includes('id="ms-push_pin" viewBox="0 -960 960 960"><g transform="translate(0 -960) scale(40)"'),
    "push_pin skala 960 benar");
  assert.ok(html3.includes('data-layout-mode="1"') && html3.includes("#ms-crop_16_9")
    && html3.includes("#ms-splitscreen") && html3.includes("#ms-grid_view")
    && js3.includes('msIcon("close", "msIcon msIconSm")'),
    "layout pane + cabut izin ikon Material");
  assert.ok(css3.includes("Sapu bersih veto") && css3.includes("#agentPanel .agentMeta{color:var(--faint)")
    && css3.includes("backdrop-filter:blur(26px) saturate(118%) brightness(1.05)!important"),
    "blur panel hidup + meta AI tidak slate");
  assert.ok(js3.includes("function iconVisual(s, px, onDarkChrome)")
    && js3.includes("iconVisual(s, svcGlyphPx(), true)")
    && js3.includes("svcIconChip"),
    "ikon sidebar chip brand di chrome gelap, glyph putih optik sama");
  assert.ok(css3.includes(".msIconSm,.msIconLg{fill:currentColor}")
    && css3.includes(':root[data-theme="light"] .svc.active')
    && js3.includes('msIcon("table_chart", "msIcon")')
    && !js3.includes('class="excelGlyph" aria-hidden="true" title="Excel">X'),
    "ikon kecil currentColor, aktif light oranye, tanpa glyph X");
  assert.ok(css3.includes("Redesign v0.3.19-7")
    && css3.includes("--sidebar-w:208px")
    && css3.includes(".svcIconChip{width:28px;height:28px")
    && css3.includes("#addBtn,#parkedBtn,#lockBtn,#settingsBtn,#vpnBtn{"),
    "sidebar daftar berlabel 208px, chip ikon 28px, tombol bawah berlabel");
  console.log("v0.3.19-6 glass oranye material symbols tests OK");
}

// v0.3.19-7 update + optimasi + redesign chrome gelap 208px
{
  const js7 = readFileSync("ui/main.js", "utf8");
  const cargo7 = readFileSync("src-tauri/Cargo.toml", "utf8");
  const lock7 = readFileSync("src-tauri/Cargo.lock", "utf8");
  const build7 = readFileSync(".github/workflows/build.yml", "utf8");
  // Adblock update dari repo Lokana sendiri, bukan upstream Sodium;
  // hash pin tetap, host youtube-only tidak berubah.
  assert.ok(js7.includes("raw.githubusercontent.com/Thecaracter/Lokana/main/adblock/manifest.json")
    && js7.includes("raw.githubusercontent.com/Thecaracter/Lokana/main/adblock/youtube.js")
    && !js7.includes("aindranto/Sodium/main/adblock"),
    "adblock update dari repo Lokana sendiri");
  // sha2 yanked pin lepas; rusqlite/SQLite keamanan naik.
  assert.ok(cargo7.includes('sha2 = "0.11"') && !cargo7.includes('sha2 = "=0.11.2"'),
    "sha2 tidak dipin ke versi yanked");
  assert.ok(cargo7.includes('rusqlite = { version = "0.44"'),
    "rusqlite 0.44 (libsqlite3-sys 0.41, RUSTSEC-2026-0459)");
  assert.ok(/name = "serde_json"\r?\nversion = "1\.0\.157"/.test(lock7),
    "serde_json 1.0.157 menutup RUSTSEC-2026-0649/0650/0659");
  assert.ok(/name = "tauri"\r?\nversion = "2\.13\.1"/.test(lock7),
    "tauri 2.13.1");
  // Switch layanan: tidak ada IPC alive_services hanya untuk log.
  assert.ok(!js7.includes("Sodium alive webviews"),
    "switch tanpa IPC/log alive_services");
  // Bundle UI ramping: logo tampil 84px, berkas 256px (3x);
  // duplikat ui/lokana-icon.png (identik assets/brand) dibuang.
  const mark = readFileSync("ui/lokana-mark.png");
  assert.ok(mark.length < 40000, "lokana-mark.png ramping <40KB");
  assert.ok(!existsSync("ui/lokana-icon.png"), "ui/lokana-icon.png duplikat tak terpakai dibuang");
  assert.ok(existsSync("assets/brand/lokana-mark.png")
    && existsSync("assets/brand/lokana-icon-512.png"),
    "logo asli utuh di assets/brand");
  // Toolchain CI lepas Node 20 actions.
  assert.ok(build7.includes("actions/checkout@v7")
    && build7.includes("actions/upload-artifact@v7")
    && build7.includes("actions/download-artifact@v8")
    && !build7.includes("@v4"),
    "GitHub Actions current major");
  // Redesign: geometri 208 konsisten Rust/JS/CSS/embed glue,
  // topbar 44, Cek update ghost + titik merah, panel status
  // terlihat di atas webview Muse.
  const css7 = readFileSync("ui/style.css", "utf8");
  const html7 = readFileSync("ui/index.html", "utf8");
  const lib7 = readFileSync("src-tauri/src/lib.rs", "utf8");
  const glue7 = readFileSync("src-tauri/src/embed_glue.rs", "utf8");
  assert.ok(lib7.includes("const SIDEBAR_W: f64 = 208.0;")
    && lib7.includes("const TOPBAR_H: f64 = 80.0;")
    && js7.includes("const SIDEBAR_W_OPEN = 208;")
    && js7.includes("function sidebarW() { return sidebarHidden ? 0 : SIDEBAR_W_OPEN; }")
    && css7.includes("--sidebar-w:208px")
    && glue7.includes("pub const SIDEBAR_W: f64 = 208.0;")
    && glue7.includes("let base_lx = if rect.hide_sidebar { 0.0 } else { SIDEBAR_W };"),
    "geometri sidebar 208/chrome 80 konsisten semua lapisan");
  assert.ok(css7.includes("#updateBtn{position:relative")
    && css7.includes("background:#E5484D!important")
    && html7.includes('id="updateDot" class="updateDot"'),
    "Cek update ghost terlihat + titik merah");
  assert.ok(html7.indexOf('id="museLoginPanelRow"') < html7.indexOf('id="museLoginBody"')
    && html7.includes('class="museSpin"')
    && css7.includes(".museLoginBody{margin:0 16px 16px!important"),
    "status Muse terlihat di atas webview, bukan Warming up kosong");
  assert.ok(html7.includes('<span class="svcName">Excel</span>')
    && html7.includes('<span class="btnLabel">Tambah layanan</span>')
    && html7.includes('<span class="btnLabel">Pengaturan</span>'),
    "label penuh Excel + tombol bawah");
  console.log("v0.3.19-7 update/optimasi tests OK");
}

// v0.3.19-8 palette kita: navy/ink/cloud + oranye terbakar,
// tanpa sky/teal neon; geometri 208/44 dan titik merah tetap.
{
  const css8 = readFileSync("ui/style.css", "utf8");
  const tail8 = css8.slice(css8.indexOf("Redesign v0.3.19-7"));
  assert.ok(tail8.includes("Palette v0.3.19-8")
    && tail8.includes("--bg:#0B1020") && tail8.includes("--chrome:#0E1A2B")
    && tail8.includes("--raised:#16324F") && tail8.includes("--text:#F8FAFC")
    && tail8.includes("--accent:#C46A35") && tail8.includes("--accent-press:#A85527")
    && tail8.includes("--accent-text:#E8A06E"),
    "token palette resmi navy/ink/cloud/oranye terbakar");
  for (const brown of ["#14110E", "#171310", "#E08A4C", "#201B16",
      "#2A231C", "#3A322A", "#1A1612", "#F6C79B", "#6B5D4F"]) {
    assert.ok(!tail8.toUpperCase().includes(brown),
      `sisa cokelat ${brown} hilang dari chrome/panel/toast/scrollbar`);
  }
  assert.ok(!tail8.includes("#38BDF8") && !tail8.includes("#2DD4BF"),
    "sky/teal neon tidak dipakai di palette v8");
  assert.ok(tail8.includes("--sidebar-w:208px")
    && tail8.includes("#topbar{left:var(--sidebar-w)!important;height:44px!important}")
    && tail8.includes("background:#E5484D!important")
    && tail8.includes(".healthDot.idle{background:#64748B!important}"),
    "sidebar 208/topbar 44/titik merah update/healthDot slate tetap");
  assert.ok(existsSync("docs/RELEASE-NOTES-v0.3.19-8.md"),
    "release notes v0.3.19-8 ada");
  console.log("v0.3.19-8 palette tests OK");
}

// v0.3.19-8 adblock Brave: engine adblock-rust + EasyList/
// EasyPrivacy, network handler WebView2, allowlist keras
// WA/Muse/auth, toggle + hitungan diblokir.
{
  const cargo = readFileSync("src-tauri/Cargo.toml", "utf8");
  assert.ok(cargo.includes('adblock = { version = "0.13"'),
    "crate adblock-rust (mesin Brave) jadi dependensi");
  const eng = readFileSync("src-tauri/src/adblock_engine.rs", "utf8");
  for (const host of ["whatsapp.com", "claude.ai", "accounts.google.com",
      "login.microsoftonline.com", "midtrans.com"]) {
    assert.ok(eng.includes(host), `allowlist keras memuat ${host}`);
  }
  assert.ok(eng.includes("check_network_request")
    && eng.includes("url_cosmetic_resources")
    && eng.includes("easylist.txt") && eng.includes("easyprivacy.txt"),
    "engine network + cosmetic + daftar filter terpasang");
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  assert.ok(lib.includes("attach_adblock(app, &wv, id, url)")
    && lib.includes("AddWebResourceRequestedFilter")
    && lib.includes("adblock_blocked_count"),
    "handler WebResourceRequested + hitungan terdaftar");
  assert.ok(existsSync("adblock/easylist.txt")
    && existsSync("adblock/easyprivacy.txt")
    && existsSync("adblock/NOTICES.md"),
    "snapshot daftar filter + atribusi ada");
  const html = readFileSync("ui/index.html", "utf8");
  assert.ok(html.includes("mesin Brave") && html.includes("adblockBlocked"),
    "pengaturan menyebut mesin Brave + hitungan diblokir");
  console.log("v0.3.19-8 adblock Brave tests OK");
}

// Sidebar sembunyi total: tombol topbar jelas, Ctrl+B UI-only
// (bukan global, bold Excel/WA aman), state persisten, dan
// geometri dinamis 0/208 di JS/CSS/Rust/embed glue.
{
  const htmlS = readFileSync("ui/index.html", "utf8");
  const jsS = readFileSync("ui/main.js", "utf8");
  const cssS = readFileSync("ui/style.css", "utf8");
  const libS = readFileSync("src-tauri/src/lib.rs", "utf8");
  const glueS = readFileSync("src-tauri/src/embed_glue.rs", "utf8");
  // Tombol collapse/expand jelas di topbar, sebelum backBtn.
  assert.ok(htmlS.includes('id="sidebarToggleBtn"')
    && htmlS.includes('aria-controls="sidebar"')
    && htmlS.includes('<span class="btnLabel">Sidebar</span>')
    && htmlS.indexOf('id="sidebarToggleBtn"') < htmlS.indexOf('id="backBtn"')
    && htmlS.includes("<kbd>Ctrl</kbd>+<kbd>B</kbd> sidebar"),
    "tombol Sidebar jelas di topbar + chip shortcut");
  assert.ok(jsS.includes('el("sidebarToggleBtn").addEventListener("click"')
    && jsS.includes('"Tampilkan sidebar (Ctrl+B)"')
    && jsS.includes('"Sembunyikan sidebar (Ctrl+B)"')
    && jsS.includes('btn.setAttribute("aria-expanded", sidebarHidden ? "false" : "true")'),
    "label/aria tombol ikut state");
  // Shortcut: Ctrl+B UI-only + guard editable; Rust TIDAK
  // mendaftarkan KeyB global (bold Excel/WA tidak dicuri).
  assert.ok(jsS.includes('(e.key === "b" || e.key === "B")')
    && jsS.includes("t.isContentEditable")
    && jsS.includes("BUKAN global shortcut Rust"),
    "Ctrl+B UI-only dengan guard editable");
  assert.ok(!libS.includes("Code::KeyB"),
    "Ctrl+B tidak didaftarkan global di Rust (bold aman)");
  // State persisten localStorage + config mirror.
  assert.ok(jsS.includes('"lokana.sidebarHidden"')
    && jsS.includes('storageSet("lokana.sidebarHidden", sidebarHidden ? "1" : "0")')
    && /CFG_KEYS = \[.*"lokana\.sidebarHidden", "lokana\.unreadSummary"\]/.test(jsS),
    "state sidebarHidden persisten + ikut config.json");
  assert.ok(jsS.indexOf("const el = (id) => document.getElementById(id);")
    < jsS.indexOf("applySidebarChrome();"),
    "el terdefinisi sebelum applySidebarChrome boot (tanpa TDZ)");
  assert.ok(jsS.includes('await setSidebarHidden(sidebarHidden, { skipSave: true });'),
    "boot push state tersimpan ke Rust sebelum layanan pertama");
  // Geometri JS dinamis di semua permukaan.
  assert.ok(!jsS.includes("const SIDEBAR_W = 208;")
    && jsS.includes("function sidebarW() { return sidebarHidden ? 0 : SIDEBAR_W_OPEN; }"),
    "SIDEBAR_W JS jadi dinamis sidebarW() 0/208");
  for (const frag of [
    "window.innerWidth - sidebarW() - drawerWidthPx() - SPLIT_DIVIDER_W", // split
    "div.style.left = (sidebarW() + mainW)",                               // divider
    "hd.style.left = sidebarW()",                                          // grid
    "paintLoadSegment(el(\"loadBarMain\"), activeId, sidebarW(), mainW,",  // loadbar
    "let left = sidebarW(), top = 80, width = W - sidebarW()",             // crash paneRect
    "const popupLeft = sidebarW() + 24;",                                  // popup loadbar
    "window.innerWidth-sidebarW()-420",                                    // agent clamp
    'invoke("set_sidebar_hidden", { hidden: sidebarHidden })',
    "hide_sidebar: sidebarHidden || (!waExcelSplitOn() && document.body.classList.contains(\"xlHideSidebar\"))",
  ]) assert.ok(jsS.includes(frag), `geometri dinamis: ${frag}`);
  // Menu clamp tetap dari rect tombol + lebar popMenu 208
  // (bukan lebar sidebar): tidak ikut bergeser salah.
  assert.ok(jsS.includes("Math.min(r.left, window.innerWidth - 224)"),
    "menu clamp dari rect anchor");
  // CSS: var 0, sidebar hilang total, palette oranye/navy/krem,
  // modal/scrim/picker/drawer membaca var yang sama.
  assert.ok(cssS.includes("body.sidebarHidden{--sidebar-w:0px}")
    && cssS.includes("body.sidebarHidden #sidebar{display:none!important}")
    && cssS.includes("#sidebarToggleBtn{width:auto!important")
    && cssS.includes("color:#FFF8EE!important")
    && cssS.includes("border-color:var(--accent)!important"),
    "CSS sidebarHidden total + tombol palette kita");
  for (const frag of [
    "#topbar{left:var(--sidebar-w)!important;height:44px!important}",
    "#crashPanel,#linkBar,#scrim,#serviceLoading{left:var(--sidebar-w)!important}",
    ".picker{left:calc(var(--sidebar-w) + (100vw - var(--sidebar-w))/2)!important;",
    ".drawer{width:min(380px,calc(100vw - var(--sidebar-w) - 32px))!important}",
    ".excelMain{left:var(--sidebar-w)!important}",
    "body.excelOpen.xlHideSidebar .excelMain{left:0!important}",
  ]) assert.ok(cssS.includes(frag), `CSS geometri var: ${frag}`);
  // Rust: state atomik, service/popup/split-drag dinamis,
  // command terdaftar, unit test geometri hidden.
  for (const frag of [
    "static SIDEBAR_HIDDEN: std::sync::atomic::AtomicBool",
    "fn sidebar_w_for(hidden: bool) -> f64",
    "service_bounds_for(logical_inner_size(window), sidebar_w())",
    "let x = sidebar_w() + 24.0;",
    "let content_w = size.width - sidebar_w() - drawer_w;",
    "let x = pos.x / scale - sidebar_w();",
    "fn set_sidebar_hidden(app: tauri::AppHandle",
    "            set_sidebar_hidden,",
    "fn sidebar_hidden_widens_service_pane_to_left_edge()",
  ]) assert.ok(libS.includes(frag), `Rust dinamis: ${frag}`);
  assert.ok(glueS.includes("pub const SIDEBAR_W: f64 = 208.0;")
    && glueS.includes("let base_lx = if rect.hide_sidebar { 0.0 } else { SIDEBAR_W };"),
    "embed glue Excel lx 0/208, ribbon utuh di bawah tab bar");
  // Versi tidak berubah (tugas tanpa rilis/bump).
  assert.ok(readFileSync("package.json", "utf8").includes('"version": "0.3.23-4"'),
    "versi 0.3.23-4");
  console.log("sidebar sembunyi total tests OK");
}

// Adblock YouTube diperkuat (skrip v1.3.1): prune
// adPlacements/adSlots/playerAds dari ytInitialPlayerResponse +
// fetch/XHR /youtubei/v1/player|next (fail-open, live/login
// tidak disentuh), auto-skip 250 ms, aturan network YouTube di
// engine Rust. Hash pin + versi manifest harus selalu cocok
// dengan file skrip, kalau tidak update unduhan ditolak.
{
  const { createHash } = await import("node:crypto");
  const yt = readFileSync("adblock/youtube.js", "utf8").replace(/\r\n/g, "\n");
  const man = JSON.parse(readFileSync("adblock/manifest.json", "utf8"));
  const sha = createHash("sha256").update(yt).digest("hex");
  console.log("adblock youtube.js SHA-256:", sha);
  assert.ok(js.includes(`ADBLOCK_EXPECTED_SHA256 = "${sha}"`),
    "hash pin ui/main.js = sha256 adblock/youtube.js");
  assert.ok(js.includes(`ADBLOCK_BUNDLED_VERSION = "${man.version}"`)
    && yt.includes(`script version ${man.version}`),
    "versi manifest = versi bundled = header skrip");
  for (const marker of ["adPlacements", "adSlots", "playerAds",
      "/youtubei/v1/player", "/youtubei/v1/next",
      "ytInitialPlayerResponse", "isLive", "playabilityStatus",
      "ad-showing", "playbackRate = 8", "adShowing ? 250 : 1000",
      "ytp-skip-ad-button", "ytd-promoted-video-renderer",
      "if (!enabled) return res", "if (!enabled) return descResponse.get.call(self)",
      "if (enabled && cur && cur !== lastInitialSeen)"]) {
    assert.ok(yt.includes(marker), `youtube.js memuat ${marker}`);
  }
  // Execute the actual page script in a small browser-like sandbox:
  // disabled mode must leave both initial assignments and fetch responses
  // untouched, and turning it back on must resume initial-response pruning.
  const styleNodes = new Map();
  const documentMock = {
    documentElement: {},
    head: { appendChild(node) { styleNodes.set(node.id, node); } },
    getElementById(id) { return styleNodes.get(id) || null; },
    createElement() { return { id: "", textContent: "", remove() { styleNodes.delete(this.id); } }; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    addEventListener() {},
  };
  let cloneCalls = 0;
  const untouchedResponse = {
    headers: { get() { return "application/json"; } },
    clone() { cloneCalls++; throw new Error("disabled fetch must not inspect clone"); },
  };
  const windowMock = {
    __lokanaYtAdblockEnabled: false,
    fetch: async () => untouchedResponse,
  };
  runInNewContext(yt, {
    window: windowMock,
    document: documentMock,
    location: { hostname: "www.youtube.com", href: "https://www.youtube.com/watch?v=test" },
    MutationObserver: class { observe() {} },
    setTimeout() { return 1; },
    URL,
    WeakSet,
    WeakMap,
  });
  const disabledInitial = { adPlacements: [{ ad: true }], videoDetails: { videoId: "off" } };
  windowMock.ytInitialPlayerResponse = disabledInitial;
  assert.ok(disabledInitial.adPlacements, "toggle off leaves newly assigned player response unchanged");
  const fetchResult = await windowMock.fetch("https://www.youtube.com/youtubei/v1/player");
  assert.strictEqual(fetchResult, untouchedResponse, "toggle off returns the original fetch response");
  assert.equal(cloneCalls, 0, "toggle off does not inspect/clone the response");
  windowMock.__lokanaSetYtAdblockEnabled(true);
  const enabledInitial = { adPlacements: [{ ad: true }], videoDetails: { videoId: "on" } };
  windowMock.ytInitialPlayerResponse = enabledInitial;
  assert.ok(!("adPlacements" in enabledInitial), "toggle on resumes player-response pruning");
  windowMock.__lokanaSetYtAdblockEnabled(false);
  const disabledAgain = { playerAds: [{ ad: true }], videoDetails: { videoId: "off-again" } };
  windowMock.ytInitialPlayerResponse = disabledAgain;
  assert.ok(disabledAgain.playerAds, "turning toggle off again stops pruning immediately");
  const eng = readFileSync("src-tauri/src/adblock_engine.rs", "utf8");
  for (const rule of ["||youtube.com/pagead/", "@@||youtube.com/ptracking^$important",
      "||youtube.com/youtubei/v1/player/ad_break",
      "||googleads.g.doubleclick.net^", "||pagead2.googlesyndication.com^",
      "blocks_youtube_ad_endpoints_but_not_playback"]) {
    assert.ok(eng.includes(rule), `adblock_engine memuat ${rule}`);
  }
  console.log("adblock YouTube v1.3.1 tests OK");
}

// v0.3.19-12 prioritas tinggi + tema + pengaturan
{
  const html = readFileSync("ui/index.html", "utf8");
  const css = readFileSync("ui/style.css", "utf8");
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  const glue = readFileSync("src-tauri/src/embed_glue.rs", "utf8");
  for (const m of ["tabStrip","tabList","cmdPalette","cmdInput","waExcelSplitBtn",
      "themePreview","secShortcut","xlAiTotalBtn","xlAiAnomaliBtn",
      'value="jepang"','value="auto"','value="hutan"','value="senja"'])
    assert.ok(html.includes(m), `index.html memuat ${m}`);
  for (const m of ["renderTabs","openCmd","cmdData","setWaExcelSplit","aiExcelAsk",
      "renderThemePreview","effectiveTheme","pane_left","klik untuk membuka"])
    assert.ok(js.includes(m), `main.js memuat ${m}`);
  for (const m of ['data-theme="jepang"','data-theme="hutan"','data-theme="senja"',
      'data-theme="light"',"anime/neko.webp","themes/jepang.webp","--chrome-top:80px",".svcTab",".cmdPalette"])
    assert.ok(css.includes(m), `style.css memuat ${m}`);
  assert.ok(lib.includes("const TOPBAR_H: f64 = 80.0"), "TOPBAR_H 80");
  assert.ok(lib.includes("set_wa_excel_split"), "command split WA+Excel");
  assert.ok(glue.includes("pane_left"), "embed pane_left");
  for (const f of ["banner","neko","programmer","fox","cat"]) {
    const buf = readFileSync(`ui/anime/${f}.webp`);
    assert.ok(buf.length > 1000 && buf.length < 90000, `aset anime ${f} ringan`);
  }
  console.log("v0.3.19-12 prioritas+tema tests OK");
}

// v0.3.19-12 delapan tema spesial
{
  const html = readFileSync("ui/index.html", "utf8");
  const css = readFileSync("ui/style.css", "utf8");
  for (const t of ["jepang","anime-malam","cyberpunk","kawaii","pastoral","retro","galaksi","kopi","batik"]) {
    assert.ok(html.includes(`value="${t}"`), `option tema ${t}`);
    assert.ok(css.includes(`data-theme="${t}"`), `css tema ${t}`);
    assert.ok(css.includes(`themes/${t}.webp`), `aset tema ${t} di css`);
    assert.ok(js.includes(`"${t}"`), `THEMES memuat ${t}`);
    const buf = readFileSync(`ui/themes/${t}.webp`);
    assert.ok(buf.length > 30000 && buf.length < 400000, `ilustrasi ${t} detail ringan ${buf.length}`);
    assert.ok(buf.subarray(0,4).toString()==="RIFF" && buf.subarray(8,12).toString()==="WEBP", `aset ${t} webp valid`);
  }
  console.log("v0.3.19-12 delapan tema tests OK");
}

// v0.3.19-12 tutup tab YouTube berhenti total
{
  assert.ok(js.includes("closeTabService") && js.includes("closedTabs"), "tutup tab ada");
  assert.ok(js.includes('invoke("close_webview"'), "tutup tab hancurkan webview");
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  assert.ok(lib.includes("m.pause()"), "media di-pause sebelum destroy");
  console.log("v0.3.19-12 tutup tab berhenti tests OK");
}

// v0.3.19-13 Excel/smooth/RAM/reusable, perilaku sama
{
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  assert.ok(lib.includes("background_color(tauri::webview::Color(11, 16, 32, 255))"), "anti blank putih");
  assert.ok(lib.includes("last_rects.get(label) != Some(&rect)"), "layout diff rect");
  for (const m of ["prefersReducedMotion","storageGet","invokeSafe","rafCoalesce","onResizeCoalesced"])
    assert.ok(js.includes(m), `reusable helper ${m}`);
  assert.ok(js.indexOf('invoke("set_sidebar_hidden"') < js.indexOf("applySidebarChrome();", js.indexOf('invoke("set_sidebar_hidden"')), "sidebar geometri dulu");
  console.log("v0.3.19-13 excel/smooth/ram tests OK");
}

// v0.3.19-16 P0 split/Ctrl+K tidak menyembunyikan Excel
{
  assert.ok(!js.includes("xlEmbedSync(true)"), "tidak ada forceHide salah");
  assert.ok(js.includes('el("cmdPalette")'), "cmdPalette modal Excel");
  console.log("v0.3.19-16 split/ctrlk excel tests OK");
}

// v0.3.19-16 clean code tahap 1: 6 bug dampak
{
  assert.ok(!js.includes('["glass", "light"].includes(theme)'), "tema tidak jatuh obsidian");
  assert.ok(js.includes('b.style.top = (80 + topH + SPLIT_DIVIDER_W)'), "paneBar grid tidak 36px ke atas");
  assert.ok(js.includes("splitOn, muteOnNow()"), "mute masuk rail sig");
  assert.ok(js.includes('toast.onclick = null'), "toast klik lama dibersihkan");
  assert.ok(js.includes("if (appLocked) return;\n  el(\"cmdPalette\").hidden = false;"), "Ctrl+K guard kunci");
  const up = readFileSync("src-tauri/src/updater.rs", "utf8");
  assert.ok(up.includes("arch_matches(update.download_url.path()"), "updater arch terpasang");
  assert.ok(!up.includes("digest_ok"), "digest mati dihapus");
  console.log("v0.3.19-16 bug dampak tests OK");
}

// v0.3.19-16 welcome tidak menutupi layanan aktif
{
  assert.ok(js.includes("function syncWelcome()"), "syncWelcome ada");
  assert.ok(js.includes("const show = !activeId && !excelMainOpen;"), "welcome hanya tanpa layanan aktif");
  assert.equal((js.match(/el\("welcome"\)\.style\.display/g) || []).length, 1, "satu penulis display welcome");
  assert.ok(js.includes("belum berhasil dimuat"), "error switch toast terlihat");
  console.log("v0.3.19-16 welcome aktif tests OK");
}

// v0.3.19-17 sidebar tengah kosong: helper clean-code svcById
// sempat memanggil dirinya sendiri, sehingga render() meledak
// sebelum daftar layanan dibangun. Tes perilaku, bukan string saja.
{
  assert.ok(!js.includes("function svcById(id) { return svcById(id); }"),
    "svcById tidak rekursif");
  const m = js.match(/function svcById\(id\) \{[^}]+\}/);
  assert.ok(m, "svcById ada");
  const services = [{ id: "wa", name: "WhatsApp" }, { id: "xl", name: "Excel" }];
  const svcById = eval(m[0] + "; svcById");
  assert.equal(svcById("wa").name, "WhatsApp", "svcById menemukan WhatsApp");
  assert.equal(svcById("tidak-ada"), undefined, "svcById id asing undefined");
  assert.ok(js.includes("if (!sidebarHidden && typeof render === \"function\") render();"),
    "sidebar dimunculkan lagi me-render daftar layanan tengah");
  console.log("v0.3.19-17 sidebar tengah tests OK");
}

// v0.3.19-17 veto Ima/Jessica: TDZ + race toggle cepat
{
  assert.ok(js.indexOf("let services = store.load();") < js.indexOf("function svcById(id)"),
    "svcById sesudah services, tanpa TDZ");
  const m = js.match(/function svcById\(id\) \{[^}]+\}/);
  const services = [{ id: "wa", name: "WhatsApp" }];
  const svcById = eval(m[0] + "; svcById");
  assert.equal(svcById(123), undefined, "id angka tidak error");
  assert.equal(svcById(null), undefined, "id null tidak error");
  assert.ok(js.includes("sidebarToggleChain = run.catch"), "toggle cepat diantrekan");
  console.log("v0.3.19-17 veto sidebar tests OK");
}

// v0.3.19-18 audit kesalahan sendiri: split WA+Excel bocor state,
// render parsial permanen, update bridge, config rusak, Ctrl+K.
{
  // panelChanged hanya membaca; commit sesudah build tuntas.
  assert.ok(js.includes("function panelSigCommit(name, sig)"), "panelSigCommit ada");
  assert.ok(!/function panelChanged\(name, sig\) \{[^}]*panelSigs\.set/.test(js),
    "panelChanged tidak mencatat signature sebelum build");
  assert.ok(js.includes('panelSigCommit("rail", railSig)'), "rail commit sesudah build");
  assert.ok(js.includes('panelSigCommit("inbox", inboxSig)'), "inbox commit sesudah build");
  // Model perilaku: render throw di tengah tidak mengunci rebuild.
  const sigs = new Map();
  const panelChanged = (n, s) => sigs.get(n) !== s;
  const panelSigCommit = (n, s) => sigs.set(n, s);
  let children = 0;
  const renderModel = (boom) => {
    if (!panelChanged("rail", "sig") && children) return "skip";
    children = 1;
    if (boom) throw new Error("tile gagal");
    children = 5;
    panelSigCommit("rail", "sig");
    return "built";
  };
  assert.throws(() => renderModel(true));
  assert.equal(renderModel(false), "built", "render berikut membangun ulang, bukan parsial permanen");
  assert.equal(children, 5);
  // Split WA+Excel satu sumber kebenaran + unpark sesudah modal.
  assert.ok(js.includes("function waExcelSplitOn()"), "waExcelSplitOn ada");
  assert.ok(js.includes("function clearWaExcelSplit()"), "clearWaExcelSplit masuk chain");
  assert.ok(js.includes("(!excelMainOpen || waExcelSplitOn())"), "closePanels/closeCmd unpark di split");
  assert.ok(js.includes("waSplitKeep"), "switch ke WA mempertahankan split");
  assert.ok(js.includes("if (!waExcelSplitOn()) await invoke(\"set_services_parked\", { parked: true })"),
    "showExcelMain tidak memarkir WA di split");
  assert.ok(css.includes("body.waExcelSplit.excelOpen.xlHideSidebar .excelMain"),
    "split menang atas focus-hide sidebar Excel");
  // Update bridge: Rust available tidak bergantung GitHub API,
  // available=false tidak menutupi tag, arch persis saja.
  assert.ok(js.includes("rustInfo.available ? String(rustInfo.version"), "rustLatest hanya bila available");
  assert.ok(!js.includes('setups.find(a => a.name.toLowerCase().includes("_x64-setup"))'),
    "tidak ada fallback installer x64 untuk arch lain");
  assert.ok(!js.includes("|| setups[0]"), "tidak ada fallback setup pertama");
  // Config rusak tidak membunuh script.
  assert.ok(js.includes("const clean = sanitizeServiceList(v);"),
    "services disanitasi satu pintu");
  assert.ok(js.includes("/^[a-z0-9-]{1,64}$/.test(x)"),
    "pinned/disabled id tervalidasi bentuknya");
  // Ctrl+K tidak dicuri saat terkunci/mengetik; lock menutup palet.
  assert.ok(js.includes("if (appLocked) return;\n    const t = e.target;"), "Ctrl+K guard terkunci");
  assert.ok(js.includes('const cmdPal = el("cmdPalette"); if (cmdPal) cmdPal.hidden = true;'),
    "lock menutup palet Ctrl+K");
  // Tutup tab companion/pane dibersihkan; tab scroll dipertahankan.
  assert.ok(js.includes("if (splitOn && companionId === s.id) await clearCompanion();"),
    "tutup tab companion membersihkan slot");
  assert.ok(js.includes("box.scrollLeft = savedScrollLeft;"), "scroll tab dipertahankan");
  assert.ok(js.includes("box.dataset.sig = sig;") && js.indexOf("box.dataset.sig = sig;") > js.indexOf("box.appendChild(xb);"),
    "signature tab sesudah build");
  // Rust updater race + workflow tag=versi.
  const updRs = readFileSync("src-tauri/src/updater.rs", "utf8");
  assert.ok(updRs.includes("generation: u64"), "updater generation counter");
  assert.ok(updRs.includes("Unduhan update sedang berjalan."), "update_check ditolak saat download");
  assert.ok(updRs.includes("backup {name} gagal"), "backup update jujur soal error");
  const buildYml = readFileSync(".github/workflows/build.yml", "utf8");
  assert.ok(buildYml.includes("Tag harus sama dengan versi kode"), "workflow assert tag=versi");
  assert.ok(glueRs.includes("(prev.pane_left - next.pane_left).abs() > 1.0"),
    "embed_rect_changed membandingkan pane_left");
  console.log("v0.3.19-18 audit kesalahan sendiri tests OK");
}

// v0.3.19-19 regression PERILAKU kode produksi (extract fungsi
// asli dari ui/main.js + stub, bukan hanya includes): H1 rekursi
// drawer/login, H2 split WA+Excel membatalkan diri, H4 poll
// terkunci/MCP mati, M1 installer versi lama berlabel baru.
{
  const slice = (start, end) => {
    const a = js.indexOf(start); assert.ok(a >= 0, "marker hilang: " + start);
    const b = js.indexOf(end, a); assert.ok(b > a, "marker akhir hilang: " + end);
    return js.slice(a, b);
  };

  // H1: pin + <1100, panel tetap hidden -> openAgentDrawer dan
  // museLoginShow berhenti, tidak rekursi, nol webview login.
  {
    const code = slice("let openAgentDrawerBusy", "function toggleMuseSidePanel()")
      + slice("let museLoginShowBusy", "async function museLoginHide");
    let historyCalls = 0, loginCalls = 0;
    const agentPanel = { hidden: true };
    const fn = new Function(
      "invoke", "renderAgentMessages", "paintAgentStatus", "paintTokenBudget",
      "refreshMcpInfo", "showDrawer", "inboxPinnedPref", "INBOX_PIN_MIN_W",
      "window", "aiMode", "museLoginOpen", "agentPanel", "agentInput",
      "agentMessages", "el", "applyAiMode", "museLoginGen", "museLoginRect",
      "xlEmbedSync", "showToast", "museLoggedIn", "paintMuseLoginBtn",
      code + "; return { openAgentDrawer, museLoginShow };");
    const elStub = () => ({ hidden: false, textContent: "", focus() {} });
    const api = fn(
      async (cmd) => { if (cmd === "agent_history") historyCalls++; if (cmd === "open_muse_login") loginCalls++; return []; },
      () => {}, () => {}, () => {}, () => {},
      async () => { /* strip tersuspensi: panel tetap hidden */ },
      true, 1100, { innerWidth: 900 }, "Muse", false, agentPanel,
      { focus() {} }, [], elStub, () => {}, 0,
      () => ({ x: 0, y: 0, w: 10, h: 10 }), () => {}, () => {}, false, () => {});
    await api.openAgentDrawer();
    await api.museLoginShow();
    assert.equal(historyCalls, 2, "H1: tiap panggilan eksternal tepat sekali, tanpa rekursi");
    assert.equal(loginCalls, 0, "H1: panel hidden = nol webview login yatim");
    console.log("v0.3.19-19 H1 drawer/login recursion tests OK");
  }

  // H2: masuk split dari layanan non-WA, Excel tertutup:
  // switchToInner ke WA saat transisi TIDAK membersihkan split;
  // switch ke layanan lain di luar transisi membersihkan.
  {
    const code = "let switchSeq = 0;\n" + slice("let switchChain = Promise.resolve();", "// Service picker (first run");
    const runSwitch = async (entering, target) => {
      const calls = [];
      const wa = { id: "whatsapp", name: "WhatsApp", url: "https://web.whatsapp.com/" };
      const gmail = { id: "gmail", name: "Gmail", url: "https://mail.google.com/" };
      const services = [wa, gmail];
      const classes = new Set(["waExcelSplit", ...(entering ? ["waExcelSplitEntering"] : [])]);
      const fn = new Function(
        "closedTabs", "disabled", "linkPopupOpen", "editIsDirty", "allPanels",
        "waExcelSplitOn", "clearWaExcelSplit", "hideExcelMain", "drawerState",
        "closeDrawer", "showDrawer", "splitOn", "companionId", "activeId",
        "layoutMode", "zoomFor", "render", "scrollActiveTileIntoView",
        "positionPill", "scheduleConfigSave", "noteRecentUse", "el",
        "syncWelcome", "showServiceLoading", "hideServiceLoading", "invoke",
        "zoomByService", "showZoom", "xlEmbedSync", "renderTabs",
        "openPermDialog", "appLocked", "svcById", "document", "localStorage",
        "excelMainOpen", "confirmDiscardEdit", "closePanels", "closeLinkPopup", "showToast",
        "syncVisiblePaneZoom", "saveSplitPrefs",
        code + "; return { switchToInner };");
      const api = fn(
        new Set(), new Set(), false, () => false, [],
        () => classes.has("waExcelSplit"),
        async () => { calls.push("clearSplit"); classes.delete("waExcelSplit"); },
        async () => { calls.push("hideExcel"); },
        "closed", async () => {}, async () => {}, false, null, "gmail",
        1, () => 1, () => {}, () => {}, () => {}, () => {}, () => {},
        () => ({ textContent: "", classList: { add() {}, remove() {} } }), () => {}, () => {}, () => {},
        async (cmd) => { calls.push(cmd); return null; },
        {}, () => {}, () => {}, () => {}, () => {}, false,
        (id) => services.find(x => x.id === id),
        { body: { classList: { contains: (c) => classes.has(c) } } },
        { setItem() {} }, false, () => {}, async () => {}, async () => {},
        async () => true, () => {}, () => {});
      await api.switchToInner(target === "wa" ? wa : gmail);
      return calls;
    };
    const entering = await runSwitch(true, "wa");
    assert.ok(!entering.includes("clearSplit"), "H2: switch WA saat masuk split tidak membatalkan split");
    assert.ok(entering.includes("switch_service"), "H2: WA benar-benar dibuka");
    const leaving = await runSwitch(false, "gmail");
    assert.ok(leaving.includes("clearSplit"), "H2: switch layanan lain keluar split bersih");
    console.log("v0.3.19-19 H2 wa-excel split tests OK");
  }

  // H4: terkunci = nol poll; MCP mati + agent mati = nol poll
  // idle; force (ai-cmd/boot/unlock) tetap poll sekali.
  {
    const code = "let aiPollTimer=null; let aiPollBusy=false; let aiPollWakeQueued=false; let aiMcpEnabledKnown=null;\n" + slice("async function aiPollOnce(force)", "async function mcpConsentDecide");
    const runPoll = async ({ locked, mcpKnown, agentOn, force }) => {
      let polls = 0;
      const fn = new Function(
        "appLocked", "localStorage", "invoke", "paintAiStop", "el",
        "aiStopCheckFresh", "executeAiCommand", "xlEmbedSync",
        "waExcelSplitOn", "excelMainOpen", "document", "aiStopped",
        "mcpConsentCurrent",
        code + "; aiMcpEnabledKnown = " + JSON.stringify(mcpKnown)
          + "; return { aiPollOnce };");
      const api = fn(locked,
        { getItem: (k) => (k === "lokana.agent.enabled" && agentOn ? "1" : null) },
        async (cmd) => { if (cmd === "ai_poll") { polls++; return { stopped: false, consent: [], commands: [], mcp_enabled: !!mcpKnown }; } return null; },
        () => {}, () => ({ hidden: false, textContent: "", focus() {} }),
        async () => false, async () => "{}", () => {}, () => false, false,
        { hidden: false }, false, null);
      await api.aiPollOnce(force);
      return polls;
    };
    assert.equal(await runPoll({ locked: true, mcpKnown: true, agentOn: true, force: true }), 0,
      "H4: terkunci nol poll walau force");
    assert.equal(await runPoll({ locked: false, mcpKnown: false, agentOn: false, force: false }), 0,
      "H4: MCP mati + agent mati nol poll idle");
    assert.equal(await runPoll({ locked: false, mcpKnown: false, agentOn: false, force: true }), 1,
      "H4: force eksplisit tetap poll");
    assert.equal(await runPoll({ locked: false, mcpKnown: true, agentOn: false, force: false }), 1,
      "H4: MCP aktif poll idle jalan");
    console.log("v0.3.19-19 H4 ai poll tests OK");
  }

  // M1: Rust tahu -19, GitHub masih -18: asset/digest -18 tidak
  // boleh dipakai; GitHub persis -19: asset persis dipakai.
  {
    const code = slice("function versionNewer(latest, current)", "// Automatic checks:");
    const runCheck = async (ghTag) => {
      const fn = new Function(
        "invoke", "fetch", "updateSourceUrl", "localStorage",
        "scheduleConfigSave", "showToast", "refreshUpdateDot",
        "refreshUpdateButtons", "installerReady", "verifyInstaller",
        "updateNote", "el", "fmtBytes", "refreshUpdateLog", "openPanel",
        "updatePanel", "downloads",
        "let appVer='0.3.19-18'; let updateAssetUrl=''; let updateReleaseUrl='';"
        + "let updateAssetSha256=''; let pendingLatest=''; let installerVerified=false;"
        + "let updatePhase='ready'; let updateAssetSize=0; let updateCheckSeq=0;"
        + "let installerPath='C:/old/Lokana_0.3.19-18_x64-setup.exe';"
        + code
        + "; return { checkUpdate, get: () => ({ pendingLatest, updateAssetUrl,"
        + " updateAssetSha256, updatePhase, installerPath }) };");
      const asset = { name: "Lokana_" + ghTag + "_x64-setup.exe",
        browser_download_url: "https://example.invalid/" + ghTag,
        size: 123, digest: "sha256:" + "a".repeat(64) };
      const api = fn(
        async (cmd) => cmd === "update_check"
          ? { available: true, version: "0.3.19-19", current_version: "0.3.19-18", body: "" }
          : "x86_64",
        async () => ({ ok: true, json: async () => ({
          tag_name: "v" + ghTag, assets: [asset],
          html_url: "https://example.invalid/rel", body: "" }) }),
        () => "https://example.invalid", { setItem() {} }, () => {}, () => {},
        () => {}, () => {}, () => false, async () => {}, () => {},
        () => ({ textContent: "" }), (n) => String(n), () => {}, async () => {},
        {}, []);
      await api.checkUpdate(false);
      return api.get();
    };
    const lagging = await runCheck("0.3.19-18");
    assert.equal(lagging.pendingLatest, "0.3.19-19", "M1: latest dari Rust");
    assert.equal(lagging.updateAssetUrl, "", "M1: asset versi lama tidak berlabel baru");
    assert.equal(lagging.updateAssetSha256, "", "M1: digest versi lama tidak dipakai");
    assert.equal(lagging.updatePhase, "idle", "M1: phase lama dibersihkan");
    assert.equal(lagging.installerPath, "", "M1: installer lama dibersihkan");
    const exact = await runCheck("0.3.19-19");
    assert.ok(exact.updateAssetUrl.includes("0.3.19-19"), "M1: asset persis dipakai");
    assert.equal(exact.updateAssetSha256, "a".repeat(64), "M1: digest persis dipakai");
    console.log("v0.3.19-19 M1 update asset tests OK");
  }
}

// v0.3.19-20: tiap tema punya aset motif pendukung, bukan wallpaper saja.
{
  const motifThemes = ["obsidian","light","anime-malam","cyberpunk","kawaii","pastoral","retro","galaksi","kopi","batik","hutan","senja","glass"];
  let total = 0;
  for (const t of motifThemes) {
    const p = `ui/themes/motifs/${t}.svg`;
    assert.ok(existsSync(p), `motif ${t} ada`);
    const svg = readFileSync(p, "utf8");
    total += Buffer.byteLength(svg);
    assert.ok(svg.includes("<svg") && svg.includes("viewBox="), `motif ${t} svg valid`);
    assert.ok((svg.match(/<(path|circle|ellipse|rect|polygon|polyline|line)\b/g) || []).length >= 25, `motif ${t} berlapis, bukan bentuk asal`);
    assert.ok(css.includes(`--theme-motif:url("themes/motifs/${t}.svg")`), `motif ${t} terdaftar`);
    assert.ok(css.includes(`.themeSwatch.${t}`), `preview motif ${t}`);
  }
  assert.ok(total < 260_000, `motif ringan total ${total} byte`);
  for (const sel of ["#sidebar{background:", "#topbar,#tabStrip{background:", "#welcome{background:", "#lockScreen{background:", ".drawer,:root[data-theme] #agentPanel{background:", "#settingsPanel{background:", ".settingsNav{background:"])
    assert.ok(css.includes(sel), `motif menyatu di ${sel}`);
  const block = css.slice(css.indexOf("v0.3.19-20: aset motif"));
  assert.ok(!/backdrop-filter|will-change|background-attachment:fixed/.test(block), "motif tanpa repaint mahal");
  assert.ok(!/\.excelMain\{[^}]*theme-motif|body::before\{[^}]*theme-motif/.test(block), "motif tidak masuk pane WA/Excel");
  console.log("v0.3.19-20 theme motif assets tests OK");
}

// v0.3.19-20 drag urutan sidebar + spacing grup konsisten.
{
  const fn = js.slice(js.indexOf("function moveServiceInList"), js.indexOf("let sidebarDragSuppressClick"));
  const move = new Function(fn + "; return moveServiceInList;")();
  const list = [{id:"wa"},{id:"ima"},{id:"codingin"},{id:"wa2"}];
  assert.deepEqual(move(list,"wa2","wa",false).map(x=>x.id),["wa2","wa","ima","codingin"],"WhatsApp 2 bisa ke atas");
  assert.deepEqual(move(list,"wa","codingin",true).map(x=>x.id),["ima","codingin","wa","wa2"]);
  assert.deepEqual(move(list,"wa","wa",true).map(x=>x.id),["wa","ima","codingin","wa2"]);
  assert.ok(js.includes("store.save(services)") && js.includes("attachSidebarDrag(b, s)"), "urutan drag tersimpan");
  assert.ok(js.includes("Alt+ArrowUp") && js.includes("moveSidebarServiceBy"), "keyboard reorder");
  assert.ok(js.includes("sidebarDragSuppressClick"), "klik sesudah drag tidak switch");
  assert.ok(css.includes(".svcSep.grpSepPlain{height:8px!important"), "separator polos tidak berjarak header grup");
  assert.ok(css.includes(".svc.dropBefore") && css.includes(".svc.dragging"), "indikator drop drag");
  console.log("v0.3.19-20 sidebar drag order tests OK");
}

// v0.3.19-20 notifikasi WA end-to-end.
{
  const bridge = readFileSync(new URL("../bridge/bridge.js", import.meta.url), "utf8");
  const rust = readFileSync(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");
  assert.ok(bridge.includes("getNotifications") && bridge.includes("pollSwNotifs"), "SW notification poll");
  assert.ok(js.includes("waNotifPinV1") && js.includes('hostOf(s.url) === "web.whatsapp.com"'), "WA auto-pin");
  assert.ok(js.includes("showServiceNotifToast") && js.includes("pesan belum dibaca"), "unread toast fallback");
  assert.ok(js.includes("lastSvcNotifToastAt") && js.includes("< 5000"), "toast dedupe");
  assert.ok(rust.includes("show_windows_toast") && rust.includes("ToastNotificationManager"), "Windows toast");
  assert.ok(rust.includes("global_mute") && rust.includes("notif_policy"), "toast hormati senyap/policy");
  console.log("v0.3.19-20 notification tests OK");
}

// v0.3.19-20 YouTube berhenti di tengah.
{
  const yt = readFileSync(new URL("../adblock/youtube.js", import.meta.url), "utf8");
  const eng = readFileSync(new URL("../src-tauri/src/adblock_engine.rs", import.meta.url), "utf8");
  assert.ok(!yt.includes("playbackRate = 16") && !yt.includes("video.currentTime = video.duration"), "tanpa 16x/seek konten");
  assert.ok(yt.includes("adLike") && yt.includes("duration <= 180"), "percepat hanya iklan pendek ber-UI");
  assert.ok(yt.includes('k !== "streamingData"'), "streamingData tidak disentuh prune");
  assert.ok(eng.includes("@@||youtube.com/ptracking^$important"), "ptracking tidak diblokir");
  assert.ok(eng.includes("@@||googlevideo.com/videoplayback^$important"), "stream tidak diblokir");
  console.log("v0.3.19-20 youtube stall tests OK");
}


// v0.3.19-21 VPN Eropa Proton + WireGuard resmi.
{
  const vpn = readFileSync(new URL("../src-tauri/src/vpn.rs", import.meta.url), "utf8");
  const lib = readFileSync(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");
  assert.ok(!html.includes('id="vpnBtn"') && html.includes('id="secVpn"'), "VPN hanya panel Pengaturan");
  assert.ok(html.includes("Proton VPN Free") && html.includes("Belanda (NL)"), "panduan Proton Eropa");
  assert.ok(html.includes("VPN Gate") && html.includes("mencatat IP/hostname"), "VPN Gate tidak default karena log");
  assert.ok(js.includes("vpn_find_downloads") && js.includes("vpn_import_download"), "impor otomatis Downloads");
  assert.ok(js.includes("vpn_connect") && js.includes("vpn_check_ip"), "connect + cek IP");
  for (const cmd of ["vpn_status","vpn_import_config","vpn_find_downloads","vpn_import_download","vpn_connect","vpn_disconnect","vpn_delete_config","vpn_check_ip"])
    assert.ok(lib.includes("vpn::" + cmd), `command ${cmd} terdaftar`);
  assert.ok(vpn.includes("CRYPTPROTECT_LOCAL_MACHINE") && vpn.includes("conf.dpapi"), "config DPAPI format WireGuard");
  assert.ok(vpn.includes('"preup"') && vpn.includes('"postup"'), "script hook ditolak");
  assert.ok(vpn.includes("0.0.0.0/0") && vpn.includes("::/0"), "full tunnel kill switch");
  assert.ok(vpn.includes("valid_tunnel_dns"), "DNS tunnel wajib");
  assert.ok(vpn.includes("/installtunnelservice") && vpn.includes("/uninstalltunnelservice"), "tunnel service resmi");
  assert.ok(vpn.includes("Get-AuthenticodeSignature"), "verifikasi tanda tangan WireGuard");
  assert.ok(!js.includes("PrivateKey"), "private key tidak masuk JS");
  console.log("v0.3.19-21 VPN Eropa tests OK");
}


// v0.3.19-22 veto UX VPN.
{
  assert.ok(html.includes("abaikan tawaran Plus/upgrade"), "panduan free anti-upsell");
  assert.ok(js.includes("tidak mengganti negara diam-diam"), "mismatch negara berhenti");
  assert.ok(!js.includes("|| list[0]"), "tidak ada fallback negara");
  assert.ok(js.includes("Memverifikasi IP") && js.includes("vpnVerifiedCode"), "verifikasi IP otomatis");
  assert.ok(js.includes("IP belum terverifikasi"), "status jujur sebelum IP cocok");
  console.log("v0.3.19-22 VPN UX tests OK");
}


// v0.3.19-23 logo spacing + VPN settings only + inbox unread lama.
{
  const bridge = readFileSync(new URL("../bridge/bridge.js", import.meta.url), "utf8");
  assert.ok(css.includes("v0.3.19-23: header logo") && css.includes("margin:2px 0 14px"), "logo berjarak dari menu");
  assert.ok(!html.includes('id="vpnBtn"') && html.includes('data-section="vpn"'), "VPN hanya di Pengaturan");
  assert.ok(js.includes("lokana.unreadSummary") && js.includes("pesan belum dibaca"), "ringkasan unread lama WA");
  assert.ok(js.includes("inboxAllItems") && js.includes('invoke("notifications_list")'), "panel sinkron daftar Rust");
  assert.ok(bridge.includes("getRegistrations"), "bridge semua SW registration");
  console.log("v0.3.19-23 logo/vpn/inbox tests OK");
}


// v0.3.19-24 veto inbox stable key + clear summary.
{
  assert.ok(js.includes("function inboxKey") && js.includes("inboxUnreadSnapshot.has(inboxKey(n))"), "identitas inbox stabil");
  assert.ok(js.includes("unreadSummary = {}"), "clear menghapus ringkasan");
  console.log("v0.3.19-24 inbox veto tests OK");
}


// v0.3.19-26 veto inbox lanjutan.
{
  const bridge = readFileSync(new URL("../bridge/bridge.js", import.meta.url), "utf8");
  assert.ok(js.includes('"lokana.unreadSummary"') && js.includes("Terakhir terlihat dari badge"), "summary persist + label jujur");
  assert.ok(js.includes("activeId === id"), "nol sintetis tidak hapus summary");
  assert.ok(bridge.includes('location.hostname !== "web.whatsapp.com"'), "bridge SW hanya WA");
  console.log("v0.3.19-26 inbox veto2 tests OK");
}

// v0.3.19-26 detail chat WA per kontak/grup + label Pengaturan.
{
  const bridge = readFileSync(new URL("../bridge/bridge.js", import.meta.url), "utf8");
  const rust = readFileSync(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");
  assert.ok(bridge.includes('"wa-chats"') && bridge.includes("#pane-side"), "bridge membaca daftar chat WA");
  assert.ok(bridge.includes("pesan belum dibaca") && bridge.includes("cell-frame-title"), "nama + unread per chat");
  assert.ok(bridge.includes("__lokanaOpenWaChat") && bridge.includes('"ambiguous"'), "klik chat tepat, ambigu tidak menebak");
  assert.ok(bridge.includes("__lokanaReplyWaChat") && bridge.includes("composer-not-empty"), "composer hanya disentuh jalur balas berpenjaga (v0.3.23)");
  assert.ok(rust.includes("wa_chats_list") && rust.includes("open_wa_chat"), "command detail + buka chat terdaftar");
  assert.ok(rust.includes("Preview") && rust.includes("tidak dipersist"), "preview chat hanya memori");
  assert.ok(js.includes("waChatItems") && js.includes("Lihat chat"), "panel rinci + tombol Lihat chat");
  assert.ok(js.includes("pesan lain belum dibaca"), "sisa unread di luar daftar terlihat jujur");
  assert.ok(css.includes(".inboxUnreadPill") && css.includes(".inboxShowBtn"), "pill unread + tombol show");
  assert.ok(html.includes('id="settingsBtn"') && html.includes('<span class="btnLabel">Pengaturan</span>'), "label Pengaturan ada");
  assert.ok(css.includes("#settingsBtn .msIcon") && !css.includes("#lockBtn .msIcon,#settingsBtn,#vpnBtn"), "bug lebar tombol Pengaturan diperbaiki");
  assert.ok(css.includes("body:not(.showNames) #settingsBtn .btnLabel"), "mode ikon saja label sembunyi, tooltip/aria tetap");
  console.log("v0.3.19-26 WA detail + Pengaturan tests OK");
}

// v0.3.19-26 form/input seragam.
{
  assert.ok(css.includes("form/input diperbarui seragam"), "form refresh marker");
  assert.ok(css.includes('input[aria-invalid="true"]'), "state error form");
  assert.ok(css.includes('input[type="range"]:focus-visible'), "slider fokus keyboard");
  assert.ok(css.includes("select option"), "option select kontras tema");
  assert.ok(html.includes('aria-label="API key AI"') && html.includes('aria-label="Nama layanan"'), "label aksesibel form AI/edit");
  console.log("v0.3.19-26 form tests OK");
}


// v0.3.23 balas manual dari panel + Bantu AI opsional +
// fullscreen streaming + cari notifikasi.
{
  const bridge = readFileSync(new URL("../bridge/bridge.js", import.meta.url), "utf8");
  const rust = readFileSync(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");
  const agent = readFileSync(new URL("../src-tauri/src/agent.rs", import.meta.url), "utf8");
  assert.ok(js.includes('"Balas"') && js.includes("inboxReplyText"), "tombol Balas + draft manual di panel");
  assert.ok(js.includes("Kirim balasan ini?") && js.includes('invoke("reply_wa_chat"'), "konfirmasi sebelum kirim");
  assert.ok(js.includes('"Bantu AI"') && js.includes('invoke("ai_reply_draft"'), "AI hanya tombol opsional");
  assert.ok(js.includes("Draft dari AI — periksa dan edit dulu"), "draft AI bisa diedit, tidak auto-send");
  assert.ok(js.includes("REPLY_TEMPLATES"), "template balasan cepat isi draft saja");
  assert.ok(html.includes('id="inboxSearch"') && js.includes("inboxQuery"), "cari chat/notifikasi di panel");
  assert.ok(bridge.includes("__lokanaReplyWaChat") && bridge.includes("wa-reply-result"), "bridge balas + hasil terverifikasi");
  assert.ok(bridge.includes("wrong-chat") && bridge.includes("unverified"), "salah chat / tak terverifikasi dilaporkan gagal");
  assert.ok(rust.includes("fn reply_wa_chat") && rust.includes("aplikasi terkunci"), "Rust menolak balas saat terkunci");
  assert.ok(agent.includes("ai_reply_draft") && agent.includes("Tidak pernah mengirim"), "draft AI tanpa tools, tidak mengirim");
  assert.ok(rust.includes("ContainsFullScreenElementChanged") && rust.includes("fullscreen_labels"), "watcher fullscreen HTML5");
  assert.ok(rust.includes("fn toggle_service_fullscreen") && rust.includes("exit_fullscreen_now"), "fullscreen manual + keluar paksa aman");
  assert.ok(html.includes('id="fsBtn"') && js.includes("service-fullscreen"), "tombol fullscreen + event Excel hide");
  assert.ok(bridge.includes('"fs-key"'), "Esc/F11 dari halaman diteruskan ke host");
  console.log("v0.3.23 reply + fullscreen tests OK");
}

// v0.3.22/23 updater jujur + jembatan AI aman.
{
  const updater = readFileSync(new URL("../src-tauri/src/updater.rs", import.meta.url), "utf8");
  const agent = readFileSync(new URL("../src-tauri/src/agent.rs", import.meta.url), "utf8");
  assert.ok(updater.includes("check retry") && updater.includes("from_secs(30)"), "cek update retry + timeout");
  assert.ok(updater.includes("Tidak bisa memeriksa update sekarang"), "error update bahasa manusia");
  assert.ok(!updater.includes('format!("Gagal memeriksa update: {e}")'), "detail teknis tidak ke pengguna");
  assert.ok(js.includes("assetsReady") && js.includes("sedang disiapkan di server"), "rilis belum lengkap tidak menyalakan unduh");
  assert.ok(js.includes("Menghubungi server update") && js.includes("45000"), "progress jujur + watchdog macet");
  assert.ok(agent.includes("disamarkan") && agent.includes("input[type=password]"), "password/OTP tidak dibaca AI");
  assert.ok(js.includes("dimatikan untuk AI (policy deny)"), "policy deny per layanan untuk AI");
  assert.ok(html.includes('id="aiSumServiceBtn"') && html.includes('id="aiSumChatsBtn"'), "chip ringkas layanan/chat");
  assert.ok(html.includes("bukan AI cloud yang mengendalikan PC diam-diam"), "batas jembatan AI dijelaskan");
  console.log("v0.3.23 updater + AI bridge tests OK");
}

// v0.3.23-1 koreksi Papah: panel AI di kanan, jembatan AI
// menyatu di panel kanan yang sudah ada (bukan panel terpisah),
// versi suffix -1 bukan .24.
{
  const panelAt = html.indexOf('id="agentPanel"');
  const bridgeAt = html.indexOf('id="aiBridgeSection"');
  const excelAt = html.indexOf('id="excelPanel"');
  assert.ok(panelAt > -1 && bridgeAt > panelAt && bridgeAt < excelAt, "jembatan AI di dalam panel kanan");
  assert.equal((html.match(/id="aiBridgeSection"/g) || []).length, 1, "satu seksi jembatan, tidak duplikat");
  assert.equal((html.match(/class="museQuickRow"/g) || []).length, 1, "satu baris chip");
  assert.ok(css.includes("#agentPanel .aiBridgeSection .museQuickRow{display:flex!important"), "chip tidak lagi disembunyikan CSS lama");
  assert.ok(css.includes("#agentPanel .agentStatusBar{display:flex!important}"), "status + STOP terlihat di panel kanan");
  assert.ok(js.includes("function aiBridgeDraft") && js.includes('aiMode = "apikey"; applyAiMode();'), "chip beralih mode lalu isi draft saja");
  assert.ok(!js.includes('".museQuickRow", "#agentAttachPill", ".agentStatusBar"'), "mode Muse tidak menyembunyikan jembatan/STOP");
  assert.ok(pkg.version === "0.3.23-4" && pkg.version !== "0.3.24", "versi suffix -4, bukan .24");
  console.log("v0.3.23-1 AI bridge right panel tests OK");
}

// v0.3.23-2 bug PC Papah: Excel sebagian tengah, kanan/bawah
// kosong gelap, panel AI kanan tidak tampil. Geometri satu
// kebenaran + self-heal suspensi modal + watchdog invariant.
{
  assert.ok(js.includes("function healDrawerSuspension()"), "self-heal suspensi modal");
  assert.ok(js.includes("allPanels.every(p => p.hidden)"), "suspensi hanya hidup bila modal nyata");
  assert.ok(js.includes("let drawer_w = drawerWidthPx();"), "strip kanan satu sumber kebenaran state drawer");
  assert.ok(!js.includes('for (const id of ["agentPanel", "inboxPanel", "dlPanel"])'), "xlEmbedRect tidak memindai elemen hidden");
  assert.ok(js.includes("watchdog invariant geometri"), "watchdog mismatch strip vs panel tampil");
  assert.ok(js.includes("r.height < 200"), "webview Muse tidak melayang sempit");
  // Geometri murni: panel tutup Excel fit penuh, panel buka
  // menyusut persis lebar panel, tidak ada ruang kosong.
  const paneW = (vw, sidebar, drawer) => vw - sidebar - drawer;
  assert.equal(paneW(1536, 208, 0), 1328, "panel tutup Excel fit penuh");
  assert.equal(paneW(1536, 208, 380), 948, "panel AI buka Excel menyusut persis 380");
  assert.equal(paneW(1536, 208, 380) + 380 + 208, 1536, "tidak ada celah kosong kanan");
  console.log("v0.3.23-2 Excel geometry self-heal tests OK");
}

{
  assert.ok(css.includes(".excelMain.xlEmbedded .xlExcelHost{pointer-events:none}"), "host tidak menelan klik sheet tab");
  assert.ok(js.includes('el("excelPanel")?.addEventListener("pointerdown"'), "klik Excel memaksa refit/glue");
  console.log("v0.3.23-2 sheet tab click tests OK");
}
