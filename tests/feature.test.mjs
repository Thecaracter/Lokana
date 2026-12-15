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
