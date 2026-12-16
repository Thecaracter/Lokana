import assert from "node:assert";
import { readFileSync, existsSync } from "node:fs";
const html = readFileSync("ui/index.html", "utf8");
const js = readFileSync("ui/main.js", "utf8");
const css = readFileSync("ui/style.css", "utf8");
const build = readFileSync(".github/workflows/build.yml", "utf8");
// versionNewer logic mirrored from ui/main.js
function versionNewer(latest, current) {
  const a = String(latest).split("-")[0].split(".").map(n => parseInt(n, 10) || 0);
  const b = String(current).split("-")[0].split(".").map(n => parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    if ((a[i] || 0) !== (b[i] || 0)) return (a[i] || 0) > (b[i] || 0);
  }
  return false;
}
assert.equal(versionNewer("0.2.0", "0.1.0"), true);
assert.equal(versionNewer("0.1.0", "0.1.0"), false);
assert.equal(versionNewer("0.1.0", "0.2.0"), false);
assert.equal(versionNewer("1.0.0-beta", "0.9.9"), true);
// update checker points at Lokana releases only, hash + session gate present
assert.ok(js.includes("https://api.github.com/repos/Thecaracter/Lokana/releases/latest"));
assert.ok(!js.includes("aindranto/Sodium/releases"));
assert.ok(js.includes("sessionDownloadPaths.has(installerPath)"));
assert.ok(js.includes("file_sha256"));
assert.ok(js.includes("setup\\.exe"));
// light theme selectable + persisted
assert.ok(html.includes('value="light"'));
assert.ok(css.includes('[data-theme="light"]'));
assert.ok(js.includes('"glass", "light"'));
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
assert.ok(js.includes('iconVisual(s, svcGlyphPx())'));
assert.ok(html.includes('Muse · Agent'));
// Friendly UX: shortcut hints, agent safety copy, generous targets
assert.ok(html.includes('shortcutChips'));
assert.ok(html.includes('agentHint'));
assert.ok(html.includes('selalu menunggu konfirmasi Papah'));
assert.ok(css.includes('.toolBtn{min-width:36px;height:36px}'));
assert.ok(css.includes('@media (pointer:coarse)'));
// Excel & workspace berizin
assert.ok(html.includes('id="excelPanel"'));
assert.ok(html.includes('id="excelBtn"'));
assert.ok(html.includes('Pilih folder berizin'));
assert.ok(html.includes('id="excelStopBtn"'));
assert.ok(js.includes('invoke("ws_pick_folder")'));
assert.ok(js.includes('invoke("xl_open"'));
assert.ok(js.includes('invoke("xl_preview_edit"'));
assert.ok(js.includes('invoke("xl_apply_edit"'));
assert.ok(js.includes('invoke("xl_summary"'));
assert.ok(js.includes('invoke("ws_restore_trash"'));
assert.ok(css.includes('table.xlGrid'));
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
