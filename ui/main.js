// Lokana UI - no framework, no bundler. Sidebar + service picker.
// The heavy lifting (creating / destroying webviews) happens in Rust:
// see src-tauri/src/lib.rs -> switch_service()

// Lokana key migration: copy legacy sodium.* localStorage keys to
// lokana.* once, without deleting the old keys (rollback-safe).
(function migrateLokanaKeys() {
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (k && k.startsWith("sodium.")) {
        const nk = "lokana." + k.slice("sodium.".length);
        if (localStorage.getItem(nk) === null) localStorage.setItem(nk, localStorage.getItem(k));
      }
    }
  } catch {}
})();

// Catalog of popular services with their official web apps, shown in the
// picker (first run, and whenever "+" is clicked). "slug" points into
// ICON_PATHS (icons.js, Simple Icons paths): the service renders as the
// real brand logo, drawn in the service's iconColor on its colour tile.
// Entries without a slug are not in Simple Icons (Tokopedia, Lazada,
// OpenAI/ChatGPT) and render a generic glyph instead ("glyph" key into
// GLYPHS, icons.js). No emoji anywhere since v0.8.0.
const CATALOG = [
  { id: "whatsapp",  name: "WhatsApp",        url: "https://web.whatsapp.com/",        color: "#1faa55", slug: "whatsapp" },
  { id: "telegram",  name: "Telegram",        url: "https://web.telegram.org/k/",      color: "#229ed9", slug: "telegram" },
  { id: "instagram", name: "Instagram",       url: "https://www.instagram.com/",       color: "#c13584", slug: "instagram" },
  { id: "messenger", name: "Messenger",       url: "https://www.messenger.com/",       color: "#0084ff", slug: "messenger" },
  { id: "discord",   name: "Discord",         url: "https://discord.com/channels/@me", color: "#5865f2", slug: "discord" },
  { id: "gmail",     name: "Gmail",           url: "https://mail.google.com/",         color: "#d93025", slug: "gmail" },
  { id: "facebook",  name: "Facebook",        url: "https://www.facebook.com/",        color: "#1877f2", slug: "facebook" },
  { id: "tiktok",    name: "TikTok",          url: "https://www.tiktok.com/",          color: "#161823", slug: "tiktok" },
  { id: "youtube",   name: "YouTube",         url: "https://www.youtube.com/",         color: "#ff0000", slug: "youtube" },
  { id: "twitter",   name: "X (Twitter)",     url: "https://x.com/",                   color: "#14171a", slug: "x" },
  { id: "slack",     name: "Slack",           url: "https://app.slack.com/client",     color: "#611f69", slug: "slack" },
  { id: "teams",     name: "Microsoft Teams", url: "https://teams.microsoft.com/",     color: "#4b53bc", slug: "microsoftteams" },
  { id: "gcal",      name: "Google Calendar", url: "https://calendar.google.com/",     color: "#4285f4", slug: "googlecalendar" },
  { id: "spotify",   name: "Spotify",         url: "https://open.spotify.com/",        color: "#1db954", slug: "spotify" },
  { id: "github",    name: "GitHub",          url: "https://github.com/",              color: "#24292e", slug: "github" },
  { id: "linkedin",  name: "LinkedIn",        url: "https://www.linkedin.com/",        color: "#0a66c2", slug: "linkedin" },
  { id: "reddit",    name: "Reddit",          url: "https://www.reddit.com/",          color: "#ff4500", slug: "reddit" },
  { id: "pinterest", name: "Pinterest",       url: "https://www.pinterest.com/",       color: "#e60023", slug: "pinterest" },
  { id: "netflix",   name: "Netflix",         url: "https://www.netflix.com/",         color: "#b20710", slug: "netflix" },
  { id: "tokopedia", name: "Tokopedia",       url: "https://www.tokopedia.com/",       color: "#42b549", glyph: "bag" },
  { id: "shopee",    name: "Shopee",          url: "https://shopee.co.id/",            color: "#ee4d2d", slug: "shopee" },
  { id: "lazada",    name: "Lazada",          url: "https://www.lazada.co.id/",        color: "#0f146d", glyph: "bag" },
  { id: "blibli",    name: "Blibli",          url: "https://www.blibli.com/",          color: "#0072ff", slug: "blibli" },
  { id: "bukalapak", name: "Bukalapak",       url: "https://www.bukalapak.com/",       color: "#e31e52", slug: "bukalapak" },
  { id: "threads",   name: "Threads",         url: "https://www.threads.net/",         color: "#14171a", slug: "threads" },
  { id: "chatgpt",   name: "ChatGPT",         url: "https://chatgpt.com/",             color: "#10a37f", glyph: "chat" },
  { id: "gemini",    name: "Google Gemini",   url: "https://gemini.google.com/",       color: "#8e75b2", slug: "googlegemini" },
  { id: "claude",    name: "Claude",          url: "https://claude.ai/",               color: "#d97757", slug: "claude" },
  { id: "notion",    name: "Notion",          url: "https://www.notion.so/",           color: "#14161a", slug: "notion" },
  { id: "zoom",      name: "Zoom",            url: "https://zoom.us/",                 color: "#2d8cff", slug: "zoom" },
  { id: "gdrive",    name: "Google Drive",    url: "https://drive.google.com/",        color: "#0066da", slug: "googledrive" },
];


const DEFAULT_SERVICES = [
  // WhatsApp is pre-added; everything else comes from the picker.
  { id: "whatsapp", name: "WhatsApp", url: "https://web.whatsapp.com/", icon: "Wa", color: "#1faa55", brand: "whatsapp", iconColor: "#ffffff" },
];

// Sanitasi daftar layanan dari sumber mana pun (localStorage,
// config.json mirror, impor): mirror config TIDAK lewat
// validateImport, jadi id liar (path traversal profil), URL
// javascript:/userinfo, warna non-hex (innerHTML iconVisual),
// img file:/tracking, dan tipe field liar wajib dibersihkan di
// sini, satu pintu untuk semua jalur. Entri sehat dipertahankan.
function sanitizeServiceList(v) {
  if (!Array.isArray(v)) return [];
  const hex = /^#[0-9a-fA-F]{3,8}$/;
  const clean = [];
  for (const x of v) {
    if (!x || typeof x !== "object" || Array.isArray(x)) continue;
    if (typeof x.id !== "string" || !/^[a-z0-9-]{1,64}$/.test(x.id)) continue;
    if (typeof x.name !== "string" || !x.name.trim()) continue;
    if (typeof x.url !== "string" || !validateServiceUrl(x.url).ok) continue;
    const svc = { ...x, name: x.name.slice(0, 120), url: validateServiceUrl(x.url).url };
    if (svc.color !== undefined && !hex.test(String(svc.color))) svc.color = "#262a33";
    if (svc.iconColor !== undefined && !hex.test(String(svc.iconColor))) svc.iconColor = "#ffffff";
    if (svc.img !== undefined) {
      const img = String(svc.img);
      const imgOk = (img.startsWith("data:image/") && img.includes(";base64,") && img.length <= 700 * 1024)
        || /^https:\/\//i.test(img);
      if (!imgOk) delete svc.img; else svc.img = img;
    }
    if (svc.favicon !== undefined && !/^https:\/\//i.test(String(svc.favicon))) delete svc.favicon;
    for (const k of ["icon", "brand", "glyph", "group"]) {
      if (svc[k] !== undefined && typeof svc[k] !== "string") delete svc[k];
      else if (typeof svc[k] === "string") svc[k] = svc[k].slice(0, 80);
    }
    if (svc.notif !== undefined && !["allow", "default", "deny"].includes(svc.notif)) delete svc.notif;
    if (svc.media !== undefined && !["allow", "default", "deny"].includes(svc.media)) delete svc.media;
    if (svc.permAsked !== undefined) svc.permAsked = svc.permAsked === true;
    if (svc.hue !== undefined && !(typeof svc.hue === "number" && Number.isFinite(svc.hue))) delete svc.hue;
    clean.push(svc);
  }
  return clean;
}
const store = {
  load() {
    try {
      const v = JSON.parse(localStorage.getItem("lokana.services"));
      // Config/impor rusak (bukan array / entri bukan objek) tidak
      // boleh membunuh script di healDuplicateIds/render: sidebar
      // kosong total. Entri sehat dipertahankan apa adanya.
      const clean = sanitizeServiceList(v);
      return clean.length ? clean : structuredClone(DEFAULT_SERVICES);
    } catch { return structuredClone(DEFAULT_SERVICES); }
  },
  save(list) { storageSet("lokana.services", JSON.stringify(list)); scheduleConfigSave(); if (typeof pushAgentConfig === "function") pushAgentConfig(); },
  pinned() {
    try { const v = JSON.parse(localStorage.getItem("lokana.pinned") || "[]"); return new Set(Array.isArray(v) ? v.filter(x => typeof x === "string" && /^[a-z0-9-]{1,64}$/.test(x)) : []); }
    catch { return new Set(); }
  },
  savePinned(set) { storageSet("lokana.pinned", JSON.stringify([...set])); scheduleConfigSave(); },
  disabled() {
    try { const v = JSON.parse(localStorage.getItem("lokana.disabled") || "[]"); return new Set(Array.isArray(v) ? v.filter(x => typeof x === "string" && /^[a-z0-9-]{1,64}$/.test(x)) : []); }
    catch { return new Set(); }
  },
  saveDisabled(set) { storageSet("lokana.disabled", JSON.stringify([...set])); scheduleConfigSave(); },
};

// Storage writes that must not fail silently (S4, v0.17.2):
// localStorage.setItem throws QuotaExceededError when the
// profile storage is full, and every caller below used to
// let it propagate (or swallow it). One helper for all of
// them: false on failure, plus a throttled toast so a full
// disk says so instead of losing changes quietly.

// ---- Reusable helpers (satu sumber kebenaran, v0.3.19-13) ----
const REDUCED_MOTION_QUERY = "(prefers-reduced-motion: reduce)";
function prefersReducedMotion() {
  return window.matchMedia(REDUCED_MOTION_QUERY).matches
    || document.body.classList.contains("saveMotion");
}
function storageGet(key, fallback = null) {
  try { const v = localStorage.getItem(key); return v === null ? fallback : v; }
  catch { return fallback; }
}
function clamp(v, min, max) { return Math.max(min, Math.min(max, v)); }
function invokeSafe(command, args) {
  return invoke(command, args).catch(() => undefined);
}
// Coalesce banyak event resize jadi satu kerja per frame.
const rafJobs = new Map();
function rafCoalesce(key, job) {
  if (rafJobs.has(key)) return;
  rafJobs.set(key, requestAnimationFrame(() => { rafJobs.delete(key); job(); }));
}
function onResizeCoalesced(key, job) {
  window.addEventListener("resize", () => rafCoalesce(key, job));
}

let storageFullWarnedAt = 0;
function storageSet(key, value) {
  try { localStorage.setItem(key, value); return true; }
  catch {
    const now = Date.now();
    if (now - storageFullWarnedAt > 10000) {
      storageFullWarnedAt = now;
      showToast("Penyimpanan penuh — perubahan tidak tersimpan.");
    }
    return false;
  }
}

// Service ids (v0.16.6). An id names the webview (service-<id>),
// the profile folder (profiles/<id>) and every per-service policy
// key, so two services sharing one id corrupt each other: rename
// and delete hit the wrong twin, and both fight over one profile.
// Ids used to be derived from the display name or a timestamp,
// which could collide (rename "WhatsApp 2" away, add WhatsApp
// again, and the new service reused "whatsapp-2"). New ids are
// minted here instead: a readable stem plus a random suffix,
// checked against every id already in use.
const ID_ALPHABET = "0123456789abcdefghijklmnopqrstuvwxyz";
function randSuffix6() {
  const bytes = new Uint8Array(6);
  crypto.getRandomValues(bytes);
  let out = "";
  for (const b of bytes) out += ID_ALPHABET[b % 36];
  return out;
}
// A safe id stem from arbitrary text: lowercase [a-z0-9-], no
// leading/trailing dash, at most 48 chars, never empty.
function slugPrefix(raw) {
  let s = String(raw == null ? "" : raw).toLowerCase()
    .replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
  if (s.length > 48) s = s.slice(0, 48).replace(/-+$/g, "");
  return s || "layanan";
}
// stem already carries its trailing separator ("whatsapp-",
// "whatsapp-d"); taken is the Set of ids that must not be reused.
// The result always satisfies Rust's valid_id ([a-z0-9-], <= 64).
function mintServiceId(stem, taken) {
  let candidate = stem + randSuffix6();
  for (let i = 0; i < 100 && (taken.has(candidate) || candidate.length > 64); i++) {
    candidate = stem + randSuffix6();
  }
  return candidate;
}
// Heal a list that already contains duplicate ids (an old config,
// an imported file): the FIRST occurrence keeps its id — and with
// it the profile folder and every keyed setting — while each later
// twin is minted a fresh id and therefore starts with an empty
// profile folder. Mutates the list; returns how many were healed.
// Silent by design: a duplicate was already broken, and no healthy
// data is lost.
function healDuplicateIds(list) {
  const taken = new Set(list.map(s => s.id));
  const seen = new Set();
  let healed = 0;
  for (const s of list) {
    if (!seen.has(s.id)) { seen.add(s.id); continue; }
    const nid = mintServiceId(slugPrefix(s.id) + "-", taken);
    s.id = nid;
    taken.add(nid);
    seen.add(nid);
    healed++;
  }
  return healed;
}

// Durable mirror of the local settings in config.json on the Rust
// side: localStorage is the working copy, but it dies with the
// webview profile data; config.json survives that. Saves are
// debounced and revisioned; at startup a newer config.json wins.
// M1 (5 Des 2026, audit 3 Des 2026): "lokana.ytAdblockScript" is
// deliberately NOT a CFG_KEYS entry. The script is code injected
// into YouTube webviews, so it must never ride config import,
// export, or the config.json mirror — a crafted config file could
// otherwise overwrite it silently. The script lives only in
// localStorage and is updated solely from the repo by
// checkYtAdblock(); the on/off switch (sodium.ytAdblock) and its
// version metadata (sodium.ytAdblockInfo, no script content) stay
// in CFG_KEYS as ordinary settings.
// Agent keys here are non-secret only: enabled/chat id/api base/model/
// allowed services/poll. API key + Telegram token live encrypted in
// config.json under sodium.agentSecrets (Rust/DPAPI) and never ride
// CFG_KEYS, config export, or import.
const CFG_KEYS = ["lokana.services", "lokana.pinned", "lokana.disabled", "lokana.groups", "lokana.showNames", "lokana.lastActive", "lokana.onboarded", "lokana.zoom", "lokana.zoomByService", "lokana.maxAlive", "lokana.downloads", "lokana.dlSeenAt", "lokana.lastUpdateCheck", "lokana.updateSource", "lokana.iconSize", "lokana.ytAdblock", "lokana.ytAdblockInfo", "lokana.splitRatio", "lokana.splitCompanion", "lokana.splitOn", "lokana.notifSeenAt", "lokana.inboxPinned", "lokana.mute", "lokana.lockAuto", "lokana.lockTrigger", "lokana.theme", "lokana.batik", "lokana.agent.enabled", "lokana.agent.tgChatId", "lokana.agent.apiBase", "lokana.agent.model", "lokana.agent.allowedServices", "lokana.agent.pollEnabled", "lokana.layoutMode", "lokana.gridRatioY", "lokana.pane2", "lokana.pane3", "lokana.tokenBudget", "lokana.tokenUsage", "lokana.agentW", "lokana.collapsedGroups", "lokana.museLoggedIn", "lokana.sidebarHidden", "lokana.unreadSummary"];
let cfgRev = parseInt(localStorage.getItem("lokana.cfgRev") || "0", 10) || 0;
let cfgTimer = null;
let applyingConfig = false;
function scheduleConfigSave() {
  if (applyingConfig) return;
  clearTimeout(cfgTimer);
  cfgTimer = setTimeout(() => {
    cfgRev += 1;
    storageSet("lokana.cfgRev", String(cfgRev));
    const data = {};
    for (const k of CFG_KEYS) {
      const v = localStorage.getItem(k);
      if (v !== null) data[k] = v;
    }
    invoke("save_config", { data: JSON.stringify({ rev: cfgRev, data }) }).catch(() => {
      // S4: a failed config.json mirror used to vanish silently.
      const now = Date.now();
      if (now - storageFullWarnedAt > 10000) {
        storageFullWarnedAt = now;
        showToast("Gagal menyimpan config.json — perubahan mungkin hilang.");
      }
    });
  }, 250);
}

let services = store.load();
// Satu-satunya pencarian layanan by id. Dideklarasikan sesudah
// `services` agar tidak ada jalur TDZ; id asing/angka menghasilkan
// undefined, bukan error yang mengosongkan sidebar.
function svcById(id) { return services.find(s => s.id === id); }
// v0.3.19-3: akun bernama sama TIDAK dihapus senyap (veto Ima);
// ikon Muse dibedakan tag nama di render().
if (healDuplicateIds(services) > 0) store.save(services);
// Unread counts per service id, reported by Rust from page titles
// ("(3) WhatsApp"). Only alive webviews report; Rust sends 0 when a
// webview is closed or evicted, so a badge never shows a stale count.
const unread = new Map();
let pinned = store.pinned();
let disabled = store.disabled();
let activeId = null;
// Navigation state per service id (v0.18.3): { back, fwd, url }
// as last reported by Rust's HistoryChanged/SourceChanged
// watchers (event "nav-state"). The topbar buttons paint only
// from the active service's entry, so a late event from a
// background service can never repaint another service's
// buttons. Entries die with their webview (service-evicted).
const navState = new Map();
// Services whose webview process failed and whose one automatic
// recovery is spent (v0.18.3): id -> "crashed" | "unresponsive".
// Rust parks the native webview; the UI shows the rail marker
// and, for the active service or split companion, the recovery
// panel. Cleared by "service-recovered" or a manual reload.
const crashedServices = new Map();
// Loading-bar state per service id (and "link-popup"), as
// last reported by Rust's WebView2 navigation watchers
// (event "load-state", v0.19.1). Rust is the source of
// truth: the UI never starts a bar from a click, so SPA
// route changes (WhatsApp chat switches) never light it.
// phase: starting | content | dom | done | failed | idle.
// startedMs is Rust's clock (same machine, so Date.now()
// compares directly) and drives the anti-flicker delay,
// the minimum hold, and the long-wait pulse. Visual
// bookkeeping (when the bar actually became visible, its
// timers) lives in loadVisual, keyed the same way.
const loadState = new Map();
const loadVisual = new Map();
const LOAD_SHOW_DELAY_MS = 140;
const LOAD_MIN_HOLD_MS = 260;
const LOAD_PULSE_AFTER_MS = 10000;
const LOAD_STAGE = {
  starting: [0.18, 0.42],
  content: [0.58, 0.72],
  dom: [0.82, 0.90],
};
function loadStageTarget(phase) {
  const st = LOAD_STAGE[phase];
  return st ? st[0] : 0;
}
function loadStageCeiling(phase) {
  const st = LOAD_STAGE[phase];
  return st ? st[1] : 0;
}
let showNames = localStorage.getItem("lokana.showNames") !== "0";
// Sidebar icon size (40/48/56 px button): a CSS variable the
// stylesheet reads, so low-resolution screens can shrink the icons.
let iconSize = Math.max(32, Math.min(56, parseInt(localStorage.getItem("lokana.iconSize") || "40", 10) || 40));
function applyIconSize() {
  document.documentElement.style.setProperty("--svc", iconSize + "px");
  document.documentElement.style.setProperty("--svc-sm", Math.round(iconSize * 28 / 48) + "px");
}
// Sidebar berlabel: glyph 16-22px mengikuti slider ukuran ikon,
// kotak chip tetap 28px supaya baris tidak bergeser.
function svcGlyphPx() { return Math.round(16 + (iconSize - 32) * 6 / 24); }
applyIconSize();

// Tema tampilan (v0.18.1): Obsidian Na (bawaan, opak) atau Glass
// (chrome blur, CSS saja). Nilai liar dari impor/config lama
// jatuh ke obsidian, jadi tampilan lama tidak pernah rusak.
const THEMES = ["obsidian", "light", "auto", "jepang", "anime-malam", "cyberpunk", "kawaii", "pastoral", "retro", "galaksi", "kopi", "batik", "hutan", "senja", "glass"];
let theme = localStorage.getItem("lokana.theme") || "obsidian";
if (!THEMES.includes(theme)) theme = "obsidian";
function effectiveTheme() {
  if (theme !== "auto") return theme;
  const h = new Date().getHours();
  return (h >= 6 && h < 19) ? "light" : "obsidian";
}
function applyTheme() {
  document.documentElement.setAttribute("data-theme", effectiveTheme());
  document.documentElement.setAttribute("data-theme-pref", theme);
}
applyTheme();
setInterval(() => { if (theme === "auto") applyTheme(); }, 60000);
let batik = localStorage.getItem("lokana.batik") === "mati" ? "mati" : "halus";
function applyBatik() {
  document.documentElement.setAttribute("data-batik", batik);
}
applyBatik();

const nav = document.getElementById("services");
const svcFadeTop = document.getElementById("svcFadeTop");
const svcFadeBottom = document.getElementById("svcFadeBottom");
const { invoke } = window.__TAURI__.core;
const el = (id) => document.getElementById(id);
// Lebar sidebar daftar berlabel (redesign v0.3.19-7); harus sama
// dengan SIDEBAR_W di Rust dan --sidebar-w di CSS. Sidebar bisa
// disembunyikan total (tombol topbar / Ctrl+B): lebar efektif
// sidebarW() 0 saat tersembunyi, 208 saat tampil. SEMUA geometri
// JS (split, drawer, loadbar, crash/paneRect, menu clamp, agent
// clamp, popup) wajib lewat sidebarW(), bukan konstanta mentah,
// dan Rust menerima state yang sama via invoke set_sidebar_hidden
// supaya pane WA/Excel ikut melebar refit. Pref Excel xlHideSidebar
// (focus mode) terpisah: hanya menggeser rect embed Excel, tidak
// mengubah --sidebar-w global (peek sidebar tetap bisa muncul).
const SIDEBAR_W_OPEN = 208;
let sidebarHidden = localStorage.getItem("lokana.sidebarHidden") === "1";
function sidebarW() { return sidebarHidden ? 0 : SIDEBAR_W_OPEN; }
// Split WA+Excel: body class adalah sumber kebenaran yang bisa
// dibaca fungsi awal file (let waExcelSplit dideklarasikan di
// akhir file; membacanya dari showExcelMain/closePanels sebelum
// deklarasi dieksekusi = TDZ). Semua jalur wajib lewat sini.
function waExcelSplitOn() { return document.body.classList.contains("waExcelSplit"); }
function applySidebarChrome() {
  document.body.classList.toggle("sidebarHidden", sidebarHidden);
  document.documentElement.style.setProperty("--sidebar-w", sidebarW() + "px");
  const btn = el("sidebarToggleBtn");
  if (btn) {
    btn.setAttribute("aria-expanded", sidebarHidden ? "false" : "true");
    btn.setAttribute("aria-label", sidebarHidden ? "Tampilkan sidebar" : "Sembunyikan sidebar");
    btn.title = sidebarHidden ? "Tampilkan sidebar (Ctrl+B)" : "Sembunyikan sidebar (Ctrl+B)";
    btn.classList.toggle("on", sidebarHidden);
  }
  const sb = el("sidebar");
  if (sb) sb.setAttribute("aria-hidden", sidebarHidden ? "true" : "false");
}
async function setSidebarHidden(hidden, opts) {
  const next = !!hidden;
  const changed = next !== sidebarHidden;
  sidebarHidden = next;
  if (!(opts && opts.skipSave)) {
    storageSet("lokana.sidebarHidden", sidebarHidden ? "1" : "0");
    scheduleConfigSave();
  }
  // Fokus tidak boleh tertinggal di sidebar yang hilang total.
  if (sidebarHidden && el("sidebar") && el("sidebar").contains(document.activeElement)) {
    el("sidebarToggleBtn")?.focus();
  }
  if (sidebarHidden && typeof hideGroupMenu === "function") hideGroupMenu();
  // Rust dulu (pane WA/split/popup refit satu pass layout),
  // baru chrome HTML menyusul geometri yang sama.
  try { await invoke("set_sidebar_hidden", { hidden: sidebarHidden }); } catch (_) {}
  applySidebarChrome();
  if (typeof layoutSplitChrome === "function") layoutSplitChrome();
  if (typeof paintCrashPanel === "function") paintCrashPanel();
  if (typeof paintLoadBars === "function") paintLoadBars();
  if (typeof syncDrawerStrip === "function") syncDrawerStrip();
  if (typeof xlEmbedSync === "function") xlEmbedSync(false);
  if (window.__museLoginOpen && typeof museLoginRect === "function") {
    invoke("muse_login_resize", { rect: museLoginRect() }).catch(() => {});
  }
  return changed;
}
let sidebarToggleChain = Promise.resolve();
function toggleSidebar() {
  // Klik/Ctrl+B berulang cepat diantrekan: tiap toggle membaca
  // state terbaru sesudah toggle sebelumnya selesai, jadi lebar,
  // aria, render, dan geometri Rust tidak balapan.
  const run = sidebarToggleChain.then(async () => {
    const changed = await setSidebarHidden(!sidebarHidden);
    // Saat sidebar dimunculkan lagi, bangun ulang daftar layanan
    // di tengahnya. Render-on-change tetap aman: render() hanya
    // melewati rebuild bila nav benar-benar sudah berisi tile.
    if (!sidebarHidden && typeof render === "function") render();
    return changed;
  });
  sidebarToggleChain = run.catch(() => {});
  return run;
}
applySidebarChrome();
// Google Material Symbols Rounded (Apache-2.0), sprite lokal di index.html.
function msIcon(name, cls) { return '<svg class="' + (cls || "msIcon") + '" aria-hidden="true"><use href="#ms-' + name + '"/></svg>'; }
// ---- Efficiency v0.1.3: render-on-change, power hints, lazy work ----
// FNV-1a signature so panels repaint only when their data changed.
function renderSig(parts) {
  let h = 0xcbf29ce484222325n;
  for (const part of parts) {
    const text = String(part ?? "");
    for (let i = 0; i < text.length; i++) {
      h ^= BigInt(text.charCodeAt(i) & 0xff);
      h = (h * 0x100000001b3n) & 0xffffffffffffffffn;
    }
    h ^= 0xffn;
    h = (h * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return h.toString(36);
}
const panelSigs = new Map();
function panelChanged(name, sig) {
  // Hanya MEMBACA: signature dicatat panelSigCommit() sesudah
  // build selesai. Lama dicatat di sini, jadi render yang throw
  // di tengah (satu tile sempat masuk) membuat render berikut
  // melewati rebuild selamanya = sidebar parsial permanen.
  return panelSigs.get(name) !== sig;
}
function panelSigCommit(name, sig) { panelSigs.set(name, sig); }
// Power hints for Rust adaptive polling + idle reaper, and the
// animation-saving body class (unfocused / hidden / battery
// saver / reduced motion). Battery API is best-effort.
let batterySaverHint = false;
function pushPowerHints() {
  const focused = document.hasFocus();
  const visible = !document.hidden;
  const reduced = window.matchMedia(REDUCED_MOTION_QUERY).matches;
  document.body.classList.toggle("saveMotion", !focused || !visible || batterySaverHint || reduced);
  invoke("set_power_hints", { focused, visible, batterySaver: batterySaverHint }).catch(() => {});
}
window.addEventListener("focus", pushPowerHints);
window.addEventListener("blur", pushPowerHints);
document.addEventListener("visibilitychange", pushPowerHints);
if (navigator.getBattery) {
  navigator.getBattery().then((battery) => {
    const update = () => {
      batterySaverHint = !battery.charging && battery.level <= 0.2;
      pushPowerHints();
    };
    battery.addEventListener("chargingchange", update);
    battery.addEventListener("levelchange", update);
    update();
  }).catch(() => {});
}
// Defer noncritical startup work to idle time (lazy startup):
// first paint and pinned notifications never wait for it.
function deferIdle(fn) {
  if (window.requestIdleCallback) requestIdleCallback(fn, { timeout: 3000 });
  else setTimeout(fn, 300);
}


function hostOf(u) {
  try { return new URL(u).hostname.replace(/^www\./, ""); } catch { return ""; }
}

// Validate a service URL the user typed (add custom / edit
// save, T6): a scheme must be present or implied, the URL must
// parse, the scheme must be http(s), and the host must not be
// empty. The old code only checked for a non-empty string and
// blindly prepended "https://" — "htp://contoh.com" became
// "https://htp://contoh.com" and was stored. Returns { ok, url,
// key }: url is the stored form (scheme fixed, otherwise as
// typed), key is the normalised form used for duplicate checks
// (new URL already lowercases the host).
function validateServiceUrl(raw) {
  const v = String(raw || "").trim();
  if (!v) return { ok: false, error: "URL layanan wajib diisi." };
  let url = v;
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(url)) url = "https://" + url;
  let parsed;
  try { parsed = new URL(url); } catch { return { ok: false, error: "URL tidak valid." }; }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return { ok: false, error: "URL harus diawali http:// atau https://." };
  if (!parsed.hostname) return { ok: false, error: "URL tidak punya host." };
  // R43: a userinfo URL (https://user:pass@host/) is never a
  // legitimate service address — reject it here so every path
  // (add, edit, import) refuses it the same way.
  if (parsed.username || parsed.password) return { ok: false, error: "URL tidak boleh memakai userinfo." };
  return { ok: true, url, key: parsed.href };
}
// Peringatan HTTP (v0.18.2): URL http:// tetap diizinkan (dasbor
// lokal jalan di HTTP polos), tapi lalu lintasnya tidak terenkripsi —
// form tambah custom memperingatkan inline dan meminta konfirmasi
// sekali lagi sebelum simpan. URL tanpa skema dihitung sebagai
// https://, persis seperti validateServiceUrl.
function isInsecureUrl(raw) {
  let v = String(raw || "").trim();
  if (!v) return false;
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(v)) v = "https://" + v;
  try { return new URL(v).protocol === "http:"; } catch { return false; }
}
// A service already using this URL (normalised key), if any —
// except the service being edited. A duplicate is a warning,
// not a hard error: a second account on the same service
// legitimately shares its URL (see duplicateService).
function serviceUrlInUse(key, exceptId) {
  for (const s of services) {
    if (exceptId && s.id === exceptId) continue;
    try { if (new URL(s.url).href === key) return s; } catch { /* stored URL predates validation */ }
  }
  return null;
}

// A service's group name (free text set in the Kelola panel);
// "" means ungrouped. Groups only affect sidebar separators,
// the quick switcher captions and "Mulai kelompok".
function groupOf(s) {
  return (s && s.group ? String(s.group) : "").trim();
}

// A service's notification permission mode: "allow" (also when
// the field is absent), "default" (leave the request to WebView2)
// or "deny". The answer itself is given by Rust's permission
// handler on the service webview, so the mode is mirrored there
// with set_service_notif — at startup for every service, and
// whenever the edit dialog saves.
function notifModeOf(s) {
  return s && (s.notif === "default" || s.notif === "deny") ? s.notif : "allow";
}
function pushNotifPolicy(s) {
  invoke("set_service_notif", { id: s.id, mode: notifModeOf(s) }).catch(() => {});
}

// A service's microphone/camera permission mode (v0.8.8): one
// shared mode for both kinds, stored and mirrored exactly like
// the notification mode — Rust's permission handler on the
// service webview answers both kinds from it via set_service_media.
function mediaModeOf(s) {
  return s && (s.media === "default" || s.media === "deny") ? s.media : "allow";
}
function pushMediaPolicy(s) {
  invoke("set_service_media", { id: s.id, mode: mediaModeOf(s) }).catch(() => {});
}

// ------------------------------------------------------------------
// Mode Senyap (v0.13.0): one global quiet switch over every
// service. The model lives here in the UI — a manual silence
// (a duration, Slack-style: 30 mnt / 1 jam / 2 jam / sampai
// besok pagi 07.00 / sampai dimatikan) OR the Jadwal Tenang,
// one recurring window (start–end, may cross midnight, with
// a day selection); effective = manual OR schedule. Only the
// effective bool travels to Rust (set_global_mute), whose
// permission handler answers Deny to every notification
// request while it is on — ahead of, and without touching,
// the per-service policies. The bridge recorder is NOT
// involved: the notification panel keeps recording during
// silence, so nothing is lost; only the toasts are held and
// the badges hidden (see the gates in renderInboxBadge,
// updateBadge and render). State persists as one JSON value
// (a CFG_KEYS entry, so it rides config.json and exports);
// a timed manual silence is stored as its end timestamp, so
// it survives a restart and is simply re-evaluated on boot.
const MUTE_DEFAULTS = { manualUntil: 0, manualOn: false, schedOn: false, schedStart: "22:00", schedEnd: "07:00", schedDays: "everyday", schedCustom: [1, 2, 3, 4, 5] };
let muteCfg = loadMuteCfg();
let muteEff = computeMute(new Date());
let mutePushed = null; // last effective bool sent to Rust; null = never
// App lock (v0.15.0): while the app is locked, this hold forces
// the effective mute on (toasts silenced) WITHOUT touching the
// manual/schedule model — clearing it on unlock restores the
// exact previous state through the normal evaluation below.
let lockMuteHold = false;

function loadMuteCfg() {
  let c = {};
  try { c = JSON.parse(localStorage.getItem("lokana.mute") || "{}"); } catch { c = {}; }
  const out = { ...MUTE_DEFAULTS };
  if (c && typeof c === "object") {
    if (typeof c.manualUntil === "number" && c.manualUntil > 0) out.manualUntil = c.manualUntil;
    if (typeof c.manualOn === "boolean") out.manualOn = c.manualOn;
    if (typeof c.schedOn === "boolean") out.schedOn = c.schedOn;
    if (/^\d{2}:\d{2}$/.test(c.schedStart || "")) out.schedStart = c.schedStart;
    if (/^\d{2}:\d{2}$/.test(c.schedEnd || "")) out.schedEnd = c.schedEnd;
    if (["everyday", "weekdays", "weekend", "custom"].includes(c.schedDays)) out.schedDays = c.schedDays;
    if (Array.isArray(c.schedCustom)) out.schedCustom = c.schedCustom.filter(d => Number.isInteger(d) && d >= 0 && d <= 6);
  }
  return out;
}
function saveMuteCfg() {
  localStorage.setItem("lokana.mute", JSON.stringify(muteCfg));
  scheduleConfigSave();
}

function muteDayMatches(day) {
  if (muteCfg.schedDays === "everyday") return true;
  if (muteCfg.schedDays === "weekdays") return day >= 1 && day <= 5;
  if (muteCfg.schedDays === "weekend") return day === 0 || day === 6;
  return muteCfg.schedCustom.includes(day);
}
// The schedule window that STARTS on a given local date:
// end <= start means it runs past midnight into the next
// day; start == end is read as a full 24 hours.
function muteSchedWindowAt(now) {
  const [sh, sm] = muteCfg.schedStart.split(":").map(Number);
  const [eh, em] = muteCfg.schedEnd.split(":").map(Number);
  let durMin = ((eh * 60 + em) - (sh * 60 + sm)) % 1440;
  if (durMin <= 0) durMin += 1440;
  for (const back of [0, 1]) {
    const start = new Date(now.getFullYear(), now.getMonth(), now.getDate() - back, sh, sm, 0, 0);
    if (!muteDayMatches(start.getDay())) continue;
    const endAt = start.getTime() + durMin * 60000;
    if (now.getTime() >= start.getTime() && now.getTime() < endAt) return { active: true, endAt };
  }
  return { active: false, endAt: 0 };
}
function computeMute(now) {
  const manual = muteCfg.manualOn || muteCfg.manualUntil > now.getTime();
  const sched = muteCfg.schedOn ? muteSchedWindowAt(now) : { active: false, endAt: 0 };
  return {
    on: manual || sched.active,
    manual,
    manualEnd: muteCfg.manualOn ? 0 : muteCfg.manualUntil, // 0 = sampai dimatikan
    sched: sched.active,
    schedEndAt: sched.endAt,
  };
}
function muteOnNow() { return !!(muteEff && muteEff.on); }

function fmtClock(ms) {
  const d = new Date(ms);
  return String(d.getHours()).padStart(2, "0") + "." + String(d.getMinutes()).padStart(2, "0");
}
function muteDaysLabel() {
  if (muteCfg.schedDays === "everyday") return "Setiap hari";
  if (muteCfg.schedDays === "weekdays") return "Hari kerja";
  if (muteCfg.schedDays === "weekend") return "Akhir pekan";
  return "Hari pilihan";
}
function muteStatusText() {
  if (muteEff.manual) return muteEff.manualEnd ? "Senyap sampai " + fmtClock(muteEff.manualEnd) : "Senyap sampai dimatikan";
  if (muteEff.sched) return "Jadwal Tenang aktif · " + muteCfg.schedStart.replace(":", ".") + "–" + muteCfg.schedEnd.replace(":", ".");
  if (muteCfg.schedOn) return "Nonaktif · Jadwal Tenang " + muteCfg.schedStart.replace(":", ".") + "–" + muteCfg.schedEnd.replace(":", ".") + " · " + muteDaysLabel();
  return "Nonaktif";
}

// Recompute the effective state, push the bool to Rust when
// it flips, and repaint the chrome that shows it (moon
// button, status line, badges). Called at startup (via
// resyncMute), on every settings change, and on the 30 s
// tick, so a schedule boundary or an expiring duration is
// picked up while the app runs.
function evaluateMute() {
  const was = muteEff ? muteEff.on : false;
  muteEff = computeMute(new Date());
  if (lockMuteHold) muteEff = { ...muteEff, on: true };
  if (mutePushed !== muteEff.on) {
    mutePushed = muteEff.on;
    invoke("set_global_mute", { muted: muteEff.on }).catch(() => {});
  }
  paintMuteChrome(muteEff.on !== was);
}
function paintMuteChrome(stateFlipped) {
  const btn = el("muteBtn");
  btn.classList.toggle("on", muteEff.on);
  btn.title = muteEff.on ? "Mode Senyap — " + muteStatusText() : "Mode Senyap";
  el("muteStatus").textContent = muteStatusText();
  // S9 (v0.17.2): the pill gets its own active variant, so the
  // state is visible at a glance instead of only in the text.
  el("muteStatus").classList.toggle("on", muteEff.on);
  if (stateFlipped) {
    // Badges appear/disappear with the state: the inbox
    // badge repaints itself, the sidebar tiles need a render.
    renderInboxBadge(false);
    render();
  }
}
// After config.json or an import replaced the stored
// settings wholesale: reload the model and force a fresh
// push, exactly like the other Rust-side settings.
function resyncMute() {
  muteCfg = loadMuteCfg();
  mutePushed = null;
  evaluateMute();
  paintMuteSettings();
}

function muteNextMorning() {
  const n = new Date();
  const t = new Date(n.getFullYear(), n.getMonth(), n.getDate(), 7, 0, 0, 0);
  if (t.getTime() <= n.getTime()) t.setDate(t.getDate() + 1);
  return t.getTime();
}
// Start (or replace) the manual silence from a duration key:
// "30" | "60" | "120" | "morning" | "on".
function startManualMute(key) {
  if (key === "on") { muteCfg.manualOn = true; muteCfg.manualUntil = 0; }
  else if (key === "morning") { muteCfg.manualOn = false; muteCfg.manualUntil = muteNextMorning(); }
  else {
    const mins = parseInt(key, 10);
    if (!mins) return;
    muteCfg.manualOn = false;
    muteCfg.manualUntil = Date.now() + mins * 60000;
  }
  saveMuteCfg();
  evaluateMute();
  paintMuteSettings();
}
function endManualMute() {
  muteCfg.manualOn = false;
  muteCfg.manualUntil = 0;
  saveMuteCfg();
  evaluateMute();
  paintMuteSettings();
}

// Persistent, ordered list of group names (v0.8.8). Before this,
// a group existed only while a service used it: empty groups were
// invisible everywhere and vanished when their last service moved
// out. The list keeps empty groups alive so Kelola can show them
// (with a drop slot); the sidebar still derives its separators
// from the services themselves, so empty groups render nothing
// there. Names compare case-insensitively everywhere here: the
// list never holds two names that differ only by case.
let groups = [];
let collapsedGroups = new Set((() => { try { const v = JSON.parse(localStorage.getItem("lokana.collapsedGroups") || "[]"); return Array.isArray(v) ? v.filter(x => typeof x === "string") : []; } catch { return []; } })());
function sameGroupName(a, b) {
  return String(a || "").trim().toLowerCase() === String(b || "").trim().toLowerCase();
}
function canonicalGroup(name) {
  const hit = groups.find(g => sameGroupName(g, name));
  return hit || String(name || "").trim();
}
// Group names are always stored ALL CAPS (keputusan Agung,
// 6 Des 2026, dikoreksi 6 Des 14:17): whatever the user types,
// "muse" becomes "MUSE" and "kerja keras" becomes "KERJA KERAS".
// Koreksi atas Title Case 6 Des 08:45 (salah tafsir "kapital").
// One helper for every entry point, so no path can store a
// differently-cased name.
function normalizeGroupName(name) {
  return String(name || "").trim().replace(/\s+/g, " ").toUpperCase();
}
// Live uppercasing for a group-name input (v0.17.1): the letter
// becomes capital as it is typed, caret position preserved.
function upperGroupInput(input) {
  const start = input.selectionStart, end = input.selectionEnd;
  input.value = input.value.toUpperCase();
  input.setSelectionRange(start, end);
}
// The groups in display order: non-empty groups in
// first-appearance order in the services array (canonical
// spelling), then empty groups in `groups` order. Drives the
// move up/down menu states and the neighbours a move uses.
function orderedGroupNames() {
  const out = [];
  const push = (name) => { if (name && !out.some(x => sameGroupName(x, name))) out.push(canonicalGroup(name)); };
  for (const s of services) push(groupOf(s));
  for (const g of groups) if (groupIsEmpty(g)) push(g);
  return out;
}
function groupIsEmpty(name) {
  return !services.some(s => sameGroupName(groupOf(s), name));
}
function saveGroups() {
  storageSet("lokana.groups", JSON.stringify(groups));
  scheduleConfigSave();
}
function loadGroups() {
  let stored = [];
  try { stored = JSON.parse(localStorage.getItem("lokana.groups") || "[]"); } catch { stored = []; }
  if (!Array.isArray(stored)) stored = [];
  groups = [];
  for (const g of stored) {
    const name = normalizeGroupName(g);
    if (name && !groups.some(x => sameGroupName(x, name))) groups.push(name);
  }
  // Migration / union: every group a service uses joins the list,
  // in first-appearance order, so the list always covers the
  // derived groups too. Old lowercase names (stored before the
  // title-case rule) are normalised here and on the services
  // themselves, so a reload capitalises them everywhere.
  let changed = JSON.stringify(groups) !== JSON.stringify(stored);
  let servicesChanged = false;
  for (const s of services) {
    const g = groupOf(s);
    if (!g) continue;
    const norm = normalizeGroupName(g);
    if (norm !== g) { s.group = norm; servicesChanged = true; }
    if (!groups.some(x => sameGroupName(x, norm))) { groups.push(norm); changed = true; }
  }
  if (changed) saveGroups();
  if (servicesChanged) store.save(services);
}
loadGroups();

// ------------------------------------------------------------------
// Split view (v0.9.0): two services side by side — the main
// (left) pane, which the sidebar / reload / bell keep
// controlling exactly as before, and a companion (right) pane.
// v0.9.1 adds the companion header strip (name + Ganti /
// Tutup) over the right pane and replace-picking: Ganti
// re-opens the picker there while Rust parks the companion.
// Rust owns the native layout (bounds, the double gate, the
// cursor-polled divider drag); this side owns the choices: the
// ratio and the companion id are persisted here (localStorage +
// config.json mirror), and the mode itself is restored at
// startup only when the gate passes at that moment.
//
// The geometry constants mirror the Rust layout (DIVIDER_W /
// MIN_PANE_W in lib.rs) so the divider strip and the companion
// picker land exactly on the boundary Rust computes.
const SPLIT_DIVIDER_W = 6;
const SPLIT_MIN_PANE = 400;
let splitOn = false;
let splitGateOk = false;
let splitRatio = 0.5;
let companionId = null;
let layoutMode = [2,4].includes(parseInt(localStorage.getItem("lokana.layoutMode") || "1", 10)) ? parseInt(localStorage.getItem("lokana.layoutMode"), 10) : 1;
let gridRatioY = parseFloat(localStorage.getItem("lokana.gridRatioY") || "0.5") || 0.5;
let paneIds = [null, null, localStorage.getItem("lokana.pane2") || null, localStorage.getItem("lokana.pane3") || null];
// Visible-pane set for the shared top-bar zoom: mode 1 (or
// split off) is the active service alone, mode 2 adds the
// companion, mode 4 adds both bottom panes. Duplicates (the
// same service picked in two slots, or switched into the main
// pane while still listed below) collapse to one entry, in
// pane order, so zoom is persisted/invoked once per service.
// Pure: feature tests eval this slice directly.
function visiblePaneIds(mode, split, active, companion, panes) {
  if (!active) return [];
  const raw = (!split || mode === 1)
    ? [active]
    : mode === 4
      ? [active, companion, panes && panes[2], panes && panes[3]]
      : [active, companion];
  return [...new Set(raw.filter(Boolean))];
}
// Top-row height of the 2x2 grid, mirroring grid_rects in
// Rust exactly: the divider comes off the content height
// first, the ratio clamps to 0.05..0.95, and neither row may
// shrink below min(240, half the available height). The old
// JS clamp (120..contentH-126) disagreed with Rust at extreme
// ratios, so the horizontal divider and pane bars landed
// inside the top panes (overlap) or short of them (gap).
// Pure: feature tests eval this slice directly.
function gridTopH(contentH, ratioY, dividerW = SPLIT_DIVIDER_W) {
  const availH = Math.max(0, contentH - dividerW);
  const minTop = Math.min(240, availH / 2);
  const wanted = availH * Math.min(0.95, Math.max(0.05, ratioY));
  return Math.min(Math.max(wanted, minTop), Math.max(minTop, availH - minTop));
}
// A pane choice is only live while its service still exists and
// is not disabled. paneIds[2]/[3] used to outlive their service:
// disabling or deleting a bottom-pane service (or importing a
// config without it) left the id in paneIds + localStorage, so
// the shared zoom kept persisting/invoking set_service_zoom for
// a service that is not on screen, and re-entering mode 4
// resurrected the choice. Prune at every mutation point below
// (disable/delete/import/layout entry) and again in
// applyZoomToVisiblePanes as the last line of defence.
function livePaneService(id) {
  return !!id && services.some(x => x.id === id) && !disabled.has(id);
}
// Drop stale bottom-pane choices from memory + storage. Returns
// the pruned slots so the caller can also clear Rust's
// extra_panes (clearStaleGridPanes). Storage keys are removed
// directly instead of via saveSplitPrefs: during an import the
// in-memory splitOn/layoutMode may not be the imported ones yet,
// and saveSplitPrefs would write them back over the import.
function pruneStaleGridPanes() {
  const pruned = [];
  for (const slot of [2, 3]) {
    if (paneIds[slot] && !livePaneService(paneIds[slot])) {
      paneIds[slot] = null;
      pruned.push(slot);
      try { localStorage.removeItem("lokana.pane" + slot); } catch {}
    }
  }
  if (pruned.length && typeof scheduleConfigSave === "function") scheduleConfigSave();
  return pruned;
}
async function clearStaleGridPanes() {
  const pruned = pruneStaleGridPanes();
  for (const slot of pruned) {
    try { await invoke("layout_set_pane", { slot, id: null, url: null }); } catch {}
  }
  return pruned;
}
// Replace-picking (v0.9.1): true while the picker is open in
// the right pane to CHANGE an existing companion. The current
// companion stays chosen (and persisted) the whole time; Rust
// parks its webview behind the picker (split_set_picking), so
// Batal / Esc brings the exact same view back, and picking
// another service simply replaces it.
let splitPicking = false;
// What the companion header strip last painted (companion id
// + name), so layoutSplitChrome only rebuilds its icon when
// the companion actually changed; render() clears it so
// renames and icon edits repaint too.
let barRenderedKey = null;
// Drawer state machine (v0.19.0). The notification and
// downloads drawers used to be ordinary exclusive panels;
// pinning the notification panel breaks that assumption, so
// the drawer now has its own small state machine, separate
// from the modal panels (see the panel machinery below):
//   closed            no drawer
//   inbox             temporary notification drawer
//   inboxPinned       pinned notification panel
//   downloads         temporary downloads drawer
//   downloadsOverPin  downloads swapped over the pinned panel
// inboxPinnedPref is the persisted preference
// (sodium.inboxPinned, in CFG_KEYS so it survives export /
// import); drawerState is what is on screen right now. The
// two differ while the pin is suspended: below a 1100px
// window (an HTML panel cannot float over a native service
// webview, and pushing the service that narrow helps nobody),
// under a modal panel, or while the app is locked. Declared
// here, before the split geometry that reads the strip.
const INBOX_PIN_MIN_W = 1100;
let inboxPinnedPref = localStorage.getItem("lokana.inboxPinned") === "1";
let drawerState = "closed";
let drawerReturn = null; // "inbox" | "inboxPinned": confirm return
let drawerHiddenByModal = false;
let drawerClosing = false; // exit beat running, strip still taken
let drawerLocked = false; // mirrors appLocked for the strip test
let drawerBootReady = false;
// Whether the drawer strip is physically taken right now.
// This is the GEOMETRY question the split chrome, the crash
// panel, the load bars and the Rust drawer flag all ask, so
// a modal suspending the pinned panel does NOT free the
// strip (v0.19.2): the panes park at their final size with
// the strip still taken, and closing the modal moves them
// back without a resize. Whether the HTML panel itself is
// on screen is drawerVisible() below. The lock screen and
// the narrow-window pin suspension still free the strip.
function drawerStripOccupied() {
  return (drawerState !== "closed" || drawerClosing) &&
    !drawerLocked &&
    !(inboxPinnedPref && window.innerWidth < INBOX_PIN_MIN_W);
}
let agentPanelW = (() => { const w = parseInt(localStorage.getItem("lokana.agentW") || "380", 10); return Number.isFinite(w) ? Math.max(300, Math.min(560, w)) : 380; })();
function drawerWidthPx() {
  if (!drawerStripOccupied()) return 0;
  const want = (drawerState === "muse" || drawerState === "museOverPin") ? agentPanelW : 380;
  return Math.min(want, Math.max(0, window.innerWidth - 108));
}
function reloadSplitPrefs() {
  const r = parseFloat(localStorage.getItem("lokana.splitRatio") || "0.5");
  splitRatio = Number.isFinite(r) && r > 0 && r < 1 ? r : 0.5;
  companionId = localStorage.getItem("lokana.splitCompanion") || null;
  // The grid prefs reload too: an import replaces pane2/pane3,
  // layoutMode and gridRatioY in storage, and leaving the old
  // in-memory paneIds behind meant the zoom (and the next
  // saveSplitPrefs) kept using the pre-import bottom panes.
  const mode = parseInt(localStorage.getItem("lokana.layoutMode") || "1", 10);
  layoutMode = [2, 4].includes(mode) ? mode : 1;
  const ry = parseFloat(localStorage.getItem("lokana.gridRatioY") || "0.5");
  gridRatioY = Number.isFinite(ry) && ry > 0 && ry < 1 ? ry : 0.5;
  paneIds = [null, null, localStorage.getItem("lokana.pane2") || null, localStorage.getItem("lokana.pane3") || null];
}
reloadSplitPrefs();
// Boot: a bottom-pane choice whose service was deleted/disabled
// in a previous session (or by a config written elsewhere) is
// dropped before anything can zoom or restore it.
pruneStaleGridPanes();
function saveSplitPrefs() {
  localStorage.setItem("lokana.splitRatio", String(splitRatio));
  if (companionId) localStorage.setItem("lokana.splitCompanion", companionId);
  else localStorage.removeItem("lokana.splitCompanion");
  // The mode itself is persisted too (v0.15.1): before this,
  // only the ratio and the companion CHOICE were stored, and
  // boot restore treated a stored choice as "split was on" —
  // so split always came back at startup even when the user
  // had explicitly turned it off before quitting. Only the
  // user-driven paths (enterSplit / exitSplit) write this
  // flag; a gate collapse mirrors splitOn in memory but must
  // not rewrite the stored preference.
  localStorage.setItem("lokana.splitOn", splitOn ? "1" : "0");
  localStorage.setItem("lokana.layoutMode", String(layoutMode));
  localStorage.setItem("lokana.gridRatioY", String(gridRatioY));
  if (paneIds[2]) localStorage.setItem("lokana.pane2", paneIds[2]); else localStorage.removeItem("lokana.pane2");
  if (paneIds[3]) localStorage.setItem("lokana.pane3", paneIds[3]); else localStorage.removeItem("lokana.pane3");
  scheduleConfigSave();
}
// The main pane's width in logical px for the current window,
// clamped exactly like the Rust layout clamps it. An occupied
// drawer strip (v0.19.0) comes off the content width first,
// mirroring split_pane_widths in lib.rs, so both panes shrink
// beside a pinned panel instead of the companion parking.
function splitMainW() {
  const avail = Math.max(0, window.innerWidth - sidebarW() - drawerWidthPx() - SPLIT_DIVIDER_W);
  if (avail <= 0) return 0;
  const minMain = Math.min(SPLIT_MIN_PANE, avail / 2);
  return Math.min(Math.max(avail * splitRatio, minMain), avail - minMain);
}
function refreshSplitBtn() {
  const btn = el("splitBtn");
  btn.hidden = !splitGateOk;
  btn.classList.toggle("on", splitOn);
  btn.setAttribute("aria-pressed", splitOn ? "true" : "false");
  btn.title = splitOn ? "Matikan tampilan split" : "Tampilan split (dua layanan berdampingan)";
  const ctl = el("layoutModeCtl");
  if (ctl) {
    ctl.hidden = !splitGateOk;
    ctl.querySelectorAll("[data-layout-mode]").forEach(b => b.setAttribute("aria-pressed", Number(b.dataset.layoutMode) === layoutMode ? "true" : "false"));
  }
}
// Position the divider strip, the companion picker and the
// companion header strip over the content area. Called on
// every split state change and on window resize; cheap style
// writes only, no layout reads.
function layoutSplitChrome() {
  const div = el("splitDivider");
  const picker = el("splitPicker");
  const bar = el("companionBar");
  if (!splitOn) { div.hidden = true; picker.hidden = true; bar.hidden = true; el("gridDividerH").hidden = true; el("paneBar2").hidden = true; el("paneBar3").hidden = true; paintLoadBars(); return; }
  const mainW = splitMainW();
  div.hidden = false;
  div.style.left = (sidebarW() + mainW) + "px";
  const avail = Math.max(1, window.innerWidth - sidebarW() - drawerWidthPx() - SPLIT_DIVIDER_W);
  div.setAttribute("aria-valuenow", String(Math.round(mainW / avail * 100)));
  const rightLeft = sidebarW() + mainW + SPLIT_DIVIDER_W;
  // The companion strip and picker end where the drawer strip
  // begins (v0.19.0); their CSS right:0 would otherwise slide
  // the Ganti/Tutup buttons under a pinned panel.
  bar.style.right = drawerWidthPx() + "px";
  picker.style.right = drawerWidthPx() + "px";
  if (companionId && !splitPicking) {
    // Companion on display: its header strip owns the top of
    // the right pane (Rust shrinks the webview by the same
    // 32px to make room), the picker hides.
    picker.hidden = true;
    bar.hidden = false;
    bar.style.left = rightLeft + "px";
    const s = svcById(companionId);
    const key = companionId + "|" + (s ? s.name : "");
    if (barRenderedKey !== key) { barRenderedKey = key; renderCompanionBar(); }
  } else {
    // No companion yet, or re-picking one: the picker fills
    // the right pane and the strip hides. The Batal footer
    // and the hint text only make sense in replace mode.
    bar.hidden = true;
    picker.hidden = false;
    picker.style.left = rightLeft + "px";
    el("splitPickerFoot").hidden = !splitPicking;
    el("splitPickerHint").textContent = splitPicking
      ? "Pilih layanan lain untuk mengganti pendamping di panel kanan. Batal (atau tombol Esc) menampilkan lagi pendamping yang sekarang."
      : "Layanan ini tampil di panel kanan, berdampingan dengan layanan utama. Matikan tampilan split dari tombol split di bar atas untuk menutup pemilih ini.";
  }
  // Grid 2x2 chrome (v0.1.2): horizontal divider + pane 3/4 bars.
  const grid = layoutMode === 4;
  const hd = el("gridDividerH");
  hd.hidden = !grid;
  const contentW = Math.max(0, window.innerWidth - sidebarW() - drawerWidthPx());
  const contentH = Math.max(0, window.innerHeight - 80);
  const topH = gridTopH(contentH, gridRatioY);
  if (grid) {
    hd.style.left = sidebarW() + "px"; hd.style.width = contentW + "px"; hd.style.top = (80 + topH) + "px";
    const rightW = Math.max(0, contentW - mainW - SPLIT_DIVIDER_W);
    for (const slot of [2, 3]) {
      const b = el("paneBar" + slot);
      b.hidden = false;
      b.style.top = (80 + topH + SPLIT_DIVIDER_W) + "px";
      b.style.left = (slot === 2 ? sidebarW() : rightLeft) + "px";
      b.style.width = (slot === 2 ? mainW : rightW) + "px";
      const sel = el("paneSelect" + slot);
      const cur = paneIds[slot] || "";
      const opts = ['<option value="">Pilih layanan…</option>'].concat(services.filter(x => !disabled.has(x.id)).map(x => '<option value="' + x.id + '">' + x.name.replace(/</g, "&lt;") + '</option>')).join("");
      if (sel.dataset.opts !== opts) { sel.innerHTML = opts; sel.dataset.opts = opts; }
      sel.value = cur;
      const dot = b.querySelector(".healthDot");
      dot.style.background = !cur ? "#A08A78" : crashedServices.has(cur) ? "#e5484d" : "#30a46c";
      b.title = !cur ? "Pane kosong" : crashedServices.has(cur) ? "Layanan error" : "Layanan sehat/terbuka";
    }
    // Companion picker/bar only owns top-right quadrant in grid.
    bar.style.width = rightW + "px";
    picker.style.bottom = "auto"; picker.style.height = topH + "px";
  } else {
    el("paneBar2").hidden = true; el("paneBar3").hidden = true;
    bar.style.width = ""; picker.style.height = ""; picker.style.bottom = "";
  }
}
// Paint the companion header strip: the companion service's
// small icon and name (same icon-building pattern as the
// picker tiles). Called by layoutSplitChrome only when the
// companion or its name changed.
function renderCompanionBar() {
  const s = svcById(companionId);
  const ic = el("companionIcon");
  ic.innerHTML = "";
  ic.style.background = "";
  el("companionName").textContent = s ? s.name : "";
  if (!s) return;
  if (s.img) {
    const im = document.createElement("img");
    im.className = "svcImg"; im.src = s.img; im.alt = "";
    const f = imgFilter(s); if (f) im.style.filter = f;
    im.onerror = () => { im.replaceWith(iconVisual(s, 13)); if (s.color) ic.style.background = s.color; };
    ic.appendChild(im);
  } else {
    if (s.color) ic.style.background = s.color;
    ic.appendChild(iconVisual(s, 13));
  }
}
function renderSplitPicker() {
  const grid = el("splitGrid");
  if (!grid) return;
  grid.innerHTML = "";
  for (const s of services) {
    if (s.id === activeId || disabled.has(s.id)) continue;
    const t = document.createElement("button");
    t.type = "button";
    t.className = "tile";
    t.title = "Jadikan " + s.name + " pendamping di panel kanan";
    const ic = document.createElement("span");
    ic.className = "tileIcon";
    if (s.img) {
      const im = document.createElement("img");
      im.className = "svcImg"; im.src = s.img; im.alt = "";
      const f = imgFilter(s); if (f) im.style.filter = f;
      im.onerror = () => { im.replaceWith(iconVisual(s, 28)); if (s.color) ic.style.background = s.color; };
      ic.appendChild(im);
    } else {
      if (s.color) ic.style.background = s.color;
      ic.appendChild(iconVisual(s, 28));
    }
    const nm = document.createElement("span");
    nm.className = "tileName"; nm.textContent = s.name;
    t.append(ic, nm);
    t.addEventListener("click", () => {
      // In replace mode, picking the service that already is
      // the companion changes nothing: it is the Batal path.
      if (splitPicking && s.id === companionId) { cancelSplitPick(); return; }
      setCompanion(s);
    });
    grid.appendChild(t);
  }
  if (!grid.children.length) {
    const d = document.createElement("div");
    d.className = "pickerEmpty";
    d.textContent = "Tidak ada layanan lain yang bisa jadi pendamping. Tambah layanan dulu lewat tombol + di sidebar.";
    grid.appendChild(d);
  }
}
async function enterSplit(restoreCompanion = true) {
  // Clean stale bottom panes even when entry is refused below
  // (no active service / gate closed): the choice must not sit
  // in storage waiting to be zoomed or restored later.
  await clearStaleGridPanes();
  if (!activeId || !splitGateOk || splitOn) return;
  if (layoutMode === 1) layoutMode = 2;
  splitOn = true;
  splitPicking = false;
  saveSplitPrefs();
  refreshSplitBtn();
  try { await invoke("split_enter", { ratio: splitRatio }); } catch { /* gate still rules in Rust */ }
  if (restoreCompanion && companionId) {
    const comp = svcById(companionId);
    if (comp && comp.id !== activeId && !disabled.has(comp.id)) {
      await setCompanion(comp);
    } else {
      companionId = null;
      saveSplitPrefs();
    }
  }
  // Boot restore of a persisted 4-pane layout: split_enter
  // alone only revives the companion (Rust starts at mode
  // 1/2, extra panes empty), so the bottom panes and the
  // grid mode itself must be pushed here too — otherwise the
  // chrome showed pane bars over two empty quadrants until
  // the user re-clicked mode 4.
  if (layoutMode === 4) {
    try { await invoke("layout_set_mode", { mode: 4, ratioX: splitRatio, ratioY: gridRatioY }); } catch {}
    for (const slot of [2, 3]) {
      const svc = svcById(paneIds[slot]);
      if (svc && !disabled.has(svc.id)) await setGridPane(slot, svc, false);
      else if (paneIds[slot]) { paneIds[slot] = null; saveSplitPrefs(); }
    }
  }
  // One shared zoom for every visible pane, aligned to the
  // main pane the top bar labels.
  await syncVisiblePaneZoom();
  layoutSplitChrome();
  if (!companionId) renderSplitPicker();
}
async function exitSplit() {
  if (!splitOn && layoutMode === 1) return;
  layoutMode = 1;
  splitOn = false;
  splitPicking = false;
  saveSplitPrefs();
  refreshSplitBtn();
  layoutSplitChrome();
  try { await invoke("split_exit"); } catch { /* nothing to undo */ }
}
async function setLayoutMode(mode) {
  await clearStaleGridPanes();
  if (mode === 1) { await exitSplit(); refreshSplitBtn(); return; }
  if (!activeId || !splitGateOk) { showToast("Layout 2/4 butuh layanan aktif dan layar lebar."); return; }
  const wasSplitOn = splitOn;
  layoutMode = mode;
  // enterSplit restores companion + grid panes itself when
  // split was off; only re-push the bottom panes when split
  // was already running (mode 2 -> 4, or re-clicking 4).
  if (!splitOn) { await enterSplit(); }
  splitOn = true;
  saveSplitPrefs(); refreshSplitBtn();
  try { await invoke("layout_set_mode", { mode, ratioX: splitRatio, ratioY: gridRatioY }); } catch {}
  if (mode === 4 && wasSplitOn) {
    for (const slot of [2, 3]) {
      const svc = svcById(paneIds[slot]);
      if (svc && !disabled.has(svc.id)) await setGridPane(slot, svc, false);
      else if (paneIds[slot]) { paneIds[slot] = null; saveSplitPrefs(); }
    }
  }
  // Entering (or re-entering) a multi-pane layout aligns
  // every visible pane to the main pane's zoom, so panes
  // never sit at different scales side by side.
  await syncVisiblePaneZoom();
  layoutSplitChrome();
}
async function setGridPane(slot, svc, save = true) {
  paneIds[slot] = svc ? svc.id : null;
  if (save) saveSplitPrefs();
  try {
    // A pane joining the grid adopts the shared zoom (the
    // main pane's scale), not whatever scale it last had on
    // its own; pushed before layout_set_pane so Rust stores
    // it and a freshly created webview opens already scaled.
    if (svc && !(await syncVisiblePaneZoom())) {
      await invoke("set_service_zoom", { id: svc.id, scale: zoomFor(svc.id) });
    }
    await invoke("layout_set_pane", { slot, id: svc ? svc.id : null, url: svc ? svc.url : null });
  } catch (err) { showToast(typeof err === "string" ? err : "Pane gagal dibuka."); }
  layoutSplitChrome();
  if (svc && !svc.permAsked) openPermDialog(svc);
}
// Pick a companion: its webview is created through the same
// path as a normal switch (own zoom pushed first, profile and
// permission handlers from Rust's create path), so the
// first-open permission ask (v0.8.8) fires for it too.
async function setCompanion(s) {
  // A choice ends any replace pick in progress (Rust's
  // split_set_companion resets its picking flag too): the old
  // companion is hidden by the layout, never closed, and the
  // new one takes the right pane under its header strip.
  splitPicking = false;
  companionId = s.id;
  saveSplitPrefs();
  try {
    // Same shared-zoom rule as a grid pane: the companion
    // joins at the main pane's scale. Pushed before
    // split_set_companion so a new webview is created at it.
    if (!(await syncVisiblePaneZoom())) {
      await invoke("set_service_zoom", { id: s.id, scale: zoomFor(s.id) });
    }
    await invoke("split_set_companion", { id: s.id, url: s.url });
  } catch {
    // Gagal: jangan tinggalkan pane kosong berheader nama
    // layanan dengan picker tersembunyi.
    companionId = null;
    saveSplitPrefs();
    showToast(s.name + " belum berhasil dibuka sebagai pendamping. Pilih lagi dari daftar.");
  }
  layoutSplitChrome();
  if (!s.permAsked) openPermDialog(s);
}
async function clearCompanion() {
  splitPicking = false;
  companionId = null;
  saveSplitPrefs();
  try { await invoke("split_set_companion", { id: null, url: null }); } catch { /* already gone */ }
  layoutSplitChrome();
  if (splitOn) renderSplitPicker();
}
// Reconcile Rust's split state with the split prefs an import
// (or an import rollback) just loaded into memory/storage.
// reloadSplitPrefs alone only moved the JS side: a companion
// or bottom pane the import changed, dropped (null), or
// re-URLed never reached Rust, so the old webview kept its
// slot (or the cleared slot stayed empty), and an imported
// layoutMode/splitOn change was never pushed at all. Push
// unconditionally instead of diffing against the pre-import
// state — re-pushing an unchanged pane is a no-op slot
// assignment in Rust, while a changed/absent/re-URLed one
// (its webview already closed by reloadImportedState) is
// created fresh at the imported URL.
async function reconcileImportedSplit() {
  splitPicking = false;
  // Bottom-pane choices whose service the import removed or
  // disabled are dropped from memory + storage first, so the
  // pushes below can only target live services.
  pruneStaleGridPanes();
  let comp = companionId ? svcById(companionId) : null;
  if (companionId && (!comp || disabled.has(comp.id) || comp.id === activeId)) {
    companionId = null;
    comp = null;
    try { localStorage.removeItem("lokana.splitCompanion"); } catch {}
    scheduleConfigSave();
  }
  const wantSplit = localStorage.getItem("lokana.splitOn") === "1" && !!activeId;
  if (!wantSplit || !splitGateOk) {
    // Split stays (or goes) off: empty every Rust slot so no
    // stale companion/bottom pane stays protected or
    // resurrects, but keep the stored choices (companionId,
    // paneIds, layoutMode, and a stored splitOn the gate or a
    // lost main service merely suspended) for re-entry.
    // saveSplitPrefs is deliberately not called: it would
    // rewrite the suspended splitOn/layoutMode preference.
    splitOn = false;
    try { await invoke("layout_set_mode", { mode: 1, ratioX: splitRatio, ratioY: gridRatioY }); } catch {}
    try { await invoke("split_set_companion", { id: null, url: null }); } catch {}
    for (const slot of [2, 3]) {
      try { await invoke("layout_set_pane", { slot, id: null, url: null }); } catch {}
    }
    refreshSplitBtn();
    layoutSplitChrome();
    return;
  }
  if (layoutMode < 2) layoutMode = 2;
  splitOn = true;
  saveSplitPrefs();
  try { await invoke("layout_set_mode", { mode: layoutMode, ratioX: splitRatio, ratioY: gridRatioY }); } catch {}
  // Companion changed, absent, or re-URLed: all three land
  // here — setCompanion (re)creates it at the imported URL,
  // absence clears the Rust slot so the picker owns the pane.
  if (comp) await setCompanion(comp);
  else {
    try { await invoke("split_set_companion", { id: null, url: null }); } catch {}
  }
  if (layoutMode === 4) {
    // Both bottom slots, including a null choice: the old
    // Rust slot must not outlive an imported empty pane.
    for (const slot of [2, 3]) {
      const svc = svcById(paneIds[slot]);
      await setGridPane(slot, svc && !disabled.has(svc.id) ? svc : null, false);
    }
  } else {
    // Mode 2: bottom panes are not on screen, so their Rust
    // slots are emptied (an imported 4 -> 2 must not leave
    // the old grid panes parked in extra_panes) while the
    // paneIds choices stay stored for a return to mode 4,
    // which re-pushes them in setLayoutMode. setGridPane is
    // not used here: it would either create hidden webviews
    // or null the stored choice.
    for (const slot of [2, 3]) {
      try { await invoke("layout_set_pane", { slot, id: null, url: null }); } catch {}
    }
  }
  refreshSplitBtn();
  layoutSplitChrome();
  if (!companionId) renderSplitPicker();
}
// "Ganti" on the companion header strip (v0.9.1): re-open the
// picker in the right pane to choose a different companion.
// The current companion is PARKED by Rust (split_set_picking),
// never closed, so cancelling brings the exact same view
// back; choosing another service replaces it via setCompanion.
async function startReplacePick() {
  if (!splitOn || !companionId || splitPicking) return;
  splitPicking = true;
  renderSplitPicker();
  layoutSplitChrome();
  try { await invoke("split_set_picking", { picking: true }); } catch { /* companion stays shown */ }
}
// Batal / Esc in replace mode: close the picker and show the
// same companion again under its strip.
async function cancelSplitPick() {
  if (!splitPicking) return;
  splitPicking = false;
  layoutSplitChrome();
  try { await invoke("split_set_picking", { picking: false }); } catch { /* already restored */ }
}

// Top-bar bell (v0.8.5): a second door to the same per-service
// notification setting as the edit dialog. The icon mirrors the
// ACTIVE service's effective mode — plain bell for "allow", a
// dimmed bell for "default", a slashed bell for "deny" — and the
// click opens the small anchored menu (notifMenu) with the three
// choices. refreshNotifBtn() runs at the end of every render(),
// which covers service switches, edit-dialog saves, deletion /
// disabling of the active service, config import and startup.
const NOTIF_LABELS = { allow: "Diizinkan", default: "Ikuti bawaan", deny: "Ditolak" };
function bellSvg(mode) {
  return msIcon(mode === "deny" ? "notifications_off" : "notifications");
}
function refreshNotifBtn() {
  const btn = el("notifBtn");
  const s = svcById(activeId);
  if (!s) { btn.hidden = true; return; }
  const mode = notifModeOf(s);
  btn.hidden = false;
  btn.innerHTML = bellSvg(mode);
  btn.classList.toggle("notifDim", mode === "default");
  btn.title = "Notifikasi: " + NOTIF_LABELS[mode] + " — klik untuk mengubah";
}

// One-time migrations for services stored by older versions: adopt
// the catalog colour when missing, adopt the real brand logo (or the
// catalog glyph) when the service's URL matches a catalog entry and
// the user has not customised the icon, and — since v0.8.0 dropped
// emoji icons — turn a stored emoji icon on a brand-less service
// into the name's initials (brand services render their logo anyway
// and are left untouched).
(function migrate() {
  let changed = false;
  for (const s of services) {
    const cat = CATALOG.find(c => hostOf(c.url) === hostOf(s.url));
    if (cat && !s.color) { s.color = cat.color; changed = true; }
    if (cat && cat.slug && !s.brand && !s.img && !s.glyph) { s.brand = cat.slug; changed = true; }
    if (cat && cat.glyph && !s.brand && !s.img && !s.glyph) { s.glyph = cat.glyph; changed = true; }
    if (!s.brand && s.icon && /[^\x00-\x7F]/.test(s.icon)) { s.icon = s.name.slice(0, 2); changed = true; }
  }
  if (changed) store.save(services);
})();

// Panels (service picker / right-click menu / icon changer)
//
// Service webviews are NATIVE controls layered on top of this UI webview,
// so any panel rendered here would sit *behind* e.g. the WhatsApp webview
// and look like the button does nothing. While a panel is open we ask Rust
// to hide the service webviews (hide, not destroy: sessions stay alive).
const pickerPanel = el("pickerPanel");
const ctxPanel = el("ctxPanel");
const editPanel = el("editPanel");
const confirmPanel = el("confirmPanel");
const settingsPanel = el("settingsPanel");
const dlPanel = el("dlPanel");
const inboxPanel = el("inboxPanel");
const agentPanel = el("agentPanel");
const excelPanel = el("excelPanel");
// The inbox drawer's ⋯ menu is NOT in allPanels on purpose:
// like the Kelola group menu, it opens over its (already open)
// parent panel and is shown / hidden by hand (hideInboxMenu),
// so the panel machinery never tears the drawer down under it.
const inboxMenu = el("inboxMenu");
// Same for the downloads drawer's ⋯ menu (v0.14.0).
const dlMenu = el("dlMenu");
const agentMenu = el("agentMenu");
const updatePanel = el("updatePanel");
const quickPanel = el("quickPanel");
const groupPanel = el("groupPanel");
const notifMenu = el("notifMenu");
const muteMenu = el("muteMenu");
const permPanel = el("permPanel");
const groupNamePanel = el("groupNamePanel");
// The Kelola group context menu is NOT in allPanels on purpose:
// it opens over the (already open) Kelola panel and is shown /
// hidden by hand (see openGroupMenu), so the panel machinery
// never tears Kelola down underneath it.
const groupMenu = el("groupMenu");
const parkedPanel = el("parkedPanel");
// Modal panels only (v0.19.0): the two drawers left this list
// when the notification panel learned to pin — a pinned panel
// coexists with the services and is suspended under modals
// instead of being closed by them. The drawer state machine
// below owns dlPanel / inboxPanel; openPanel / closePanels
// own everything in this list. The Agent drawer is a modal
// member here on purpose: opening it suspends a pinned
// notification panel under the modal (drawerHiddenByModal)
// and closePanels brings the pin back, so the pin geometry
// and state machine stay upstream-owned.
const allPanels = [pickerPanel, ctxPanel, editPanel, confirmPanel, settingsPanel, updatePanel, quickPanel, groupPanel, notifMenu, muteMenu, permPanel, groupNamePanel, parkedPanel];
let excelMainOpen = false;
let ctxService = null;

let lastFocus = null;
// Panels leave through a short exit beat (v0.8.6): closePanels()
// marks the open panel .closing for ~110ms before [hidden] lands,
// so exits are faster than entrances instead of an instant vanish.
// panelSeq invalidates a pending close whenever a newer open or
// close takes over mid-beat, so the timeout can never hide a panel
// that was just (re)opened.
let panelSeq = 0;
// True while a modal owns the screen (v0.19.2): the drawer
// strip flag sent to Rust is frozen for the whole modal, so
// geometry cannot change under the parked panes. A strip
// change the modal itself caused (a temporary drawer it
// closed) is synced on close, while the panes are still
// parked, before they move back.
let modalOpen = false;
async function openPanel(panel) {
  // Seq diambil SEBELUM await pertama: close/open yang lebih
  // baru selama await wajib menang, panel lama tidak boleh
  // bangkit lagi sesudahnya (race openPanel/closePanels).
  // App lock (v0.15.0): while locked, NO panel may open — not
  // Settings, not the drawers, not the update prompt (it is
  // deferred until unlock). closePanels stays usable: locking
  // itself closes whatever is open. Cek lock SEBELUM seq supaya
  // open yang ditolak tidak membatalkan close yang berjalan.
  if (appLocked) return;
  const seq = ++panelSeq;
  if (typeof xlEmbedHideNow === "function" && panel.classList.contains("picker")) await xlEmbedHideNow();
  if (seq !== panelSeq || appLocked) return;
  // The first-open permission dialog saves on ANY way out
  // (v0.8.8): if another panel takes over while it is up, its
  // current choices land first. savePermChoices is defined with
  // the dialog further down; it no-ops when no dialog is pending.
  if (panel !== permPanel) savePermChoices();
  hideGroupMenu();
  hideInboxMenu();
  hideDlMenu();
  hideAgentMenu();
  lastFocus = document.activeElement;
  for (const p of allPanels) { p.hidden = true; p.classList.remove("closing"); }
  // R32: every panel just hid, so both top-bar menus are closed.
  el("muteBtn").setAttribute("aria-expanded", "false");
  el("notifBtn").setAttribute("aria-expanded", "false");
  el("agentBtn").setAttribute("aria-expanded", panel === agentPanel ? "true" : "false");
  paintExcelMainState();
  // Only the modal popups (picker / Kelola / right-click menu,
  // class "picker") get the dimmed backdrop.
  el("scrim").hidden = !panel.classList.contains("picker");
  // A modal suspends the drawer (v0.19.0): a temporary drawer
  // ends here as it always did, but a pinned notification
  // panel only hides and comes back when the modal closes.
  // Downloads over the pin collapse back to the pin first, so
  // what returns is the notifications, not the downloads.
  // The one exception is a confirm dialog opened FROM the
  // drawer (clear-all notifications): drawerReturn remembers
  // the drawer state to hand back on cancel.
  if (drawerState === "downloadsOverPin") drawerState = "inboxPinned";
  if (drawerState === "inboxPinned" || drawerReturn) {
    drawerHiddenByModal = true;
    paintDrawer();
  } else if (drawerState !== "closed") {
    drawerState = "closed";
    paintDrawer();
  }
  modalOpen = true;
  await syncDrawerStrip();
  if (seq !== panelSeq) return; // close/open lebih baru mengambil alih
  // Park the panes shown off-screen at their final size
  // (v0.19.2), never hide: the old hide/show cycle painted
  // a black first frame and reflowed the page on close.
  await invoke("set_services_parked", { parked: true }).catch(() => {});
  if (seq !== panelSeq) {
    // Close yang menang bisa sudah unpark sebelum park ini
    // mendarat: jangan tinggalkan layanan parkir tanpa modal.
    if (!appLocked && allPanels.every(p => p.hidden)
      && (!excelMainOpen || waExcelSplitOn())) {
      await invoke("set_services_parked", { parked: false }).catch(() => {});
    }
    return;
  }
  panel.hidden = false;
  paintLoadBars();
  const f = panel.querySelector("input:not([type='file']), button:not([disabled])");
  if (f) f.focus();
}

async function closePanels() {
  // Same save-on-any-exit rule as openPanel: Escape, outside
  // clicks and service switches all funnel through here.
  savePermChoices();
  hideGroupMenu();
  hideInboxMenu();
  hideDlMenu();
  hideAgentMenu();
  // R32: the top-bar menus close through here too (Esc, outside
  // click, toggle-off).
  el("muteBtn").setAttribute("aria-expanded", "false");
  el("notifBtn").setAttribute("aria-expanded", "false");
  el("agentBtn").setAttribute("aria-expanded", "false");
  const open = allPanels.filter(p => !p.hidden);
  if (open.includes(settingsPanel)) el("manageFilter").value = "";
  const seq = ++panelSeq;
  if (open.length) {
    for (const p of open) p.classList.add("closing");
    const reduced = prefersReducedMotion();
    await new Promise(r => setTimeout(r, reduced ? 0 : 115));
    if (seq !== panelSeq) return; // a newer open/close took over
    for (const p of open) { p.hidden = true; p.classList.remove("closing"); }
  }
  el("scrim").hidden = true;
  // The modal is gone: a suspended pinned panel (or a drawer
  // a confirm dialog promised to return to) comes back
  // (v0.19.0). drawerReturn only ever names a drawer state;
  // the confirm paths clear it when they take another route.
  const wasSuspended = drawerHiddenByModal;
  if (drawerReturn && drawerState === "closed") {
    drawerState = drawerReturn;
    drawerReturn = null;
  }
  drawerHiddenByModal = false;
  modalOpen = false;
  paintDrawer();
  // Sync any strip change the modal caused while the panes
  // are still parked, so a resize lands off-screen, then
  // move the panes back (v0.19.2).
  await syncDrawerStrip();
  if (seq !== panelSeq) return; // panel baru terbuka: jangan unpark di bawah modal
  if (wasSuspended) inboxBecameVisible();
  // While the app is locked (v0.15.0) the services stay hidden
  // no matter which close path ran — the lock screen owns the
  // window until unlockApp restores them, and locking clears
  // the modal park in Rust, so there is nothing to restore.
  if (!appLocked && (!excelMainOpen || waExcelSplitOn())) await invoke("set_services_parked", { parked: false }).catch(() => {});
  if (waExcelSplitOn() && typeof xlEmbedSync === "function") xlEmbedSync(false);
  paintLoadBars();
  if (lastFocus && document.contains(lastFocus) && !lastFocus.closest("[hidden]")) lastFocus.focus();
}

// ------------------------------------------------------------------
// Drawer state machine (v0.19.0): the notification panel can
// pin open beside the services; downloads stay temporary and
// swap over the pin. States and suspension rules are declared
// with the split geometry above. Every transition funnels
// through paintDrawer + syncDrawerStrip, so the HTML panel,
// the Rust drawer flag, the split chrome and the crash panel
// can never disagree about whether the strip is taken.
let drawerSeq = 0;
let drawerStripSent = false;
function drawerVisible() {
  // The HTML panel on screen: strip taken and not suspended
  // under a modal (v0.19.2). Watermark and paint logic ask
  // this; geometry asks drawerStripOccupied().
  return drawerStripOccupied() && !drawerHiddenByModal;
}
// v0.3.23-2 self-heal geometri: suspensi modal tidak boleh
// hidup lebih lama dari modalnya. Screenshot PC pengguna: strip
// kanan dicadangkan (Excel menyusut, area gelap kosong) tapi
// panel AI tidak tampil — flag suspensi nyangkut sesudah modal
// tutup adalah jalur yang menghasilkan persis keadaan itu.
// Bila tidak ada modal nyata terbuka, suspensi dibersihkan.
function healDrawerSuspension() {
  if (drawerHiddenByModal && !modalOpen && allPanels.every(p => p.hidden)) {
    drawerHiddenByModal = false;
    return true;
  }
  return false;
}
function paintDrawer() {
  healDrawerSuspension();
  const vis = drawerVisible();
  const showInbox = vis && (drawerState === "inbox" || drawerState === "inboxPinned");
  const showDl = vis && (drawerState === "downloads" || drawerState === "downloadsOverPin");
  const showCopilot = vis && (drawerState === "muse" || drawerState === "museOverPin");
  agentPanel.hidden = !showCopilot;
  el("agentBtn").setAttribute("aria-expanded", showCopilot ? "true" : "false");
  // v0.3.8 ikon Muse sidebar kiri = toggle side-panel kanan.
  el("aiBurgerBtn")?.setAttribute("aria-expanded", showCopilot ? "true" : "false");
  // Panel ditutup saat login terbuka: webview login ikut tutup,
  // tidak yatim melayang di atas pane.
  if (!showCopilot && window.__museLoginOpen) window.__museLoginHide?.();
  if (!showInbox) hideInboxMenu();
  if (!showDl) hideDlMenu();
  inboxPanel.hidden = !showInbox;
  dlPanel.hidden = !showDl;
  const pinBtn = el("inboxPinBtn");
  pinBtn.classList.toggle("on", inboxPinnedPref);
  pinBtn.setAttribute("aria-pressed", inboxPinnedPref ? "true" : "false");
  pinBtn.title = inboxPinnedPref ? "Lepas pin panel notifikasi" : "Pin panel notifikasi";
  pinBtn.setAttribute("aria-label", pinBtn.title);
  el("inboxBtn").setAttribute("aria-expanded", showInbox ? "true" : "false");
  el("dlBtn").setAttribute("aria-expanded", showDl ? "true" : "false");
}
async function syncDrawerStrip() {
  const occupied = drawerStripOccupied();
  document.body.classList.toggle("drawerOccupied", occupied);
  // Frozen while a modal owns the screen (v0.19.2): the Rust
  // flag keeps the pre-modal geometry until closePanels
  // syncs the final state with the panes still parked.
  if (!modalOpen && (occupied !== drawerStripSent || occupied)) {
    drawerStripSent = occupied;
    await invoke("set_drawer_open", { open: occupied, width: drawerWidthPx() }).catch(() => {});
  }
  layoutSplitChrome();
  paintCrashPanel();
  paintLoadBars();
  // v0.3.5: panel Muse open/closed -> Excel refits remaining pane
  if (typeof xlEmbedSync === "function") { xlEmbedSync(false); setTimeout(() => xlEmbedSync(false), 200); }
}
// Show a drawer state. `animate` is false for content swaps
// (notifications <-> downloads over the pin) and for panels
// returning from suspension, so the slide-in never replays
// when only the content changed. Focus moves only when the
// user explicitly opened or pinned (opts.focus).
// The inbox just became visible after being swapped away or
// suspended: entries that arrived meanwhile are unread, so
// snapshot them for their dots, then move the watermark —
// visible means read, exactly as opening the drawer always
// meant. Defined here, used by every return path.
function inboxBecameVisible() {
  if (!drawerVisible()) return;
  if (drawerState !== "inbox" && drawerState !== "inboxPinned") return;
  inboxUnreadSnapshot = new Set(inboxAllItems().filter(x => x.at_ms > inboxSeenAt).map(inboxKey));
  renderInbox();
  { const all = inboxAllItems(); if (all.length) inboxSeenAt = Math.max(inboxSeenAt, all[0].at_ms); }
  saveInboxSeenAt();
  renderInboxBadge(false);
}
async function showDrawer(state, opts) {
  // No lock guard here: boot and import set the state while
  // locked and paintDrawer keeps it behind the lock screen;
  // the user-facing openers are unreachable while locked.
  const prevState = drawerState;
  drawerSeq++;
  drawerClosing = false;
  inboxPanel.classList.remove("closing");
  dlPanel.classList.remove("closing");
  agentPanel.classList.remove("closing");
  const swap = drawerStripOccupied();
  drawerState = state;
  // A modal already up (import landing under Settings, the
  // first-run picker at boot) keeps the drawer suspended
  // until it closes; showDrawer never lifts a modal.
  drawerHiddenByModal = allPanels.some(p => !p.hidden);
  const panel = (state === "downloads" || state === "downloadsOverPin") ? dlPanel : (state === "muse" || state === "museOverPin") ? agentPanel : inboxPanel;
  panel.classList.toggle("noDrawerAnim", swap || !!(opts && opts.noAnim));
  paintDrawer();
  await syncDrawerStrip();
  if (prevState === "downloadsOverPin" && state === "inboxPinned") inboxBecameVisible();
  if (opts && opts.focus) {
    const f = panel === agentPanel ? agentInput : el(panel === dlPanel ? "dlMenuBtn" : "inboxMenuBtn");
    if (f) f.focus();
  }
}
// Close the drawer for good (temporary drawer dismissed, or
// the pin released through inboxBtn / the X button). The exit
// beat keeps the strip taken until the panel has slid out, so
// the expanding service cannot cover it mid-slide — the same
// order the old panel machinery used.
async function closeDrawer() {
  hideInboxMenu();
  hideDlMenu();
  if (drawerState === "closed" && !drawerClosing) { paintDrawer(); return; }
  const panel = !agentPanel.hidden ? agentPanel : (!inboxPanel.hidden ? inboxPanel : (!dlPanel.hidden ? dlPanel : null));
  const seq = ++drawerSeq;
  drawerState = "closed";
  drawerReturn = null;
  if (panel) {
    drawerClosing = true;
    panel.classList.add("closing");
    const reduced = prefersReducedMotion();
    await new Promise(r => setTimeout(r, reduced ? 0 : 115));
    if (seq !== drawerSeq) return; // reopened mid-beat
    panel.hidden = true;
    panel.classList.remove("closing");
    drawerClosing = false;
  }
  paintDrawer();
  await syncDrawerStrip();
}
// Persist the pin preference (sodium.inboxPinned rides
// CFG_KEYS, so it survives the config mirror, export and
// import; only the exact value "1" means pinned).
function saveInboxPinnedPref() {
  if (inboxPinnedPref) localStorage.setItem("lokana.inboxPinned", "1");
  else localStorage.removeItem("lokana.inboxPinned");
  scheduleConfigSave();
}
// Re-read the preference after the config mirror or an import
// replaced localStorage, and put the drawer where the new
// preference says — without stealing focus. Called once boot
// restore finished, and after an import's modal has closed.
async function applyInboxPinnedPref() {
  inboxPinnedPref = localStorage.getItem("lokana.inboxPinned") === "1";
  if (!drawerBootReady) { paintDrawer(); return; }
  if (inboxPinnedPref) {
    if (drawerState === "closed" || drawerState === "inbox" || drawerState === "downloads") {
      inboxUnreadSnapshot = new Set(inboxAllItems().filter(x => x.at_ms > inboxSeenAt).map(inboxKey));
      renderInbox();
      await showDrawer("inboxPinned", { noAnim: true });
      if (drawerVisible()) {
        { const all = inboxAllItems(); if (all.length) inboxSeenAt = Math.max(inboxSeenAt, all[0].at_ms); }
        saveInboxSeenAt();
        renderInboxBadge(false);
      }
    } else {
      paintDrawer();
      await syncDrawerStrip();
    }
  } else if (drawerState === "inboxPinned" || drawerState === "downloadsOverPin") {
    await closeDrawer();
  } else {
    paintDrawer();
    await syncDrawerStrip();
  }
}
// An outside press (UI click outside the drawer, or a press on
// the service page reported through page-pointer): downloads
// over the pin fall back to the pinned notifications, a
// temporary drawer closes, the pinned panel itself ignores
// it. Sidebar presses are judged by the caller: they are
// switch commands, but they still collapse downloads-over-pin.
function drawerOutsidePress() {
  if (drawerState === "downloadsOverPin" || drawerState === "museOverPin") {
    showDrawer("inboxPinned", { noAnim: true });
  } else if (drawerState === "inbox" || drawerState === "downloads" || drawerState === "muse") {
    closeDrawer();
  }
}

// Dismissing the quick switcher WITHOUT choosing (Escape /
// outside click) hands keyboard focus back to the active
// service webview (v0.16.7): while the palette is up, the UI
// webview holds the OS focus, and focus() inside this page
// cannot move it across native webview controls — Rust has
// to set_focus the service again, the mirror image of the
// global-shortcut handler focusing the UI on the way in.
// Choosing a row never lands here: activateQuick and the
// quick actions close the palette themselves, and the switch
// they run focuses the target service. If another panel took
// over during the exit beat, focus stays where it is.
async function dismissQuickSwitch() {
  await closePanels();
  if (allPanels.every(p => p.hidden)) {
    invoke("focus_active_service").catch(() => {});
  }
}

// Clicking outside an open panel (welcome area, top bar) closes it.
// Sidebar clicks are excluded: they run their own open/switch logic.
// Two implicit-dismiss guards: a dirty edit draft asks before it is
// thrown away, and clicking outside the discard confirmation itself
// counts as cancelling it (back to the edit dialog).
document.addEventListener("click", (e) => {
  // The Kelola group menu floats over the Kelola panel: a click
  // anywhere else closes the menu first, and a click that stays
  // inside Kelola goes no further.
  const path = e.composedPath ? e.composedPath() : [e.target];
  // The inbox ⋯ menu floats over the drawer: a click anywhere
  // outside the menu (and not on its own button, which toggles
  // it) dismisses the menu only — the drawer itself is judged
  // by the panel logic below.
  if (!inboxMenu.hidden && !path.includes(inboxMenu) && !path.includes(el("inboxMenuBtn"))) hideInboxMenu();
  // The downloads drawer's ⋯ menu gets the same treatment.
  if (!dlMenu.hidden && !path.includes(dlMenu) && !path.includes(el("dlMenuBtn"))) hideDlMenu();
  if (!agentMenu.hidden && !path.includes(agentMenu) && !path.includes(el("agentMenuBtn"))) hideAgentMenu();
  if (!groupMenu.hidden) {
    if (path.includes(groupMenu)) return;
    hideGroupMenu();
    if (path.includes(settingsPanel)) return;
  }
  // A Kelola drag in flight owns the pointer (captured by the
  // grip, inside the panel): no outside-click dismissal may
  // fire until the drop lands (review point, v0.12.0).
  if (mgDrag) return;
  const open = allPanels.find(p => !p.hidden);
  if (open) {
    // Use composedPath: a handler may detach e.target mid-click.
    if (path.includes(open)) return;
    if (path.some(n => n && n.id === "sidebar")) return;
    if (open === confirmPanel && confirmReturnTo) { cancelConfirm(); return; }
    if (open === editPanel && editIsDirty()) { confirmDiscardEdit(); return; }
    // R34: an outside click on a typed group name asks first.
    if (open === groupNamePanel && groupNameIsDirty()) { askDiscardGroupName(); return; }
    if (open === settingsPanel && settingsReturnEditId) { closeSettingsOrReturn(); return; }
    if (open === quickPanel) { dismissQuickSwitch(); return; }
    closePanels();
    return;
  }
  // No modal: judge the drawer (v0.19.0). Clicks inside the
  // drawer (download actions included) and on its two top-bar
  // toggle buttons are the drawer's own business. A sidebar
  // click is a switch command: it collapses downloads-over-pin
  // back to the pin but never dismisses the pin itself, and a
  // temporary drawer is left to switchTo. Anything else is an
  // outside press.
  if (drawerState === "closed") return;
  if (path.includes(inboxPanel) || path.includes(dlPanel) || path.includes(agentPanel)) return;
  if (path.includes(el("inboxBtn")) || path.includes(el("dlBtn")) || path.includes(el("agentBtn")) || path.includes(el("aiBurgerBtn"))) return;
  if (path.some(n => n && n.id === "sidebar")) {
    if (drawerState === "downloadsOverPin") showDrawer("inboxPinned", { noAnim: true });
    return;
  }
  drawerOutsidePress();
});

// Read a user-picked icon image (.jpg/.jpeg/.png/.ico) and return a data
// URL small enough to keep in localStorage. Raster images are downscaled
// to a 96x96 square (cover-crop) as PNG; .ico files are stored as-is
// (they are already tiny icon containers, and canvas cannot reliably
// decode them) with a size cap.
function processIconFile(file) {
  return new Promise((resolve, reject) => {
    const name = (file.name || "").toLowerCase();
    const isIco = name.endsWith(".ico") || file.type.includes("icon");
    const reader = new FileReader();
    reader.onload = () => {
      const dataUrl = reader.result;
      if (isIco) {
        if (dataUrl.length > 700 * 1024) return reject(new Error("File .ico kegedean (maks ~500 KB)."));
        return resolve(dataUrl);
      }
      const img = new Image();
      img.onload = () => {
        const c = document.createElement("canvas");
        c.width = 96; c.height = 96;
        const ctx = c.getContext("2d");
        const side = Math.min(img.width, img.height);
        ctx.drawImage(img, (img.width - side) / 2, (img.height - side) / 2, side, side, 0, 0, 96, 96);
        resolve(c.toDataURL("image/png"));
      };
      img.onerror = () => reject(new Error("Gambar nggak bisa dibaca."));
      img.src = dataUrl;
    };
    reader.onerror = () => reject(new Error("File nggak bisa dibaca."));
    reader.readAsDataURL(file);
  });
}

// Sidebar
// The visual for a service without an uploaded image. Precedence:
// an explicitly chosen glyph wins over the brand logo, which wins
// over the text icon (initials). Explicit choices in the edit dialog
// clear the fields they override, so this order can never resurrect
// a logo the user replaced (the pre-v0.8.0 bug: typed text never
// showed for brand services). Uploaded images always win: render()
// handles them before calling this.
function glyphSvg(key, px, col) {
  return '<svg viewBox="0 -960 960 960" width="' + px + '" height="' + px + '" fill="' + col + '" aria-hidden="true">' + GLYPHS[key] + "</svg>";
}

// CSS filter for an uploaded icon image with a hue shift (0 = none).
function imgFilter(s) {
  return s && s.hue ? "hue-rotate(" + s.hue + "deg)" : "";
}

// A colour that is not a plain hex value must never reach an
// innerHTML string: iconVisual splices the colour into an SVG
// fill attribute, so a crafted value (e.g. from an imported
// config) could break out of the attribute and inject markup
// (review finding, v0.12.0). Anything else falls back.
function safeColor(c, fallback) {
  return /^#[0-9a-fA-F]{3,8}$/.test(c || "") ? c : fallback;
}

function iconVisual(s, px, onDarkChrome) {
  // Chrome gelap hangat (redesign v0.3.19-7): di sidebar ikon duduk
  // di chip warna brand 28px dengan glyph putih optik sama; di tile
  // berwarna lain (picker/parked) glyph putih tetap. Warna ikon
  // custom non-putih dihormati di luar sidebar.
  const col = onDarkChrome ? "#ffffff"
    : safeColor(s.iconColor, "#ffffff");
  const sp = document.createElement("span");
  if (onDarkChrome) {
    sp.classList.add("svcIconChip");
    sp.style.background = safeColor(s.color, "#2A251F");
    // Layanan Muse dibedakan huruf awal namanya, bukan ikon
    // gelembung generik yang sama untuk semua akun.
    if (hostOf(s.url) === "muse.ai") {
      sp.classList.add("txtIcon");
      sp.style.color = "#ffffff";
      sp.textContent = String(s.name || "M").trim().charAt(0).toUpperCase() || "M";
      return sp;
    }
  }
  if (s.glyph && GLYPHS[s.glyph]) {
    sp.className = "svgIcon";
    sp.innerHTML = glyphSvg(s.glyph, px, col);
  } else if (s.brand && ICON_PATHS[s.brand]) {
    sp.className = "svgIcon";
    sp.innerHTML = '<svg viewBox="0 0 24 24" width="' + px + '" height="' + px + '" fill="' + col + '" aria-hidden="true"><path d="' + ICON_PATHS[s.brand] + '"/></svg>';
  } else {
    sp.className = "txtIcon";
    sp.style.color = col;
    sp.textContent = s.icon || s.name.slice(0, 2);
  }
  return sp;
}

// True for the YouTube service (and any custom service on a YouTube
// host): those get the extra "Adblock YouTube" menu item / dialog
// button, and their webviews get the adblock script injected.
function isYouTubeService(s) {
  const h = hostOf(s.url);
  return h === "youtube.com" || h.endsWith(".youtube.com");
}

// The right-click menu is a panel like the others: opening it
// hides the service webviews; it shows as a centred modal.
let ctxFromParked = false;
async function openCtx(s, fromParked) {
  ctxService = s;
  ctxFromParked = !!fromParked;
  el("ctxTitle").textContent = s.name;
  el("ctxPin").textContent = pinned.has(s.id) ? "Unpin" : "Pin (tetap hidup buat notif)";
  el("ctxDisable").textContent = disabled.has(s.id) ? "Aktifkan lagi" : "Nonaktifkan (matikan total sementara)";
  // "Buka di panel kanan" only makes sense for a service that
  // can actually open and is not already one of the two panes,
  // and only while the split gate passes (the button that
  // reveals the feature is hidden otherwise). With split
  // already on, choosing it for another service REPLACES the
  // current companion (v0.9.1) — the click handler below goes
  // through setCompanion, which swaps the right pane without
  // closing the old companion's webview.
  el("ctxSplit").hidden = !splitGateOk || disabled.has(s.id) || s.id === activeId || (splitOn && s.id === companionId);
  el("ctxAdblock").hidden = !isYouTubeService(s);
  await openPanel(ctxPanel);
  el("ctxPin").focus();
}

// Unread badge pop (v0.8.6): a CSS transition, not a keyframe, so
// a burst of count changes retargets mid-flight instead of
// restarting. The class is added, held briefly, then removed; a
// repeat pop restarts from the current scale via a forced reflow.
function popBadge(bd) {
  bd.classList.remove("pop");
  void bd.offsetWidth;
  bd.classList.add("pop");
  clearTimeout(bd._popTimer);
  bd._popTimer = setTimeout(() => bd.classList.remove("pop"), 180);
}

// The two service lists (v0.19.0): the main rail holds every
// enabled service in stored order; disabled services park in
// the grid behind the button at the rail's foot. The stored
// array order never changes for display, and Ctrl+Tab /
// Ctrl+1..9 follow the rail list.
function railServices() {
  return services.filter(s => !disabled.has(s.id));
}
function parkedServices() {
  return services.filter(s => disabled.has(s.id));
}

// Local badge update for one service tile (v0.8.6): an unread
// change touches only that tile's badge instead of re-rendering
// the whole sidebar. A parked disabled service has no tile
// and never shows unread (v0.19.0), so its count is dropped
// here instead of forcing a render.
function updateBadge(id, popped) {
  if (disabled.has(id)) return;
  const btn = nav.querySelector('.svc[data-svc="' + id + '"]');
  if (!btn) { render(); return; }
  let bd = btn.querySelector(".badge");
  // Mode Senyap (v0.13.0): hidden while silence is effective
  // (the count in the unread map is untouched).
  const n = muteOnNow() ? 0 : (unread.get(id) || 0);
  if (!n) {
    if (bd) bd.remove();
    return;
  }
  if (!bd) {
    bd = document.createElement("span");
    bd.className = "badge";
    btn.appendChild(bd);
  }
  bd.textContent = n > 99 ? "99+" : String(n);
  if (popped) popBadge(bd);
  if (id === popId) popId = null;
}


// Drag-and-drop urutan sidebar (v0.3.19-20): seret baris layanan
// ke posisi baru, urutan array services tersimpan persis seperti
// Kelola. Klik biasa tetap switch (ambang 7px), scroll tetap
// jalan sebelum ambang, Alt+Panah atas/bawah untuk keyboard.
function moveServiceInList(list, id, targetId, after) {
  const from = list.findIndex(x => x.id === id);
  const to = list.findIndex(x => x.id === targetId);
  if (from < 0 || to < 0 || id === targetId) return list.slice();
  const out = list.slice();
  const [item] = out.splice(from, 1);
  let insert = out.findIndex(x => x.id === targetId);
  if (after) insert += 1;
  out.splice(insert, 0, item);
  return out;
}
let sidebarDragSuppressClick = 0;
function commitSidebarOrder(id, targetId, after, targetGroup) {
  const item = svcById(id), target = svcById(targetId);
  if (!item || !target || id === targetId) return false;
  services = moveServiceInList(services, id, targetId, after);
  // Menyeberang grup berarti ikut grup tujuan; tanpa ini header
  // grup lama muncul lagi di tengah dan urutan terlihat acak.
  const g = targetGroup !== undefined ? targetGroup : groupOf(target);
  if (g) item.group = g; else delete item.group;
  store.save(services);
  render();
  const btn = nav.querySelector('.svc[data-svc="' + id + '"]');
  if (btn) btn.focus({ preventScroll: true });
  return true;
}
function moveSidebarServiceBy(id, dir) {
  const rail = railServices();
  const i = rail.findIndex(x => x.id === id);
  const j = i + dir;
  if (i < 0 || j < 0 || j >= rail.length) return false;
  return commitSidebarOrder(id, rail[j].id, dir > 0);
}
function attachSidebarDrag(b, s) {
  b.setAttribute("aria-keyshortcuts", "Alt+ArrowUp Alt+ArrowDown");
  b.title += " — seret untuk mengatur urutan, Alt+Panah untuk pindah";
  b.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || e.pointerType === "touch") return;
    const startY = e.clientY, startScroll = nav.scrollTop;
    let dragging = false, cancelled = false, target = null, after = false, targetGroup;
    const clearMarks = () => nav.querySelectorAll(".dropBefore,.dropAfter").forEach(x => x.classList.remove("dropBefore", "dropAfter"));
    const onMove = (ev) => {
      if (!dragging && Math.abs(ev.clientY - startY) < 7) return;
      if (!dragging) {
        dragging = true;
        b.classList.add("dragging");
        nav.classList.add("dragging");
        try { b.setPointerCapture(ev.pointerId); } catch (_) {}
      }
      ev.preventDefault();
      b.style.transform = "translateY(" + (ev.clientY - startY - (nav.scrollTop - startScroll)) + "px)";
      const navRect = nav.getBoundingClientRect();
      if (ev.clientY < navRect.top + 36) nav.scrollTop -= 12;
      else if (ev.clientY > navRect.bottom - 36) nav.scrollTop += 12;
      clearMarks(); target = null; targetGroup = undefined;
      for (const child of nav.children) {
        if (child === b) continue;
        const r = child.getBoundingClientRect();
        if (ev.clientY < r.top || ev.clientY > r.bottom) continue;
        if (child.classList.contains("svc") && child.dataset.svc) {
          target = child.dataset.svc;
          after = ev.clientY > r.top + r.height / 2;
          child.classList.add(after ? "dropAfter" : "dropBefore");
        } else if (child.classList.contains("grpHead") && child.dataset.group) {
          const first = railServices().find(x => groupOf(x) === child.dataset.group && x.id !== s.id);
          if (first) { target = first.id; after = false; targetGroup = child.dataset.group; child.classList.add("dropAfter"); }
        }
        break;
      }
    };
    const onKey = (ev) => { if (ev.key === "Escape" && dragging) { cancelled = true; onUp(ev); } };
    const onUp = (ev) => {
      b.removeEventListener("pointermove", onMove);
      b.removeEventListener("pointerup", onUp);
      b.removeEventListener("pointercancel", onUp);
      document.removeEventListener("keydown", onKey, true);
      if (!dragging) return;
      sidebarDragSuppressClick = Date.now();
      b.classList.remove("dragging");
      nav.classList.remove("dragging");
      b.style.transform = "";
      clearMarks();
      if (target && !cancelled) commitSidebarOrder(s.id, target, after, targetGroup);
      else render();
    };
    b.addEventListener("pointermove", onMove);
    b.addEventListener("pointerup", onUp);
    b.addEventListener("pointercancel", onUp);
    document.addEventListener("keydown", onKey, true);
  });
}

function render() {
  syncWelcome();
  document.body.classList.toggle("showNames", showNames);
  // Render-on-change (v0.1.3): skip the rail rebuild when
  // nothing it paints has changed; tail painters still run.
  const railSig = renderSig([
    showNames, iconSize, activeId, companionId, splitOn, muteOnNow(),
    [...pinned].sort().join(","), [...disabled].sort().join(","),
    [...unread.entries()].map(([k, v]) => k + ":" + v).join(","),
    [...crashedServices.keys()].sort().join(","),
    [...collapsedGroups].sort().join(","),
    services.map(x => [x.id, x.name, x.img || "", x.color || "", groupOf(x) || "", x.glyph || "", x.icon || "", x.hue || 0, x.url || "", x.brand || "", x.iconColor || ""].join("|")).join(";"),
  ]);
  if (!panelChanged("rail", railSig) && nav.children.length) {
    positionPill(false);
    refreshNotifBtn();
    refreshSplitBtn();
    paintNavButtons();
    paintCrashPanel();
    barRenderedKey = null;
    layoutSplitChrome();
    updateSvcFades();
    paintParkedBtn();
    paintLoadBars();
    return;
  }
  // Keep the rail's scroll position across the rebuild below:
  // innerHTML wipes the scroll offset, and without this a user
  // scrolled to the bottom is yanked back to the top on every
  // switch, rename or group move.
  const savedScrollTop = nav.scrollTop;
  nav.innerHTML = "";
  let prevGroup = null;
  // Only enabled services ride the rail (v0.19.0); disabled
  // ones park behind the foot button. Separators are computed
  // from the visible neighbours, so a group whose members all
  // parked leaves no orphan hairline behind.
  for (const s of railServices()) {
    // Group separator: a hairline between two neighbours whose
    // groups differ (when at least one of them is grouped). The
    // divider that introduces a named group carries the group:
    // right-clicking it offers "Mulai kelompok".
    const g = groupOf(s);
    if (g !== prevGroup && (g || prevGroup)) {
      const sep = document.createElement("div");
      sep.className = "svcSep grpHead" + (g ? "" : " grpSepPlain");
      if (g) {
        sep.dataset.group = g;
        sep.innerHTML = msIcon(collapsedGroups.has(g) ? "chevron_right" : "expand_more", "msIcon msIconSm grpChev"); sep.append(document.createTextNode(g));
        sep.title = "Kelompok " + g + " — klik buka/tutup, klik kanan menu";
        sep.setAttribute("aria-label", sep.title);
        sep.addEventListener("click", () => {
          if (collapsedGroups.has(g)) collapsedGroups.delete(g); else collapsedGroups.add(g);
          try { localStorage.setItem("lokana.collapsedGroups", JSON.stringify([...collapsedGroups])); } catch (_) {}
          render();
        });
        sep.addEventListener("contextmenu", (e) => {
          e.preventDefault();
          openGroupPanel(g);
        });
        // Keyboard alternative to the right-click above: the
        // separator is focusable and Enter/Space (or the context
        // menu keys) opens the same group panel.
        sep.tabIndex = 0;
        sep.setAttribute("role", "button");
        sep.addEventListener("keydown", (e) => {
          if (e.key === "Enter" || e.key === " " || e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
            e.preventDefault();
            openGroupPanel(g);
          }
        });
      }
      nav.appendChild(sep);
    }
    prevGroup = g;
    if (g && collapsedGroups.has(g) && s.id !== activeId) continue;
    const b = document.createElement("button");
    b.className = "svc" + (s.id === activeId ? " active" : "");
    b.dataset.svc = s.id;
    b.title = s.name + (pinned.has(s.id) ? " (pinned - tetap hidup)" : "") + (crashedServices.has(s.id) ? " (error, klik untuk memulihkan)" : (s.id === activeId || s.id === companionId ? " (aktif)" : " (belum dibuka)"));
    b.setAttribute("aria-label", b.title);
    if (s.img) {
      const im = document.createElement("img");
      im.className = "svcImg"; im.src = s.img; im.alt = "";
      const f = imgFilter(s); if (f) im.style.filter = f;
      // A remote favicon URL can fail to load (offline, site gone):
      // fall back to the text/brand icon instead of a broken image.
      im.onerror = () => {
        im.replaceWith(iconVisual(s, svcGlyphPx(), true));
        if (s.color) b.style.background = s.color;
      };
      b.appendChild(im);
    } else {
      b.appendChild(iconVisual(s, svcGlyphPx(), true));
    }
    if (pinned.has(s.id)) {
      const p = document.createElement("span"); p.className = "pin"; b.appendChild(p);
    }
    if (!showNames && hostOf(s.url) === "muse.ai" && services.filter(x => hostOf(x.url) === "muse.ai").length > 1) {
      const tag = document.createElement("span"); tag.className = "svcTag";
      tag.textContent = String(s.name || "Muse").trim().split(/\s+/)[0].slice(0, 7);
      b.appendChild(tag);
    }
    if (showNames) {
      const nm = document.createElement("span");
      nm.className = "svcName";
      nm.textContent = s.name;
      nm.title = s.name;
      nm.dir = "auto";
      b.appendChild(nm);
    }
    const health = document.createElement("span");
    const healthState = crashedServices.has(s.id) ? "bad" : (s.id === activeId || s.id === companionId || pinned.has(s.id) ? "ok" : "idle");
    health.className = "healthDot " + healthState;
    health.title = healthState === "bad" ? "Error — klik untuk memulihkan" : healthState === "ok" ? "Aktif / sehat" : "Belum dibuka / parked";
    health.setAttribute("aria-hidden", "true");
    b.appendChild(health);
    const n = unread.get(s.id);
    if (n && !muteOnNow()) {
      const bd = document.createElement("span");
      bd.className = "badge";
      bd.textContent = n > 99 ? "99+" : String(n);
      b.appendChild(bd);
      if (s.id === popId) popBadge(bd);
    }
    attachSidebarDrag(b, s);
    b.addEventListener("click", () => { if (Date.now() - sidebarDragSuppressClick > 250) switchTo(s); });
    b.addEventListener("contextmenu", async (e) => {
      e.preventDefault();
      await openCtx(s);
    });
    b.addEventListener("keydown", async (e) => {
      if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
        e.preventDefault();
        moveSidebarServiceBy(s.id, e.key === "ArrowUp" ? -1 : 1);
      } else if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
        e.preventDefault();
        await openCtx(s);
      }
    });
    nav.appendChild(b);
  }
  popId = null;
  if (typeof renderTabs === "function") renderTabs();
  // Restore the scroll position saved above, before the pill
  // measures the active tile (its rect depends on the scroll).
  nav.scrollTop = savedScrollTop;
  positionPill(false);
  refreshNotifBtn();
  refreshSplitBtn();
  paintNavButtons();
  paintCrashPanel();
  if (splitOn && !companionId) renderSplitPicker();
  // Force the companion strip to repaint below: a rename or
  // icon edit must reach it even though the companion id did
  // not change.
  barRenderedKey = null;
  layoutSplitChrome();
  updateSvcFades();
  paintParkedBtn();
  if (!parkedPanel.hidden) renderParkedGrid();
  paintLoadBars();
  panelSigCommit("rail", railSig);
}

// Parked disabled services (v0.19.0): one button at the foot
// of the rail, above Tambah, opens a modal grid of every
// disabled service — modal because an HTML panel cannot float
// over a native service webview. The button only exists while
// something is parked; the grid still answers honestly if it
// empties while open (activation, deletion, import).
function paintParkedBtn() {
  const btn = el("parkedBtn");
  const n = parkedServices().length;
  btn.hidden = n === 0;
  el("parkedCount").textContent = n > 99 ? "99+" : String(n);
  btn.title = "Layanan nonaktif (" + n + ")";
  btn.setAttribute("aria-label", "Buka layanan nonaktif, " + n + " layanan");
}
// Parked sections keep the stored service order. A new
// section starts whenever the group changes, so interleaved
// groups stay where the user put them instead of being sorted
// for display. Pure apart from groupOf, so the logic test can
// cover the sectioning.
function parkedSections(parked) {
  const sections = [];
  for (const s of parked) {
    const g = groupOf(s);
    const last = sections[sections.length - 1];
    if (!last || last.group !== g) sections.push({ group: g, services: [s] });
    else last.services.push(s);
  }
  return sections;
}
function renderParkedGrid() {
  const grid = el("parkedGrid");
  grid.innerHTML = "";
  const parked = parkedServices();
  if (!parked.length) {
    const d = document.createElement("div");
    d.className = "parkedEmpty";
    d.textContent = "Tidak ada layanan nonaktif. Semua layanan tampil di sidebar. Nonaktifkan layanan dari klik kanan ikonnya atau dari Pengaturan, nanti ikonnya parkir di sini.";
    grid.appendChild(d);
    return;
  }
  const hasNamedGroup = parked.some(s => groupOf(s));
  for (const section of parkedSections(parked)) {
    const wrap = document.createElement("section");
    wrap.className = "parkedSection";
    // "LAINNYA" only labels the ungrouped run of a mixed
    // panel; an all-ungrouped panel needs no heading at all.
    if (section.group || hasNamedGroup) {
      const h = document.createElement("h3");
      h.className = "parkedGroupHead";
      h.textContent = section.group || "Lainnya";
      h.dir = "auto";
      wrap.appendChild(h);
    }
    const list = document.createElement("ul");
    list.className = "parkedGrid";
    for (const s of section.services) {
      const card = document.createElement("li");
      card.className = "parkedCard";
      const t = document.createElement("button");
      t.type = "button";
      t.className = "parkedMain";
      t.title = "Aktifkan dan buka " + s.name;
      t.setAttribute("aria-label", t.title);
      const ic = document.createElement("span");
      ic.className = "parkedIcon";
      ic.setAttribute("aria-hidden", "true");
      if (s.img) {
        const im = document.createElement("img");
        im.className = "parkedIconImg";
        im.src = s.img; im.alt = "";
        const f = imgFilter(s); if (f) im.style.filter = f;
        im.onerror = () => { im.replaceWith(iconVisual(s, 20)); if (s.color) ic.style.background = s.color; };
        ic.appendChild(im);
      } else {
        ic.appendChild(iconVisual(s, 20));
        if (s.color) ic.style.background = s.color;
      }
      const nm = document.createElement("span");
      nm.className = "parkedName";
      nm.textContent = s.name;
      nm.title = s.name;
      nm.dir = "auto";
      const on = document.createElement("span");
      on.className = "parkedActivate";
      on.textContent = "Aktifkan";
      // No unread badge and no pin dot here: a parked service
      // is not running, and its pin only matters again once it
      // is back on the rail.
      t.append(ic, nm, on);
      t.addEventListener("click", async () => {
        await setServiceDisabled(s, false);
        await closePanels();
        switchTo(s);
      });
      const more = document.createElement("button");
      more.type = "button";
      more.className = "parkedMore";
      more.innerHTML = msIcon("more_horiz");
      more.title = "Pilihan lain untuk " + s.name;
      more.setAttribute("aria-label", more.title);
      more.addEventListener("click", async () => {
        await openCtx(s, true);
      });
      const openMenu = async (e) => {
        e.preventDefault();
        await openCtx(s, true);
      };
      card.addEventListener("contextmenu", openMenu);
      t.addEventListener("keydown", async (e) => {
        if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) await openMenu(e);
      });
      card.append(t, more);
      list.appendChild(card);
    }
    wrap.appendChild(list);
    grid.appendChild(wrap);
  }
}
async function openParked() {
  renderParkedGrid();
  await openPanel(parkedPanel);
  const first = parkedPanel.querySelector(".parkedMain") || el("parkedDone");
  if (first) first.focus();
}
el("parkedBtn").addEventListener("click", openParked);
el("parkedClose").addEventListener("click", closePanels);
el("parkedDone").addEventListener("click", closePanels);

// Discord-style active indicator: a small accent pill at the left
// edge of the rail that slides to the active service icon.
const pillEl = el("activePill");
let pillShown = false;
function positionPill(instant) {
  const _pill = el("activePill"); if (!_pill || _pill.offsetParent === null) return;
  const active = nav.querySelector(".svc.active");
  if (!active) { pillEl.hidden = true; pillShown = false; return; }
  const sb = el("sidebar").getBoundingClientRect();
  const r = active.getBoundingClientRect();
  const y = r.top - sb.top + (r.height - 24) / 2;
  pillEl.hidden = false;
  if (instant || !pillShown) {
    pillEl.style.transition = "none";
    pillEl.style.transform = "translateY(" + y + "px)";
    pillEl.getBoundingClientRect();
    pillEl.style.transition = "";
  } else {
    pillEl.style.transform = "translateY(" + y + "px)";
  }
  pillShown = true;
}
// Sidebar scroll cue (v0.17.3, Opsi B): a fade at the bottom of the
// rail while more services sit below the fold, and at the top once
// scrolled down. The fades are pointer-events:none, so tiles stay
// clickable through them. The 1px slack absorbs sub-pixel rounding.
function updateSvcFades() {
  const canScroll = nav.scrollHeight > nav.clientHeight + 1;
  svcFadeTop.hidden = !canScroll || nav.scrollTop <= 1;
  svcFadeBottom.hidden = !canScroll || nav.scrollTop + nav.clientHeight >= nav.scrollHeight - 1;
}
nav.addEventListener("scroll", () => { positionPill(true); updateSvcFades(); });
onResizeCoalesced("rail", () => { positionPill(true); updateSvcFades(); });

// Session usage order for the command palette's "Terakhir
// dipakai" (v0.16.0): service ids, most recent first, kept
// in memory only — the persisted sodium.lastActive written
// alongside every call below seeds it across restarts (the
// boot restore switches to that service first).
let recentUse = [];
function noteRecentUse(id) {
  recentUse = [id, ...recentUse.filter(x => x !== id)].slice(0, 12);
}

// Switch attempt counter: every switchTo call takes the next
// number, and a failed attempt only surfaces the welcome
// screen + error when its number is still the newest — a
// slow failure from an earlier tap must not cover the service
// the user has already moved on to (the visible half of the
// lifecycle race the Rust mutex now prevents at the source).
let switchSeq = 0;
// v0.3.19-16: welcome HANYA saat belum ada layanan aktif dan
// Excel tidak terbuka. Satu sumber kebenaran: activeId +
// excelMainOpen. Jalur mana pun (switch gagal, evict, tutup
// tab, config reload) tidak boleh menampilkan welcome di atas
// layanan yang tab/sidebar-nya aktif (bug PC 28 Des).
function syncWelcome() {
  const show = !activeId && !excelMainOpen;
  el("welcome").style.display = show ? "" : "none";
  if (!show && !excelMainOpen) {
    const svc = svcById(activeId);
    if (svc) el("activeName").textContent = svc.name;
  }
}
function showServiceLoading(name){const n=el("serviceLoading");if(!n)return;n.querySelector("strong").textContent="Membuka "+name+"…";n.hidden=false;}
function hideServiceLoading(){const n=el("serviceLoading");if(n)n.hidden=true;}

// Keep the active tile visible in the rail (v0.17.3): switching
// from the keyboard, the palette or a group to a service below
// the fold scrolls the rail to it. Instant (behavior "auto"),
// so reduced-motion stays safe; "nearest" only scrolls when
// the tile is actually out of view.
function scrollActiveTileIntoView() {
  const active = nav.querySelector(".svc.active");
  if (active) active.scrollIntoView({ block: "nearest", behavior: "auto" });
}

let switchChain = Promise.resolve();
function switchTo(s) {
  // Serial: klik cepat WA->Gmail tidak boleh selesai terbalik
  // (pane terlihat Gmail, tab aktif WA, atau sebaliknya).
  const run = switchChain.then(() => switchToInner(s));
  switchChain = run.catch(() => {});
  return run;
}
async function switchToInner(s) {
  // Revalidasi SESUDAH antrean switchChain: layanan bisa sudah
  // dihapus/dinonaktifkan, atau aplikasi terkunci, selagi klik
  // ini mengantre di belakang switch sebelumnya. Objek segar
  // dari daftar dipakai (URL/nama bisa berubah), bukan snapshot
  // basi dari klik lama.
  const fresh = svcById(s && s.id);
  if (!fresh || disabled.has(fresh.id) || appLocked) return;
  s = fresh;
  closedTabs.delete(s.id);
  const mySwitch = ++switchSeq;
  if (linkPopupOpen) await closeLinkPopup();
  // Switching away would close the panels: a dirty edit draft
  // asks first instead of being discarded silently.
  if (editIsDirty()) { confirmDiscardEdit(() => switchTo(s)); return; }
  if (allPanels.some(p => !p.hidden)) await closePanels();
  // Split WA+Excel: pindah ke WA sendiri mempertahankan split
  // (Excel tetap separuh kanan); pindah ke layanan lain keluar
  // split dulu, kalau tidak pane layanan tinggal separuh lebar
  // dan flag Rust WA_EXCEL_SPLIT bocor selamanya.
  // Transisi masuk split (setWaExcelSplitInner): Excel belum
  // terbuka dan switch ke WA adalah bagian dari masuk split,
  // bukan keluar split — jangan batalkan split yang baru mulai.
  const waSplitEntering = document.body.classList.contains("waExcelSplitEntering");
  const waSplitKeep = waExcelSplitOn() && (excelMainOpen || waSplitEntering) && (/whatsapp/i.test(s.name) || /whatsapp/i.test(s.url || ""));
  if (waExcelSplitOn() && !waSplitKeep && typeof clearWaExcelSplit === "function") await clearWaExcelSplit();
  if (excelMainOpen && !waSplitKeep) await hideExcelMain(false);
  // Drawer on a switch (v0.19.0): a temporary drawer closes
  // as it always did; downloads over the pin collapse back to
  // the pinned notifications; the pinned panel itself stays
  // put across switches, Ctrl+Tab included.
  if (drawerState === "inbox" || drawerState === "downloads" || drawerState === "muse") await closeDrawer();
  else if (drawerState === "downloadsOverPin" || drawerState === "museOverPin") await showDrawer("inboxPinned", { noAnim: true });
  // Split view: "switching" to the service that is currently
  // the companion swaps the two panes instead of switching —
  // the companion becomes the main service and the main becomes
  // the companion. Both webviews already exist, so this goes
  // through split_swap, never switch_service (which would park
  // the old main and collapse the pair onto one service).
  if (splitOn && companionId && activeId && s.id === companionId && s.id !== activeId) {
    const prevMainId = activeId;
    try { await invoke("split_swap"); } catch { return; }
    splitPicking = false;
    companionId = prevMainId;
    saveSplitPrefs();
    activeId = s.id;
    localStorage.setItem("lokana.lastActive", s.id); scheduleConfigSave();
    noteRecentUse(s.id);
    el("activeName").textContent = s.name;
    render();
    scrollActiveTileIntoView(); positionPill(true);
    // Both panes already share one scale; re-sync anyway so
    // any drift (e.g. an imported zoom map) heals on swap.
    await syncVisiblePaneZoom();
    showZoom();
    invoke("service_nav_state", { id: s.id }).catch(() => {});
    return;
  }
  // Switching the main pane inside a 2/4 layout: the shared
  // scale belongs to the layout, so capture it before
  // activeId moves — the incoming service joins at that
  // scale instead of jumping the whole grid to its own.
  const sharedZoom = (splitOn && layoutMode >= 2 && activeId && activeId !== s.id)
    ? zoomFor(activeId) : null;
  activeId = s.id; render();
  scrollActiveTileIntoView(); positionPill(true);
  localStorage.setItem("lokana.lastActive", s.id); scheduleConfigSave();
  noteRecentUse(s.id);
  el("activeName").textContent = s.name;
  syncWelcome();
  showServiceLoading(s.name);
  let openedOk = false;
  try {
    // Push the zoom first: Rust stores it and applies it
    // when the webview is created (or right away if it
    // already exists). Inside a multi-pane layout that is
    // the layout's shared scale, persisted for this service
    // too; in single mode it is the service's own zoom.
    if (sharedZoom !== null) {
      zoomByService[s.id] = sharedZoom;
      localStorage.setItem("lokana.zoomByService", JSON.stringify(zoomByService));
      scheduleConfigSave();
    }
    await invoke("set_service_zoom", { id: s.id, scale: sharedZoom !== null ? sharedZoom : zoomFor(s.id) });
    try {
      await invoke("switch_service", { id: s.id, url: s.url });
    } catch (firstErr) {
      // Sekali coba lagi: webview bisa sedang dibuat/dievict
      // saat klik pertama. Tab aktif tidak boleh berakhir di
      // welcome hanya karena satu invoke gagal sesaat.
      await new Promise(r => setTimeout(r, 350));
      // Retry batal bila modal terbuka / terkunci / layanan
      // hilang-nonaktif selama menunggu: unpark+switch ulang
      // di bawah modal/layar kunci tidak boleh terjadi.
      if (mySwitch !== switchSeq || appLocked
        || allPanels.some(p => !p.hidden)
        || !svcById(s.id) || disabled.has(s.id)) throw firstErr;
      await invoke("set_services_parked", { parked: false }).catch(() => {});
      await invoke("switch_service", { id: s.id, url: s.url });
    }
    syncWelcome();
    showZoom();
    invoke("service_nav_state", { id: s.id }).catch(() => {});
    // v0.3.19-7: alive_services tidak lagi diinvoke di jalur
    // switch hanya untuk console.log — satu IPC + await lebih
    // sedikit tiap pindah layanan (state/cache tidak berubah).
    el("ramNote").textContent = "";
    el("ramNote").classList.remove("error");
    openedOk = true;
    hideServiceLoading();
    if (waSplitKeep) {
      await invoke("set_services_parked", { parked: false }).catch(() => {});
      if (typeof xlEmbedSync === "function") xlEmbedSync(false);
      renderTabs();
    }
  } catch (err) {
    hideServiceLoading();
    if (mySwitch === switchSeq) {
      // Welcome tidak dipakai sebagai pengganti diam-diam:
      // tab tetap aktif, error tampil sebagai toast yang
      // terlihat, sesi login tidak dihapus.
      syncWelcome();
      showToast(s.name + " belum berhasil dimuat. Klik tabnya lagi untuk mencoba. Sesi login Anda tidak dihapus.");
      el("ramNote").textContent = "Gagal membuka " + s.name + ": " + err;
      el("ramNote").classList.add("error");
    }
  }
  // First-open permission ask (v0.8.8): a service that has never
  // been asked gets the one-time dialog now that it is open. This
  // also covers every pre-v0.8.8 service on its first open after
  // the update — none of them carries permAsked yet.
  if (openedOk && !s.permAsked) openPermDialog(s);
}

// Service picker (first run + "+" button)
const grid = el("pickerGrid");
const searchInput = el("pickerSearch");

// How many instances of a catalog service already exist (the first
// add, plus numbered copies for other accounts).
function instanceCount(cat) {
  return services.filter(s =>
    (cat.slug && s.brand === cat.slug) || hostOf(s.url) === hostOf(cat.url)
  ).length;
}

// Add one instance of a catalog service. The first keeps the catalog
// id and name; further instances (another account) get the smallest
// free number in the NAME: "WhatsApp 2", "WhatsApp 3", ... The id of
// a further instance is minted random (v0.16.6): numbering it from
// the name let a renamed-away "WhatsApp 2" hand its id to the next
// add, producing a duplicate. Each instance is its own service with
// its own empty profile folder, so logins never mix.
function addCatalogService(cat) {
  let id = cat.id;
  let name = cat.name;
  if (instanceCount(cat) > 0) {
    let n = 2;
    while (services.some(s => s.name === cat.name + " " + n)) n++;
    id = mintServiceId(cat.id + "-", new Set(services.map(s => s.id)));
    name = cat.name + " " + n;
  }
  const svc = { id, name, url: cat.url, icon: cat.name.slice(0, 2), color: cat.color, iconColor: "#ffffff" };
  if (cat.slug) svc.brand = cat.slug;
  if (cat.glyph) svc.glyph = cat.glyph;
  services.push(svc);
  store.save(services);
  render();
  markOnboarded();
  return instanceCount(cat);
}

function catalogAddedName(catName, count) {
  return count > 1 ? catName + " " + count : catName;
}

function renderPicker() {
  const q = searchInput.value.trim().toLowerCase();
  grid.innerHTML = "";
  for (const cat of CATALOG) {
    if (q && !cat.name.toLowerCase().includes(q)) continue;
    const t = document.createElement("button");
    t.type = "button";
    t.className = "tile";
    t.title = "Klik untuk menambah " + cat.name;
    const ic = document.createElement("span");
    ic.className = "tileIcon"; ic.style.background = cat.color;
    ic.appendChild(iconVisual({ brand: cat.slug, glyph: cat.glyph, icon: cat.name.slice(0, 2), name: cat.name, color: cat.color, iconColor: "#ffffff" }, 28));
    const nm = document.createElement("span");
    nm.className = "tileName"; nm.textContent = cat.name;
    t.append(ic, nm);
    const badge = document.createElement("span");
    badge.className = "tileBadge";
    const n0 = instanceCount(cat);
    badge.textContent = n0 ? "\u00d7" + n0 : "";
    badge.hidden = !n0;
    t.appendChild(badge);
    // Click = add right away; there is no select-then-confirm step.
    // Only this tile's badge is updated, the grid is not re-rendered,
    // so the panel stays open and the click target stays attached.
    t.addEventListener("click", () => {
      const n = addCatalogService(cat);
      badge.textContent = "\u00d7" + n;
      badge.hidden = false;
      // S16 (v0.17.2): say what was added — the panel stays
      // open for adding more, but the click is no longer silent.
      showToast(catalogAddedName(cat.name, n) + " ditambahkan.");
    });
    grid.appendChild(t);
  }
  if (!grid.children.length) {
    const d = document.createElement("div");
    d.className = "pickerEmpty";
    d.textContent = "Tidak ada layanan yang cocok dengan \"" + searchInput.value.trim() + "\". Coba kata lain, atau tambah lewat form custom URL di bawah.";
    grid.appendChild(d);
  }
}

function markOnboarded() { localStorage.setItem("lokana.onboarded", "1"); scheduleConfigSave(); }

async function openPicker() {
  searchInput.value = "";
  el("pickerSkip").textContent = localStorage.getItem("lokana.onboarded") ? "Tutup" : "Lewati";
  renderPicker();
  await openPanel(pickerPanel);
  searchInput.focus();
}

// Right-click menu actions: pin, disable, and the door to the
// Kelola panel.
el("ctxPin").addEventListener("click", async () => {
  if (!ctxService) return;
  togglePin(ctxService);
  // From the parked grid (v0.19.0), simple toggles hand the
  // user back to the grid they came from.
  if (ctxFromParked && parkedServices().length) { await openParked(); return; }
  await closePanels();
});
el("ctxSplit").addEventListener("click", async () => {
  if (!ctxService) return;
  const s = ctxService;
  await closePanels();
  // With no main service yet there is nothing to accompany:
  // the service simply becomes the main one.
  if (!activeId) { switchTo(s); return; }
  if (!splitOn) await enterSplit(false);
  // R36: the gate can still fail between menu and click — say
  // so instead of returning to the service without a word.
  if (!splitOn) { showToast("Tampilan split tidak tersedia di ukuran jendela ini."); return; } // the gate failed between menu and click
  if (companionId !== s.id) await setCompanion(s);
});
el("ctxDisable").addEventListener("click", async () => {
  if (!ctxService) return;
  await setServiceDisabled(ctxService, !disabled.has(ctxService.id));
  if (ctxFromParked && parkedServices().length) { await openParked(); return; }
  await closePanels();
});
el("ctxManage").addEventListener("click", async () => {
  await openManage();
});
el("ctxAdblock").addEventListener("click", async () => {
  await openSettings("adblock");
});

el("addBtn").addEventListener("click", openPicker);
searchInput.addEventListener("input", renderPicker);
el("pickerSkip").addEventListener("click", async () => { markOnboarded(); await closePanels(); });

// Custom-service icon choice: a glyph from the generic set, or an
// uploaded image; with neither, the service starts with its name's
// initials and (as before) a best-effort favicon fetch after adding.
let customImg = null;
let customGlyph = null;
function clearCustomImg() {
  customImg = null;
  el("cIconPreview").hidden = true;
  el("cIconPreview").removeAttribute("src");
}
function paintCustomGlyphs() {
  const box = el("customGlyphs");
  box.innerHTML = "";
  for (const key of Object.keys(GLYPHS)) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "glyphBtn" + (key === customGlyph ? " sel" : "");
    b.title = GLYPH_LABELS[key] || key;
    b.setAttribute("aria-label", b.title);
    b.innerHTML = glyphSvg(key, 20, "currentColor");
    b.addEventListener("click", () => {
      customGlyph = customGlyph === key ? null : key;
      if (customGlyph) clearCustomImg();
      paintCustomGlyphs();
    });
    box.appendChild(b);
  }
}
paintCustomGlyphs();
el("cUploadBtn").addEventListener("click", () => el("cIconFile").click());
el("cIconPreview").addEventListener("click", clearCustomImg);
// The preview image is a click target (click = discard the image),
// so it needs a keyboard path too: it carries tabindex/role in the
// markup, and Enter/Space do what a click does.
el("cIconPreview").addEventListener("keydown", (e) => {
  if (e.key === "Enter" || e.key === " ") {
    e.preventDefault();
    clearCustomImg();
  }
});
el("cIconFile").addEventListener("change", async (e) => {
  const f = e.target.files[0];
  e.target.value = "";
  if (!f) return;
  try {
    customImg = await processIconFile(f);
    customGlyph = null;
    paintCustomGlyphs();
    el("cIconPreview").src = customImg;
    el("cIconPreview").hidden = false;
  } catch { /* unreadable file: keep the glyph / initials icon */ }
});
el("cName").addEventListener("input", () => { el("customErr").hidden = true; });
el("cUrl").addEventListener("input", () => { el("customErr").hidden = true; el("customHttpWarn").hidden = !isInsecureUrl(el("cUrl").value); });
el("customAdd").addEventListener("click", async () => {
  const name = el("cName").value.trim();
  const rawUrl = el("cUrl").value.trim();
  // Empty name/URL used to stop silently; say what is missing,
  // inline, and focus the first invalid field.
  const cerr = el("customErr");
  if (!name) { cerr.textContent = "Nama layanan wajib diisi."; cerr.hidden = false; el("cName").focus(); return; }
  if (!rawUrl) { cerr.textContent = "URL layanan wajib diisi."; cerr.hidden = false; el("cUrl").focus(); return; }
  const checked = validateServiceUrl(rawUrl);
  if (!checked.ok) { cerr.textContent = checked.error; cerr.hidden = false; el("cUrl").focus(); return; }
  cerr.hidden = true;
  const url = checked.url;
  // Simpan (dipakai jalur langsung dan jalur konfirmasi HTTP):
  // duplikat tetap ditanya sekali, seperti sebelumnya.
  const save = async () => {
    const dup = serviceUrlInUse(checked.key, null);
    if (dup) {
      // Same URL, new service: usually a second account (fine),
      // sometimes a typo (not fine) — ask once, then proceed.
      openConfirm({
        title: "URL sudah dipakai",
        body: "URL ini sudah dipakai layanan \"" + dup.name + "\". Tambah sebagai layanan baru?",
        okLabel: "Tetap tambah",
        returnTo: pickerPanel,
        onOk: async () => { await addCustomService(name, url); },
      });
      return;
    }
    await addCustomService(name, url);
  };
  // Peringatan HTTP (v0.18.2): URL http:// (termasuk localhost)
  // tetap diizinkan, tapi minta konfirmasi sekali lagi sebelum simpan.
  if (isInsecureUrl(url)) {
    openConfirm({
      title: "Koneksi tidak aman",
      body: "Layanan ini memakai http://, bukan https:// — data yang dikirim bisa disadap di jaringan. Lanjutkan hanya bila kamu percaya jaringan ini.",
      okLabel: "Tetap tambah",
      returnTo: pickerPanel,
      onOk: save,
    });
    return;
  }
  await save();
});
async function addCustomService(name, url) {
  const id = mintServiceId(slugPrefix(name) + "-", new Set(services.map(s => s.id)));
  const svc = { id, name, url, icon: name.slice(0, 2) };
  if (customGlyph) svc.glyph = customGlyph;
  if (customImg) svc.img = customImg;
  services.push(svc);
  if (!customImg) fetchFaviconFor(svc);
  store.save(services); render();
  el("cName").value = ""; el("cUrl").value = "";
  el("customHttpWarn").hidden = true;
  customGlyph = null;
  paintCustomGlyphs();
  clearCustomImg();
  markOnboarded();
  await closePanels();
}

// Favicons for custom services, best effort in order: Google,
// DuckDuckGo, the site's own /favicon.ico. CORS-readable results
// are stored as data URLs (work offline); runs once, kept in svc.img.
function faviconSources(host) {
  return [
    "https://www.google.com/s2/favicons?domain=" + host + "&sz=128",
    "https://icons.duckduckgo.com/ip3/" + host + ".ico",
    "https://" + host + "/favicon.ico",
  ];
}
function faviconAsDataUrl(url) {
  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    const to = setTimeout(() => resolve(null), 6000);
    img.onload = () => {
      clearTimeout(to);
      try {
        const w = Math.min(64, img.naturalWidth || 64);
        const h = Math.min(64, img.naturalHeight || 64);
        const c = document.createElement("canvas");
        c.width = w; c.height = h;
        c.getContext("2d").drawImage(img, 0, 0, w, h);
        resolve(c.toDataURL("image/png"));
      } catch { resolve(null); }
    };
    img.onerror = () => { clearTimeout(to); resolve(null); };
    img.src = url;
  });
}
async function fetchFaviconFor(s) {
  if (s.img || s.brand) return;
  const host = hostOf(s.url);
  if (!host) return;
  for (const u of faviconSources(host)) {
    const d = await faviconAsDataUrl(u);
    if (d) { s.img = d; s.favicon = true; store.save(services); render(); return; }
  }
  s.img = faviconSources(host)[0];
  s.favicon = true;
  store.save(services); render();
}

// Service actions, shared by the right-click menu (quick actions) and
// the Kelola layanan panel (full management, v0.4.0).
function togglePin(s) {
  const nowPinned = !pinned.has(s.id);
  if (nowPinned) pinned.add(s.id); else pinned.delete(s.id);
  store.savePinned(pinned);
  invoke("set_pinned", { id: s.id, pinned: nowPinned });
  render();
}

// Disable = destroy the webview completely (RAM freed, nothing runs),
// but keep the profile folder: cookies/session survive on disk, so
// re-enabling never asks for a new login. That is why this uses
// close_webview, NOT close_service — close_service deletes the profile
// folder (the v0.8.7 bug: disabling WhatsApp wiped its login, so it
// asked for a QR scan again on re-enable).
async function setServiceDisabled(s, off) {
  const id = s.id;
  if (!off) {
    disabled.delete(id);
  } else {
    // Split view edge cases (v0.9.0): disabling the companion
    // empties its slot (the picker returns if split is still
    // on); disabling the main service collapses split entirely
    // (the companion is parked by split_exit, never closed).
    if (splitOn && companionId === id) await clearCompanion();
    else if (splitOn && activeId === id) await exitSplit();
    disabled.add(id);
    crashedServices.delete(id);
    await invoke("close_webview", { id });
    // A disabled service cannot stay a grid bottom pane: drop
    // the paneIds choice + Rust slot so the shared zoom stops
    // persisting/invoking for it and mode 4 does not restore it.
    await clearStaleGridPanes();
    if (activeId === id) {
      activeId = null;
      if (localStorage.getItem("lokana.lastActive") === id) localStorage.removeItem("lokana.lastActive"); scheduleConfigSave();
      el("activeName").textContent = "Lokana";
      syncWelcome();
      showZoom();
    }
  }
  store.saveDisabled(disabled);
  render();
}

// Duplicate with a fresh, empty profile: same URL, icon and colours,
// next free number in the name ("WhatsApp 2", "WhatsApp 3", ...). No
// session or cookie is copied, so the copy is a clean sign-in for a
// different account. Pin and disabled state are per-service and are
// not inherited: the new id is in neither set. The copy is inserted
// right under the source, so its group stays one block.
function duplicateService(srcSvc) {
  const base = srcSvc.name.replace(/\s+\d+$/, "");
  let n = 2;
  while (services.some(s => s.name === base + " " + n)) n++;
  const copy = { ...srcSvc, id: mintServiceId(srcSvc.id.slice(0, 55) + "-d", new Set(services.map(s => s.id))), name: base + " " + n };
  // The copy is a fresh service: it has not been asked about
  // permissions yet, so the first-open dialog appears for it too
  // (its inherited notif/media values become the dialog's initial
  // choices).
  delete copy.permAsked;
  // The copy goes right under the source, so the group stays one
  // block (v0.17.1: push to the end used to split the group in two).
  const idx = services.indexOf(srcSvc);
  services.splice(idx === -1 ? services.length : idx + 1, 0, copy);
  store.save(services);
  pushNotifPolicy(copy);
  pushMediaPolicy(copy);
  render();
  return copy;
}

// Delete removes the service from the list; its profile folder stays
// on disk either way, so re-adding it later restores the login.
// (close_webview, not close_service: the latter deletes the profile —
// see the v0.8.7 note in setServiceDisabled.)
async function deleteService(id) {
  // Same split edge cases as disabling: a deleted companion
  // empties the slot; a deleted main service collapses split.
  if (splitOn && companionId === id) await clearCompanion();
  else if (splitOn && activeId === id) await exitSplit();
  services = services.filter(x => x.id !== id);
  store.save(services);
  // Same for a deleted bottom-pane service (see disable above).
  await clearStaleGridPanes();
  if (pinned.has(id)) { pinned.delete(id); store.savePinned(pinned); invoke("set_pinned", { id, pinned: false }); }
  if (disabled.has(id)) { disabled.delete(id); store.saveDisabled(disabled); }
  crashedServices.delete(id);
  if (activeId === id) {
    activeId = null;
    el("activeName").textContent = "Lokana";
    syncWelcome();
  }
  if (localStorage.getItem("lokana.lastActive") === id) localStorage.removeItem("lokana.lastActive"); scheduleConfigSave();
  await invoke("close_webview", { id });
  render();
}

// ------------------------------------------------------------------
// Edit dialog (v0.8.0): one centred dialog per service, in the spirit
// of Firefox/Zen container settings — name, URL, group, the icon
// editor, tile/logo colours, pin & disable switches, duplicate.
// The old standalone icon panel is gone: icon editing lives here.
//
// The icon editor works on a draft (mode + glyph + text + image +
// hue + colours) with a live preview; nothing lands until Simpan.
// Modes: "brand" (catalog logo), "glyph" (generic SVG), "text"
// (1-2 initials), "image" (uploaded image / favicon, with a hue
// slider). Saving a non-brand mode clears the fields it overrides,
// so an explicit user choice always wins over the brand logo.
const COLOR_SWATCHES = ["#ffffff", "#e8eaf0", "#9aa3b5", "#14161a", "#38BDF8", "#1faa55", "#229ed9", "#1877f2", "#5865f2", "#c13584", "#e60023", "#ee4d2d", "#ff4500", "#42b549", "#611f69", "#b20710"];
let editId = null;
let editDraft = null;
// Snapshot of the whole edit form (fields + icon draft) taken
// when the dialog opens. Implicit dismissals — outside click,
// Escape, switching service — compare against it and ask before
// discarding unsaved changes; the explicit Batal button and a
// successful Simpan never ask.
let editSnapshot = null;
function editFormState() {
  if (!editDraft) return "";
  return JSON.stringify({
    name: el("editName").value,
    url: el("editUrl").value,
    group: el("editGroup").value,
    pin: el("editPin").checked,
    disabled: el("editDisabled").checked,
    notif: el("editNotif").value,
    media: el("editMedia").value,
    draft: editDraft,
  });
}
function editIsDirty() {
  return !!(editId && editDraft && editSnapshot !== null && editFormState() !== editSnapshot);
}

function catalogFor(s) {
  return CATALOG.find(c => hostOf(c.url) === hostOf(s.url)) || null;
}

function refreshGroupDatalist() {
  const dl = el("groupNames");
  dl.innerHTML = "";
  // The persistent group list (which already unions in every
  // service-derived group) plus any straggler, sorted.
  const all = [...groups];
  for (const s of services) {
    const g = groupOf(s);
    if (g && !all.some(x => sameGroupName(x, g))) all.push(g);
  }
  for (const g of all.sort()) {
    const o = document.createElement("option");
    o.value = g;
    dl.appendChild(o);
  }
}

async function openEditDialog(s, opts) {
  // keepDraft (T4): returning from Settings via the Adblock
  // door reopens the dialog with the unsaved draft intact —
  // the form fields still hold the user's edits (the panel was
  // only hidden, never rebuilt) and editDraft/editSnapshot are
  // untouched. Rebuilding here would silently throw the draft
  // away; retaking the snapshot would mark the dirty draft
  // clean, so both are skipped in this mode.
  const keep = !!(opts && opts.keepDraft && editId === s.id && editDraft && editSnapshot !== null);
  if (!keep) {
    editId = s.id;
    editDraft = {
      mode: s.img ? "image" : (s.glyph ? "glyph" : (s.brand ? "brand" : "text")),
      glyph: s.glyph || "bag",
      text: (s.icon && !/[^\x00-\x7F]/.test(s.icon)) ? s.icon : s.name.slice(0, 2),
      img: s.img || null,
      favicon: !!s.favicon,
      hue: s.hue || 0,
      color: s.color || "#262a33",
      iconColor: s.iconColor || "#ffffff",
    };
    el("editName").value = s.name;
    el("editUrl").value = s.url;
    el("editGroup").value = s.group || "";
    el("editPin").checked = pinned.has(s.id);
    el("editDisabled").checked = disabled.has(s.id);
    el("editNotif").value = notifModeOf(s);
    el("editMedia").value = mediaModeOf(s);
    el("editIconMsg").textContent = "";
    el("editErr").hidden = true;
  }
  el("editAdblockBtn").hidden = !isYouTubeService(s);
  refreshGroupDatalist();
  paintEditWarn();
  paintEditIcon();
  await openPanel(editPanel);
  if (!keep) editSnapshot = editFormState();
}

function paintEditWarn() {
  const s = svcById(editId);
  const warn = el("editWarn");
  if (!s) { warn.hidden = true; return; }
  const oldHost = hostOf(s.url);
  const nh = hostOf(el("editUrl").value.trim());
  warn.hidden = !(nh && oldHost && nh !== oldHost);
  if (!warn.hidden) {
    warn.textContent = "Host berubah (" + oldHost + " → " + nh + "): webview layanan ditutup dan dibuka ulang pakai alamat baru. Sesi login lama tetap tersimpan di profil layanan ini.";
  }
}
el("editUrl").addEventListener("input", paintEditWarn);
el("editName").addEventListener("input", paintEditIcon);
el("editGroup").addEventListener("input", () => upperGroupInput(el("editGroup")));
el("editIconText").addEventListener("input", () => {
  if (!editDraft) return;
  editDraft.text = el("editIconText").value;
  paintEditPreview();
});

function paintSwatches(container, key) {
  container.innerHTML = "";
  for (const c of COLOR_SWATCHES) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "swatch" + (editDraft[key].toLowerCase() === c ? " sel" : "");
    // R30: the selected swatch must be announced, not just tinted.
    b.setAttribute("aria-pressed", editDraft[key].toLowerCase() === c ? "true" : "false");
    b.style.background = c;
    b.title = c;
    b.setAttribute("aria-label", "Warna " + c);
    b.addEventListener("click", () => { editDraft[key] = c; paintEditIcon(); });
    container.appendChild(b);
  }
}

function paintGlyphGrid(container, selected, onPick) {
  container.innerHTML = "";
  for (const key of Object.keys(GLYPHS)) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "glyphBtn" + (key === selected ? " sel" : "");
    // R30: the selected glyph must be announced, not just tinted.
    b.setAttribute("aria-pressed", key === selected ? "true" : "false");
    b.title = GLYPH_LABELS[key] || key;
    b.setAttribute("aria-label", b.title);
    b.innerHTML = glyphSvg(key, 20, "currentColor");
    b.addEventListener("click", () => onPick(key));
    container.appendChild(b);
  }
}

// The service object the draft would produce, for the live preview.
function draftVisual() {
  const s = svcById(editId);
  const cat = s ? catalogFor(s) : null;
  return {
    brand: editDraft.mode === "brand" ? ((s && s.brand) || (cat && cat.slug) || null) : null,
    glyph: editDraft.mode === "glyph" ? editDraft.glyph : null,
    icon: editDraft.text || ((s && s.name) || "?").slice(0, 2),
    name: (s && s.name) || "",
    color: editDraft.color,
    iconColor: editDraft.iconColor,
  };
}

function paintEditPreview() {
  if (!editDraft) return;
  const pv = el("editPreview");
  pv.innerHTML = "";
  pv.style.background = editDraft.color;
  if (editDraft.mode === "image" && editDraft.img) {
    const im = document.createElement("img");
    im.className = "svcImg"; im.src = editDraft.img; im.alt = "";
    const f = imgFilter(editDraft); if (f) im.style.filter = f;
    pv.appendChild(im);
  } else {
    pv.appendChild(iconVisual(draftVisual(), 28));
  }
}

function paintEditIcon() {
  const s = svcById(editId);
  if (!s || !editDraft) return;
  const cat = catalogFor(s);
  el("modeBrand").hidden = !(s.brand || (cat && cat.slug));
  el("modeImage").hidden = !editDraft.img;
  for (const b of el("editModes").querySelectorAll("button")) {
    b.classList.toggle("sel", b.dataset.mode === editDraft.mode);
    // R30: the active icon mode must be announced, not just tinted.
    b.setAttribute("aria-pressed", b.dataset.mode === editDraft.mode ? "true" : "false");
  }
  el("glyphGrid").hidden = editDraft.mode !== "glyph";
  if (editDraft.mode === "glyph") {
    paintGlyphGrid(el("glyphGrid"), editDraft.glyph, (k) => { editDraft.glyph = k; paintEditIcon(); });
  }
  el("editIconText").hidden = editDraft.mode !== "text";
  if (document.activeElement !== el("editIconText")) el("editIconText").value = editDraft.text;
  const hasImg = !!editDraft.img;
  const imgActive = hasImg && editDraft.mode === "image";
  el("editImgPreview").hidden = !hasImg;
  if (hasImg) {
    el("editImgPreview").src = editDraft.img;
    el("editImgPreview").style.filter = imgActive ? imgFilter(editDraft) : "";
  }
  el("editRemoveImg").hidden = !hasImg;
  el("hueRow").hidden = !imgActive;
  if (imgActive) {
    el("hueRange").value = String(editDraft.hue);
    el("hueVal").textContent = String(editDraft.hue);
  }
  // An uploaded image covers the whole tile, so a logo colour
  // cannot apply to it: that row is hidden while an image is used.
  el("editLogoColorRow").hidden = imgActive;
  paintSwatches(el("editTilePalette"), "color");
  paintSwatches(el("editLogoPalette"), "iconColor");
  paintEditPreview();
}

for (const b of el("editModes").querySelectorAll("button")) {
  b.addEventListener("click", () => {
    if (!editDraft) return;
    editDraft.mode = b.dataset.mode;
    paintEditIcon();
  });
}
el("editUploadBtn").addEventListener("click", () => el("editIconFile").click());
el("editIconFile").addEventListener("change", async (e) => {
  const f = e.target.files[0];
  e.target.value = "";
  if (!f || !editDraft) return;
  try {
    // Draft only: the image lands when Simpan is clicked.
    editDraft.img = await processIconFile(f);
    editDraft.favicon = false;
    editDraft.mode = "image";
    el("editIconMsg").textContent = "";
    paintEditIcon();
  } catch (err) {
    el("editIconMsg").textContent = String(err && err.message || err);
  }
});
el("editRemoveImg").addEventListener("click", () => {
  if (!editDraft) return;
  editDraft.img = null;
  editDraft.favicon = false;
  editDraft.hue = 0;
  if (editDraft.mode === "image") {
    const s = svcById(editId);
    const cat = s ? catalogFor(s) : null;
    editDraft.mode = (s && s.brand) || (cat && cat.slug) ? "brand" : "glyph";
  }
  paintEditIcon();
});
el("hueRange").addEventListener("input", () => {
  if (!editDraft) return;
  editDraft.hue = Number(el("hueRange").value) || 0;
  el("hueVal").textContent = String(editDraft.hue);
  paintEditPreview();
  if (editDraft.img) el("editImgPreview").style.filter = imgFilter(editDraft);
});
el("hueReset").addEventListener("click", () => {
  if (!editDraft) return;
  editDraft.hue = 0;
  paintEditIcon();
});
el("editAdblockBtn").addEventListener("click", async () => {
  if (editId) await openSettings("adblock", { returnEditId: editId });
});
el("editDuplicate").addEventListener("click", async () => {
  const s = svcById(editId);
  if (!s) return;
  // S24: duplicating throws the draft away, like Batal — ask
  // first when there is one (confirmDiscardEdit names the
  // service, as it does for Batal).
  if (editIsDirty()) {
    confirmDiscardEdit(async () => { duplicateService(s); await openManage(); });
    return;
  }
  editId = null; editDraft = null; editSnapshot = null;
  duplicateService(s);
  await openManage();
});
el("editCancel").addEventListener("click", async () => {
  // The explicit Batal button used to throw the draft away
  // without asking, while the implicit ways out (Esc, outside
  // click, switching service) all ask first (T3). Ask here too.
  if (editIsDirty()) { confirmDiscardEdit(() => openManage()); return; }
  editId = null; editDraft = null; editSnapshot = null;
  await openManage();
});
el("editName").addEventListener("input", () => { el("editErr").hidden = true; });
el("editUrl").addEventListener("input", () => { el("editErr").hidden = true; });
el("editSave").addEventListener("click", async () => {
  const s = svcById(editId);
  if (!s || !editDraft) return;
  const name = el("editName").value.trim();
  const rawUrl = el("editUrl").value.trim();
  // Empty name/URL used to stop silently; say what is missing,
  // inline, and focus the first invalid field.
  const eerr = el("editErr");
  if (!name) { eerr.textContent = "Nama layanan wajib diisi."; eerr.hidden = false; el("editName").focus(); return; }
  if (!rawUrl) { eerr.textContent = "URL layanan wajib diisi."; eerr.hidden = false; el("editUrl").focus(); return; }
  const checked = validateServiceUrl(rawUrl);
  if (!checked.ok) { eerr.textContent = checked.error; eerr.hidden = false; el("editUrl").focus(); return; }
  eerr.hidden = true;
  const url = checked.url;
  const dup = serviceUrlInUse(checked.key, s.id);
  if (dup) {
    openConfirm({
      title: "URL sudah dipakai",
      body: "URL ini sudah dipakai layanan \"" + dup.name + "\". Simpan \"" + name + "\" dengan URL yang sama?",
      okLabel: "Tetap simpan",
      returnTo: editPanel,
      onOk: async () => { await saveEditService(s, name, url); },
    });
    return;
  }
  await saveEditService(s, name, url);
});
async function saveEditService(s, name, url) {
  const urlChanged = url !== s.url;
  const wasDisabled = disabled.has(s.id);
  const wantDisabled = el("editDisabled").checked;
  const wantPin = el("editPin").checked;

  s.name = name;
  const grp = normalizeGroupName(el("editGroup").value);
  if (grp) s.group = grp; else delete s.group;
  // A group name typed here joins the persistent group list
  // (v0.8.8), so the group survives even its last service leaving.
  if (grp && !groups.some(g => sameGroupName(g, grp))) {
    groups.push(grp);
    saveGroups();
  }
  // Notification mode: only non-default values are stored, like
  // the group above; "allow" is the absence of the field.
  const wantNotif = el("editNotif").value;
  if (wantNotif === "default" || wantNotif === "deny") s.notif = wantNotif; else delete s.notif;
  // Microphone/camera mode: same storage semantics as notif.
  const wantMedia = el("editMedia").value;
  if (wantMedia === "default" || wantMedia === "deny") s.media = wantMedia; else delete s.media;

  // Icon draft: the chosen mode clears whatever it overrides, so
  // the explicit choice always wins over the brand logo.
  const cat = catalogFor(s);
  if (editDraft.mode === "image" && editDraft.img) {
    s.img = editDraft.img;
    if (editDraft.favicon) s.favicon = true; else delete s.favicon;
    delete s.glyph;
    if (editDraft.hue) s.hue = editDraft.hue; else delete s.hue;
  } else if (editDraft.mode === "glyph") {
    s.glyph = editDraft.glyph;
    delete s.img; delete s.favicon; delete s.brand; delete s.hue;
  } else if (editDraft.mode === "text") {
    s.icon = editDraft.text.trim() || name.slice(0, 2);
    delete s.glyph; delete s.img; delete s.favicon; delete s.brand; delete s.hue;
  } else {
    const slug = s.brand || (cat && cat.slug);
    if (slug) s.brand = slug;
    delete s.glyph; delete s.img; delete s.favicon; delete s.hue;
  }
  s.color = editDraft.color;
  s.iconColor = editDraft.iconColor;
  if (activeId === s.id) el("activeName").textContent = name;
  editId = null; editDraft = null; editSnapshot = null;
  store.save(services);
  if (wantPin !== pinned.has(s.id)) togglePin(s);
  pushNotifPolicy(s);
  pushMediaPolicy(s);
  render();

  if (urlChanged) {
    s.url = url;
    store.save(services);
    // close_webview, not close_service: a URL edit must not throw away
    // the saved login (close_service deletes the profile folder).
    await invoke("close_webview", { id: s.id });
    if (!s.brand && s.favicon) {
      delete s.img;
      delete s.favicon;
      store.save(services);
      fetchFaviconFor(s);
    }
    render();
    if (activeId === s.id && !wantDisabled) await switchTo(s);
    // A companion whose URL changed had its webview closed
    // above (and Rust cleared its companion slot): re-create it
    // at the new URL so the right pane does not stay empty.
    if (splitOn && companionId === s.id && !wantDisabled) await setCompanion(s);
    // Same for a grid bottom pane: close_webview cleared its
    // Rust slot, so re-push the still-chosen pane at the new URL.
    if (splitOn && layoutMode === 4 && !wantDisabled) {
      for (const slot of [2, 3]) {
        if (paneIds[slot] === s.id) await setGridPane(slot, s, false);
      }
    }
  }
  if (wantDisabled !== wasDisabled) await setServiceDisabled(s, wantDisabled);
  render();
  await openManage();
}

// ------------------------------------------------------------------
// Small confirm dialog (used for service deletion from the Kelola
// list): a real modal, not a two-click arm. `returnTo` names a
// panel that cancelling reopens instead of closing everything —
// the discard-changes confirmation uses it to hand the user back
// to the edit dialog with the draft untouched.
let confirmAction = null;
let confirmFromManage = false;
let confirmReturnTo = null;
function openConfirm({ title, body, okLabel, onOk, fromManage, returnTo }) {
  el("confirmTitle").textContent = title;
  el("confirmBody").textContent = body;
  el("confirmOk").textContent = okLabel || "Hapus";
  confirmAction = onOk || null;
  confirmFromManage = !!fromManage;
  confirmReturnTo = returnTo || null;
  // A confirm opened from the notification drawer (v0.19.0)
  // suspends the drawer instead of closing it: remember the
  // exact drawer state so cancelling hands it back, pinned
  // or temporary alike.
  if (returnTo === inboxPanel &&
      (drawerState === "inbox" || drawerState === "inboxPinned")) {
    drawerReturn = drawerState;
  }
  openPanel(confirmPanel);
}
async function cancelConfirm() {
  confirmAction = null;
  if (confirmReturnTo === inboxPanel) {
    // Back to the drawer: closePanels restores drawerReturn.
    confirmReturnTo = null;
    confirmFromManage = false;
    await closePanels();
    return;
  }
  if (confirmReturnTo === excelPanel) {
    confirmReturnTo = null;
    confirmFromManage = false;
    await closePanels();
    return;
  }
  if (confirmReturnTo) {
    const p = confirmReturnTo;
    confirmReturnTo = null;
    confirmFromManage = false;
    await openPanel(p);
    return;
  }
  if (confirmFromManage) { confirmFromManage = false; await openManage(); }
  else await closePanels();
}
el("confirmCancel").addEventListener("click", cancelConfirm);
el("confirmOk").addEventListener("click", async () => {
  const f = confirmAction;
  const back = confirmFromManage;
  confirmAction = null; confirmFromManage = false; confirmReturnTo = null;
  drawerReturn = null; // the action decides where we land
  if (drawerState === "inbox" || drawerState === "downloads") drawerState = "closed";
  await closePanels();
  // A throwing action used to skip the return trip below (T5):
  // guard it so the user always lands back where the dialog
  // promised, and say what failed instead of vanishing.
  if (f) {
    try { await f(); }
    catch (err) { showToast("Tindakan gagal: " + (err && err.message ? err.message : String(err || "gagal"))); }
  }
  if (back) await openManage();
});

// Ask before an implicit dismissal throws away a dirty edit
// draft. Confirming clears the draft, closes the panels, then
// runs whatever the dismissal was heading to (if anything).
function confirmDiscardEdit(after) {
  openConfirm({
    title: "Buang perubahan?",
    body: "Dialog edit punya perubahan yang belum disimpan. Buang perubahan itu?",
    okLabel: "Buang",
    returnTo: editPanel,
    onOk: async () => {
      editId = null; editDraft = null; editSnapshot = null;
      await closePanels();
      if (after) after();
    },
  });
}

// Kelola layanan panel (v0.8.0, Container-style like Firefox/Zen):
// a plain list — drag grip, icon, name, status pills, edit (pencil)
// and delete (trash, behind a confirm dialog) — plus the global
// sidebar settings. All per-service editing happens in the edit
// dialog (see openEditDialog above).
const manageList = el("manageList");

// ------------------------------------------------------------------
// Settings panel (v0.12.0): one two-column panel that absorbed
// the standalone Kelola panel, the YouTube adblock panel, the
// top-bar "Hidup bareng" picker and Kelola's header/footer
// settings, per the unified-settings plan (research 28–29 Nov).
// Sections: Layanan (the old Kelola list, moved whole — the
// drag logic below is untouched), Umum, Tampilan, Adblock,
// Data & Tentang. Everything still saves instantly through
// the same stores/commands as before; only the homes moved.
//
// Doors: the sidebar gear (this section's last-used section),
// the sidebar Kelola button (straight to Layanan — managing
// services is the frequent task, so it stays one click), the
// YouTube adblock doors in the context menu / edit dialog
// (straight to Adblock), Ctrl+, and a Quick Switcher action
// row. The panel is a normal member of allPanels, so the
// shared machinery gives it the scrim, the exit beat, focus
// restore, and the rule that every service-switch path closes
// it before switching (switchTo closes all panels first).
let settingsSectionName = "umum";
// Set when the panel was opened from the edit dialog's
// adblock door: the X button then hands the user back to that
// dialog, mirroring the old adblock panel's Tutup button. Any
// other way out (Esc, outside click, another door) just
// closes, as the old panel did.
let settingsReturnEditId = null;

async function openSettings(section, opts) {
  if (section) settingsSectionName = section;
  settingsReturnEditId = (opts && opts.returnEditId) || null;
  paintSettings();
  await openPanel(settingsPanel);
  const tab = settingsPanel.querySelector('.setNavItem[data-section="' + settingsSectionName + '"]');
  if (tab) tab.focus();
}

// Kelola's many return paths (edit dialog Batal/Simpan,
// confirm dialogs, the group prompt) all land here: the
// settings panel at the Layanan section.
async function openManage() {
  await openSettings("layanan");
}

function paintSettings() {
  renderManage();
  paintAdblockPanel();
  paintVpnPanel();
  paintMuteSettings();
  paintLockSettings();
  paintAgentSettings();
  // Default zoom: snap the stored value to the nearest step
  // so the select always shows a real choice.
  let dz = getDefaultZoom();
  if (!ZOOM_STEPS.includes(dz)) {
    dz = ZOOM_STEPS.reduce((a, b) => Math.abs(b - dz) < Math.abs(a - dz) ? b : a, 1);
  }
  el("defaultZoomSel").value = String(dz);
  el("settingsVersion").textContent = appVer ? "Lokana v" + appVer : "Lokana";
  el("updateSourceSel").value = getUpdateSource();
  paintSettingsSection();
  paintSetGroups();
  paintRestoreBackupBtn();
}

function paintSettingsSection() {
  for (const b of settingsPanel.querySelectorAll(".setNavItem")) {
    const on = b.dataset.section === settingsSectionName;
    b.classList.toggle("sel", on);
    b.setAttribute("aria-selected", on ? "true" : "false");
    b.tabIndex = on ? 0 : -1;
  }
  for (const sec of settingsPanel.querySelectorAll(".setSection")) {
    sec.hidden = sec.dataset.section !== settingsSectionName;
  }
}

for (const b of settingsPanel.querySelectorAll(".setNavItem")) {
  b.addEventListener("click", () => {
    settingsSectionName = b.dataset.section;
    paintSettingsSection();
  });
}
// Collapsible settings groups (v0.16.11; accordion v0.16.12):
// folded state per group, kept in its own localStorage key — NOT
// a CFG_KEYS entry, because UI presentation state must never ride
// config import/export. Default (v0.16.12): every group closed;
// only a stored `false` entry means open. Accordion per section:
// opening one group closes the others in the same section.
const SET_COLLAPSED_KEY = "lokana.setCollapsed";
function readSetCollapsed() {
  try {
    const v = JSON.parse(localStorage.getItem(SET_COLLAPSED_KEY) || "{}");
    return v && typeof v === "object" && !Array.isArray(v) ? v : {};
  } catch { return {}; }
}
function paintSetGroups() {
  const collapsed = readSetCollapsed();
  for (const g of settingsPanel.querySelectorAll(".setGroup[data-group]")) {
    const open = collapsed[g.dataset.group] === false;
    g.dataset.open = open ? "true" : "false";
    const head = g.querySelector(".setGroupHead");
    if (head) head.setAttribute("aria-expanded", open ? "true" : "false");
  }
}
// Open one settings group (and close its siblings in the same
// section, like a head click does), persisting the state. Used
// when code opens a form that lives inside a group — the form
// must be visible, not hidden inside a folded group (T2).
function openSetGroup(name) {
  const g = settingsPanel.querySelector('.setGroup[data-group="' + name + '"]');
  if (!g) return;
  const collapsed = readSetCollapsed();
  const section = g.closest(".setSection");
  const siblings = section ? section.querySelectorAll(".setGroup[data-group]") : [];
  for (const other of siblings) {
    if (other === g) continue;
    other.dataset.open = "false";
    const otherHead = other.querySelector(".setGroupHead");
    if (otherHead) otherHead.setAttribute("aria-expanded", "false");
    collapsed[other.dataset.group] = true;
  }
  g.dataset.open = "true";
  const head = g.querySelector(".setGroupHead");
  if (head) head.setAttribute("aria-expanded", "true");
  collapsed[name] = false;
  try { localStorage.setItem(SET_COLLAPSED_KEY, JSON.stringify(collapsed)); } catch {}
}
for (const head of settingsPanel.querySelectorAll(".setGroupHead")) {
  head.addEventListener("click", () => {
    const g = head.closest(".setGroup");
    if (!g || !g.dataset.group) return;
    const collapsed = readSetCollapsed();
    const nowOpen = g.dataset.open !== "true";
    if (nowOpen) {
      const section = g.closest(".setSection");
      const siblings = section ? section.querySelectorAll(".setGroup[data-group]") : [];
      for (const other of siblings) {
        if (other === g) continue;
        other.dataset.open = "false";
        const otherHead = other.querySelector(".setGroupHead");
        if (otherHead) otherHead.setAttribute("aria-expanded", "false");
        collapsed[other.dataset.group] = true;
      }
    }
    g.dataset.open = nowOpen ? "true" : "false";
    head.setAttribute("aria-expanded", nowOpen ? "true" : "false");
    collapsed[g.dataset.group] = !nowOpen;
    try { localStorage.setItem(SET_COLLAPSED_KEY, JSON.stringify(collapsed)); } catch {}
  });
}
// Tablist keyboard support: arrows move between sections and
// activate them (automatic activation), Home/End jump.
settingsPanel.querySelector(".settingsNav").addEventListener("keydown", (e) => {
  const tabs = [...settingsPanel.querySelectorAll(".setNavItem")];
  const i = tabs.indexOf(document.activeElement);
  if (i < 0) return;
  let j = null;
  if (e.key === "ArrowDown" || e.key === "ArrowRight") j = (i + 1) % tabs.length;
  else if (e.key === "ArrowUp" || e.key === "ArrowLeft") j = (i - 1 + tabs.length) % tabs.length;
  else if (e.key === "Home") j = 0;
  else if (e.key === "End") j = tabs.length - 1;
  if (j === null) return;
  e.preventDefault();
  settingsSectionName = tabs[j].dataset.section;
  paintSettingsSection();
  tabs[j].focus();
});
// Focus trap (T1): while a modal panel (class "picker") is the
// top layer, Tab cycles inside it. The old trap lived here and
// only checked the settings panel, so Tab escaped every other
// dialog (edit, confirm, group prompt, ...) to the sidebar and
// topbar behind the scrim — the scrim starts at left:208px,
// top:44px, so those controls sit outside it and stay
// reachable. Drawers (inbox/dl, class "drawer") are not modal —
// the services stay visible beside them — so they are exempt.
// The focus trap (v0.12.1, T1): Tab inside an open panel must
// cycle within it.
// S19 (v0.17.2): a candidate counts only if it is truly
// visible — a collapsed Settings group keeps its controls
// focusable in the layout tree (visibility:hidden still has an
// offsetParent), so check the computed visibility too.
// S21 (v0.17.2): the floating menus (group menu, download and
// inbox dropdowns, notifications, silent mode) are not panels,
// but a Tab keypress while one is open must stay inside it or
// close it — never escape to the app behind.
function trapCandidates(root) {
  return [...root.querySelectorAll("button, input, select, summary, [href], [tabindex]")]
    .filter(n => {
      if (n.disabled || n.tabIndex < 0 || n.offsetParent === null) return false;
      const style = getComputedStyle(n);
      return style.visibility !== "hidden" && style.display !== "none";
    });
}
document.addEventListener("keydown", (e) => {
  // Popup Buka file (dialog tab +): Tab terkurung di popup,
  // Escape menutup + fokus kembali ke tombol tab +.
  const xlPop = el("xlFilePopup");
  if (xlPop && !xlPop.hidden && (e.key === "Tab" || e.key === "Escape")) {
    if (e.key === "Escape") {
      e.preventDefault();
      xlFilePopupToggle(false);
      return;
    }
    const items = trapCandidates(xlPop);
    if (!items.length) { e.preventDefault(); return; }
    const first = items[0], last = items[items.length - 1];
    if (!xlPop.contains(document.activeElement)) {
      e.preventDefault();
      (e.shiftKey ? last : first).focus();
    } else if (e.shiftKey && document.activeElement === first) {
      e.preventDefault(); last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault(); first.focus();
    }
    return;
  }
  if (e.key !== "Tab") return;
  // S21: a floating menu open means the tab cycle belongs to it.
  const menu = [groupMenu, inboxMenu, dlMenu, notifMenu, muteMenu].find(m => !m.hidden);
  if (menu) {
    const items = trapCandidates(menu);
    if (!items.length) return;
    if (menu.contains(document.activeElement)) {
      const first = items[0], last = items[items.length - 1];
      if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    } else if (menu === inboxMenu) {
      hideInboxMenu();
    } else if (menu === dlMenu) {
      hideDlMenu();
    } else {
      // Focus never entered the menu: Tab moves on and the
      // menu closes, like an outside click.
      closePanels();
    }
    return;
  }
  const open = allPanels.find(p => !p.hidden);
  if (!open || !open.classList.contains("picker")) return;
  const f = trapCandidates(open);
  if (!f.length) return;
  const first = f[0], last = f[f.length - 1];
  if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
  else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
});

el("settingsBtn").addEventListener("click", () => openSettings());
// Sidebar lock button (v0.16.12): always visible. With a PIN
// configured it locks at once; without one it opens Settings at
// Keamanan and opens the PIN setup form.
el("lockBtn").addEventListener("click", async () => {
  if (lockConfigured) { lockApp(); return; }
  await openSettings("keamanan");
  openLockForm("setup");
});
// Leaving Settings back to the edit dialog it came from (the
// Adblock door, T4): reopen the dialog with the unsaved draft
// intact (keepDraft) instead of rebuilding it from the saved
// service. The X button, Esc, and outside click all use this
// same path, so no way out of Settings can silently drop the
// draft. If the service was deleted while Settings was open,
// the stashed draft belongs to nothing and is dropped.
async function closeSettingsOrReturn() {
  const back = settingsReturnEditId;
  settingsReturnEditId = null;
  if (back) {
    const s = svcById(back);
    if (s) { await openEditDialog(s, { keepDraft: true }); return; }
    editId = null; editDraft = null; editSnapshot = null;
  }
  await closePanels();
}
el("settingsClose").addEventListener("click", async () => { await closeSettingsOrReturn(); });
el("settingsUpdateBtn").addEventListener("click", () => {
  if (pendingLatest) { openPanel(updatePanel); return; }
  checkUpdate(true);
});
el("updateSourceSel").addEventListener("change", () => {
  const v = "lokana";
  localStorage.setItem("lokana.updateSource", v); scheduleConfigSave();
  // A pending result belongs to the old source: drop it so the dot
  // and the panel never offer an installer from the other repo.
  pendingLatest = "";
  updateAssetUrl = "";
  updateReleaseUrl = "";
  updateAssetSha256 = "";
  installerPath = "";
  installerVerified = false;
  refreshUpdateDot();
  refreshUpdateButtons();
});
el("defaultZoomSel").addEventListener("change", () => {
  const v = parseFloat(el("defaultZoomSel").value);
  if (!ZOOM_STEPS.includes(v)) return;
  localStorage.setItem("lokana.zoom", String(v)); scheduleConfigSave();
  showZoom();
});

el("manageAdd").addEventListener("click", openPicker);
el("manageFilter").addEventListener("input", () => renderManage());
el("manageFilter").addEventListener("keydown", (e) => {
  if (e.key === "Escape" && el("manageFilter").value) {
    e.preventDefault();
    e.stopPropagation();
    el("manageFilter").value = "";
    renderManage();
  }
});
el("showNamesToggle").addEventListener("change", () => {
  showNames = el("showNamesToggle").checked;
  localStorage.setItem("lokana.showNames", showNames ? "1" : "0"); scheduleConfigSave();
  render();
});
el("iconSizeSel").addEventListener("input", () => {
  iconSize = Math.max(32, Math.min(56, Number(el("iconSizeSel").value) || 40));
  const lab = el("iconSizeLab"); if (lab) lab.textContent = iconSize + "px";
  localStorage.setItem("lokana.iconSize", String(iconSize)); scheduleConfigSave();
  applyIconSize();
  render();
});
el("themeSel").addEventListener("change", () => {
  theme = THEMES.includes(el("themeSel").value) ? el("themeSel").value : "obsidian";
  localStorage.setItem("lokana.theme", theme); scheduleConfigSave();
  applyTheme(); renderThemePreview();
});
el("batikSel").addEventListener("change", () => {
  batik = el("batikSel").value === "mati" ? "mati" : "halus";
  localStorage.setItem("lokana.batik", batik); scheduleConfigSave();
  applyBatik();
});

const MG_ICONS = { edit: "edit", trash: "delete", chevUp: "keyboard_arrow_up", chevDown: "keyboard_arrow_down" };
function mgIconButton(icon, cls, title, onClick) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "mgAct " + cls;
  b.title = title;
  b.setAttribute("aria-label", title);
  b.innerHTML = msIcon(MG_ICONS[icon]);
  b.addEventListener("click", onClick);
  return b;
}

// Pointer-based drag reorder for the Kelola list. HTML5 drag &
// drop never actually starts inside Sodium's WebView2 windows, so
// the grip tracks pointer events directly instead: the dragged
// row follows the cursor via a transform while the other rows
// stay put in the layout.
let mgDrag = null; // { from, startY, startScroll, insertBefore, groupDrop, row, geo }

function clearDragMarks() {
  for (const r of manageList.querySelectorAll(".mgRow")) r.classList.remove("dropAbove", "dropBelow");
  for (const sl of manageList.querySelectorAll(".mgDropSlot")) sl.classList.remove("dropTarget");
}

// Where would the dragged row land if dropped at this pointer Y?
// Returns the original services index to insert before
// (services.length = past the end) and the row to mark.
// During a drag the geometry cached at dragstart is used, so a
// pointermove never measures layout: cached row centres live in
// content coordinates (invariant under scrolling), and the
// pointer's content position is derived from the cached list top
// plus the current scroll offset.
function mgInsertPoint(clientY) {
  if (mgDrag && mgDrag.geo) {
    const contentY = (clientY - mgDrag.geo.listTop) + manageList.scrollTop;
    // An empty group's drop slot wins inside its own span: the
    // drop there assigns the group instead of reordering.
    for (const sl of mgDrag.geo.slots || []) {
      if (contentY >= sl.top && contentY <= sl.bottom) {
        return { groupDrop: sl.group, mark: sl.el };
      }
    }
    let lastOther = null;
    for (const it of mgDrag.geo.items) {
      lastOther = it.row;
      if (contentY < it.mid) {
        return { before: it.idx, mark: it.row, below: false };
      }
    }
    return { before: services.length, mark: lastOther, below: true };
  }
  let lastOther = null;
  for (const r of manageList.querySelectorAll(".mgRow")) {
    if (mgDrag && r === mgDrag.row) continue;
    lastOther = r;
    const rect = r.getBoundingClientRect();
    if (clientY < rect.top + rect.height / 2) {
      return { before: Number(r.dataset.idx), mark: r, below: false };
    }
  }
  return { before: services.length, mark: lastOther, below: true };
}

// One group header row inside the Kelola list. Non-empty groups
// get one where their first row appears (mirroring the sidebar's
// separators); empty groups get a dimmed one above their drop
// slot. The header carries three visible icon buttons — rename,
// move up, move down (v0.17.0 follow-up: the actions used to live
// only in the right-click menu, which nothing hinted at). Delete
// stays in the menu: it is rare and destructive, so one step
// deeper is right for it. The menu keeps all four items as a
// second path; the header itself is a plain container, not a
// focusable button — the buttons are the tab stops.
function mgGroupHeader(name, empty, filtering) {
  const h = document.createElement("div");
  h.className = "mgGroupHead" + (empty ? " empty" : "");
  h.dataset.group = name;
  h.setAttribute("role", "group");
  h.setAttribute("aria-label", "Kelompok " + name);
  const nm = document.createElement("span");
  nm.className = "mgGroupName";
  nm.textContent = name;
  h.appendChild(nm);
  if (empty) {
    const tag = document.createElement("span");
    tag.className = "mgGroupTag";
    tag.textContent = "Kosong";
    h.appendChild(tag);
  }
  const acts = document.createElement("span");
  acts.className = "mgGroupActs";
  const { canUp, canDown } = groupMoveState(name);
  const ren = mgIconButton("edit", "", "Ganti nama kelompok " + name, async () => { await openGroupNamePrompt(name); });
  ren.classList.add("mgGroupRename");
  const up = mgIconButton("chevUp", "", "Pindah kelompok " + name + " ke atas", () => { moveGroup(name, -1); if (!focusGroupHeadButton(name, "mgGroupUp")) focusGroupHeadButton(name, "mgGroupRename"); });
  up.classList.add("mgGroupUp");
  up.disabled = !canUp || !!filtering;
  if (filtering) up.title = "Urutan hanya bisa diubah tanpa saringan";
  else if (!canUp) up.title = "Kelompok ini sudah paling atas";
  const down = mgIconButton("chevDown", "", "Pindah kelompok " + name + " ke bawah", () => { moveGroup(name, 1); if (!focusGroupHeadButton(name, "mgGroupDown")) focusGroupHeadButton(name, "mgGroupRename"); });
  down.classList.add("mgGroupDown");
  down.disabled = !canDown || !!filtering;
  if (filtering) down.title = "Urutan hanya bisa diubah tanpa saringan";
  else if (!canDown) down.title = "Kelompok ini sudah paling bawah";
  acts.append(ren, up, down);
  h.appendChild(acts);
  h.title = "Kelompok " + name;
  h.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    openGroupMenu(name, h);
  });
  h.addEventListener("keydown", (e) => {
    if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
      e.preventDefault();
      openGroupMenu(name, h);
    }
  });
  return h;
}

// After a group moves, the list re-renders and the header is a
// new element: move focus to the same button on the new header
// (same pattern as the row grip's keyboard reorder), so repeated
// moves from the keyboard keep working without re-tabbing.
function focusGroupHeadButton(name, cls) {
  for (const hd of manageList.querySelectorAll(".mgGroupHead")) {
    if (sameGroupName(hd.dataset.group, name)) {
      const b = hd.querySelector("." + cls);
      // S23: a button disabled by the move can never hold
      // focus — report it so the caller can fall back to Rename.
      if (b && !b.disabled) { b.focus(); return true; }
      return false;
    }
  }
  return false;
}

// Manage-list filter predicate (v0.18.3): case-insensitive match
// on the service name, its URL, or its group name. A group-name
// match shows the whole group — typing a group name means looking
// for its contents. q arrives trimmed and lowercased; an empty q
// matches everything.
function manageFilterMatch(s, q) {
  if (!q) return true;
  if (s.name.toLowerCase().includes(q)) return true;
  if (s.url.toLowerCase().includes(q)) return true;
  const g = groupOf(s);
  return !!g && g.toLowerCase().includes(q);
}

function renderManage() {
  hideGroupMenu();
  el("showNamesToggle").checked = showNames;
  el("iconSizeSel").value = String(iconSize);
  el("themeSel").value = theme;
  el("batikSel").value = batik;
  refreshGroupDatalist();
  // Filter state lives in the input itself (outside the list, so
  // re-renders after edit/delete keep both the text and the
  // focus). It is session-only: never stored, cleared when
  // Settings closes (closePanels).
  const filterInput = el("manageFilter");
  const q = filterInput.value.trim().toLowerCase();
  const filtering = q.length > 0;
  let shown = 0;
  manageList.innerHTML = "";
  let prevGroup = null;
  services.forEach((s, idx) => {
    if (!manageFilterMatch(s, q)) return;
    shown += 1;
    // Group header: the first VISIBLE row of a named group is
    // preceded by its header, like the sidebar's separators, so
    // a filtered-out group never leaves an orphan header. Empty
    // groups render after the rows (below).
    const g = groupOf(s);
    if (g && g !== prevGroup) {
      manageList.appendChild(mgGroupHeader(canonicalGroup(g), false, filtering));
    }
    prevGroup = g;
    const row = document.createElement("div");
    row.className = "mgRow" + (disabled.has(s.id) ? " off" : "");
    row.dataset.idx = String(idx);
    // Pointer drag reorder: only the grip starts a drag, so text
    // selection and button clicks elsewhere on the row stay normal.
    // The grip is also the keyboard path: focusable, and ArrowUp /
    // ArrowDown swap the service with its neighbour (focus follows
    // the row to its new position).
    const grip = document.createElement("span");
    grip.className = "mgGrip" + (filtering ? " off" : "");
    grip.title = filtering ? "Urutan hanya bisa diubah tanpa saringan" : "Seret untuk mengubah urutan";
    grip.setAttribute("aria-label", "Ubah urutan " + s.name + " (seret, atau fokus lalu tekan panah atas/bawah)");
    grip.tabIndex = filtering ? -1 : 0;
    grip.setAttribute("role", "button");
    grip.innerHTML = msIcon("drag_indicator");
    grip.addEventListener("keydown", (e) => {
      if (filtering) return;
      if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
      e.preventDefault();
      const j = idx + (e.key === "ArrowUp" ? -1 : 1);
      if (j < 0 || j >= services.length) return;
      const [it] = services.splice(idx, 1);
      services.splice(j, 0, it);
      store.save(services);
      render();
      renderManage();
      const g2 = manageList.querySelector('.mgRow[data-idx="' + j + '"] .mgGrip');
      if (g2) g2.focus();
    });
    grip.addEventListener("pointerdown", (e) => {
      if (filtering || e.button !== 0 || mgDrag) return;
      e.preventDefault();
      mgDrag = {
        from: idx,
        startY: e.clientY,
        startScroll: manageList.scrollTop,
        insertBefore: idx,
        row,
      };
      // Measure every row ONCE, here at dragstart: centres in
      // content coordinates plus the list's own edges. The move
      // handler below then only writes (scroll, transform, mark
      // classes) and reads scrollTop — no layout reads interleaved
      // with style writes, so no layout thrash on long lists.
      {
        const listRect = manageList.getBoundingClientRect();
        const items = [];
        for (const r of manageList.querySelectorAll(".mgRow")) {
          if (r === row) continue;
          const rect = r.getBoundingClientRect();
          items.push({
            idx: Number(r.dataset.idx),
            mid: (rect.top - listRect.top) + mgDrag.startScroll + rect.height / 2,
            row: r,
          });
        }
        // Empty-group drop slots are measured in the same pass,
        // in the same content coordinates, so the move handler
        // treats them exactly like row targets (no extra reads).
        const slots = [];
        for (const sl of manageList.querySelectorAll(".mgDropSlot")) {
          const rect = sl.getBoundingClientRect();
          slots.push({
            group: sl.dataset.group,
            top: (rect.top - listRect.top) + mgDrag.startScroll,
            bottom: (rect.bottom - listRect.top) + mgDrag.startScroll,
            el: sl,
          });
        }
        mgDrag.geo = { listTop: listRect.top, listBottom: listRect.bottom, items, slots };
      }
      row.classList.add("dragging");
      manageList.classList.add("dragging");
      try { grip.setPointerCapture(e.pointerId); } catch { /* older WebView2 */ }
      const onMove = (ev) => {
        if (!mgDrag) return;
        // Auto-scroll when the pointer nears the list's edges,
        // then follow the pointer (the scroll delta is part of the
        // offset so the row stays glued to the cursor).
        if (ev.clientY < mgDrag.geo.listTop + 40) manageList.scrollTop -= 10;
        else if (ev.clientY > mgDrag.geo.listBottom - 40) manageList.scrollTop += 10;
        const dy = (ev.clientY - mgDrag.startY) + (manageList.scrollTop - mgDrag.startScroll);
        row.style.transform = "translateY(" + dy + "px)";
        const p = mgInsertPoint(ev.clientY);
        mgDrag.insertBefore = p.before;
        mgDrag.groupDrop = p.groupDrop || null;
        clearDragMarks();
        if (p.groupDrop) p.mark.classList.add("dropTarget");
        else if (p.mark) p.mark.classList.add(p.below ? "dropBelow" : "dropAbove");
      };
      const onUp = () => {
        grip.removeEventListener("pointermove", onMove);
        grip.removeEventListener("pointerup", onUp);
        grip.removeEventListener("pointercancel", onUp);
        if (!mgDrag) return;
        const from = mgDrag.from;
        const groupDrop = mgDrag.groupDrop || null;
        let to = mgDrag.insertBefore;
        mgDrag = null;
        if (groupDrop) {
          // Dropped on an empty group's slot: assign the group,
          // keep the row's position in the list.
          const svc = services[from];
          if (svc && !sameGroupName(groupOf(svc), groupDrop)) {
            svc.group = groupDrop;
            store.save(services);
            render();
          }
          renderManage();
          return;
        }
        if (to > from) to -= 1;
        if (to !== from && to >= 0 && to < services.length) {
          const [it] = services.splice(from, 1);
          services.splice(to, 0, it);
          store.save(services);
          render();
        }
        renderManage();
      };
      grip.addEventListener("pointermove", onMove);
      grip.addEventListener("pointerup", onUp);
      grip.addEventListener("pointercancel", onUp);
    });
    const ic = document.createElement("span");
    ic.className = "tileIcon mgIcon";
    if (s.img) {
      const im = document.createElement("img");
      im.className = "svcImg"; im.src = s.img; im.alt = "";
      const f = imgFilter(s); if (f) im.style.filter = f;
      im.onerror = () => { im.replaceWith(iconVisual(s, 24)); if (s.color) ic.style.background = s.color; };
      ic.appendChild(im);
    } else {
      if (s.color) ic.style.background = s.color;
      ic.appendChild(iconVisual(s, 24));
    }
    const info = document.createElement("div");
    info.className = "mgInfo";
    const nm = document.createElement("div");
    nm.className = "mgName"; nm.textContent = s.name;
    const sub = document.createElement("div");
    sub.className = "mgSub"; sub.textContent = s.url; sub.title = s.url;
    info.append(nm, sub);
    const slot = document.createElement("div");
    slot.className = "mgStatusSlot";
    if (pinned.has(s.id)) {
      const p = document.createElement("span");
      p.className = "mgPill pin"; p.textContent = "Dipin";
      slot.appendChild(p);
    }
    if (disabled.has(s.id)) {
      const p = document.createElement("span");
      p.className = "mgPill"; p.textContent = "Nonaktif";
      slot.appendChild(p);
    }
    const acts = document.createElement("div");
    acts.className = "mgActs";
    acts.append(
      mgIconButton("edit", "", "Edit layanan", () => openEditDialog(s)),
      mgIconButton("trash", "danger", "Hapus layanan", () => askDeleteService(s)),
    );
    row.append(grip, ic, info, slot, acts);
    manageList.appendChild(row);
  });
  el("manageFilterCount").textContent = filtering
    ? shown + " dari " + services.length + " layanan"
    : "";
  if (filtering && shown === 0) {
    const empty = document.createElement("div");
    empty.className = "mgEmpty";
    empty.textContent = "Tidak ada layanan yang cocok dengan saringan.";
    manageList.appendChild(empty);
  }
  // Empty groups (v0.8.8): dimmed header + dashed drop slot, in
  // the persistent list's order. Dropping a service row on a slot
  // assigns it to that group (see the drag handlers above).
  // Neither they nor the new-group button are filter results, so
  // both hide while a filter is active.
  for (const name of filtering ? [] : groups) {
    if (!groupIsEmpty(name)) continue;
    manageList.appendChild(mgGroupHeader(name, true));
    const slotEl = document.createElement("div");
    slotEl.className = "mgDropSlot";
    slotEl.dataset.group = name;
    slotEl.textContent = "Seret layanan ke sini";
    manageList.appendChild(slotEl);
  }
  if (!filtering) {
    const addGroup = document.createElement("button");
    addGroup.type = "button";
    addGroup.className = "mgAddGroup";
    addGroup.textContent = "+ Kelompok baru";
    addGroup.addEventListener("click", openGroupNamePrompt);
    manageList.appendChild(addGroup);
  }
}

function askDeleteService(s) {
  openConfirm({
    title: "Hapus layanan",
    body: "Hapus \"" + s.name + "\" dari Lokana? Webview-nya akan ditutup dan layanan hilang dari daftar.",
    okLabel: "Hapus",
    fromManage: true,
    onOk: async () => { await deleteService(s.id); renderManage(); },
  });
}

// ------------------------------------------------------------------
// Group menu + new-group prompt (v0.8.8). The menu is an anchored
// popover in the notification menu's style (clamped to the window,
// growing from its invocation point), but it is shown and hidden
// by hand — not through openPanel — because it floats over the
// Kelola panel, which must stay open underneath. Dismissal paths:
// outside click and Escape are intercepted in their global
// handlers; openPanel / closePanels / renderManage also hide it.
let groupMenuCtx = null; // { name, anchor }
// Move availability (v0.17.0): shared by the group menu and the
// header buttons — one computation, two surfaces. A non-empty
// group moves among the non-empty groups (empty ones are skipped
// — they always render after the rows); an empty group moves
// among the empty groups in the `groups` order.
function groupMoveState(name) {
  if (groupIsEmpty(name)) {
    const empties = groups.filter(g => groupIsEmpty(g));
    const i = empties.findIndex(g => sameGroupName(g, name));
    return { canUp: i > 0, canDown: i >= 0 && i < empties.length - 1 };
  }
  const filled = orderedGroupNames().filter(g => !groupIsEmpty(g));
  const i = filled.findIndex(g => sameGroupName(g, name));
  return { canUp: i > 0, canDown: i >= 0 && i < filled.length - 1 };
}
// Pure state for the group menu (S14, v0.17.2): which actions
// are available for this group. openGroupMenu paints from it.
function groupMenuStates(name) {
  const { canUp, canDown } = groupMoveState(name);
  return { canDelete: groupIsEmpty(name), canUp, canDown };
}

function openGroupMenu(name, anchor) {
  hideGroupMenu();
  const states = groupMenuStates(name);
  groupMenuCtx = { name, anchor };
  el("groupMenuTitle").textContent = "Kelompok " + name;
  const del = el("groupMenuDelete");
  // S14: real `disabled`, like the header buttons — a
  // keyboard user can no longer focus and press an item
  // that does nothing.
  del.disabled = !states.canDelete;
  del.title = states.canDelete ? "" : "Hanya kelompok kosong yang bisa dihapus";
  const up = el("groupMenuMoveUp");
  const down = el("groupMenuMoveDown");
  up.disabled = !states.canUp;
  up.title = states.canUp ? "" : "Kelompok ini sudah paling atas";
  down.disabled = !states.canDown;
  down.title = states.canDown ? "" : "Kelompok ini sudah paling bawah";
  groupMenu.hidden = false;
  // Anchor under the header row, clamped inside the window; open
  // upward when the space below is not enough.
  const r = anchor.getBoundingClientRect();
  const left = Math.max(8, Math.min(r.left, window.innerWidth - 224));
  groupMenu.style.left = left + "px";
  const menuH = groupMenu.offsetHeight;
  const upward = r.bottom + 6 + menuH > window.innerHeight && r.top - 6 - menuH >= 8;
  groupMenu.style.top = (upward ? r.top - 6 - menuH : r.bottom + 6) + "px";
  // The popover grows from the header (same rule as the bell menu).
  const originX = Math.max(0, Math.min(r.left + r.width / 2 - left, 208));
  groupMenu.style.transformOrigin = originX + "px " + (upward ? "100%" : "0px");
  // R33: Rename is always the first action, in a full group
  // and in an empty one alike — focus it unconditionally.
  el("groupMenuRename").focus();
}
function hideGroupMenu() {
  if (groupMenu.hidden) { groupMenuCtx = null; return; }
  groupMenu.hidden = true;
  const anchor = groupMenuCtx && groupMenuCtx.anchor;
  groupMenuCtx = null;
  if (anchor && document.contains(anchor)) anchor.focus();
}
el("groupMenuDelete").addEventListener("click", () => {
  if (!groupMenuCtx) return;
  if (el("groupMenuDelete").disabled) return;
  const name = groupMenuCtx.name;
  hideGroupMenu();
  // S15 (v0.17.2): deleting a group asks first, like deleting
  // a service — even an empty group, because the action cannot
  // be undone and used to happen without a trace.
  openConfirm({
    title: "Hapus kelompok",
    body: "Hapus kelompok \"" + name + "\"? Kelompok ini kosong, jadi tidak ada layanan yang berubah.",
    okLabel: "Hapus",
    fromManage: true,
    onOk: async () => {
      // Deleting an empty group only drops its name from the list —
      // no service references it, so nothing else changes.
      groups = groups.filter(g => !sameGroupName(g, name));
      saveGroups();
      renderManage();
      showToast("Kelompok \"" + name + "\" dihapus.");
    },
  });
});

// Move a whole group (v0.17.0): a non-empty group moves as one
// contiguous block of services, past the nearest non-empty
// group; an empty group swaps its place with the nearest empty
// neighbour in the `groups` order. Services that were split
// into two blocks gather into one block at the destination.
// A live service's webview is not moved — only its order
// changes, like dragging a single service today.
function moveGroup(name, dir) {
  if (groupIsEmpty(name)) {
    const idx = groups.findIndex(g => sameGroupName(g, name));
    if (idx < 0) return;
    // Nearest EMPTY neighbour in the list order — a non-empty
    // neighbour does not count, empty groups always render
    // after the rows.
    let k = idx + dir;
    while (k >= 0 && k < groups.length && !groupIsEmpty(groups[k])) k += dir;
    if (k < 0 || k >= groups.length) return;
    const [it] = groups.splice(idx, 1);
    groups.splice(k, 0, it);
    saveGroups();
  } else {
    const filled = orderedGroupNames().filter(g => !groupIsEmpty(g));
    const i = filled.findIndex(g => sameGroupName(g, name));
    const ni = i + dir;
    if (i < 0 || ni < 0 || ni >= filled.length) return;
    const neighbour = filled[ni];
    const block = services.filter(s => sameGroupName(groupOf(s), name));
    services = services.filter(s => !sameGroupName(groupOf(s), name));
    if (dir < 0) {
      // Insert before the neighbour's first service.
      const at = services.findIndex(s => sameGroupName(groupOf(s), neighbour));
      services.splice(at < 0 ? 0 : at, 0, ...block);
    } else {
      // Insert after the neighbour's last service.
      let at = -1;
      services.forEach((s, idx) => { if (sameGroupName(groupOf(s), neighbour)) at = idx; });
      services.splice(at + 1, 0, ...block);
    }
    store.save(services);
    // S3 (v0.17.2): the move above reorders services, but the
    // `groups` list kept the old position — the group fell back
    // to it the moment it became empty. Sync the list to the
    // new order (empty groups keep their relative order, since
    // orderedGroupNames appends them in `groups` order).
    groups = orderedGroupNames();
    saveGroups();
  }
  render();
  renderManage();
  showToast("Kelompok \"" + name + "\" dipindahkan.");
}
el("groupMenuMoveUp").addEventListener("click", () => {
  if (!groupMenuCtx) return;
  if (el("groupMenuMoveUp").disabled) return;
  const name = groupMenuCtx.name;
  hideGroupMenu();
  moveGroup(name, -1);
});
el("groupMenuMoveDown").addEventListener("click", () => {
  if (!groupMenuCtx) return;
  if (el("groupMenuMoveDown").disabled) return;
  const name = groupMenuCtx.name;
  hideGroupMenu();
  moveGroup(name, 1);
});
el("groupMenuRename").addEventListener("click", async () => {
  if (!groupMenuCtx) return;
  const name = groupMenuCtx.name;
  hideGroupMenu();
  await openGroupNamePrompt(name);
});

// New-group prompt: a small centred modal in the panel system.
// Saving returns to Kelola, where the group appears at once as a
// dimmed header + drop slot; cancelling returns there too.
// Rename mode (v0.17.0): the input is prefilled with the old
// name (text selected, so typing replaces it at once) and the
// panel title changes; saving renames in place instead.
let groupNameMode = null; // { rename: string } | null
async function openGroupNamePrompt(renameOf) {
  groupNameMode = renameOf ? { rename: renameOf } : null;
  el("groupNameInput").value = renameOf ? canonicalGroup(renameOf) : "";
  el("groupNameErr").hidden = true;
  const title = groupNamePanel.querySelector("h2");
  if (title) title.textContent = renameOf ? "Ganti nama kelompok" : "Kelompok baru";
  await openPanel(groupNamePanel);
  el("groupNameInput").focus();
  if (renameOf) el("groupNameInput").select();
}
// R34: the group-name prompt is a draft like the edit panel —
// a name already typed is not thrown away silently.
function groupNameIsDirty() {
  const value = el("groupNameInput").value.trim();
  if (groupNameMode && groupNameMode.rename) {
    return value !== "" && normalizeGroupName(value) !== canonicalGroup(groupNameMode.rename);
  }
  return value !== "";
}
function askDiscardGroupName() {
  openConfirm({
    title: "Buang nama kelompok?",
    body: "Nama kelompok yang sudah diketik akan hilang.",
    okLabel: "Buang",
    onOk: async () => { groupNameMode = null; closePanels(); await openManage(); },
    returnTo: groupNamePanel,
  });
}
function saveGroupName() {
  const name = normalizeGroupName(el("groupNameInput").value);
  const err = el("groupNameErr");
  if (!name) {
    err.textContent = "Nama kelompok wajib diisi.";
    err.hidden = false;
    el("groupNameInput").focus();
    return;
  }
  if (groupNameMode) {
    // Rename: the old name itself is not a duplicate; any other
    // group with this name is. A case-only change ("kerja" typed
    // as "KERJA") normalises to the same name and saves cleanly.
    const old = groupNameMode.rename;
    if (groups.some(g => !sameGroupName(g, old) && sameGroupName(g, name))) {
      err.textContent = "Kelompok \"" + name + "\" sudah ada. Pakai nama lain.";
      err.hidden = false;
      el("groupNameInput").focus();
      return;
    }
    // Rename in place: the group's position in the list does
    // not change, and every service using the old name follows.
    const i = groups.findIndex(g => sameGroupName(g, old));
    if (i >= 0) groups[i] = name; else groups.push(name);
    let servicesChanged = false;
    for (const s of services) {
      if (sameGroupName(groupOf(s), old)) { s.group = name; servicesChanged = true; }
    }
    groupNameMode = null;
    saveGroups();
    if (servicesChanged) store.save(services);
    // S15 (v0.17.2): group actions say what happened.
    showToast("Kelompok diganti namanya menjadi \"" + name + "\".");
    openManage();
    return;
  }
  if (groups.some(g => sameGroupName(g, name))) {
    err.textContent = "Kelompok \"" + name + "\" sudah ada. Pakai nama lain.";
    err.hidden = false;
    el("groupNameInput").focus();
    return;
  }
  groups.push(name);
  saveGroups();
  showToast("Kelompok \"" + name + "\" dibuat.");
  openManage();
}
el("groupNameSave").addEventListener("click", saveGroupName);
el("groupNameCancel").addEventListener("click", async () => {
  // R34: Batal with a typed name asks first, like the edit panel.
  if (groupNameIsDirty()) { askDiscardGroupName(); return; }
  groupNameMode = null;
  await openManage();
});
el("groupNameInput").addEventListener("input", () => { upperGroupInput(el("groupNameInput")); el("groupNameErr").hidden = true; });
el("groupNameInput").addEventListener("keydown", (e) => {
  if (e.key === "Enter") { e.preventDefault(); saveGroupName(); }
});

// Link popup
//
// Links inside a service that ask for a new window (target=_blank,
// window.open) are denied by Rust and reported here as a "link-clicked"
// event instead. The UI shows the link bar and asks Rust to open the
// popup webview floating over the active service.
const linkBar = el("linkBar");
let linkPopupOpen = false;
let currentLink = "";
window.__TAURI__.event.listen("link-clicked", async (e) => {
  // Payload is [sourceId, url] since v0.18.2 (a plain string stays
  // readable for anything still emitting the old shape).
  const pair = Array.isArray(e.payload) ? e.payload : [null, e.payload];
  const source = typeof pair[0] === "string" && pair[0] ? pair[0] : null;
  const url = String(pair[1] || "");
  if (!url) return;
  currentLink = url;
  el("linkUrlText").textContent = url;
  el("linkUrlText").title = url;
  el("linkCopy").textContent = "Salin link";
  linkBar.hidden = false;
  linkPopupOpen = true;
  paintLoadBars();
  if (typeof xlEmbedHideNow === "function") await xlEmbedHideNow();
  try { await invoke("open_link_popup", { url, source }); }
  catch { /* popup failed to open; the bar still offers copy / external */ }
});
async function closeLinkPopup() {
  if (!linkPopupOpen) return;
  linkPopupOpen = false;
  linkBar.hidden = true;
  paintLoadBars();
  await invoke("close_link_popup");
  if (typeof xlEmbedSync === "function") xlEmbedSync(false);
}
el("linkClose").addEventListener("click", closeLinkPopup);
el("linkExternal").addEventListener("click", async () => {
  if (currentLink) { try { await invoke("open_external", { url: currentLink }); } catch { /* ignore */ } }
  closeLinkPopup();
});
el("linkCopy").addEventListener("click", async () => {
  if (!currentLink) return;
  try { await navigator.clipboard.writeText(currentLink); }
  catch {
    const ta = document.createElement("textarea");
    ta.value = currentLink;
    document.body.appendChild(ta);
    ta.select();
    document.execCommand("copy");
    ta.remove();
  }
  el("linkCopy").textContent = "Tersalin";
  setTimeout(() => { el("linkCopy").textContent = "Salin link"; }, 1500);
});

// Downloads: Rust reports starts and finishes. Starts drive the
// top-bar pill; finishes feed the toast and the history panel
// (kept in localStorage, newest first, capped at 50).
let toastTimer = null;
function showToast(text, title) {
  const toast = el("toast");
  toast.onclick = null; toast.classList.remove("clickable");
  toast.textContent = text;
  toast.title = title || text;
  toast.classList.remove("closing");
  toast.hidden = false;
  clearTimeout(toastTimer);
  // Dismissal mirrors the entrance (v0.8.6): a short exit beat
  // through .closing before [hidden] lands.
  toastTimer = setTimeout(() => {
    toast.classList.add("closing");
    toastTimer = setTimeout(() => {
      toast.hidden = true;
      toast.classList.remove("closing");
    }, 100);
  }, 4500);
}

// Downloads drawer (v0.14.0): the old centred .picker
// history panel became a right-side .drawer on the
// notification drawer's machinery (push in single mode,
// both panes shrink in split since v0.19.0, outside clicks
// close it the same way),
// and the rows are live now. Rust's download observer
// (attach_download_observer) subscribes to each WebView2
// DownloadOperation and streams "download-progress" —
// the Tauri handler underneath still owns the Save As
// dialog and the final path, and its download-finished
// event still writes the completed history entries (and
// drives the update-installer flow). The observer owns
// everything else: running rows, pause / resume / cancel,
// and the failed / cancelled history entries.
//
// History stays where it always was — localStorage
// ["lokana.downloads"], newest first, capped at 50 — with
// the entry shape extended by status / size / reason.
// Entries written before v0.14.0 have no status and read
// as "completed". Update-installer downloads (source
// "lokana-update") never enter this drawer: they keep
// their own updater flow, exactly as before.
let downloads = [];
try { const dv = JSON.parse(localStorage.getItem("lokana.downloads") || "[]"); downloads = Array.isArray(dv) ? dv.filter(x => x && typeof x === "object") : []; } catch { downloads = []; }
let activeDownloads = 0;
let installerPath = ""; // set when an update installer finishes downloading
// Paths downloaded in THIS session only (T8): the history
// drawer also shows entries from previous sessions and from
// imports, but only a path the app itself saved in this run
// may be opened or installed from here — an imported entry
// can otherwise point at any local file. Populated by the
// download-finished / download-progress handlers below.
// (Deliberately in-memory: it must not survive a restart,
// or an imported fake would survive with it.)
const sessionDownloadPaths = new Set();

// Live downloads by observer id, newest last. A row lives
// here while it can still change: downloading, paused, or
// interrupted-but-resumable. Terminal states move the row
// to history (completed via download-finished, failed /
// cancelled via the observer) or drop it (a download the
// user backed out of at the Save As dialog never had a row
// and leaves no trace — the pre-v0.14.0 behaviour).
const runningDownloads = new Map();
// Final byte counts by path, so the completed history
// entry can carry a size whichever of the two finish
// signals (observer / Tauri) lands second.
const dlFinalSize = new Map();
// path -> bool, refreshed lazily when the drawer renders:
// the stale-row check ("Berkas tidak ditemukan").
const dlExist = new Map();
// Unseen-completed watermark (v0.15.1), the downloads twin
// of the inbox's sodium.notifSeenAt: history entries with
// status "completed" whose time is after dlSeenAt count as
// unread on the #dlBtn badge; opening the drawer moves the
// watermark to now and the count clears. The first run of
// this version seeds the watermark to now, so the existing
// history does not flood the badge.
let dlSeenAt = parseInt(localStorage.getItem("lokana.dlSeenAt") || "", 10);
if (!Number.isFinite(dlSeenAt)) {
  dlSeenAt = Date.now();
  localStorage.setItem("lokana.dlSeenAt", String(dlSeenAt));
}
function dlUnseenCount() {
  return downloads.reduce((n, d) => n + ((d.status || "completed") === "completed" && d.time > dlSeenAt ? 1 : 0), 0);
}
function markDlSeen() {
  dlSeenAt = Date.now();
  localStorage.setItem("lokana.dlSeenAt", String(dlSeenAt));
  scheduleConfigSave();
}

function saveDownloads() {
  storageSet("lokana.downloads", JSON.stringify(downloads.slice(0, 50)));
  scheduleConfigSave();
}

function sourceName(sourceId) {
  if (sourceId === "link-popup") return "Popup link";
  if (sourceId === "lokana-update") return "Update Lokana";
  const s = svcById(sourceId);
  return s ? s.name : sourceId;
}

function fmtBytes(n) {
  if (typeof n !== "number" || n < 0) return "";
  if (n < 1024) return n + " B";
  if (n < 1024 * 1024) return (n / 1024).toLocaleString("id-ID", { maximumFractionDigits: 1 }) + " KB";
  if (n < 1024 * 1024 * 1024) return (n / (1024 * 1024)).toLocaleString("id-ID", { maximumFractionDigits: 1 }) + " MB";
  return (n / (1024 * 1024 * 1024)).toLocaleString("id-ID", { maximumFractionDigits: 2 }) + " GB";
}

function hideDlMenu() {
  dlMenu.hidden = true;
  el("dlMenuBtn").setAttribute("aria-expanded", "false");
}

// The #dlBtn dressing: aggregate ring while anything runs
// (sum of bytes over the downloads whose total is known),
// a count badge for the running set when bytes cannot be
// aggregated, and — when nothing runs — the same badge
// showing how many completed downloads are still unseen
// (v0.15.1, replacing the old "just finished" dot). Called
// on every progress event.
function renderDlBtn() {
  let run = 0, got = 0, tot = 0;
  for (const r of runningDownloads.values()) {
    if (r.status === "downloading") run++;
    if (r.total > 0) { got += r.received; tot += r.total; }
  }
  const ring = el("dlRing");
  const count = el("dlCount");
  if (tot > 0) {
    ring.hidden = false;
    count.hidden = true;
    const pct = Math.max(0, Math.min(1, got / tot));
    el("dlRingFill").style.strokeDashoffset = String(100.53 * (1 - pct));
  } else if (run > 0) {
    ring.hidden = true;
    count.hidden = false;
    count.textContent = String(run);
  } else {
    ring.hidden = true;
    const unseen = dlUnseenCount();
    if (unseen > 0) {
      count.hidden = false;
      count.textContent = unseen > 99 ? "99+" : String(unseen);
    } else count.hidden = true;
  }
}

// The top-bar pill follows the running set: one download
// shows its name and percent, several collapse to a count
// with the aggregate percent. (The pill's show/hide still
// rides the Tauri start/finish counter below.)
function renderDlPill() {
  if (activeDownloads === 0) return;
  const pill = el("dlPill");
  const rows = [...runningDownloads.values()].filter(r => r.status === "downloading");
  let got = 0, tot = 0;
  for (const r of rows) if (r.total > 0) { got += r.received; tot += r.total; }
  const pct = tot > 0 ? " — " + Math.floor((got / tot) * 100) + "%" : "";
  if (rows.length === 1) pill.textContent = "Mengunduh: " + (rows[0].name || "file") + pct;
  else if (rows.length > 1) pill.textContent = rows.length + " unduhan berjalan" + pct;
  pill.hidden = false;
}

window.__TAURI__.event.listen("download-started", (e) => {
  activeDownloads += 1;
  const pill = el("dlPill");
  pill.textContent = "Mengunduh: " + String(e.payload || "file") + "…";
  pill.hidden = false;
});

// A service evicted while it was the active service (or the
// split companion) leaves a blank pane unless the UI clears
// its own pointers too (T7): Rust cleared its slots and says
// so here. Mirrors the active-clearing in setServiceDisabled.
window.__TAURI__.event.listen("service-evicted", async (e) => {
  const id = String(e.payload || "");
  if (!id) return;
  navState.delete(id);
  loadState.delete(id);
  if (companionId === id) await clearCompanion();
  // Rust cleared the extra_panes slot on eviction; drop the
  // matching paneIds choice too, or the shared zoom would keep
  // targeting a pane that is no longer on screen.
  for (const slot of [2, 3]) {
    if (paneIds[slot] === id) { paneIds[slot] = null; saveSplitPrefs(); }
  }
  if (activeId === id) {
    if (splitOn) await exitSplit();
    activeId = null;
    if (localStorage.getItem("lokana.lastActive") === id) localStorage.removeItem("lokana.lastActive");
    scheduleConfigSave();
    el("activeName").textContent = "Lokana";
    syncWelcome();
    showZoom();
  }
  render();
});

window.__TAURI__.event.listen("download-finished", (e) => {
  const [path, sourceId, success] = e.payload || [];
  activeDownloads = Math.max(0, activeDownloads - 1);
  if (activeDownloads === 0) el("dlPill").hidden = true;
  if (success && path) {
    const name = String(path).split(/[\\/]/).pop();
    downloads.unshift({
      name, path: String(path), source: sourceId || "", time: Date.now(),
      status: "completed", size: dlFinalSize.get(String(path)) ?? null,
    });
    saveDownloads();
    // This path really came from the app's own download flow
    // in this session (T8): it may be opened or installed
    // from the history drawer. Imported or older entries are
    // never added here.
    sessionDownloadPaths.add(String(path));
    if (sourceId === "lokana-update") { installerPath = String(path); refreshUpdateButtons(); verifyInstaller(); }
    showToast("Tersimpan: " + path, path);
    // A running row for this path is done either way; the
    // observer's own "completed" may land a beat later and
    // finds nothing to do.
    for (const [id, r] of runningDownloads) {
      if (r.path === String(path)) runningDownloads.delete(id);
    }
    renderDlBtn();
    if (!dlPanel.hidden) renderDownloads();
  } else if (!success) {
    showToast("Unduhan gagal atau dibatalkan.");
  }
});

// Progress stream from Rust's observer. Terminal states:
// completed just retires the running row (history belongs
// to download-finished above); cancelled / interrupted
// write their history row here — but only for a download
// that actually had a row, so backing out of the Save As
// dialog leaves no trace.
window.__TAURI__.event.listen("download-progress", (e) => {
  const p = e.payload || {};
  if (!p.id || p.source === "lokana-update") return;
  const prev = runningDownloads.get(p.id);
  const now = Date.now();
  const speed = prev && now > prev.at && p.received >= prev.received
    ? (p.received - prev.received) / ((now - prev.at) / 1000)
    : (prev ? prev.speed : 0);
  if (p.status === "completed") {
    if (p.path) {
      dlFinalSize.set(String(p.path), p.received);
      // If download-finished already wrote the history
      // entry (it carries no size of its own), patch it in.
      const entry = downloads.find(d => d.path === String(p.path) && (d.status || "completed") === "completed" && !d.size);
      if (entry) { entry.size = p.received; saveDownloads(); }
    }
    runningDownloads.delete(p.id);
  } else if (p.status === "cancelled" || (p.status === "interrupted" && !p.can_resume)) {
    runningDownloads.delete(p.id);
    if (prev) {
      downloads.unshift({
        name: p.name || prev.name || "file", path: p.path || prev.path || "",
        source: p.source || "", time: now,
        status: p.status === "cancelled" ? "cancelled" : "failed",
        size: null, reason: p.reason || "",
      });
      saveDownloads();
      // A real download attempt in this session, even though
      // it ended early: its (partial) file may still be
      // opened from the row, like before (T8).
      if (p.path || prev.path) sessionDownloadPaths.add(String(p.path || prev.path));
    }
  } else {
    runningDownloads.set(p.id, {
      id: p.id, source: p.source || "", name: p.name || (prev && prev.name) || "file",
      path: p.path || (prev && prev.path) || "", received: p.received || 0,
      total: typeof p.total === "number" ? p.total : -1,
      status: p.status, canResume: !!p.can_resume, reason: p.reason || "",
      speed, at: now,
    });
  }
  renderDlBtn();
  renderDlPill();
  if (!dlPanel.hidden) renderDownloads();
});

// Retire a running row whose Rust-side operation is gone
// for good (v0.16.1). Two roads lead here: Rust emits
// "download-orphaned" when it drops a tracked download
// because its source webview was destroyed, and the
// drawer-open reconciliation below reaches the same
// conclusion from download_live_ids. Either way the row
// moves to history as failed — never a zombie sitting in
// "Sedang berjalan" with buttons aimed at nothing (the
// frozen popup download: before this fix, closing the
// link popup dropped the operation silently and Jeda /
// Batal became clicks that did nothing, forever).
function retireOrphanedDownload(id, status, reason) {
  const prev = runningDownloads.get(id);
  if (!prev) return;
  runningDownloads.delete(id);
  // download-finished will never arrive for this one, so
  // settle the pill counter here like it does there.
  activeDownloads = Math.max(0, activeDownloads - 1);
  if (activeDownloads === 0) el("dlPill").hidden = true;
  downloads.unshift({
    name: prev.name || "file", path: prev.path || "",
    source: prev.source || "", time: Date.now(),
    status, size: null, reason: reason || "",
  });
  saveDownloads();
  renderDlBtn();
  renderDlPill();
  if (!dlPanel.hidden) renderDownloads();
}
window.__TAURI__.event.listen("download-orphaned", (e) => {
  retireOrphanedDownload(String(e.payload || ""), "failed", "Sumber unduhan ditutup");
});

// Reconciliation when the drawer opens (v0.16.1): ask
// Rust which downloads it still holds a live operation
// for and retire every running row that is not among
// them. Belt-and-braces next to the orphaned event — a
// row whose operation vanished through any path is
// caught here at the latest when the user looks.
async function reconcileRunningDownloads() {
  const live = await invoke("download_live_ids").catch(() => null);
  if (!Array.isArray(live)) return;
  const liveSet = new Set(live.map(String));
  for (const id of [...runningDownloads.keys()]) {
    if (!liveSet.has(id)) retireOrphanedDownload(id, "failed", "Sumber unduhan ditutup");
  }
}

async function refreshDlExistence() {
  const paths = [...new Set(downloads.map(d => d.path).filter(Boolean))];
  if (!paths.length) return;
  const res = await invoke("files_exist", { paths }).catch(() => null);
  if (!Array.isArray(res)) return;
  let changed = false;
  paths.forEach((p, i) => {
    if (dlExist.get(p) !== res[i]) { dlExist.set(p, res[i]); changed = true; }
  });
  if (changed && !dlPanel.hidden) renderDownloads();
}

function dlActBtn(label, fn) {
  const b = document.createElement("button");
  b.className = "dlActBtn";
  b.textContent = label;
  b.addEventListener("click", fn);
  return b;
}

// Icon-only actions for history rows (folder / trash),
// Feather paths drawn the same way as MG_ICONS/QUICK_ICONS.
const DL_ICONS = { copy: "content_copy", folder: "folder_open", trash: "delete" };
function dlIconBtn(icon, cls, label, fn) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "dlIconBtn" + (cls ? " " + cls : "");
  b.title = label;
  b.setAttribute("aria-label", label);
  b.innerHTML = msIcon(DL_ICONS[icon]);
  b.addEventListener("click", fn);
  return b;
}

function renderDownloads() {
  const list = el("dlList");
  list.innerHTML = "";
  const running = [...runningDownloads.values()].reverse();
  if (!running.length && !downloads.length) {
    const d = document.createElement("div");
    d.className = "dlEmpty";
    d.textContent = "Belum ada unduhan.";
    list.appendChild(d);
    return;
  }
  if (running.length) {
    const h = document.createElement("div");
    h.className = "inboxGroupHead";
    h.textContent = "Sedang berjalan";
    list.appendChild(h);
    for (const r of running) {
      const row = document.createElement("div");
      row.className = "dlRow dlRowCol";
      const info = document.createElement("div");
      info.className = "dlInfo";
      const name = document.createElement("div");
      name.className = "dlName";
      name.textContent = r.name;
      if (r.path) name.title = r.path;
      const meta = document.createElement("div");
      meta.className = "dlMeta";
      const src = sourceName(r.source);
      if (r.status === "paused") meta.textContent = src + " · Dijeda · " + fmtBytes(r.received) + " terunduh";
      else if (r.status === "interrupted") meta.textContent = src + " · Terputus" + (r.reason ? " — " + r.reason : "") + " · " + fmtBytes(r.received) + " terunduh";
      else if (r.total > 0) {
        meta.textContent = src + " · " + fmtBytes(r.received) + " dari " + fmtBytes(r.total)
          + (r.speed > 0 ? " · " + fmtBytes(Math.round(r.speed)) + "/dtk" : "");
      } else {
        meta.textContent = src + " · " + fmtBytes(r.received) + " terunduh";
      }
      info.append(name, meta);
      const bar = document.createElement("div");
      bar.className = "dlBar";
      const fill = document.createElement("div");
      fill.className = "dlBarFill";
      if (r.status === "downloading" && r.total > 0) {
        fill.style.transform = "scaleX(" + Math.max(0, Math.min(100, (r.received / r.total) * 100)) / 100 + ")";
      } else if (r.status === "downloading") {
        fill.classList.add("indet");
      } else {
        // Paused / interrupted: the bar freezes where it was.
        fill.style.transform = "scaleX(" + (r.total > 0 ? Math.max(0, Math.min(100, (r.received / r.total) * 100)) / 100 : 0) + ")";
      }
      bar.appendChild(fill);
      const acts = document.createElement("div");
      acts.className = "dlActs";
      if (r.status === "downloading") {
        acts.appendChild(dlActBtn("Jeda", () => invoke("download_pause", { id: r.id })
          .catch(() => showToast("Jeda gagal — unduhan sudah tidak berjalan."))));
      }
      if ((r.status === "paused" || r.status === "interrupted") && r.canResume) {
        acts.appendChild(dlActBtn("Lanjut", () => invoke("download_resume", { id: r.id })
          .catch(() => showToast("Lanjut gagal — unduhan sudah tidak bisa dilanjutkan."))));
      }
      // Batal always retires the row (v0.16.1): when Rust
      // reports the operation is already gone, the row is
      // retired locally as cancelled instead of the click
      // landing nowhere.
      acts.appendChild(dlActBtn("Batal", () => invoke("download_cancel", { id: r.id })
        .catch(() => retireOrphanedDownload(r.id, "cancelled", ""))));
      row.append(info, bar, acts);
      list.appendChild(row);
    }
  }
  // History under day heads, reusing the notification
  // drawer's grouping helpers (v0.11.1).
  let lastDay = null;
  for (const d of downloads) {
    const key = inboxDayKey(d.time);
    if (key !== lastDay) {
      lastDay = key;
      const h = document.createElement("div");
      h.className = "inboxGroupHead";
      h.textContent = inboxDayLabel(d.time);
      list.appendChild(h);
    }
    const status = d.status || "completed";
    const missing = d.path ? dlExist.get(d.path) === false : false;
    // History rows share the running rows' stacked shape:
    // the name gets the full row width instead of being
    // squeezed by three text buttons. There is no "Buka
    // file" button anymore — clicking the name opens the
    // file — and folder / delete are icon-only buttons on
    // the actions row, where Jeda/Batal sit on running rows.
    const row = document.createElement("div");
    row.className = "dlRow dlRowCol" + (missing ? " stale" : "");
    const info = document.createElement("div");
    info.className = "dlInfo";
    const name = document.createElement("div");
    name.className = "dlName";
    name.textContent = d.name;
    // The name opens the file whenever the file is actually
    // there — any status (a failed row's partial file counts);
    // a missing file's name stays plain text.
    const canOpen = !!d.path && !missing;
    if (canOpen) {
      name.classList.add("dlNameLink");
      name.title = "Buka file";
      name.setAttribute("role", "button");
      name.tabIndex = 0;
      const openIt = () => {
        // T8: only a file this session actually downloaded may
        // be opened from here. Older or imported history rows
        // can point anywhere on disk; open those from Explorer.
        if (!sessionDownloadPaths.has(d.path)) { showToast("File ini tidak diunduh di sesi ini — buka lewat File Explorer."); return; }
        invoke("open_file", { path: d.path }).catch(() => {});
      };
      name.addEventListener("click", openIt);
      name.addEventListener("keydown", (e) => {
        if (e.key === "Enter" || e.key === " ") { e.preventDefault(); openIt(); }
      });
    } else if (d.path) {
      name.title = d.path;
    }
    const meta = document.createElement("div");
    meta.className = "dlMeta";
    let metaText = sourceName(d.source)
      + (d.size ? " · " + fmtBytes(d.size) : "")
      + " · " + new Date(d.time).toLocaleString("id-ID");
    if (status === "failed") metaText += " · Gagal" + (d.reason ? " — " + d.reason : "");
    if (status === "cancelled") metaText += " · Dibatalkan";
    if (missing) metaText += " · Berkas tidak ditemukan";
    meta.textContent = metaText;
    if (status === "failed") meta.classList.add("dlStatusFail");
    info.append(name, meta);
    const acts = document.createElement("div");
    acts.className = "dlActs";
    if ((status === "completed" && !missing) || (status === "failed" && d.path && !missing)) {
        acts.appendChild(dlIconBtn("copy", "", "Salin file (tinggal Ctrl+V di WhatsApp)", async () => {
          // Same session gate as open/reveal: an imported download
          // history must not point copy at an arbitrary local file.
          if (!sessionDownloadPaths.has(d.path)) { showToast("File ini tidak diunduh di sesi ini — buka lewat File Explorer."); return; }
          try {
            await invoke("copy_file_to_clipboard", { path: d.path });
            showToast("File disalin — tekan Ctrl+V di WhatsApp untuk mengirim.");
          } catch (err) {
            showToast(typeof err === "string" ? err : "Gagal menyalin file.");
          }
        }));
      acts.appendChild(dlIconBtn("folder", "", "Buka folder", () => {
        // S31: same session gate as open_file — only a file this
        // session actually downloaded may have its folder revealed.
        if (!sessionDownloadPaths.has(d.path)) { showToast("File ini tidak diunduh di sesi ini — buka lewat File Explorer."); return; }
        invoke("reveal_file", { path: d.path }).catch(() => {});
      }));
    }
    acts.appendChild(dlIconBtn("trash", "danger", "Hapus", () => {
      downloads = downloads.filter(x => x !== d);
      saveDownloads();
      renderDownloads();
    }));
    row.append(info, acts);
    list.appendChild(row);
  }
}

// Opening the downloads drawer, shared by the top-bar
// button and the command palette (v0.16.0). Opening marks
// every completed download as seen (v0.15.1): the badge
// count clears.
function openDownloads() {
  markDlSeen();
  renderDlBtn();
  renderDownloads();
  refreshDlExistence();
  reconcileRunningDownloads();
  // Downloads stay temporary (v0.19.0): over a pinned
  // notification panel they swap the drawer content at the
  // same width, and any outside press swaps back.
  showDrawer(inboxPinnedPref && drawerState !== "closed" ? "downloadsOverPin" : "downloads",
    { focus: true });
}
el("dlBtn").addEventListener("click", () => {
  if (drawerState === "downloads") { closeDrawer(); return; }
  if (drawerState === "downloadsOverPin") { showDrawer("inboxPinned", { noAnim: true }); return; }
  openDownloads();
});
el("dlClose").addEventListener("click", () => {
  if (drawerState === "downloadsOverPin") showDrawer("inboxPinned", { noAnim: true });
  else closeDrawer();
});
el("dlMenuBtn").addEventListener("click", () => {
  const show = dlMenu.hidden;
  if (show) {
    dlMenu.hidden = false;
    el("dlMenuBtn").setAttribute("aria-expanded", "true");
    // S20: the arrow-key handler only works on a focused menu —
    // put focus on its first item when it opens.
    const first = dlMenu.querySelector(".popItem:not([disabled])");
    if (first) first.focus();
  } else {
    hideDlMenu();
  }
});
// "Bersihkan yang selesai": only the completed entries go,
// as the label promises — failed and cancelled rows stay,
// they are the ones a user may still want to inspect.
// Entries without a status read as "completed" everywhere
// else in this drawer, so they go too. Running downloads
// are not history and stay untouched.
el("dlClearDone").addEventListener("click", () => {
  hideDlMenu();
  if (!downloads.length) return;
  downloads = downloads.filter(d => (d.status || "completed") !== "completed");
  saveDownloads();
  renderDownloads();
});

// Notification drawer (v0.11.0, Jalur B tahap 2; drawer
// redesign v0.11.1 after the UI research of 28 Nov): every
// page notification the bridge script records, across all
// services, in one right-side drawer. Rust persists the
// store (notifications.json); this side mirrors it for
// rendering. "Unread" = entries that arrived since the
// drawer was last opened; the watermark lives in
// localStorage and rides the config mirror like every other
// durable setting. The drawer only ever shows what the
// page-side hooks caught — a notification born purely
// inside a service worker can slip past it (the Windows
// toasts are unaffected either way).
//
// v0.11.1 shape (the approved research package): the drawer
// PUSHES the active service aside, in split mode both panes
// shrink beside it (v0.19.0) — Rust owns that
// geometry through set_drawer_open, driven from the drawer
// state machine so every transition restores the service
// rect. Unread entries keep a per-item dot for
// the whole open session: the set is snapshotted BEFORE the
// watermark moves (inboxUnreadSnapshot), so the badge can
// clear immediately while the dots stay until the next open.
let inboxItems = [];
let waChatItems = [];
// Ringkasan unread lama per layanan (v0.3.19-23): badge WA
// 99+/68 berasal dari judul, sedangkan notifikasi lama bisa
// tidak pernah ter-record/SW sudah bersih. Satu baris ringkas
// per akun memastikan panel tidak kosong bohong; tanpa isi chat.
let unreadSummary = {};
try { unreadSummary = JSON.parse(localStorage.getItem("lokana.unreadSummary") || "{}") || {}; } catch { unreadSummary = {}; }
function saveUnreadSummary() {
  try { localStorage.setItem("lokana.unreadSummary", JSON.stringify(unreadSummary)); } catch {}
  try { scheduleConfigSave(); } catch {}
}
function inboxKey(n) {
  return [n.service_id || "", n.at_ms || 0, n.title || "", n.body || "", n.summary ? "summary" : (n.waChat ? "wa:" + (n.chat_key || n.title || "") : (n.tag || ""))].join("|");
}
function waTimeApprox(label, fallback) {
  const text = String(label || "").trim().toLowerCase();
  const now = new Date();
  const day = (offset, h = 12, m = 0) => new Date(now.getFullYear(), now.getMonth(), now.getDate() - offset, h, m).getTime();
  let m = text.match(/^(\d{1,2})[.:](\d{2})$/);
  if (m) return day(0, +m[1], +m[2]);
  if (text === "kemarin" || text === "yesterday") return day(1);
  const days = { minggu:0, senin:1, selasa:2, rabu:3, kamis:4, jumat:5, sabtu:6, sunday:0, monday:1, tuesday:2, wednesday:3, thursday:4, friday:5, saturday:6 };
  if (text in days) {
    let offset = (now.getDay() - days[text] + 7) % 7;
    if (!offset) offset = 7;
    return day(offset);
  }
  m = text.match(/^(\d{1,2})[\/-](\d{1,2})(?:[\/-](\d{2,4}))?$/);
  if (m) {
    let year = m[3] ? +m[3] : now.getFullYear();
    if (year < 100) year += 2000;
    return new Date(year, +m[2] - 1, +m[1], 12, 0).getTime();
  }
  return fallback || Date.now();
}
function inboxAllItems() {
  const details = waChatItems
    .filter(c => c && c.unread > 0 && svcById(c.service_id) && notifModeOf(svcById(c.service_id)) !== "deny")
    .map(c => ({
      service_id: c.service_id,
      title: c.name || "(tanpa nama)",
      body: c.preview || "(tanpa cuplikan)",
      at_ms: waTimeApprox(c.time_label, c.at_ms),
      seen_at_ms: c.at_ms || Date.now(),
      time_label: c.time_label || "",
      unread_count: c.unread,
      muted_chat: !!c.muted,
      pinned_chat: !!c.pinned,
      chat_key: c.chat_key || "",
      order: c.order || 0,
      waChat: true,
    }));
  const detailByService = new Map();
  for (const d of details) detailByService.set(d.service_id, (detailByService.get(d.service_id) || 0) + d.unread_count);
  const summaries = Object.entries(unreadSummary)
    .filter(([id, v]) => v && v.count > 0 && svcById(id))
    .map(([service_id, v]) => {
      const shown = detailByService.get(service_id) || 0;
      const residual = Math.max(0, v.count - shown);
      if (!residual) return null;
      return {
        service_id,
        title: residual + " pesan lain belum dibaca",
        body: shown
          ? "Detail di atas baru sebagian dari daftar terlihat. Klik untuk membuka akun ini."
          : "Terakhir terlihat dari badge. Klik untuk membuka akun ini.",
        at_ms: v.at_ms || Date.now(),
        summary: true,
      };
    })
    .filter(Boolean);
  const detailKeys = new Set(details.map(d => d.service_id + "|" + d.title.toLowerCase()));
  const history = inboxItems.filter(n => {
    const svc = svcById(n.service_id);
    if (!svc || hostOf(svc.url) !== "web.whatsapp.com") return true;
    return !detailKeys.has(n.service_id + "|" + String(n.title || "").toLowerCase());
  });
  return [...details, ...summaries, ...history]
    .sort((a, b) => (b.at_ms - a.at_ms) || ((a.order || 0) - (b.order || 0)));
}
let inboxSeenAt = parseInt(localStorage.getItem("lokana.notifSeenAt") || "0", 10) || 0;
let inboxUnreadSnapshot = new Set();

function hideInboxMenu() {
  inboxMenu.hidden = true;
  el("inboxMenuBtn").setAttribute("aria-expanded", "false");
}

function inboxUnreadCount() {
  return inboxAllItems().reduce((n, x) => n + (x.at_ms > inboxSeenAt ? 1 : 0), 0);
}
function renderInboxBadge(popped) {
  const bd = el("inboxBadge");
  // Mode Senyap (v0.13.0): the badge is not drawn while
  // silence is effective; the count and the watermark keep
  // running underneath and it reappears as it was.
  if (muteOnNow()) { bd.hidden = true; return; }
  const n = inboxUnreadCount();
  if (!n) { bd.hidden = true; return; }
  bd.hidden = false;
  bd.textContent = n > 99 ? "99+" : String(n);
  if (popped) popBadge(bd);
}
function saveInboxSeenAt() {
  localStorage.setItem("lokana.notifSeenAt", String(inboxSeenAt));
  scheduleConfigSave();
}

// "5 mnt lalu" while it is fresh; a plain date + time once it
// is a day old, when a relative label stops meaning anything.
function relTimeNotif(ms) {
  const diff = Date.now() - ms;
  if (diff < 60 * 1000) return "baru saja";
  if (diff < 60 * 60 * 1000) return Math.floor(diff / 60000) + " mnt lalu";
  if (diff < 24 * 60 * 60 * 1000) return Math.floor(diff / 3600000) + " jam lalu";
  return new Date(ms).toLocaleString("id-ID", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
}

// Day grouping for the drawer list (v0.11.1): "Hari ini" and
// "Kemarin" by local calendar day, a full id-ID date after
// that. Entries arrive newest-first, so equal keys are always
// adjacent and a header goes in whenever the key changes.
function inboxDayKey(ms) {
  const d = new Date(ms);
  return d.getFullYear() + "-" + d.getMonth() + "-" + d.getDate();
}
function inboxDayLabel(ms) {
  const startOf = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((startOf(new Date()) - startOf(new Date(ms))) / 86400000);
  if (days <= 0) return "Hari ini";
  if (days === 1) return "Kemarin";
  return new Date(ms).toLocaleDateString("id-ID", { day: "numeric", month: "long", year: "numeric" });
}

// Balas dari panel (v0.3.20): manual adalah default — Pak
// sendiri yang menulis dan menekan kirim. "Bantu AI" hanya
// mengisi draft yang bisa diedit, tidak pernah mengirim.
const replyDrafts = new Map();
const replyStatus = new Map();
const pendingReplies = new Map();
let replyOpenKey = "";
let inboxQuery = "";
function replyKey(n) { return n.service_id + "|" + (n.title || ""); }
const REPLY_TEMPLATES = ["Siap, terima kasih.", "Baik, nanti saya kabari lagi.", "Mohon tunggu sebentar ya."];
function replyReasonText(reason) {
  return {
    "ambiguous": "Ada chat bernama sama, Lokana tidak menebak. Buka WhatsApp dan balas manual di sana.",
    "not-found": "Chat tidak ditemukan di daftar WhatsApp. Balasan belum terkirim.",
    "wrong-chat": "Chat yang terbuka tidak cocok dengan tujuan. Balasan dibatalkan demi keamanan.",
    "not-opened": "Chat belum bisa dibuka otomatis. Balasan belum terkirim.",
    "composer-not-empty": "Composer WhatsApp chat itu sudah berisi draft. Lokana tidak menimpanya; selesaikan draft itu dulu.",
    "fill-failed": "Teks gagal masuk ke composer WhatsApp. Balasan belum terkirim.",
    "unverified": "Belum terverifikasi terkirim. Cek chatnya di WhatsApp sebelum mengirim ulang.",
    "empty": "Pesan kosong.",
    "preview-changed": "Pesan terakhir chat itu sudah berubah. Balasan dibatalkan; periksa panel lagi lalu konfirmasi ulang.",
    "busy": "Balasan lain sedang dikirim. Tunggu selesai dulu.",
    "cancelled": "Balasan dibatalkan (aplikasi dikunci). Belum terkirim.",
    "send-not-found": "Tombol kirim WhatsApp tidak ditemukan. Balasan belum terkirim.",
    "too-long": "Balasan lebih dari 2000 karakter. Pendekkan dulu.",
  }[reason] || "Balasan gagal terkirim. Cek chatnya di WhatsApp.";
}

function renderInbox() {
  const ae = document.activeElement;
  if (ae && ae.classList && ae.classList.contains("inboxReplyText")) return;
  const q = inboxQuery.trim().toLowerCase();
  const allInboxItems = inboxAllItems().filter(x => !q ||
    String(x.title || "").toLowerCase().includes(q) ||
    String(x.body || "").toLowerCase().includes(q) ||
    String((svcById(x.service_id) || {}).name || "").toLowerCase().includes(q));
  const inboxSig = renderSig([
    allInboxItems.map(x => [x.at_ms, x.service_id || "", x.title || "", x.body || "", x.unread_count || "", x.time_label || "", x.chat_key || ""].join("|")).join(";"),
    [...inboxUnreadSnapshot].sort().join(","),
    services.map(x => x.id + x.name).join(","),
    replyOpenKey, q,
    [...replyStatus.entries()].map(([k, v]) => k + "=" + v).join(";"),
  ]);
  if (!panelChanged("inbox", inboxSig) && el("inboxList").children.length) return;
  const list = el("inboxList");
  list.innerHTML = "";
  if (!allInboxItems.length) {
    const wrap = document.createElement("div");
    wrap.className = "inboxEmpty";
    const ic = document.createElement("span");
    ic.className = "inboxEmptyIcon";
    ic.innerHTML = msIcon("inbox", "msIcon msIconHuge");
    const t = document.createElement("div");
    t.className = "inboxEmptyTitle";
    t.textContent = q ? "Tidak ada yang cocok" : "Belum ada notifikasi tercatat";
    const sub = document.createElement("div");
    sub.className = "inboxEmptySub";
    sub.textContent = q ? "Coba kata kunci lain." : "Notifikasi dari semua layanan akan terkumpul di sini.";
    wrap.append(ic, t, sub);
    list.appendChild(wrap);
    panelSigCommit("inbox", inboxSig);
    return;
  }
  let lastDay = null;
  for (const n of allInboxItems) {
    const key = inboxDayKey(n.at_ms);
    if (key !== lastDay) {
      lastDay = key;
      const h = document.createElement("div");
      h.className = "inboxGroupHead";
      h.textContent = inboxDayLabel(n.at_ms);
      list.appendChild(h);
    }
    const s = svcById(n.service_id);
    const unread = inboxUnreadSnapshot.has(inboxKey(n));
    const row = document.createElement("div");
    row.className = "inboxRow" + (unread ? " unread" : "");
    const ic = document.createElement("span");
    ic.className = "inboxIcon";
    if (s && s.img) {
      const im = document.createElement("img");
      im.src = s.img; im.alt = "";
      const f = imgFilter(s); if (f) im.style.filter = f;
      im.onerror = () => { im.replaceWith(iconVisual(s, 16)); if (s.color) ic.style.background = s.color; };
      ic.appendChild(im);
    } else if (s) {
      ic.appendChild(iconVisual(s, 16));
      if (s.color) ic.style.background = s.color;
    } else {
      // The owning service was deleted after the notification
      // arrived: the entry stays readable, just without a
      // live icon or a click target.
      const t = document.createElement("span");
      t.className = "txtIcon";
      t.textContent = n.service_id.slice(0, 2);
      ic.appendChild(t);
    }
    const main = document.createElement("div");
    main.className = "inboxMain";
    const head = document.createElement("div");
    head.className = "inboxHead";
    const svc = document.createElement("span");
    svc.className = "inboxSvc";
    svc.textContent = s ? s.name : n.service_id;
    const time = document.createElement("span");
    time.className = "inboxTime";
    time.textContent = n.time_label || relTimeNotif(n.at_ms);
    head.append(svc, time);
    if (unread) {
      const dot = document.createElement("span");
      dot.className = "inboxDot";
      dot.title = "Belum dibaca";
      head.appendChild(dot);
    }
    const title = document.createElement("div");
    title.className = "inboxTitle";
    title.textContent = n.title || "(tanpa judul)";
    if (n.waChat && n.unread_count) {
      const pill = document.createElement("span");
      pill.className = "inboxUnreadPill" + (n.muted_chat ? " muted" : "");
      pill.textContent = n.unread_count > 99 ? "99+" : String(n.unread_count);
      pill.title = n.unread_count + " pesan belum dibaca" + (n.muted_chat ? " (chat dibisukan)" : "");
      title.appendChild(pill);
    }
    main.append(head, title);
    if (n.body) {
      const body = document.createElement("div");
      body.className = "inboxBody";
      body.textContent = n.body;
      main.appendChild(body);
    }
    if (n.waChat && (n.muted_chat || n.pinned_chat || Date.now() - (n.seen_at_ms || 0) > 120000)) {
      const meta = document.createElement("div");
      meta.className = "inboxMeta";
      meta.textContent = [
        n.pinned_chat ? "Disematkan" : "",
        n.muted_chat ? "Dibisukan" : "",
        Date.now() - (n.seen_at_ms || 0) > 120000 ? "Terakhir terlihat " + relTimeNotif(n.seen_at_ms) : "",
      ].filter(Boolean).join(" · ");
      main.appendChild(meta);
    }
    row.append(ic, main);
    if (s && !disabled.has(s.id)) {
      row.classList.add("clickable");
      row.title = n.waChat ? "Lihat chat " + n.title + " di " + s.name : "Buka " + s.name;
      const openTarget = async () => {
        await switchTo(s);
        if (n.waChat) {
          setTimeout(() => {
            invoke("open_wa_chat", { id: s.id, name: n.title, preview: n.body }).catch(() => {
              showToast("Chat belum bisa dibuka otomatis. Akun " + s.name + " sudah dibuka.");
            });
          }, 450);
        }
      };
      row.addEventListener("click", openTarget);
      if (n.waChat) {
        const key = replyKey(n);
        const actions = document.createElement("div");
        actions.className = "inboxActions";
        const show = document.createElement("button");
        show.type = "button";
        show.className = "inboxShowBtn";
        show.textContent = "Lihat chat";
        show.setAttribute("aria-label", "Lihat chat " + n.title + " di " + s.name);
        show.addEventListener("click", (ev) => { ev.stopPropagation(); openTarget(); });
        const replyBtn = document.createElement("button");
        replyBtn.type = "button";
        replyBtn.className = "inboxShowBtn inboxReplyBtn";
        replyBtn.textContent = "Balas";
        replyBtn.setAttribute("aria-label", "Balas chat " + n.title + " di " + s.name);
        replyBtn.setAttribute("aria-expanded", replyOpenKey === key ? "true" : "false");
        replyBtn.addEventListener("click", (ev) => {
          ev.stopPropagation();
          replyOpenKey = replyOpenKey === key ? "" : key;
          renderInbox();
          const ta = el("inboxList").querySelector(".inboxReplyText");
          if (ta) ta.focus();
        });
        actions.append(show, replyBtn);
        main.appendChild(actions);
        if (replyOpenKey === key) {
          const box = document.createElement("div");
          box.className = "inboxReplyBox";
          box.addEventListener("click", (ev) => ev.stopPropagation());
          const to = document.createElement("div");
          to.className = "inboxReplyTo";
          to.textContent = "Membalas via " + s.name + " ke " + n.title;
          box.appendChild(to);
          const ta = document.createElement("textarea");
          ta.className = "inboxReplyText";
          ta.rows = 3;
          ta.maxLength = 2000;
          ta.placeholder = "Tulis balasan untuk " + n.title + "…";
          ta.setAttribute("aria-label", "Balasan untuk " + n.title + " di " + s.name);
          ta.value = replyDrafts.get(key) || "";
          ta.addEventListener("input", () => replyDrafts.set(key, ta.value));
          const chips = document.createElement("div");
          chips.className = "inboxReplyChips";
          for (const tpl of REPLY_TEMPLATES) {
            const chip = document.createElement("button");
            chip.type = "button";
            chip.className = "inboxChip";
            chip.textContent = tpl;
            chip.title = "Isi draft (tidak langsung terkirim)";
            chip.addEventListener("click", () => {
              // Template tidak menimpa draft Pak: ditambahkan
              // di akhir bila draft sudah berisi.
              ta.value = ta.value.trim() ? ta.value.replace(/\s+$/, "") + " " + tpl : tpl;
              replyDrafts.set(key, ta.value);
              ta.focus();
            });
            chips.appendChild(chip);
          }
          const btns = document.createElement("div");
          btns.className = "inboxReplyBtns";
          const aiBtn = document.createElement("button");
          aiBtn.type = "button";
          aiBtn.className = "btnGhost inboxAiBtn";
          aiBtn.textContent = "Bantu AI";
          aiBtn.title = "AI hanya membuat draft; Bapak tetap yang mengedit dan menekan kirim";
          aiBtn.addEventListener("click", async () => {
            aiBtn.disabled = true;
            aiBtn.textContent = "AI menulis…";
            try {
              const draft = await invoke("ai_reply_draft", {
                chatName: n.title, preview: n.body || "", currentDraft: ta.value || "",
              });
              ta.value = String(draft || "");
              replyDrafts.set(key, ta.value);
              replyStatus.set(key, "Draft dari AI — periksa dan edit dulu, lalu tekan Kirim.");
            } catch (err) {
              replyStatus.set(key, String((err && err.message) || err || "AI gagal membuat draft."));
            }
            aiBtn.disabled = false;
            aiBtn.textContent = "Bantu AI";
            renderInbox();
            const ta2 = el("inboxList").querySelector(".inboxReplyText");
            if (ta2) ta2.focus();
          });
          const cancelBtn = document.createElement("button");
          cancelBtn.type = "button";
          cancelBtn.className = "btnGhost";
          cancelBtn.textContent = "Batal";
          cancelBtn.addEventListener("click", () => { replyOpenKey = ""; renderInbox(); });
          const sendBtn = document.createElement("button");
          sendBtn.type = "button";
          sendBtn.className = "btnPrimary inboxSendBtn";
          sendBtn.textContent = "Kirim";
          sendBtn.addEventListener("click", () => {
            const text = (ta.value || "").trim();
            if (!text) { replyStatus.set(key, "Tulis balasannya dulu."); renderInbox(); return; }
            if (text.length > 2000) { replyStatus.set(key, replyReasonText("too-long")); renderInbox(); return; }
            if ([...pendingReplies.values()].some(x => x.key === key)) return;
            openConfirm({
              title: "Kirim balasan ini?",
              body: "Ke: " + n.title + " (" + s.name + ")" +
                (n.body ? "\nMembalas: \"" + n.body + "\"" : "") +
                "\n\n\"" + text + "\"",
              okLabel: "Kirim",
              returnTo: inboxPanel,
              onOk: async () => {
                const nonce = (crypto.randomUUID ? crypto.randomUUID() : "r" + Date.now() + "-" + Math.random().toString(36).slice(2, 14));
                pendingReplies.set(nonce, { key, svcId: s.id, svcName: s.name, title: n.title });
                setTimeout(() => {
                  if (!pendingReplies.has(nonce)) return;
                  pendingReplies.delete(nonce);
                  replyStatus.set(key, replyReasonText("unverified"));
                  if (!inboxPanel.hidden) renderInbox();
                }, 45000);
                replyStatus.set(key, "Mengirim…");
                replyOpenKey = key;
                renderInbox();
                try {
                  await invoke("reply_wa_chat", { id: s.id, name: n.title, preview: n.body || "", text, nonce });
                } catch (err) {
                  pendingReplies.delete(nonce);
                  replyStatus.set(key, "Gagal: " + String((err && err.message) || err || "layanan belum hidup") + ". Buka akunnya dulu lalu coba lagi.");
                  renderInbox();
                }
              },
            });
          });
          btns.append(aiBtn, cancelBtn, sendBtn);
          box.append(ta, chips, btns);
          const st = replyStatus.get(key);
          if (st) {
            const status = document.createElement("div");
            status.className = "inboxReplyStatus";
            status.textContent = st;
            box.appendChild(status);
          }
          main.appendChild(box);
        }
      }
    }
    list.appendChild(row);
  }
  panelSigCommit("inbox", inboxSig);
}

async function openInbox() {
  try {
    const chats = await invoke("wa_chats_list");
    if (Array.isArray(chats)) waChatItems = chats;
  } catch { /* snapshot lama tetap dipakai, berlabel terakhir terlihat */ }
  try {
    const list = await invoke("notifications_list");
    if (Array.isArray(list)) {
      const seen = new Set();
      inboxItems = list.filter(n => {
        const k = [n.service_id, n.at_ms, n.title, n.body, n.tag || ""].join("|");
        if (seen.has(k)) return false;
        seen.add(k); return true;
      });
    }
  } catch { /* mirror lama tetap dipakai */ }
  // Snapshot the unread set BEFORE the watermark moves: the
  // badge clears as soon as the drawer opens (as before), but
  // these entries keep their dot + tint for the whole open
  // session and only lose them on the NEXT open (v0.11.1,
  // research decision D3). Entries arriving while the drawer
  // is open are never in the snapshot, so they get no dot.
  inboxUnreadSnapshot = new Set(inboxAllItems().filter(x => x.at_ms > inboxSeenAt).map(inboxKey));
  renderInbox();
  await showDrawer(inboxPinnedPref ? "inboxPinned" : "inbox", { focus: true });
  // Opening the drawer reads everything in it: the watermark
  // moves to the newest entry and the badge clears. A pin
  // suspended by a narrow window shows nothing, so it reads
  // nothing either (v0.19.0) — the badge stays honest until
  // the panel is actually on screen.
  if (drawerVisible()) { const all = inboxAllItems(); if (all.length) inboxSeenAt = Math.max(inboxSeenAt, all[0].at_ms); }
  saveInboxSeenAt();
  renderInboxBadge(false);
}

el("inboxBtn").addEventListener("click", () => {
  // While pinned, the opener button releases the pin and
  // closes the panel (v0.19.0) — the agreed way out, next to
  // the X button. A temporary drawer just toggles.
  if (drawerState === "inboxPinned" || drawerState === "downloadsOverPin") {
    inboxPinnedPref = false;
    saveInboxPinnedPref();
    closeDrawer();
    return;
  }
  if (drawerState === "inbox") { closeDrawer(); return; }
  openInbox();
});
el("inboxClose").addEventListener("click", () => {
  if (inboxPinnedPref) { inboxPinnedPref = false; saveInboxPinnedPref(); }
  closeDrawer();
});
// The pin button itself only toggles the preference: pinning
// keeps the panel where it is; unpinning leaves it open as a
// temporary drawer that the next outside press dismisses.
el("inboxPinBtn").addEventListener("click", async () => {
  inboxPinnedPref = !inboxPinnedPref;
  saveInboxPinnedPref();
  if (inboxPinnedPref) {
    await showDrawer("inboxPinned", { noAnim: true });
  } else if (drawerState === "inboxPinned") {
    await showDrawer("inbox", { noAnim: true });
  } else {
    paintDrawer();
  }
});
el("inboxMenuBtn").addEventListener("click", () => {
  const show = inboxMenu.hidden;
  if (show) {
    inboxMenu.hidden = false;
    el("inboxMenuBtn").setAttribute("aria-expanded", "true");
    // S20: the arrow-key handler only works on a focused menu —
    // put focus on its first item when it opens.
    const first = inboxMenu.querySelector(".popItem:not([disabled])");
    if (first) first.focus();
  } else {
    hideInboxMenu();
  }
});
// "Tandai semua dibaca": moves the watermark and drops the
// dots in the open drawer — the entries themselves stay.
el("inboxMarkRead").addEventListener("click", () => {
  hideInboxMenu();
  { const all = inboxAllItems(); if (all.length) inboxSeenAt = Math.max(inboxSeenAt, all[0].at_ms); }
  inboxUnreadSnapshot = new Set();
  saveInboxSeenAt();
  renderInboxBadge(false);
  renderInbox();
});
el("inboxClear").addEventListener("click", () => {
  hideInboxMenu();
  if (!inboxAllItems().length) return;
  openConfirm({
    title: "Bersihkan semua notifikasi?",
    body: "Seluruh riwayat di panel notifikasi dihapus. Notifikasi Windows dari layanannya sendiri tidak terpengaruh.",
    okLabel: "Bersihkan",
    returnTo: inboxPanel,
    onOk: async () => {
      await invoke("notifications_clear").catch(() => {});
      inboxItems = [];
      waChatItems = [];
      unreadSummary = {};
      saveUnreadSummary();
      renderInboxBadge(false);
      await openInbox();
    },
  });
});

// New entries arrive live from Rust: the badge ticks up, and
// an open drawer re-renders (its entries are read by
// definition, so the watermark follows along; the new entry
// is not in the unread snapshot, so it gets no dot).
const lastSvcNotifToastAt = new Map();
function showServiceNotifToast(svc, text) {
  if (!svc || disabled.has(svc.id) || muteOnNow()) return;
  if (!(excelMainOpen || activeId !== svc.id)) return;
  const now = Date.now();
  if (now - (lastSvcNotifToastAt.get(svc.id) || 0) < 5000) return;
  lastSvcNotifToastAt.set(svc.id, now);
  showToast(text);
  const t = el("toast");
  t.classList.add("clickable");
  t.onclick = () => { t.classList.remove("clickable"); t.onclick = null; switchTo(svc); };
}
window.__TAURI__.event.listen("notif-added", (e) => {
  const n = e.payload;
  if (!n || typeof n.at_ms !== "number") return;
  inboxItems.unshift(n);
  if (inboxItems.length > 200) inboxItems.length = 200;
  if (!inboxPanel.hidden) {
    inboxSeenAt = Math.max(inboxSeenAt, n.at_ms);
    saveInboxSeenAt();
    renderInbox();
  }
  renderInboxBadge(true);
  // Pesan masuk walau lagi di Excel/layanan lain: toast bisa
  // diklik lompat ke chat-nya. Tidak auto-reply, tidak blast.
  const svc = svcById(n.service_id);
  showServiceNotifToast(svc, svc ? svc.name + ": " + (n.title || "Pesan baru") + " — klik untuk membuka" : "");
});

window.__TAURI__.event.listen("wa-chats-updated", (e) => {
  if (!Array.isArray(e.payload)) return;
  waChatItems = e.payload;
  if (!inboxPanel.hidden) renderInbox();
  renderInboxBadge(false);
});
window.__TAURI__.event.listen("wa-open-result", (e) => {
  const [, ok, reason] = Array.isArray(e.payload) ? e.payload : [];
  if (ok) return;
  showToast(reason === "ambiguous"
    ? "Ada chat bernama sama, jadi Lokana tidak menebak. Pilih chatnya di WhatsApp."
    : "Chat tidak ditemukan di daftar WhatsApp. Akunnya sudah dibuka.");
});
window.__TAURI__.event.listen("wa-reply-result", (e) => {
  const [svcId, nonce, ok, reason] = Array.isArray(e.payload) ? e.payload : [];
  const pending = pendingReplies.get(nonce);
  if (!pending || pending.svcId !== svcId) return;
  pendingReplies.delete(nonce);
  if (ok) {
    replyDrafts.delete(pending.key);
    replyStatus.set(pending.key, "Terkirim ke " + pending.title + " (" + pending.svcName + ").");
    showToast("Balasan terkirim ke " + pending.title + ".");
  } else {
    replyStatus.set(pending.key, replyReasonText(reason));
    showToast("Balasan belum terkirim ke " + pending.title + ".");
  }
  if (!inboxPanel.hidden) renderInbox();
});
el("inboxSearch").addEventListener("input", (e) => {
  inboxQuery = e.target.value || "";
  renderInbox();
});

// A pointerdown on a service page while the drawer strip is
// taken (v0.12.2; any drawer since v0.14.0): the bridge
// reports the press, Rust gates it on the drawer flag (the
// page itself never learns the drawer state) and forwards it
// here. It is an outside press (v0.19.0): downloads over the
// pin fall back to the pinned notifications, a temporary
// drawer closes, and the pinned panel itself ignores it.
window.__TAURI__.event.listen("page-pointer", () => {
  drawerOutsidePress();
});

invoke("wa_chats_list").then((list) => {
  waChatItems = Array.isArray(list) ? list : [];
  if (!inboxPanel.hidden) renderInbox();
}).catch(() => {});
invoke("notifications_list").then((list) => {
  inboxItems = Array.isArray(list) ? list : [];
  renderInboxBadge(false);
  // A pinned panel may already be up before the list lands.
  if (!inboxPanel.hidden) inboxBecameVisible();
}).catch(() => {});
// A fresh UI always starts with the drawer strip free: reset
// the Rust flag so a UI reload mid-drawer cannot strand the
// active service in its shrunken rect (v0.11.1). A pinned
// panel reopens from the preference once boot restore
// finishes (applyInboxPinnedPref), not from here.
invoke("set_drawer_open", { open: false }).catch(() => {});
el("reloadBtn").addEventListener("click", () => { invoke("reload_service").catch(() => {}); });
// Fullscreen streaming (v0.3.20): tombol/F11 memperluas
// layanan aktif; tombol fullscreen bawaan YouTube/streaming
// juga bekerja lewat watcher Rust. Excel disembunyikan
// selama fullscreen dan dipulihkan sesudahnya.
let serviceFullscreen = false;
el("fsBtn").addEventListener("click", () => {
  invoke("toggle_service_fullscreen").catch(() => showToast("Belum ada layanan aktif untuk fullscreen."));
});
window.__TAURI__.event.listen("service-fullscreen", async (e) => {
  serviceFullscreen = !!e.payload;
  el("fsBtn").setAttribute("aria-pressed", serviceFullscreen ? "true" : "false");
  if (serviceFullscreen) {
    if (typeof xlEmbedHideNow === "function") await xlEmbedHideNow();
  } else if (typeof xlEmbedSync === "function") {
    xlEmbedSync(false);
    setTimeout(() => xlEmbedSync(false), 250);
  }
});
document.addEventListener("keydown", (e) => {
  const t = e.target;
  const typing = t && (t.isContentEditable || /INPUT|TEXTAREA|SELECT/.test(t.tagName || ""));
  if (e.key === "F11" && !typing && !excelMainOpen) {
    e.preventDefault();
    invoke("toggle_service_fullscreen").catch(() => {});
  }
});

el("sidebarToggleBtn").addEventListener("click", () => { toggleSidebar(); });

// Back / forward / copy-address (v0.18.3). The buttons paint
// only from the active service's navState entry — Rust's
// HistoryChanged/SourceChanged watchers are the source of truth,
// so a disabled button is honestly disabled, never a guess.
// While the link popup is open all three disable: they would
// otherwise aim at the service behind the popup, and the popup
// bar already has its own copy-link.
function paintNavButtons() {
  const popupOpen = !el("linkBar").hidden;
  const st = activeId ? navState.get(activeId) : null;
  el("backBtn").disabled = popupOpen || !st || !st.back;
  el("fwdBtn").disabled = popupOpen || !st || !st.fwd;
  el("copyUrlBtn").disabled = popupOpen || !activeId;
}
el("backBtn").addEventListener("click", () => { invoke("service_go_back").catch(() => {}); });
el("fwdBtn").addEventListener("click", () => { invoke("service_go_forward").catch(() => {}); });
el("copyUrlBtn").addEventListener("click", async () => {
  if (!activeId) return;
  const st = navState.get(activeId);
  let url = st && st.url ? st.url : "";
  if (!url) {
    // No watcher report yet (fresh webview): ask Rust for the
    // webview's current URL instead of copying a stale guess.
    try { url = (await invoke("service_current_url", { id: activeId })) || ""; } catch { url = ""; }
  }
  if (!url) { showToast("Alamat belum tersedia."); return; }
  try { await navigator.clipboard.writeText(url); }
  catch {
    const ta = document.createElement("textarea");
    ta.value = url;
    document.body.appendChild(ta);
    ta.select();
    try { document.execCommand("copy"); } catch { /* clipboard unavailable */ }
    ta.remove();
  }
  showToast("Alamat tersalin.");
});
window.__TAURI__.event.listen("nav-state", (e) => {
  const [id, back, fwd, url] = e.payload || [];
  if (!id) return;
  navState.set(id, { back: !!back, fwd: !!fwd, url: String(url || "") });
  if (id === activeId) paintNavButtons();
});

// Loading bars (v0.19.1): one 3px accent segment per visible
// pane, on the bottom edge of the chrome that owns the pane
// (topbar for the main pane, companion header for split,
// link bar for the popup) because HTML cannot float over a
// native service webview. Stage targets map to real
// WebView2 events (NavigationStarting / ContentLoading /
// DOMContentLoaded / NavigationCompleted); the fill creeps
// slowly toward each stage ceiling and never goes backward
// inside one navigation. No percentage is ever shown.
function loadVisualFor(id) {
  let v = loadVisual.get(id);
  if (!v) {
    v = { shownAt: 0, scale: 0, timers: [], finishing: false, navKey: "" };
    loadVisual.set(id, v);
  }
  return v;
}
function clearLoadTimers(v) {
  for (const t of v.timers) clearTimeout(t);
  v.timers = [];
}
function loadNavKey(st) {
  return st ? String(st.incarnation) + ":" + String(st.startedMs) + ":" +
    (st.navigationId == null ? "" : String(st.navigationId)) : "";
}
function paintLoadSegment(seg, id, left, width, visible) {
  const fill = seg.firstElementChild;
  const st = id ? loadState.get(id) : null;
  const v = id ? loadVisualFor(id) : null;
  const now = Date.now();
  const reduced = prefersReducedMotion();
  const active = !!(st && (st.phase === "starting" || st.phase === "content" || st.phase === "dom"));
  const terminal = !!(st && (st.phase === "done" || st.phase === "failed"));
  if (!visible || !id || !st || (!active && !terminal) || width <= 0) {
    seg.hidden = true;
    seg.classList.remove("waiting", "fading", "creeping");
    return;
  }
  seg.style.left = left + "px";
  seg.style.width = width + "px";
  const key = loadNavKey(st);
  if (v.navKey !== key && active) {
    // A new navigation: reset the visual, but only once the
    // anti-flicker delay below decides it is worth showing.
    clearLoadTimers(v);
    v.navKey = key;
    v.shownAt = 0;
    v.scale = 0;
    v.finishing = false;
  }
  if (active) {
    const elapsed = now - st.startedMs;
    if (!v.shownAt && elapsed < LOAD_SHOW_DELAY_MS) {
      seg.hidden = true;
      if (!v.timers.length) {
        v.timers.push(setTimeout(paintLoadBars, LOAD_SHOW_DELAY_MS - elapsed + 5));
      }
      return;
    }
    if (!v.shownAt) v.shownAt = now;
    seg.hidden = false;
    seg.classList.remove("fading");
    seg.classList.toggle("waiting", !reduced && elapsed >= LOAD_PULSE_AFTER_MS);
    if (!reduced && elapsed < LOAD_PULSE_AFTER_MS && !v.timers.length) {
      v.timers.push(setTimeout(paintLoadBars, LOAD_PULSE_AFTER_MS - elapsed + 5));
    }
    const target = Math.max(v.scale, loadStageTarget(st.phase));
    v.scale = target;
    if (reduced) {
      seg.classList.remove("creeping");
      fill.style.transform = "scaleX(" + target + ")";
    } else {
      // Jump to the stage target first, then creep toward
      // the stage ceiling over 2.5s on the next frame.
      seg.classList.remove("creeping");
      fill.style.transform = "scaleX(" + target + ")";
      const ceiling = Math.max(target, loadStageCeiling(st.phase));
      requestAnimationFrame(() => {
        if (loadNavKey(loadState.get(id)) !== key) return;
        seg.classList.add("creeping");
        fill.style.transform = "scaleX(" + ceiling + ")";
        v.scale = ceiling;
      });
    }
    return;
  }
  // Terminal (done or failed; the colour stays accent either
  // way): fill to full, hold the minimum, then fade. A
  // navigation that finished inside the anti-flicker delay
  // never appears at all.
  if (!v.shownAt) { seg.hidden = true; return; }
  if (v.finishing) return;
  v.finishing = true;
  seg.hidden = false;
  seg.classList.remove("waiting", "creeping");
  fill.style.transform = "scaleX(1)";
  v.scale = 1;
  const hold = Math.max(0, LOAD_MIN_HOLD_MS - (now - v.shownAt));
  const fullMs = reduced ? 0 : 160;
  v.timers.push(setTimeout(() => {
    seg.classList.add("fading");
    v.timers.push(setTimeout(() => {
      seg.hidden = true;
      seg.classList.remove("fading");
      v.shownAt = 0;
      v.scale = 0;
      v.finishing = false;
      v.navKey = "";
      fill.style.transform = "scaleX(0)";
    }, reduced ? 0 : 120));
  }, hold + fullMs));
}
function paintLoadBars() {
  const modalOpen = allPanels.some(p => !p.hidden);
  const popupOpen = !el("linkBar").hidden;
  const blocked = modalOpen || appLocked;
  const contentW = Math.max(0, window.innerWidth - sidebarW() - drawerWidthPx());
  let mainW = contentW;
  let compLeft = 0;
  let compW = 0;
  if (splitOn && splitGateOk) {
    mainW = splitMainW();
    compLeft = sidebarW() + mainW + SPLIT_DIVIDER_W;
    compW = Math.max(0, contentW - mainW - SPLIT_DIVIDER_W);
  }
  paintLoadSegment(el("loadBarMain"), activeId, sidebarW(), mainW,
    !blocked && !popupOpen && !!activeId && !crashedServices.has(activeId));
  paintLoadSegment(el("loadBarCompanion"), companionId, compLeft, compW,
    !blocked && !popupOpen && splitOn && splitGateOk && !!companionId &&
    !splitPicking && !crashedServices.has(companionId));
  const popupLeft = sidebarW() + 24;
  const popupW = Math.max(0, window.innerWidth - popupLeft - 24 - drawerWidthPx());
  paintLoadSegment(el("loadBarPopup"), "link-popup", popupLeft, popupW,
    !blocked && popupOpen);
}
window.__TAURI__.event.listen("load-state", (e) => {
  const p = e.payload || {};
  const id = String(p.id || "");
  if (!id) return;
  if (p.phase === "idle") {
    loadState.delete(id);
    const v = loadVisual.get(id);
    if (v) { clearLoadTimers(v); loadVisual.delete(id); }
  } else {
    loadState.set(id, {
      phase: String(p.phase || "idle"),
      navigationId: p.navigation_id == null ? null : p.navigation_id,
      startedMs: Number(p.started_ms || Date.now()),
      incarnation: p.incarnation || 0,
    });
  }
  paintLoadBars();
});

// Crash recovery panel (v0.18.3). Rust parks the crashed native
// webview, so this HTML panel is what the user sees in its pane:
// the full content area for the active service, the right pane
// (below the companion strip) for a crashed split companion. A
// background crash never interrupts: it only gets the rail
// marker until the service is opened.
let crashPanelId = null;
let crashPanelRole = "";
function paintCrashPanel() {
  const panel = el("crashPanel");
  let id = null;
  let role = "";
  if (activeId && crashedServices.has(activeId)) { id = activeId; role = "active"; }
  else if (splitOn && splitGateOk && companionId && crashedServices.has(companionId)) { id = companionId; role = "companion"; }
  crashPanelId = id;
  crashPanelRole = role;
  if (!id) { panel.hidden = true; return; }
  const svc = svcById(id);
  const name = svc ? svc.name : "Layanan ini";
  const kind = crashedServices.get(id);
  el("crashTitle").textContent = kind === "unresponsive" ? "Layanan tidak merespons" : "Layanan berhenti";
  el("crashText").textContent = kind === "unresponsive"
    ? name + " tidak merespons. Tunggu sebentar, atau muat ulang layanan. Sesi login tetap tersimpan."
    : name + " berhenti tiba-tiba dan pemulihan otomatisnya tidak berhasil. Sesi login tetap tersimpan, muat ulang untuk melanjutkan.";
  el("crashWait").hidden = kind !== "unresponsive";
  // Geometry mirrors layout_services in Rust: content starts
  // after the labelled sidebar (sidebarW(), 0 saat tersembunyi) and 44px topbar; an occupied drawer
  // strip pushes the single-mode service (and this panel) by
  // its width, and in split mode both panes share what the
  // drawer leaves (v0.19.0) at splitRatio with a 6px divider.
  const W = window.innerWidth, H = window.innerHeight;
  let left = sidebarW(), top = 80, width = W - sidebarW(), height = H - 80;
  if (splitOn && splitGateOk) {
    const avail = width - drawerWidthPx() - 6;
    let mainW = avail * splitRatio;
    mainW = Math.max(400, Math.min(avail - 400, mainW));
    if (role === "companion") { left = sidebarW() + mainW + 6; width = avail - mainW; top = 80 + 32; height = H - 80 - 32; }
    else width = mainW;
  } else {
    width -= drawerWidthPx();
  }
  panel.style.left = left + "px";
  panel.style.top = top + "px";
  panel.style.width = Math.max(0, width) + "px";
  panel.style.height = Math.max(0, height) + "px";
  panel.style.right = "auto";
  panel.style.bottom = "auto";
  panel.hidden = false;
}
el("crashReload").addEventListener("click", () => {
  const id = crashPanelId;
  if (!id) return;
  const role = crashPanelRole;
  // Optimistic: the panel and marker go now; if the reload
  // crashes again, Rust re-marks and the panel returns.
  crashedServices.delete(id);
  render();
  invoke("reload_service_id", { id, role }).catch(() => {});
});
el("crashWait").addEventListener("click", () => {
  const id = crashPanelId;
  if (!id) return;
  crashedServices.delete(id);
  render();
  invoke("service_wait_recovery", { id }).catch(() => {});
});
onResizeCoalesced("crash", () => { paintCrashPanel(); paintLoadBars(); });
// Pin suspension at narrow widths (v0.19.0): crossing 1100px
// either way repaints the drawer and re-syncs the strip, so
// the panel hides when the window gets narrow and returns by
// itself when there is room again. The preference is never
// touched by a resize.
window.addEventListener("resize", () => {
  const wasOccupied = drawerStripSent;
  paintDrawer();
  syncDrawerStrip();
  if (drawerVisible() && !wasOccupied) inboxBecameVisible();
});
window.__TAURI__.event.listen("service-crashed", (e) => {
  const [id, kind] = e.payload || [];
  if (!id) return;
  crashedServices.set(id, kind === "unresponsive" ? "unresponsive" : "crashed");
  render();
});
window.__TAURI__.event.listen("service-recovered", (e) => {
  const id = String(e.payload || "");
  if (!id) return;
  if (crashedServices.delete(id)) render();
});

// Bell button (v0.8.5): toggles the notification menu for the
// active service. The menu is a panel like the others — opening
// it parks the service panes — but anchored under the button
// and clamped to the viewport; outside clicks, Escape and
// service switches close it via the shared panel machinery.
el("notifBtn").addEventListener("click", async () => {
  if (!notifMenu.hidden) { await closePanels(); return; }
  const s = svcById(activeId);
  if (!s) return;
  const mode = notifModeOf(s);
  for (const b of notifMenu.querySelectorAll(".popItem")) {
    const on = b.dataset.notifMode === mode;
    b.classList.toggle("on", on);
    b.setAttribute("aria-checked", on ? "true" : "false");
  }
  const r = el("notifBtn").getBoundingClientRect();
  const menuLeft = Math.max(8, Math.min(r.left, window.innerWidth - 224));
  notifMenu.style.left = menuLeft + "px";
  notifMenu.style.top = (r.bottom + 6) + "px";
  // The popover grows from the bell (v0.8.6): origin on the menu's
  // top edge, horizontally at the button's centre (the menu is
  // 208px wide; its left was clamped above, so recompute against
  // the final position).
  const originX = Math.max(0, Math.min(r.left + r.width / 2 - menuLeft, 208));
  notifMenu.style.transformOrigin = originX + "px 0px";
  await openPanel(notifMenu);
  // R32: openPanel resets aria-expanded for every panel change,
  // so set it after the open lands.
  el("notifBtn").setAttribute("aria-expanded", "true");
});
for (const b of notifMenu.querySelectorAll(".popItem")) {
  b.addEventListener("click", async () => {
    const s = svcById(activeId);
    if (s) {
      // Same storage semantics as the edit dialog: "allow" is
      // the absence of the field.
      if (b.dataset.notifMode === "default" || b.dataset.notifMode === "deny") s.notif = b.dataset.notifMode;
      else delete s.notif;
      store.save(services);
      pushNotifPolicy(s);
      refreshNotifBtn();
    }
    await closePanels();
  });
}

// ------------------------------------------------------------------
// Mode Senyap controls (v0.13.0): the moon button in the top
// bar opens the duration menu (the same popMenu pattern as
// the bell); the tray item arrives as a "mute-toggle" event
// and flips the manual silence as an until-off toggle; the
// full controls live in Pengaturan → Umum. A 30 s tick
// re-evaluates the effective state so schedule boundaries
// and expiring durations land on time.
el("muteBtn").addEventListener("click", async () => {
  if (!muteMenu.hidden) { await closePanels(); return; }
  el("muteMenuTitle").textContent = muteEff.on ? "Mode Senyap — " + muteStatusText() : "Mode Senyap";
  const endItem = el("muteEndItem");
  endItem.hidden = !muteEff.manual;
  endItem.textContent = muteEff.manual && muteEff.sched ? "Akhiri senyap manual" : "Akhiri sekarang";
  const r = el("muteBtn").getBoundingClientRect();
  const menuLeft = Math.max(8, Math.min(r.left, window.innerWidth - 224));
  muteMenu.style.left = menuLeft + "px";
  muteMenu.style.top = (r.bottom + 6) + "px";
  const originX = Math.max(0, Math.min(r.left + r.width / 2 - menuLeft, 208));
  muteMenu.style.transformOrigin = originX + "px 0px";
  await openPanel(muteMenu);
  // R32: openPanel resets aria-expanded for every panel change,
  // so set it after the open lands.
  el("muteBtn").setAttribute("aria-expanded", "true");
});
for (const b of muteMenu.querySelectorAll("[data-mute-dur]")) {
  b.addEventListener("click", async () => {
    startManualMute(b.dataset.muteDur);
    await closePanels();
  });
}
el("muteEndItem").addEventListener("click", async () => {
  endManualMute();
  await closePanels();
});
window.__TAURI__.event.listen("mute-toggle", () => {
  if (muteEff.manual) endManualMute();
  else startManualMute("on");
});
setInterval(() => { if (!document.hidden) evaluateMute(); }, 30000);

// "Bebaskan RAM" (v0.18.0): one tap closes every alive service
// except the active one, pinned ones, the split companion, and
// services with a download in flight — Rust reuses the eviction
// exemptions (free_ram), so the two paths cannot drift apart.
// Sessions survive in the profile folders, so a closed service
// re-opens in 1-3 s when picked again. The toast says the
// honest count, or that nothing was alive to close.
async function freeRam() {
  if (appLocked) return;
  try {
    const n = await invoke("free_ram");
    showToast(n > 0
      ? "Bebaskan RAM: " + n + " layanan ditutup, sesi tetap tersimpan."
      : "Tidak ada layanan lain yang hidup.");
  } catch { showToast("Bebaskan RAM gagal."); }
}
el("freeRamBtn").addEventListener("click", () => { freeRam(); });
// The tray menu's "Bebaskan RAM" arrives as a "free-ram" event
// (Rust forwards it, like tray-mute); same path as the button.
window.__TAURI__.event.listen("free-ram", () => { freeRam(); });

// Pengaturan → Umum: sync every Mode Senyap control from the
// stored model (called on panel paint, on resync, and after
// each change below, so the panel never shows a stale state).
function paintMuteSettings() {
  el("muteStatus").textContent = muteStatusText();
  el("muteStatus").classList.toggle("on", muteEff.on);
  el("muteStopBtn").hidden = !muteEff.manual;
  el("muteSchedOn").checked = muteCfg.schedOn;
  el("muteSchedStart").value = muteCfg.schedStart;
  el("muteSchedEnd").value = muteCfg.schedEnd;
  el("muteSchedDays").value = muteCfg.schedDays;
  el("muteSchedCustom").hidden = muteCfg.schedDays !== "custom";
  for (const c of el("muteSchedCustom").querySelectorAll("input[data-mute-day]")) {
    c.checked = muteCfg.schedCustom.includes(Number(c.dataset.muteDay));
  }
}
el("muteStartBtn").addEventListener("click", () => startManualMute(el("muteDurSel").value));
el("muteStopBtn").addEventListener("click", () => endManualMute());
el("muteSchedOn").addEventListener("change", () => {
  muteCfg.schedOn = el("muteSchedOn").checked;
  saveMuteCfg(); evaluateMute(); paintMuteSettings();
});
el("muteSchedStart").addEventListener("change", () => {
  if (/^\d{2}:\d{2}$/.test(el("muteSchedStart").value)) muteCfg.schedStart = el("muteSchedStart").value;
  saveMuteCfg(); evaluateMute(); paintMuteSettings();
});
el("muteSchedEnd").addEventListener("change", () => {
  if (/^\d{2}:\d{2}$/.test(el("muteSchedEnd").value)) muteCfg.schedEnd = el("muteSchedEnd").value;
  saveMuteCfg(); evaluateMute(); paintMuteSettings();
});
el("muteSchedDays").addEventListener("change", () => {
  muteCfg.schedDays = el("muteSchedDays").value;
  saveMuteCfg(); evaluateMute(); paintMuteSettings();
});
for (const c of el("muteSchedCustom").querySelectorAll("input[data-mute-day]")) {
  c.addEventListener("change", () => {
    muteCfg.schedCustom = [...el("muteSchedCustom").querySelectorAll("input[data-mute-day]")]
      .filter(x => x.checked).map(x => Number(x.dataset.muteDay));
    saveMuteCfg(); evaluateMute(); paintMuteSettings();
  });
}

// ------------------------------------------------------------------
// App lock (v0.15.0) — Kunci Aplikasi PIN, Opsi B. The UI owns
// the lock SCREEN and the triggers; the credential itself
// lives entirely in Rust (DPAPI blobs in config.json under
// "lokana.lock" — the PIN only ever crosses as a command
// argument and is never stored here). Triggers: the boot gate
// (initLockGate, called from init before any restore), the
// tray item / Alt+Shift+L / idle watcher (all arrive as the
// Rust "lock-app" event), and "Kunci sekarang" in Settings.
// While locked: services are hidden from Rust, Mode Senyap is
// forced on (lockMuteHold — the mute model itself is left
// untouched and restored on unlock), every panel open is
// refused (see openPanel), and the global-shortcut events are
// ignored below. Closing the window to the tray stays allowed;
// reopening it lands on this same screen.
let appLocked = false;
let lockConfigured = false;
let lockHelloOn = false;
let lockFails = 0;
let lockWaitUntil = 0;
let lockWaitTimer = null;
let deferredRestore = null; // boot restore, run on first unlock
let lockFormMode = null; // "setup" | "change" | "disable" | "hello"

function lockAutoMinutes() {
  const v = parseInt(localStorage.getItem("lokana.lockAuto") || "15", 10);
  return [0, 1, 5, 15, 30, 60].includes(v) ? v : 15;
}
// Lock trigger (v0.16.12, corrected in v0.19.1): the stored
// value only decides whether the PIN lock appears when the
// app opens — "startup" locks on every app open (the
// behaviour since v0.15.0), "idle" opens without the lock.
// The idle autolock below is independent and can run in
// either mode, as it did before v0.16.12. Default "startup"
// so existing PIN users see no silent change at open.
function lockTriggerMode() {
  const v = localStorage.getItem("lokana.lockTrigger") || "startup";
  return v === "idle" ? "idle" : "startup";
}
function pushLockIdle() {
  // The idle watcher always follows the chosen duration. The
  // startup choice must not cancel it: a duration the user
  // set is a lock they asked for.
  invoke("set_lock_idle", { minutes: lockAutoMinutes() }).catch(() => {});
}
// Lock note (S12, v0.17.2; wording corrected in v0.19.1): the
// two settings can run together, and the one combination
// that never locks at all still gets a warning. Pure, so the
// logic test can cover every combination.
function lockNoteText(trigger, minutes) {
  if (trigger === "idle" && minutes === 0) return "Peringatan: kunci tidak akan pernah aktif. Pilih durasi kunci otomatis di atas, atau aktifkan kunci saat aplikasi dibuka.";
  if (trigger === "startup" && minutes === 0) return "Aplikasi terkunci saat dibuka. Kunci otomatis tidak aktif karena durasinya Nonaktif.";
  if (trigger === "startup") return "Keduanya aktif: aplikasi terkunci saat dibuka dan terkunci lagi setelah " + minutes + " menit tidak aktif.";
  return "";
}
function paintLockNote() {
  const n = el("lockTriggerNote");
  if (!n) return;
  const text = lockNoteText(lockTriggerMode(), lockAutoMinutes());
  n.textContent = text;
  n.hidden = !text;
}

async function lockApp() {
  if (!lockConfigured || appLocked) return;
  appLocked = true;
  if (excelMainOpen) await hideExcelMain(false);
  // The drawer hides for the lock (v0.19.0): a temporary
  // drawer ends, downloads over the pin collapse back to it,
  // and the pinned panel itself waits behind the lock screen
  // with its preference untouched.
  drawerLocked = true;
  if (drawerState === "inbox" || drawerState === "downloads") drawerState = "closed";
  if (drawerState === "downloadsOverPin") drawerState = "inboxPinned";
  paintDrawer();
  syncDrawerStrip();
  invoke("set_app_locked", { locked: true }).catch(() => {});
  // A leftover wrong-PIN pause from a previous lock cycle
  // must not greet the new one.
  if (lockWaitTimer) { clearInterval(lockWaitTimer); lockWaitTimer = null; }
  lockWaitUntil = 0;
  lockFails = 0;
  el("lockPin").disabled = false;
  el("lockUnlockBtn").disabled = false;
  await closePanels().catch(() => {});
  // Palet Ctrl+K dan popup Buka file bukan anggota allPanels:
  // tanpa ini mereka tetap terbuka di belakang layar kunci dan
  // muncul lagi sesudah unlock dengan layanan ter-unpark.
  const cmdPal = el("cmdPalette"); if (cmdPal) cmdPal.hidden = true;
  const xlPop = el("xlFilePopup"); if (xlPop) xlPop.hidden = true;
  lockMuteHold = true;
  evaluateMute();
  el("lockPin").value = "";
  el("lockMsg").hidden = true;
  el("lockForgotText").hidden = true;
  el("lockHelloBtn").hidden = !lockHelloOn;
  el("lockScreen").hidden = false;
  paintLoadBars();
  await invoke("set_services_visible", { visible: false }).catch(() => {});
  el("lockPin").focus();
}

async function unlockApp() {
  if (!appLocked) return;
  appLocked = false;
  invoke("set_app_locked", { locked: false }).catch(() => {});
  lockFails = 0;
  lockMuteHold = false;
  evaluateMute();
  el("lockScreen").hidden = true;
  el("lockPin").value = "";
  await invoke("set_services_visible", { visible: true }).catch(() => {});
  if (deferredRestore) {
    const f = deferredRestore;
    deferredRestore = null;
    await f();
  }
  // The pinned panel returns after unlock (v0.19.0), once any
  // deferred boot restore has had its say.
  drawerLocked = false;
  paintDrawer();
  await syncDrawerStrip();
  paintLoadBars();
  inboxBecameVisible();
  // Consent/antrean yang tertahan selama terkunci diproses
  // sekarang, bukan selama layar kunci.
  if (typeof aiPollOnce === "function") aiPollOnce(true);
}

// The boot gate: asked BEFORE the pinned services start and
// before the session restore, so a locked startup never shows
// a frame of chat content — the restore is deferred whole and
// runs on the first unlock instead.
async function initLockGate() {
  pushLockIdle();
  let st = null;
  try { st = await invoke("lock_status"); } catch { st = null; }
  lockConfigured = !!(st && st.configured);
  lockHelloOn = !!(st && st.hello_on);
  if (!lockConfigured) return;
  // Startup lock choice: "idle" opens without the lock; the
  // independent idle watcher above still follows its duration.
  if (lockTriggerMode() !== "startup") return;
  appLocked = true;
  drawerLocked = true; // a pinned panel waits behind the lock
  invoke("set_app_locked", { locked: true }).catch(() => {});
  lockMuteHold = true;
  evaluateMute();
  el("lockHelloBtn").hidden = !lockHelloOn;
  el("lockScreen").hidden = false;
  await invoke("set_services_visible", { visible: false }).catch(() => {});
  el("lockPin").focus();
}

function lockMsg(text) {
  const m = el("lockMsg");
  m.textContent = text;
  m.hidden = false;
}
function shakePin() {
  const p = el("lockPin");
  p.classList.remove("shake");
  void p.offsetWidth;
  p.classList.add("shake");
  p.focus();
}
function paintLockWait() {
  const left = Math.ceil((lockWaitUntil - Date.now()) / 1000);
  if (left <= 0) {
    if (lockWaitTimer) { clearInterval(lockWaitTimer); lockWaitTimer = null; }
    el("lockMsg").hidden = true;
    el("lockPin").disabled = false;
    el("lockUnlockBtn").disabled = false;
    el("lockPin").focus();
    return;
  }
  el("lockPin").disabled = true;
  el("lockUnlockBtn").disabled = true;
  lockMsg("Terlalu banyak percobaan — tunggu " + left + " detik.");
}

async function tryUnlock() {
  if (!appLocked || Date.now() < lockWaitUntil) return;
  const pin = el("lockPin").value.trim();
  if (!/^\d{4,6}$/.test(pin)) { lockMsg("PIN salah"); shakePin(); return; }
  let ok = false;
  try { ok = await invoke("lock_verify", { pin }); } catch { ok = false; }
  if (ok) { await unlockApp(); return; }
  lockFails += 1;
  el("lockPin").value = "";
  if (lockFails >= 5) {
    // Five wrong PINs: a flat 30 s pause (UI timer), the
    // package's only brute-force brake on the live screen —
    // the credential itself has no offline-fast hash to
    // attack (see the Rust lock block).
    lockFails = 0;
    lockWaitUntil = Date.now() + 30000;
    paintLockWait();
    lockWaitTimer = setInterval(paintLockWait, 500);
  } else {
    lockMsg("PIN salah");
    shakePin();
  }
}

async function tryHelloUnlock() {
  if (!appLocked) return;
  let ok = false;
  try { ok = await invoke("lock_hello_verify"); } catch { ok = false; }
  if (ok) { await unlockApp(); return; }
  lockMsg("Windows Hello tidak berhasil — coba lagi atau pakai PIN.");
}

el("lockUnlockBtn").addEventListener("click", tryUnlock);
el("lockHelloBtn").addEventListener("click", tryHelloUnlock);
el("lockPin").addEventListener("keydown", (e) => {
  if (e.key === "Enter") tryUnlock();
});
el("lockPin").addEventListener("input", () => {
  const p = el("lockPin");
  p.value = p.value.replace(/\D/g, "").slice(0, 6);
  // A 6-digit PIN submits itself on the last digit; shorter
  // PINs use Enter / the Buka button.
  if (p.value.length === 6) tryUnlock();
});
el("lockForgot").addEventListener("click", () => {
  el("lockForgotText").hidden = !el("lockForgotText").hidden;
});
// Tray "Kunci Lokana", Alt+Shift+L and the Rust idle watcher
// all arrive as this one event; lockApp no-ops when no PIN is
// configured or the app is already locked.
window.__TAURI__.event.listen("lock-app", () => { lockApp(); });

// Pengaturan → Keamanan: the lock controls (moved out of
// Umum in v0.15.1). Painted from the Rust
// credential state on every Settings paint; the PIN form is
// one inline form reused by setup / change / disable / hello
// (each mode shows only the fields it needs).
async function paintLockSettings() {
  let st = null;
  try { st = await invoke("lock_status"); } catch { st = null; }
  lockConfigured = !!(st && st.configured);
  lockHelloOn = !!(st && st.hello_on);
  el("lockOnToggle").checked = lockConfigured;
  el("lockControls").hidden = !lockConfigured;
  el("lockAutoSel").value = String(lockAutoMinutes());
  el("lockTriggerSel").value = lockTriggerMode();
  paintLockNote();
  // Sidebar lock button title follows the PIN state (v0.16.12):
  // "Kunci aplikasi" locks at once, "Atur kunci aplikasi" opens
  // the PIN setup. Placed before the early return below so it
  // updates even when no PIN is configured yet.
  const lockBtn = el("lockBtn");
  if (lockBtn) {
    const t = lockConfigured ? "Kunci aplikasi" : "Atur kunci aplikasi";
    lockBtn.title = t;
    lockBtn.setAttribute("aria-label", t);
  }
  const helloToggle = el("lockHelloToggle");
  helloToggle.checked = lockHelloOn;
  const note = el("lockHelloNote");
  if (!lockConfigured) {
    // S22: the reason the toggle is dead must be visible —
    // "set a PIN first" is the actionable next step, and the
    // disabled switch itself gets a dimmed look (style.css).
    helloToggle.disabled = true;
    note.hidden = false;
    note.textContent = "Atur PIN dulu untuk memakai Windows Hello.";
    return;
  }
  let avail = false;
  try { avail = await invoke("lock_hello_available"); } catch { avail = false; }
  helloToggle.disabled = !avail && !lockHelloOn;
  if (!avail) {
    note.hidden = false;
    note.textContent = "Windows Hello belum diatur di perangkat ini — atur dulu di Pengaturan Windows → Akun → Opsi masuk, lalu kembali ke sini.";
  } else if (lockHelloOn) {
    note.hidden = true;
  } else {
    note.hidden = false;
    note.textContent = "Hello membuka kunci tanpa PIN dan menjadi jalan pemulihan bila PIN lupa. Mengaktifkannya meminta PIN sekali.";
  }
}

function openLockForm(mode) {
  lockFormMode = mode;
  // The PIN form lives inside the "kunci" group, which starts
  // folded (T2): open the group first, or the form unhides
  // into a hidden container and focus lands on an invisible
  // input.
  openSetGroup("kunci");
  el("lockPinForm").hidden = false;
  el("lockFormErr").hidden = true;
  const old = el("lockOldPin"), nw = el("lockNewPin"), nw2 = el("lockNewPin2");
  old.value = ""; nw.value = ""; nw2.value = "";
  old.hidden = mode === "setup";
  nw.hidden = nw2.hidden = mode === "disable" || mode === "hello";
  (mode === "setup" ? nw : old).focus();
}
function closeLockForm() {
  lockFormMode = null;
  el("lockPinForm").hidden = true;
  paintLockSettings();
}
function lockFormError(text) {
  const e = el("lockFormErr");
  e.textContent = text;
  e.hidden = false;
}

async function saveLockForm() {
  const old = el("lockOldPin").value.trim();
  const nw = el("lockNewPin").value.trim();
  const nw2 = el("lockNewPin2").value.trim();
  const pinRe = /^\d{4,6}$/;
  try {
    if (lockFormMode === "setup") {
      if (!pinRe.test(nw)) return lockFormError("PIN harus 4–6 digit angka.");
      if (nw !== nw2) return lockFormError("Ulangi PIN baru tidak sama.");
      await invoke("lock_setup", { pin: nw });
      lockConfigured = true;
      showToast("Kunci aplikasi aktif.");
    } else if (lockFormMode === "change") {
      if (!pinRe.test(nw)) return lockFormError("PIN baru harus 4–6 digit angka.");
      if (nw !== nw2) return lockFormError("Ulangi PIN baru tidak sama.");
      const ok = await invoke("lock_change", { oldPin: old, newPin: nw });
      if (!ok) return lockFormError("PIN lama salah.");
      showToast("PIN diganti.");
    } else if (lockFormMode === "disable") {
      const ok = await invoke("lock_disable", { pin: old });
      if (!ok) return lockFormError("PIN salah.");
      lockConfigured = false;
      lockHelloOn = false;
      showToast("Kunci aplikasi dimatikan.");
    } else if (lockFormMode === "hello") {
      const ok = await invoke("lock_hello_setup", { pin: old });
      if (!ok) return lockFormError("PIN salah.");
      lockHelloOn = true;
      showToast("Windows Hello aktif untuk membuka kunci.");
    } else {
      return;
    }
    lockFormMode = null;
    el("lockPinForm").hidden = true;
    paintLockSettings();
  } catch (err) {
    lockFormError(String(err));
  }
}

el("lockOnToggle").addEventListener("change", () => {
  if (el("lockOnToggle").checked && !lockConfigured) openLockForm("setup");
  else if (!el("lockOnToggle").checked && lockConfigured) openLockForm("disable");
});
el("lockChangeBtn").addEventListener("click", () => openLockForm("change"));
el("lockNowBtn").addEventListener("click", () => { lockApp(); });
// Arrow-key navigation in every popMenu (S11, v0.17.2): the
// menus carry role="menu", so ARIA expects Up/Down/Home/End,
// not just Tab. One delegated listener covers the notif, mute,
// and group menus alike.
function nextMenuIndex(items, current, dir) {
  if (!items.length) return -1;
  // No item focused yet: Down starts at the first, Up at the last.
  let i = current < 0 ? (dir > 0 ? -1 : 0) : current;
  for (let step = 0; step < items.length; step++) {
    i = (i + dir + items.length) % items.length;
    if (!items[i].disabled) return i;
  }
  return current;
}
document.addEventListener("keydown", (e) => {
  const menu = e.target && e.target.closest ? e.target.closest(".popMenu") : null;
  if (!menu || menu.hidden) return;
  const items = [...menu.querySelectorAll(".popItem")].filter(b => !b.disabled && b.offsetParent !== null);
  if (!items.length) return;
  const cur = items.indexOf(document.activeElement);
  let next = -1;
  if (e.key === "ArrowDown") next = nextMenuIndex(items, cur, 1);
  else if (e.key === "ArrowUp") next = nextMenuIndex(items, cur, -1);
  else if (e.key === "Home") next = 0;
  else if (e.key === "End") next = items.length - 1;
  else return;
  if (next >= 0) { e.preventDefault(); items[next].focus(); }
});

el("lockAutoSel").addEventListener("change", () => {
  localStorage.setItem("lokana.lockAuto", el("lockAutoSel").value);
  scheduleConfigSave();
  pushLockIdle();
  paintLockNote();
});
el("lockTriggerSel").addEventListener("change", () => {
  localStorage.setItem("lokana.lockTrigger", el("lockTriggerSel").value === "idle" ? "idle" : "startup");
  scheduleConfigSave();
  pushLockIdle();
  paintLockNote();
});
el("lockHelloToggle").addEventListener("change", async () => {
  if (el("lockHelloToggle").checked) {
    openLockForm("hello");
  } else {
    try { await invoke("lock_hello_disable"); } catch {}
    lockHelloOn = false;
    paintLockSettings();
  }
});
el("lockFormSave").addEventListener("click", saveLockForm);
el("lockFormCancel").addEventListener("click", closeLockForm);
for (const inp of [el("lockOldPin"), el("lockNewPin"), el("lockNewPin2")]) {
  inp.addEventListener("keydown", (e) => { if (e.key === "Enter") saveLockForm(); });
  inp.addEventListener("input", () => { inp.value = inp.value.replace(/\D/g, "").slice(0, 6); });
}

// ------------------------------------------------------------------
// Split view controls (v0.9.0). The toggle only exists while
// the double gate passes (Rust reports it at startup and on
// every "split-gate" change). The divider's drag is NOT tracked
// here: native service webviews swallow pointer events, so a
// pointer-capture drag would die mid-gesture — the strip's
// pointerdown only starts Rust's cursor-polling session, and
// the strip follows the "split-ratio" events it emits.
el("splitBtn").addEventListener("click", async () => {
  if (splitOn) await exitSplit();
  else await enterSplit();
});
// Companion header strip controls (v0.9.1): Ganti re-opens
// the picker over the parked companion, Tutup leaves split
// exactly like the top-bar toggle, and the picker's Batal
// returns to the companion that is already open.
document.querySelectorAll("[data-layout-mode]").forEach(b => b.addEventListener("click", () => setLayoutMode(Number(b.dataset.layoutMode))));
for (const slot of [2, 3]) {
  el("paneSelect" + slot).addEventListener("change", (e) => setGridPane(slot, svcById(e.target.value) || null));
  el("paneClear" + slot).addEventListener("click", () => setGridPane(slot, null));
}
el("gridDividerH").addEventListener("keydown", async (e) => {
  if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
  e.preventDefault();
  gridRatioY = Math.min(0.95, Math.max(0.05, gridRatioY + (e.key === "ArrowDown" ? 0.02 : -0.02)));
  saveSplitPrefs();
  try { await invoke("layout_set_ratios", { ratioX: splitRatio, ratioY: gridRatioY }); } catch {}
  layoutSplitChrome();
});
let gridDrag = false;
el("gridDividerH").addEventListener("pointerdown", (e) => { gridDrag = true; e.currentTarget.setPointerCapture(e.pointerId); });
el("gridDividerH").addEventListener("pointermove", async (e) => {
  if (!gridDrag) return;
  // Denominator excludes the divider itself, matching
  // grid_rects/gridTopH: topH = (contentH - divider) * ratioY,
  // so the divider tracks the pointer instead of lagging it.
  gridRatioY = Math.min(0.95, Math.max(0.05, (e.clientY - 80) / Math.max(1, window.innerHeight - 80 - SPLIT_DIVIDER_W)));
  layoutSplitChrome();
});
el("gridDividerH").addEventListener("pointerup", async () => {
  if (!gridDrag) return; gridDrag = false; saveSplitPrefs();
  try { await invoke("layout_set_ratios", { ratioX: splitRatio, ratioY: gridRatioY }); } catch {}
});
el("compChange").addEventListener("click", startReplacePick);
el("compClose").addEventListener("click", async () => { await exitSplit(); });
el("splitPickCancel").addEventListener("click", cancelSplitPick);
const splitDivider = el("splitDivider");
splitDivider.addEventListener("pointerdown", (e) => {
  if (e.button !== 0 || !splitOn) return;
  e.preventDefault();
  splitDivider.classList.add("dragging");
  invoke("split_drag_start").catch(() => splitDivider.classList.remove("dragging"));
});
// Fallback cleanup if the pointer comes up over the UI itself;
// the authoritative end is Rust's "split-drag-end" event.
splitDivider.addEventListener("pointerup", () => splitDivider.classList.remove("dragging"));
splitDivider.addEventListener("dblclick", async () => {
  splitRatio = 0.5;
  saveSplitPrefs();
  try { await invoke("split_set_ratio", { ratio: 0.5 }); } catch { /* layout keeps the old ratio */ }
  layoutSplitChrome();
});
splitDivider.addEventListener("keydown", async (e) => {
  if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
  e.preventDefault();
  const avail = Math.max(1, window.innerWidth - sidebarW() - drawerWidthPx() - SPLIT_DIVIDER_W);
  const cur = splitMainW() / avail;
  const next = Math.min(0.95, Math.max(0.05, cur + (e.key === "ArrowRight" ? 0.02 : -0.02)));
  splitRatio = next;
  saveSplitPrefs();
  try { await invoke("split_set_ratio", { ratio: next }); } catch { /* layout keeps the old ratio */ }
  layoutSplitChrome();
});
window.__TAURI__.event.listen("split-ratio", (e) => {
  const r = Number(e.payload);
  if (Number.isFinite(r) && r > 0 && r < 1) splitRatio = r;
  layoutSplitChrome();
});
window.__TAURI__.event.listen("split-drag-end", (e) => {
  const r = Number(e.payload);
  if (Number.isFinite(r) && r > 0 && r < 1) splitRatio = r;
  saveSplitPrefs();
  splitDivider.classList.remove("dragging");
  layoutSplitChrome();
});
window.__TAURI__.event.listen("split-gate", (e) => {
  splitGateOk = !!e.payload;
  if (!splitGateOk && splitOn) {
    // The gate collapsed under an active split: Rust already
    // parked the companion and restored the single layout.
    // Mirror it here — the companion choice stays stored, so
    // re-entering split (once the gate passes again) brings
    // the same companion back.
    splitOn = false;
    layoutMode = 1;
    splitPicking = false;
    layoutSplitChrome();
  }
  refreshSplitBtn();
});
onResizeCoalesced("split", () => layoutSplitChrome());

// ------------------------------------------------------------------
// First-open permission dialog (v0.8.8). WebView2 has no native
// permission prompt, so Sodium asks once itself: the first time a
// service is opened successfully and it has never been asked
// (permAsked absent), this centred modal offers Izinkan / Tolak
// for notifications, microphone and camera. Microphone and camera
// share the one media policy, so their two segmented rows move
// together. ANY way out of the dialog — Simpan, Escape, outside
// click, another panel taking over — saves the choices currently
// shown: openPanel and closePanels both call savePermChoices()
// before doing anything else, and it no-ops once saved.
let permSvc = null;
let permChoice = { notif: "allow", media: "allow" };
function openPermDialog(s) {
  permSvc = s;
  // Initial values come from the service's stored modes; the
  // dialog only knows Izinkan / Tolak, so a stored "default"
  // starts at Izinkan (the historical behaviour).
  permChoice = {
    notif: notifModeOf(s) === "deny" ? "deny" : "allow",
    media: mediaModeOf(s) === "deny" ? "deny" : "allow",
  };
  el("permTitle").textContent = "Izin untuk " + s.name;
  paintPermDialog();
  openPanel(permPanel);
}
function paintPermDialog() {
  for (const b of permPanel.querySelectorAll("[data-perm-kind]")) {
    const on = permChoice[b.dataset.permKind] === b.dataset.permVal;
    b.classList.toggle("sel", on);
    b.setAttribute("aria-checked", on ? "true" : "false");
  }
}
function savePermChoices() {
  const s = permSvc;
  if (!s) return;
  permSvc = null;
  // Same storage semantics as the edit dialog: "allow" (and the
  // dialog's Izinkan) is the absence of the field.
  if (permChoice.notif === "deny") s.notif = "deny"; else delete s.notif;
  if (permChoice.media === "deny") s.media = "deny"; else delete s.media;
  s.permAsked = true;
  store.save(services);
  pushNotifPolicy(s);
  pushMediaPolicy(s);
  render();
}
for (const b of permPanel.querySelectorAll("[data-perm-kind]")) {
  b.addEventListener("click", () => {
    permChoice[b.dataset.permKind] = b.dataset.permVal;
    paintPermDialog();
  });
}
// R31: a radiogroup moves with the arrow keys — Tab enters the
// group once, arrows move within it (and choose, like a native
// radio group), following the S11 menu pattern.
for (const seg of permPanel.querySelectorAll(".permSeg")) {
  seg.addEventListener("keydown", (e) => {
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft" && e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const btns = [...seg.querySelectorAll("[data-perm-kind]")];
    const i = btns.indexOf(document.activeElement);
    if (i === -1) return;
    const dir = (e.key === "ArrowRight" || e.key === "ArrowDown") ? 1 : -1;
    const next = btns[(i + dir + btns.length) % btns.length];
    next.focus();
    next.click();
    e.preventDefault();
  });
}
el("permSave").addEventListener("click", async () => {
  savePermChoices();
  await closePanels();
});

// Update check: the latest release from the chosen update source
// is compared with the running version. The installer downloads
// inside Lokana (the UI webview has the same download handler as
// the service webviews); once it lands, the panel offers to run it.
// Update source: Lokana releases only. Flexible in-app update so
// users do not reinstall manually: check -> download setup.exe ->
// SHA-256 verify -> session gate -> re-hash at install click.
// Penomoran kecil saja, bukan kanal terpisah: build uji
// 0.3.19-1, 0.3.19-2, ... lalu final 0.3.19. Angka tengah
// (3) tidak naik; updater semver menerima urutan ini dan
// satu endpoint latest.json melayani semuanya.
const UPDATE_STABLE_URL = "https://api.github.com/repos/Thecaracter/Lokana/releases/latest";
function getUpdateSource() { return "lokana"; }
function updateSourceUrl() { return UPDATE_STABLE_URL; }
let appVer = "";
let updateAssetUrl = "";
let updateReleaseUrl = ""; // S26: the release page, for "Buka di browser"
let updateAssetSha256 = ""; // S7: digest GitHub publishes for the setup asset
let pendingLatest = "";
let installerVerified = false; // S7: true only after the hash matched
let updatePhase = "idle"; // idle|downloading|paused|ready|installing|error
let updateAssetSize = 0;
let updateCheckSeq = 0; // cek lama tidak boleh menimpa hasil cek baru
function installerReady() {
  // The installer may only run from a file this session
  // actually downloaded (T8): installerPath can also be
  // restored from an old history entry, and an imported entry
  // can point it at any local .exe. A previous session's
  // installer must be downloaded again — a small price for
  // closing that hole.
  return !!installerPath
    && sessionDownloadPaths.has(installerPath)
    && downloads.some(d => d.source === "lokana-update" && d.path === installerPath);
}
function refreshUpdateButtons() {
  const legacyReady = installerReady() && installerVerified;
  const ready = updatePhase === "ready" || legacyReady;
  el("updateInstall").hidden = !ready;
  el("updateDownload").hidden = ready || updatePhase === "downloading" || !pendingLatest;
  el("updateDownload").textContent = updatePhase === "paused" ? "Lanjutkan unduhan" : "Update sekarang";
  el("updatePause").hidden = updatePhase !== "downloading";
  el("updateCancel").hidden = updatePhase !== "downloading";
  el("updateState").textContent = updatePhase === "downloading" ? "Mengunduh"
    : updatePhase === "paused" ? "Dijeda"
    : ready ? "Siap dipasang"
    : updatePhase === "installing" ? "Memasang"
    : updatePhase === "error" ? "Gagal" : "Siap";
}
async function refreshUpdateLog() {
  try {
    const st = await invoke("update_status");
    el("updateLog").textContent = (st.log || []).join("\n") || "Belum ada log.";
    if (st.last_error) updateNote(st.last_error);
  } catch {}
}
function setUpdateProgress(p) {
  updatePhase = p.phase || updatePhase;
  const wrap = el("updateProgressWrap");
  wrap.hidden = false;
  const pct = Math.max(0, Math.min(100, Number(p.percent) || 0));
  el("updateBarFill").style.width = pct + "%";
  el("updateBar").setAttribute("aria-valuenow", String(Math.round(pct)));
  el("updatePercent").textContent = Math.round(pct) + "%";
  el("updateProgressText").textContent = p.message || "Memproses update…";
  const bits = [];
  if (p.total) bits.push(fmtBytes(p.downloaded) + " / " + fmtBytes(p.total));
  if (p.speed_bps) bits.push(fmtBytes(p.speed_bps) + "/detik");
  if (p.eta_secs) bits.push("sisa ±" + p.eta_secs + " detik");
  el("updateProgressSub").textContent = bits.join(" · ");
  if (p.phase === "error" || p.phase === "cancelled" || p.phase === "paused") updateNote(p.message || "");
  if (p.phase === "ready") updateNote("Tanda tangan update terverifikasi. Pasang sekarang atau nanti — data dan login tetap.");
  refreshUpdateButtons();
  refreshUpdateLog();
}
// S7 (v0.17.2): verify the downloaded installer against the
// digest GitHub published for it. Install stays unavailable
// until the hash matches — or if no hash could be obtained.
function updateNote(text) {
  const n = el("updateNote");
  if (!n) return;
  n.textContent = text;
  n.hidden = !text;
}
async function verifyInstaller() {
  installerVerified = false;
  updateNote("");
  refreshUpdateButtons();
  if (!installerReady()) return;
  if (!updateAssetSha256) {
    updateNote("Hash installer tidak didapat dari GitHub — tombol Instal tidak tersedia.");
    refreshUpdateButtons();
    return;
  }
  updateNote("Memverifikasi hash installer…");
  const verifyPath = installerPath;
  const verifyDigest = updateAssetSha256;
  try {
    const hash = String(await invoke("file_sha256", { path: verifyPath })).toLowerCase();
    // Versi/path/digest berubah selama hash dihitung: hasil
    // lama tidak boleh memverifikasi installer versi lain.
    if (verifyPath !== installerPath || verifyDigest !== updateAssetSha256) return;
    installerVerified = hash === verifyDigest;
    updateNote(installerVerified
      ? "Hash installer cocok (SHA-256) — aman dijalankan."
      : "Hash installer TIDAK cocok — file ini tidak akan dijalankan. Unduh lagi.");
  } catch {
    updateNote("Hash installer tidak bisa dihitung — tombol Instal tidak tersedia.");
  }
  refreshUpdateButtons();
}
// Persistent dot on the top-bar update button while a newer
// version is known to exist: it survives the panel being closed
// and only clears once Lokana is up to date again.
function refreshUpdateDot() {
  el("updateDot").hidden = !pendingLatest;
}
function versionNewer(latest, current) {
  // Semver: 0.3.19-2 > 0.3.19-1 > 0.3.18, dan final
  // 0.3.19 > semua 0.3.19-N. Angka tengah tidak naik.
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

async function checkUpdate(manual) {
  const seq = ++updateCheckSeq;
  // Primary path (v0.1.6): official Tauri updater in Rust —
  // signature-verified, in-app download/install/restart.
  // GitHub API below only enriches size/notes/fallback.
  let rustInfo = null;
  let rustError = "";
  try { rustInfo = await invoke("update_check"); } catch (e) { rustInfo = null; rustError = String(e || ""); }
  if (seq !== updateCheckSeq) return;
  // GitHub API hanya pengaya (ukuran/catatan/fallback legacy).
  // Dulu kegagalannya (rate-limit/offline) membatalkan seluruh
  // cek walau Rust sudah tahu ada update: titik merah tidak
  // menyala. Sebaliknya rustInfo available=false mengembalikan
  // version=current dan menutupi tag GitHub yang lebih baru.
  let rel = null;
  try {
    const res = await fetch(updateSourceUrl(), {
      headers: { "Accept": "application/vnd.github+json" },
    });
    if (res.ok) rel = await res.json();
  } catch { rel = null; }
  if (seq !== updateCheckSeq) return;
  try {
    if (!rustInfo && !rel) throw new Error("no source");
    if (rel) {
      localStorage.setItem("lokana.lastUpdateCheck", new Date().toDateString()); scheduleConfigSave();
    }
    const current = appVer || (rustInfo && rustInfo.current_version) || "";
    const rustLatest = rustInfo && rustInfo.available ? String(rustInfo.version || "").replace(/^v/, "") : "";
    const ghLatest = rel ? String(rel.tag_name || "").replace(/^v/, "") : "";
    const latest = rustLatest && ghLatest
      ? (versionNewer(ghLatest, rustLatest) ? ghLatest : rustLatest)
      : (rustLatest || ghLatest);
    if (!latest || !current) throw new Error("no version");
    if (!appVer) appVer = current;
    if (!versionNewer(latest, appVer)) {
      pendingLatest = "";
      updateAssetUrl = ""; updateAssetSize = 0; updateAssetSha256 = "";
      installerPath = ""; installerVerified = false; updatePhase = "idle";
      refreshUpdateDot(); refreshUpdateButtons();
      if (manual) showToast("Lokana sudah versi terbaru (v" + appVer + ").");
      return;
    }
    // Pick the setup.exe matching this build's architecture
    // EXACTLY. Dulu fallback ke x64/setup pertama: digest asset
    // salah-arch itu lulus verifikasi SHA-256 dan installer
    // arch salah terpasang. Tanpa asset persis, jalur plugin
    // Rust tetap jalan; legacy download tidak ditawarkan.
    let archToken = "x64";
    try {
      const arch = String(await invoke("app_arch")).toLowerCase();
      archToken = arch === "aarch64" || arch === "arm64" ? "arm64"
        : arch === "x86" || arch === "i686" || arch === "i386" ? "x86" : "x64";
    } catch {}
    if (seq !== updateCheckSeq) return;
    // Asset/digest HANYA bila rilis GitHub persis versi latest
    // terpilih: Rust bisa tahu versi lebih baru dari GitHub
    // (rilis GitHub tertinggal), dan installer versi lama tidak
    // boleh berlabel/digest versi baru. Nama asset juga wajib
    // memuat versi persis (bukan substring: 0.3.19-1 di -19).
    const setups = (ghLatest === latest ? ((rel && rel.assets) || []) : [])
      .filter(a => /setup\.exe$/i.test(a.name));
    const asset = setups.find(a => a.name.toLowerCase()
      .includes("_" + latest.toLowerCase() + "_" + archToken + "-setup"));
    // S7 (v0.17.2): no "first asset" fallback — only a setup
    // installer is accepted. The digest GitHub publishes for
    // the asset is the trust anchor for the Install button.
    // S26: no fallback to the release page — a Download button
    // that opens a web page is not a download. The release page
    // stays reachable through "Buka di browser" (updateReleaseUrl).
    updateAssetUrl = asset ? asset.browser_download_url : "";
    updateAssetSize = asset ? Number(asset.size) || 0 : 0;
    updateReleaseUrl = (ghLatest === latest && rel && rel.html_url) || "";
    updateAssetSha256 = asset && typeof asset.digest === "string"
      ? String(asset.digest).replace(/^sha256:/i, "").toLowerCase() : "";
    if (pendingLatest !== latest) {
      // Versi berubah: phase/installer/verifikasi versi lama
      // dibersihkan, tidak diwarisi versi baru.
      installerPath = ""; installerVerified = false; updatePhase = "idle";
    }
    // Rilis yang asset-nya belum lengkap (latest.json/setup
    // belum terunggah) belum boleh menyalakan titik merah
    // atau tombol unduh: itu sumber "0% macet" dan
    // "belum ada update yang dicek".
    const assetsReady = !!rustLatest || !!asset;
    if (!assetsReady) {
      pendingLatest = "";
      refreshUpdateDot(); refreshUpdateButtons();
      updateNote("Update v" + latest + " sedang disiapkan di server. Coba cek lagi beberapa menit.");
      if (manual) openPanel(updatePanel);
      return;
    }
    pendingLatest = latest;
    // An installer for this exact version may already sit in the
    // download history (e.g. downloaded in a previous session).
    // Nama wajib versi persis di antara underscore.
    if (!installerPath) {
      const d = downloads.find(x => x.source === "lokana-update"
        && x.name.toLowerCase().includes("_" + latest.toLowerCase() + "_"));
      if (d) installerPath = d.path;
    }
    refreshUpdateButtons();
    if (installerReady()) verifyInstaller();
    // S26: say plainly when the release carries no setup.exe —
    // the Download button is hidden, the browser link is the way.
    if (!asset && !rustLatest) updateNote("Rilis ini tidak membawa installer setup.exe untuk arsitektur " + archToken + " — unduh dari halaman rilis lewat \"Buka di browser\".");
    refreshUpdateDot();
    el("updateTitle").textContent = "Lokana v" + latest + " tersedia";
    el("updateCurrent").textContent = "v" + appVer;
    el("updateNew").textContent = "v" + latest;
    el("updateSize").textContent = updateAssetSize ? fmtBytes(updateAssetSize) : "-";
    el("updateArch").textContent = archToken;
    el("updateBody").textContent = ((rustInfo && rustInfo.body) || (rel && rel.body) || "").trim() || "Catatan rilis tidak tersedia.";
    refreshUpdateLog();
    // Automatic checks only light the dot; the panel opens from the
    // button (or a manual check), never by popping up on its own.
    if (manual) openPanel(updatePanel);
  } catch {
    if (manual) showToast("Gagal memeriksa update — periksa koneksi internet.");
  }
}

// Automatic checks: once shortly after startup, then every 6 hours
// while Lokana keeps running — a release dropped mid-day is noticed
// without waiting for a restart or the next day.
function scheduleAutoUpdateChecks() {
  setTimeout(() => checkUpdate(false), 5000);
  setInterval(() => checkUpdate(false), 6 * 60 * 60 * 1000);
}

el("updateBtn").addEventListener("click", () => {
  if (pendingLatest) { openPanel(updatePanel); return; }
  checkUpdate(true);
});
el("updateLater").addEventListener("click", closePanels);
el("updateBrowser").addEventListener("click", () => {
  if (updateReleaseUrl) invoke("open_external", { url: updateReleaseUrl }).catch(() => {});
  closePanels();
});
let updateProgressAt = 0;
el("updateDownload").addEventListener("click", async () => {
  // Pastikan Rust punya pending update yang sama: cek ulang
  // dulu supaya tidak ada "belum ada update yang dicek"
  // sesudah progress 0% tampil.
  if (updatePhase !== "paused") await checkUpdate(false);
  if (!pendingLatest) { updateNote("Update belum terkonfirmasi. Tekan Cek update lagi."); return; }
  try {
    updatePhase = "downloading";
    updateProgressAt = Date.now();
    setUpdateProgress({ phase: "downloading", downloaded: 0, total: updateAssetSize, percent: 0, message: "Menghubungi server update…" });
    await invoke("update_download");
    setTimeout(function watchdog() {
      if (updatePhase !== "downloading") return;
      if (Date.now() - updateProgressAt > 45000) {
        updateNote("Unduhan belum bergerak 45 detik. Periksa koneksi/VPN; jeda atau batalkan lalu coba lagi.");
        return;
      }
      setTimeout(watchdog, 15000);
    }, 15000);
  } catch (e) {
    updatePhase = "error";
    setUpdateProgress({ phase: "error", downloaded: 0, total: 0, percent: 0, message: String(e) });
    refreshUpdateButtons();
  }
});
el("updatePause").addEventListener("click", async () => {
  try { await invoke("update_cancel", { pause: true }); } catch (e) { showToast(String(e)); }
});
el("updateCancel").addEventListener("click", async () => {
  try { await invoke("update_cancel", { pause: false }); updatePhase = "idle"; refreshUpdateButtons(); } catch (e) { showToast(String(e)); }
});
window.__TAURI__.event.listen("update-progress", (e) => { updateProgressAt = Date.now(); setUpdateProgress(e.payload || {}); });
el("updateInstall").addEventListener("click", async () => {
  if (updatePhase === "ready") {
    try {
      updatePhase = "installing"; refreshUpdateButtons();
      await invoke("update_install");
    } catch (e) {
      updatePhase = "error"; updateNote(String(e)); refreshUpdateButtons(); refreshUpdateLog();
    }
    return;
  }
  if (!installerReady()) { showToast("Installer belum diunduh di sesi ini — unduh lagi."); return; }
  if (!installerVerified) { showToast("Installer belum terverifikasi — tunggu verifikasi hash selesai."); return; }
  await verifyInstaller();
  if (!installerVerified) { showToast("Verifikasi hash gagal — instalasi dibatalkan."); return; }
  try {
    await invoke("run_installer", { path: installerPath });
  } catch {
    showToast("Gagal menjalankan installer — buka dari riwayat unduhan.");
  }
});

// YouTube adblock (v0.8.0): a small script maintained in the repo
// (adblock/youtube.js) and injected by Rust into YouTube service
// webviews at creation time. It updates independently of app
// releases: this UI periodically downloads the newest script from
// the repo, stores it in localStorage only (M1, 5 Des 2026: never
// mirrored to config.json, imported, or exported) and hands it to
// Rust via set_adblock_script. The copy bundled with
// the app is the fallback until a download succeeds. The on/off
// switch is global for every youtube.com service.
const ADBLOCK_BUNDLED_VERSION = "1.3.1";
const ADBLOCK_MANIFEST_URL = "https://raw.githubusercontent.com/Thecaracter/Lokana/main/adblock/manifest.json";
const ADBLOCK_SCRIPT_URL = "https://raw.githubusercontent.com/Thecaracter/Lokana/main/adblock/youtube.js";
// S6 (v0.17.2): the expected SHA-256 of the adblock script in
// the repo (adblock/youtube.js; version is in manifest.json). A downloaded script
// whose hash does not match is refused, so a compromised repo
// or a corrupted download cannot inject code into YouTube
// webviews. Changing the script means shipping a new app
// release carrying the new hash (see BLUEPRINT §48).
const ADBLOCK_EXPECTED_SHA256 = "8a1af95ec78fbc11f9d3b2cc6d5ec86e4e244de471209ee9e07086a0f15229c5";
async function sha256Hex(text) {
  if (!window.crypto || !crypto.subtle) throw new Error("no subtle crypto");
  const buf = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(buf)].map(b => b.toString(16).padStart(2, "0")).join("");
}
let ytAdblockEnabled = localStorage.getItem("lokana.ytAdblock") !== "0";
function ytAdblockInfo() {
  try { return JSON.parse(localStorage.getItem("lokana.ytAdblockInfo") || "{}"); } catch { return {}; }
}
function saveYtAdblockInfo(info) {
  localStorage.setItem("lokana.ytAdblockInfo", JSON.stringify(info)); scheduleConfigSave();
}
function ytAdblockVersion() {
  return ytAdblockInfo().version || ADBLOCK_BUNDLED_VERSION;
}
async function pushAdblockToRust() {
  try { await invoke("set_adblock_enabled", { enabled: ytAdblockEnabled }); } catch { /* older Rust */ }
  const script = localStorage.getItem("lokana.ytAdblockScript");
  if (!script) return;
  // R41: the stored script may predate the hash pin (or have
  // been edited by hand) — verify it before handing it to Rust.
  // A mismatch is dropped and the version reset, so the next
  // check re-downloads; Rust keeps its bundled script meanwhile.
  try {
    if ((await sha256Hex(script)) !== ADBLOCK_EXPECTED_SHA256) {
      localStorage.removeItem("lokana.ytAdblockScript");
      const info = ytAdblockInfo();
      info.version = ADBLOCK_BUNDLED_VERSION;
      saveYtAdblockInfo(info);
      return;
    }
  } catch { return; }
  try { await invoke("set_adblock_script", { script }); } catch { /* older Rust */ }
}
async function checkYtAdblock(manual) {
  try {
    const res = await fetch(ADBLOCK_MANIFEST_URL);
    if (!res.ok) throw new Error("http " + res.status);
    const man = await res.json();
    const latest = String(man.version || "").trim();
    if (!latest) throw new Error("no version");
    const info = ytAdblockInfo();
    info.lastCheck = Date.now();
    if (versionNewer(latest, ytAdblockVersion())) {
      const sres = await fetch(ADBLOCK_SCRIPT_URL);
      if (!sres.ok) throw new Error("http " + sres.status);
      const text = await sres.text();
      if (!text || !text.includes("youtube.com")) throw new Error("bad script");
      // S6: the download is only trusted when its SHA-256
      // matches the hash pinned above; anything else is refused
      // before it is stored or handed to Rust.
      const hash = await sha256Hex(text);
      if (hash !== ADBLOCK_EXPECTED_SHA256) throw new Error("bad hash");
      localStorage.setItem("lokana.ytAdblockScript", text); scheduleConfigSave();
      info.version = latest;
      info.source = "Unduhan";
      saveYtAdblockInfo(info);
      try { await invoke("set_adblock_script", { script: text }); } catch { /* older Rust */ }
      if (manual) showToast("Adblock YouTube diperbarui ke v" + latest + ".");
    } else {
      saveYtAdblockInfo(info);
      if (manual) showToast("Adblock YouTube sudah versi terbaru (v" + ytAdblockVersion() + ").");
    }
  } catch (err) {
    if (manual) showToast(String(err && err.message) === "bad hash"
      ? "Adblock YouTube gagal diperbarui — skrip tidak cocok (hash salah)."
      : "Gagal memeriksa update adblock — periksa koneksi internet.");
  }
  if (!settingsPanel.hidden && settingsSectionName === "adblock") paintAdblockPanel();
}
function scheduleYtAdblockCheck() {
  const last = ytAdblockInfo().lastCheck || 0;
  if (Date.now() - last < 24 * 60 * 60 * 1000) return;
  setTimeout(() => checkYtAdblock(false), 7000);
}

// The adblock controls live in the Settings panel's Adblock
// section since v0.12.0 (the standalone panel is gone); the
// paint function below just fills its toggle + version meta.
function paintAdblockPanel() {
  const info = ytAdblockInfo();
  el("adblockToggle").checked = ytAdblockEnabled;
  el("adblockVersion").textContent = "v" + ytAdblockVersion() + " (" + (info.source || "Bawaan") + ")";
  el("adblockChecked").textContent = info.lastCheck ? new Date(info.lastCheck).toLocaleString("id-ID") : "Belum pernah";
  invoke("adblock_blocked_count").then(n => { el("adblockBlocked").textContent = String(n); }).catch(() => {});
}
el("adblockToggle").addEventListener("change", async () => {
  ytAdblockEnabled = el("adblockToggle").checked;
  localStorage.setItem("lokana.ytAdblock", ytAdblockEnabled ? "1" : "0"); scheduleConfigSave();
  try { await invoke("set_adblock_enabled", { enabled: ytAdblockEnabled }); } catch { /* older Rust */ }
});
el("adblockCheckBtn").addEventListener("click", () => checkYtAdblock(true));

// VPN Eropa (v0.3.19-21): Proton Free + WireGuard resmi.
// Private key tidak pernah masuk JS: impor/validasi/DPAPI semua
// di Rust, UI hanya menerima metadata non-rahasia.
let vpnBusy = false;
let vpnVerifiedCode = "";
function paintVpnStatus(st) {
  if (!st) return;
  const wantCode = el("vpnCountrySel").value;
  el("vpnStatus").textContent = st.connected
    ? (vpnVerifiedCode === wantCode ? "Tersambung — IP negara cocok" : "Service berjalan — IP belum terverifikasi")
    : (st.config_imported ? "Siap — klik Sambungkan VPN" : "Belum setup");
  el("vpnEngine").textContent = st.wireguard_installed
    ? "Terpasang"
    : "Belum terpasang — klik langkah 2";
  el("vpnConfig").textContent = st.config_imported
    ? (st.label || "Terimpor") + (st.country_hint ? " · " + st.country_hint : "")
    : "Belum diimpor";
  el("vpnEndpoint").textContent = st.endpoint
    ? st.endpoint + (st.public_key_fingerprint ? " · sidik kunci " + st.public_key_fingerprint : "")
    : "-";
  el("vpnDns").textContent = st.dns || "-";
  el("vpnHandshake").textContent = st.latest_handshake
    ? st.latest_handshake + (st.transfer ? " · " + st.transfer : "")
    : (st.connected ? "Belum terbaca (perlu cek IP)" : "-");
  el("vpnConnectBtn").disabled = vpnBusy || !st.wireguard_installed || !st.config_imported || st.connected;
  el("vpnDisconnectBtn").disabled = vpnBusy || !st.connected;
  el("vpnImportBtn").disabled = vpnBusy || st.connected;
  el("vpnDeleteBtn").disabled = vpnBusy || !st.config_imported || st.connected;
  el("vpnAutoImportBtn").disabled = vpnBusy || st.connected;
}
async function paintVpnPanel() {
  try { paintVpnStatus(await invoke("vpn_status")); } catch { /* Rust lama */ }
}
async function vpnAction(cmd, okText) {
  if (vpnBusy || appLocked) return;
  vpnBusy = true;
  try {
    const st = await invoke(cmd);
    if (st) paintVpnStatus(st);
    if (okText) showToast(okText);
  } catch (err) {
    showToast(String(err && err.message ? err.message : err));
  } finally {
    vpnBusy = false;
    paintVpnPanel();
  }
}
el("vpnRefreshBtn").addEventListener("click", paintVpnPanel);
el("vpnCountrySel").value = localStorage.getItem("lokana.vpnCountry") || "NL";
el("vpnCountrySel").addEventListener("change", () => {
  localStorage.setItem("lokana.vpnCountry", el("vpnCountrySel").value);
  scheduleConfigSave();
});
el("vpnAutoImportBtn").addEventListener("click", async () => {
  if (vpnBusy || appLocked) return;
  vpnBusy = true;
  try {
    const list = await invoke("vpn_find_downloads");
    if (!list || !list.length) {
      showToast("Belum ada file config VPN valid di Downloads. Ambil dulu dari Proton langkah 1.");
      return;
    }
    const want = el("vpnCountrySel").value;
    const pick = list.find(c => (c.country_hint || "").startsWith(want));
    if (!pick) {
      showToast("Config negara pilihan belum ada di Downloads. Unduh dulu server " + want + " berlabel Free dari Proton — Lokana tidak mengganti negara diam-diam.");
      return;
    }
    if (!confirm("Impor config VPN ini dari Downloads?\n\nFile: " + pick.file_name +
      "\nNegara: " + (pick.country_hint || "tidak terbaca dari nama file") +
      "\nServer: " + pick.endpoint +
      "\nSidik kunci: " + pick.public_key_fingerprint +
      "\n\nPastikan file ini Anda unduh sendiri dari akun Proton.")) return;
    const st = await invoke("vpn_import_download", { fileName: pick.file_name });
    paintVpnStatus(st);
    showToast("Config terimpor. Hapus file .conf dari Downloads, lalu klik Sambungkan VPN.");
  } catch (err) {
    showToast(String(err && err.message ? err.message : err));
  } finally {
    vpnBusy = false;
    paintVpnPanel();
  }
});
el("vpnImportBtn").addEventListener("click", () => vpnAction("vpn_import_config", "Config VPN terimpor dan tersimpan terenkripsi."));
el("vpnDeleteBtn").addEventListener("click", () => {
  if (confirm("Hapus config VPN dari Lokana? File .conf asli di folder unduhan tidak ikut terhapus.")) {
    vpnAction("vpn_delete_config", "Config VPN dihapus dari Lokana.");
  }
});
el("vpnConnectBtn").addEventListener("click", async () => {
  let st = null;
  try { st = await invoke("vpn_status"); } catch { /* abaikan */ }
  const detail = st
    ? "\n\nServer: " + (st.endpoint || "-") + "\nDNS: " + (st.dns || "-") +
      "\nSidik kunci server: " + (st.public_key_fingerprint || "-")
    : "";
  if (!confirm("Sambungkan VPN untuk SELURUH PC?" + detail +
    "\n\nSemua trafik dan DNS akan lewat server ini. Windows akan meminta izin Administrator (UAC). LAN/printer bisa terblokir selama VPN hidup.")) return;
  vpnVerifiedCode = "";
  await vpnAction("vpn_connect", "Service VPN berjalan. Memverifikasi IP…");
  await checkVpnIp();
});
el("vpnDisconnectBtn").addEventListener("click", async () => {
  vpnVerifiedCode = "";
  el("vpnIp").textContent = "Belum dicek";
  await vpnAction("vpn_disconnect", "VPN diputuskan.");
});
async function checkVpnIp() {
  el("vpnIp").textContent = "Memeriksa…";
  try {
    const r = await invoke("vpn_check_ip");
    el("vpnIp").textContent = [r.ip, r.city, r.country].filter(Boolean).join(" · ") || "Tidak terbaca";
    const want = el("vpnCountrySel").value;
    vpnVerifiedCode = r.country_code === want ? want : "";
    showToast(vpnVerifiedCode
      ? "IP cocok negara pilihan: " + r.country + "."
      : "IP belum cocok pilihan " + want + " — keluar dari " + (r.country || "negara tidak terbaca") + ".");
    paintVpnPanel();
  } catch (err) {
    vpnVerifiedCode = "";
    el("vpnIp").textContent = "Gagal dicek";
    showToast(String(err && err.message ? err.message : err));
  }
}
el("vpnCheckIpBtn").addEventListener("click", checkVpnIp);
el("vpnProtonBtn").addEventListener("click", () => invoke("open_external", { url: "https://protonvpn.com/support/wireguard-configurations" }).catch(() => {}));
el("vpnWireguardBtn").addEventListener("click", () => invoke("open_external", { url: "https://www.wireguard.com/install/" }).catch(() => {}));
el("vpnDnsLeakBtn").addEventListener("click", () => invoke("open_external", { url: "https://dnsleaktest.com/" }).catch(() => {}));


// Read the version from the app so it cannot go stale.
window.__TAURI__.app.getVersion()
  .then(v => { appVer = v; el("appVersion").textContent = "Lokana v" + v; el("settingsVersion").textContent = "Lokana v" + v; })
  .catch(() => {});

// Unread badge counts from Rust (page-title watcher in each service
// webview). Only the affected tile's badge is updated (v0.8.6);
// popId still marks the tile whose count just rose so a full
// render (e.g. a service switch racing the event) pops it too.
let popId = null;
window.__TAURI__.event.listen("unread-changed", (e) => {
  const [id, count] = e.payload;
  const prev = unread.get(id) || 0;
  if (count > 0) unread.set(id, count); else unread.delete(id);
  const svcForSummary = svcById(id);
  if (svcForSummary && hostOf(svcForSummary.url) === "web.whatsapp.com") {
    if (count > 0) {
      const old = unreadSummary[id];
      unreadSummary[id] = { count, at_ms: old && old.count === count ? old.at_ms : Date.now() };
    } else if (activeId === id) {
      // Nol saat akun aktif = benar-benar dibaca. Nol saat
      // webview mati/evict tidak menghapus ringkasan terakhir.
      delete unreadSummary[id];
    }
    saveUnreadSummary();
    if (!inboxPanel.hidden) renderInbox();
    renderInboxBadge(false);
  }
  if (count > prev) popId = id;
  updateBadge(id, count > prev);
  // Fallback WhatsApp: notifikasi SW bisa tidak ter-record,
  // tetapi judul "(n) WhatsApp" selalu naik. Toast dari sini
  // dedupe 5 detik melawan toast notif-added.
  if (count > prev) {
    const svc = svcById(id);
    if (svc && hostOf(svc.url) === "web.whatsapp.com") {
      showServiceNotifToast(svc, svc.name + ": " + count + " pesan belum dibaca — klik untuk membuka");
    }
  }
});

// Ctrl+1..9 also arrives from Rust as a global shortcut while the
// Sodium window is focused (registered on window focus, released on
// blur), because keydown inside a service webview never reaches this UI.
// S25 (v0.17.2): one helper for "switch, or open the menu when
// the service is off" — the sidebar click, the JS shortcut, the
// palette and the global Rust shortcut all share it, so the
// S17 rule cannot drift apart again.
async function switchOrOpenCtx(s) {
  if (!s) return;
  if (disabled.has(s.id)) { await openCtx(s); return; }
  await switchTo(s);
}

window.__TAURI__.event.listen("shortcut-switch", (e) => {
  if (appLocked) return; // v0.15.0: all global shortcuts are dead while locked
  // Ctrl+1..9 follows the main rail (v0.19.0), parked
  // disabled services hold no number — same list the JS
  // fallback shortcut uses.
  const s = railServices()[Number(e.payload)];
  if (s) switchOrOpenCtx(s);
});

// Ctrl+Tab / Ctrl+Shift+Tab from Rust (global shortcut while the
// window is focused, v0.18.0): step through the services in
// sidebar order — the order set in Settings — NOT the
// most-recently-used order (Agung, 8 Des 2026). Wraps around
// (last to first, first to last); disabled services are skipped,
// and a service not yet alive opens when reached, like a
// sidebar click. Known trade-off (from the 7 Dec research):
// the global shortcut takes Ctrl+Tab from service pages that
// use it themselves; WhatsApp and Sheets do not.
function cycleStep(n, cur, dir) {
  return ((cur + dir) % n + n) % n;
}
window.__TAURI__.event.listen("shortcut-cycle", (e) => {
  if (appLocked) return; // v0.15.0: all global shortcuts are dead while locked
  const dir = Number(e.payload) >= 0 ? 1 : -1;
  const enabled = services.filter(s => !disabled.has(s.id));
  if (enabled.length < 2) return;
  let idx = enabled.findIndex(s => s.id === activeId);
  if (idx < 0) idx = dir > 0 ? -1 : 0;
  switchOrOpenCtx(enabled[cycleStep(enabled.length, idx, dir)]);
});

// Ctrl+, from Rust (global shortcut while the window is
// focused, v0.12.0): open the Settings panel.
window.__TAURI__.event.listen("shortcut-settings", () => { if (!appLocked) openSettings(); });

// "Mulai kelompok": right-clicking a named group separator in the
// sidebar opens this panel; confirming starts every (enabled)
// member hidden, then switches to the first one. switch_service's
// own eviction trims the alive set to the "Hidup bareng" limit.
let groupCtx = null;
async function openGroupPanel(name) {
  groupCtx = name;
  el("groupTitle").textContent = "Kelompok " + name;
  await openPanel(groupPanel);
}
el("groupCancel").addEventListener("click", closePanels);
// Starting a group, shared by the group panel's confirm
// button and the command palette's "Mulai kelompok …"
// rows (v0.16.0): every enabled member starts hidden, then
// the first one is switched to. switch_service's own
// eviction trims the alive set to the "Hidup bareng" limit.
async function startGroup(name) {
  const members = services.filter(s => groupOf(s) === name && !disabled.has(s.id));
  await closePanels();
  for (const m of members) {
    if (m.id === activeId) continue;
    try { await invoke("start_service_hidden", { id: m.id, url: m.url }); } catch { /* ignore */ }
  }
  if (members.length) switchTo(members[0]);
}
el("groupStart").addEventListener("click", () => { if (groupCtx) startGroup(groupCtx); });

// Command palette (v0.16.0; the Quick Switcher grown up):
// Alt+Space (arriving from Rust as a global shortcut while
// the window is focused) opens one centred panel that finds
// SERVICES and runs app COMMANDS. Matching is a scored,
// case-insensitive subsequence ("fuzzy") — exact name >
// prefix > word boundary > scattered, with plain substring
// caught as a contiguous run — and the matched letters are
// bolded in the row. A leading ">" forces command-only mode.
// With an empty query the panel is a browse list: the
// Settings command first (the habit since v0.12.0), then up
// to five most recently used services, then the rest of the
// list. Every command rides a path that already exists (a
// UI function or an invoke) — the palette adds no Rust
// surface at all. Per-service quick actions live in the
// footer; see quickActionKeys for their trigger rule.
const quickList = el("quickList");
const quickSearch = el("quickSearch");
const quickActs = el("quickActs");
let quickRows = []; // { svc | cmd, row } entries currently shown (post-filter)
let quickSel = 0;
let quickAlive = new Set();
const QUICK_MAX_RESULTS = 12;

// --- Fuzzy matching ------------------------------------------
// { score, positions } for query in text (both already
// lowercased), or null when query is not a subsequence of
// text. Tiers: an exact match towers over everything, a
// prefix over a contiguous substring, that over hits on
// word boundaries (after a space / hyphen / slash, or at a
// letter<->digit seam), and scattered hits score by how
// tight and how early they land.
function fuzzyMatch(query, text) {
  if (!query) return { score: 0, positions: [] };
  if (query === text) {
    return { score: 100000, positions: [...text].map((_, i) => i) };
  }
  const positions = [];
  let ti = 0;
  for (let qi = 0; qi < query.length; qi++) {
    let found = -1;
    while (ti < text.length) {
      if (text[ti] === query[qi]) { found = ti; ti++; break; }
      ti++;
    }
    if (found < 0) return null;
    positions.push(found);
  }
  let score = 0;
  if (text.startsWith(query)) score += 50000;
  else if (text.includes(query)) score += 30000;
  let boundary = 0, runs = 0;
  for (let i = 0; i < positions.length; i++) {
    const p = positions[i];
    if (i > 0 && p === positions[i - 1] + 1) runs++;
    if (p === 0) { boundary++; continue; }
    const prev = text[p - 1], cur = text[p];
    if (/[\s\-_/]/.test(prev) || (/\d/.test(cur) && !/\d/.test(prev)) || (/\d/.test(prev) && !/\d/.test(cur))) boundary++;
  }
  score += boundary * 4000 + runs * 1200;
  const span = positions[positions.length - 1] - positions[0] + 1;
  score -= (span - query.length) * 150 + positions[0] * 100 + text.length;
  return { score, positions };
}

// A fragment of `text` with the matched characters wrapped
// in <b>. Positions index the original text; matching ran
// on its lowercase form (same length for the names and
// labels Sodium deals with).
function highlightedText(text, positions) {
  const frag = document.createDocumentFragment();
  if (!positions || !positions.length) {
    frag.appendChild(document.createTextNode(text));
    return frag;
  }
  const set = new Set(positions);
  let run = "", runBold = null;
  const flush = () => {
    if (!run) return;
    if (runBold) {
      const b = document.createElement("b");
      b.textContent = run;
      frag.appendChild(b);
    } else {
      frag.appendChild(document.createTextNode(run));
    }
    run = "";
  };
  for (let i = 0; i < text.length; i++) {
    const bold = set.has(i);
    if (runBold === null || bold === runBold) { run += text[i]; runBold = bold; }
    else { flush(); run = text[i]; runBold = bold; }
  }
  flush();
  return frag;
}

// --- Command registry ----------------------------------------
// Stroke icons for command rows, drawn the same way as the
// gear the Settings row has always used.
function quickIcon(name) { return msIcon(name, "msIcon msIconLg"); }
const QUICK_ICONS = { gear: "settings", lock: "lock", moon: "notifications_off", bell: "notifications", download: "download", update: "system_update", reload: "refresh", plus: "add", export: "upload", import: "download", play: "play_arrow", split: "vertical_split", single: "crop_16_9", tray: "inbox" };

// Group names worth a "Mulai kelompok" command: the stored
// order first, then any group only services know about —
// and only groups that actually have a member (starting an
// empty group would do nothing).
function quickGroupNames() {
  const out = [];
  const push = (name) => {
    if (name && !out.some(x => sameGroupName(x, name))) out.push(name);
  };
  for (const g of groups) if (services.some(s => sameGroupName(groupOf(s), g))) push(canonicalGroup(g));
  for (const s of services) push(groupOf(s));
  return out;
}

// The palette's Mode Senyap command flips the EFFECTIVE
// state (its label promises exactly that): turning off ends
// the manual silence AND switches off a Jadwal Tenang that
// is active right now — it can be re-enabled in Pengaturan
// → Umum. Turning on starts the manual until-off silence,
// the same gesture as the tray item.
function toggleMuteEffective() {
  if (muteOnNow()) {
    if (muteEff.sched) muteCfg.schedOn = false;
    muteCfg.manualOn = false;
    muteCfg.manualUntil = 0;
    saveMuteCfg();
    evaluateMute();
    paintMuteSettings();
  } else {
    startManualMute("on");
  }
}

// The v1 command registry, rebuilt on every render so
// state-dependent labels (Mode Senyap) and availability
// (Kunci only when a PIN exists, split only when it can
// apply) are never stale. `keywords` carries the English
// aliases; `shortcut` is display-only — the real shortcuts
// live in Rust's focus_shortcuts and the UI fallbacks.
function quickCommands() {
  const cmds = [];
  cmds.push({
    id: "settings", label: "Pengaturan", caption: "Perintah",
    keywords: "settings preferences setelan konfigurasi options",
    shortcut: "Ctrl+,", icon: QUICK_ICONS.gear,
    run: async () => { await closePanels(); await openSettings(); },
  });
  if (lockConfigured) cmds.push({
    id: "lock", label: "Kunci Lokana", caption: "Perintah",
    keywords: "lock kunci pin gembok lock app",
    shortcut: "Alt+Shift+L", icon: QUICK_ICONS.lock,
    run: async () => { await closePanels(); await lockApp(); },
  });
  cmds.push({
    id: "mute", label: muteOnNow() ? "Matikan Mode Senyap" : "Nyalakan Mode Senyap", caption: "Perintah",
    keywords: "mute unmute senyap quiet diam bisukan notifikasi silent",
    icon: QUICK_ICONS.moon,
    run: async () => { await closePanels(); toggleMuteEffective(); },
  });
  cmds.push({
    id: "inbox", label: "Buka Notifikasi", caption: "Perintah",
    keywords: "notifications inbox notifikasi laci pemberitahuan",
    icon: QUICK_ICONS.bell,
    run: async () => { await closePanels(); await openInbox(); },
  });
  cmds.push({
    id: "downloads", label: "Buka Unduhan", caption: "Perintah",
    keywords: "downloads download unduhan unduh berkas file",
    icon: QUICK_ICONS.download,
    run: async () => { await closePanels(); openDownloads(); },
  });
  cmds.push({
    id: "vpn", label: "VPN Eropa", caption: "Perintah",
    keywords: "vpn proton wireguard eropa belanda swiss",
    icon: QUICK_ICONS.lock,
    run: async () => { await closePanels(); await openSettings("vpn"); },
  });
  cmds.push({
    id: "update", label: "Cek update sekarang", caption: "Perintah",
    keywords: "update check pembaruan versi terbaru upgrade periksa",
    icon: QUICK_ICONS.update,
    run: async () => { await closePanels(); await checkUpdate(true); },
  });
  if (activeId) cmds.push({
    id: "reload", label: "Muat ulang layanan aktif", caption: "Perintah",
    keywords: "reload refresh muat ulang segarkan restart",
    icon: QUICK_ICONS.reload,
    run: async () => { await closePanels(); invoke("reload_service").catch(() => {}); },
  });
  cmds.push({
    id: "add", label: "Tambah layanan…", caption: "Perintah",
    keywords: "add new tambah layanan baru service",
    icon: QUICK_ICONS.plus,
    run: async () => { await closePanels(); openPicker(); },
  });
  cmds.push({
    id: "export", label: "Ekspor konfigurasi…", caption: "Perintah",
    keywords: "export ekspor backup cadangan simpan konfigurasi",
    icon: QUICK_ICONS.export,
    run: async () => { await closePanels(); await exportConfig(); },
  });
  cmds.push({
    id: "import", label: "Impor konfigurasi…", caption: "Perintah",
    keywords: "import impor restore pulihkan konfigurasi",
    icon: QUICK_ICONS.import,
    run: async () => { await closePanels(); await importConfig(); },
  });
  for (const name of quickGroupNames()) cmds.push({
    id: "group:" + name, label: "Mulai kelompok " + name, caption: "Aksi · Kelompok",
    keywords: "mulai kelompok grup group start jalankan " + name.toLowerCase(),
    icon: QUICK_ICONS.play,
    run: async () => { await startGroup(name); },
  });
  if (splitGateOk && activeId && !splitOn) cmds.push({
    id: "split-enter", label: "Buka split view", caption: "Perintah",
    keywords: "split view buka dua panel pendamping berdampingan",
    icon: QUICK_ICONS.split,
    run: async () => { await closePanels(); await enterSplit(); },
  });
  if (splitOn) cmds.push({
    id: "split-exit", label: "Keluar dari split view", caption: "Perintah",
    keywords: "split view keluar tutup selesai single",
    icon: QUICK_ICONS.single,
    run: async () => { await closePanels(); await exitSplit(); },
  });
  cmds.push({
    id: "tray", label: "Sembunyikan ke tray", caption: "Perintah",
    keywords: "tray hide sembunyikan minimize perkecil latar",
    icon: QUICK_ICONS.tray,
    // window.close() in the UI webview lands in Rust's
    // CloseRequested, which hides to the tray — the same
    // path as the window's own close button.
    run: async () => { await closePanels(); window.close(); },
  });
  return cmds;
}

async function openQuickSwitch() {
  try {
    const labels = await invoke("alive_services");
    quickAlive = new Set(labels.map(l => l.startsWith("service-") ? l.slice("service-".length) : l));
  } catch { quickAlive = new Set(); }
  quickSearch.value = "";
  renderQuickList("");
  await openPanel(quickPanel);
  quickSearch.focus();
}

function quickServiceEntry(s, namePos, groupPos) {
  const row = document.createElement("div");
  row.className = "qRow" + (disabled.has(s.id) ? " off" : "");
  // Listbox semantics (v0.8.6): the container is role=listbox
  // in the markup, rows are options, and paintQuickSel keeps
  // aria-selected + the search input's aria-activedescendant
  // in step with the visual selection.
  row.setAttribute("role", "option");
  row.id = "qrow-" + s.id;
  row.setAttribute("aria-selected", "false");
  const tile = document.createElement("span");
  tile.className = "tileIcon qTile";
  if (s.img) {
    const im = document.createElement("img");
    im.className = "svcImg"; im.src = s.img; im.alt = "";
    const f = imgFilter(s); if (f) im.style.filter = f;
    // Same broken-favicon fallback as the sidebar.
    im.onerror = () => {
      im.replaceWith(iconVisual(s, 20));
      if (s.color) tile.style.background = s.color;
    };
    tile.appendChild(im);
  } else {
    if (s.color) tile.style.background = s.color;
    tile.appendChild(iconVisual(s, 20));
  }
  const info = document.createElement("div");
  info.className = "qInfo";
  const nm = document.createElement("div");
  nm.className = "qName";
  nm.appendChild(highlightedText(s.name, namePos));
  info.appendChild(nm);
  const cap = document.createElement("div");
  cap.className = "qGroup";
  const g = groupOf(s);
  if (g) {
    cap.appendChild(document.createTextNode("Layanan · "));
    const gs = document.createElement("span");
    gs.appendChild(highlightedText(g, groupPos));
    cap.appendChild(gs);
  } else {
    cap.textContent = "Layanan";
  }
  info.appendChild(cap);
  row.append(tile, info);
  if (quickAlive.has(s.id)) {
    const dot = document.createElement("span");
    dot.className = "qAlive";
    dot.title = "Sedang hidup";
    row.appendChild(dot);
  }
  if (s.id === activeId) {
    const p = document.createElement("span");
    p.className = "mgPill pin";
    p.textContent = "Aktif";
    row.appendChild(p);
  }
  return { svc: s, row };
}

function quickCommandEntry(c, labelPos) {
  const row = document.createElement("div");
  row.className = "qRow";
  row.setAttribute("role", "option");
  row.id = "qrow-cmd-" + c.id.replace(/[^a-z0-9-]/gi, "-");
  row.setAttribute("aria-selected", "false");
  const tile = document.createElement("span");
  tile.className = "tileIcon qTile";
  tile.innerHTML = quickIcon(c.icon);
  const info = document.createElement("div");
  info.className = "qInfo";
  const nm = document.createElement("div");
  nm.className = "qName";
  nm.appendChild(highlightedText(c.label, labelPos));
  const cap = document.createElement("div");
  cap.className = "qGroup";
  cap.textContent = c.caption;
  info.append(nm, cap);
  row.append(tile, info);
  if (c.shortcut) {
    const k = document.createElement("span");
    k.className = "qKey";
    k.textContent = c.shortcut;
    row.appendChild(k);
  }
  return { cmd: c, row };
}

function renderQuickList(q, keepId) {
  const raw = (q || "").trim();
  const cmdMode = raw.startsWith(">");
  const query = (cmdMode ? raw.slice(1).trim() : raw).toLowerCase();
  quickList.innerHTML = "";
  quickRows = [];
  const addRow = (entry) => {
    entry.row.addEventListener("click", () => activateQuick(entry));
    entry.row.addEventListener("mouseenter", () => {
      const i = quickRows.indexOf(entry);
      if (i >= 0) { quickSel = i; paintQuickSel(); }
    });
    quickRows.push(entry);
    quickList.appendChild(entry.row);
  };
  if (cmdMode && !query) {
    // ">" alone enumerates the registry, in registry order.
    for (const c of quickCommands()) addRow(quickCommandEntry(c, null));
  } else if (!query) {
    // Browse mode: Settings first, then up to five most
    // recently used services (the persisted lastActive seeds
    // the session order), then every remaining service.
    const settings = quickCommands().find(c => c.id === "settings");
    if (settings) addRow(quickCommandEntry(settings, null));
    const recentIds = [];
    for (const id of [localStorage.getItem("lokana.lastActive"), ...recentUse]) {
      if (id && !recentIds.includes(id)) recentIds.push(id);
    }
    const shown = new Set();
    for (const id of recentIds.slice(0, 5)) {
      const s = svcById(id);
      if (s) { addRow(quickServiceEntry(s, null, null)); shown.add(s.id); }
    }
    for (const s of services) {
      if (!shown.has(s.id)) addRow(quickServiceEntry(s, null, null));
    }
  } else {
    // Search mode: fuzzy over services (name first, group
    // name as the fallback field) and commands (label first,
    // keywords as the fallback field). Services before
    // commands, each by score; the fallback field carries a
    // flat penalty so a name/label hit always outranks it.
    const svcHits = [];
    if (!cmdMode) {
      services.forEach((s, idx) => {
        const m = fuzzyMatch(query, s.name.toLowerCase());
        if (m) { svcHits.push({ s, score: m.score, pos: m.positions, gPos: null, idx }); return; }
        const g = groupOf(s);
        if (g) {
          const gm = fuzzyMatch(query, g.toLowerCase());
          if (gm) svcHits.push({ s, score: gm.score - 20000, pos: null, gPos: gm.positions, idx });
        }
      });
      svcHits.sort((a, b) => b.score - a.score || a.idx - b.idx);
    }
    const cmdHits = [];
    quickCommands().forEach((c, idx) => {
      const m = fuzzyMatch(query, c.label.toLowerCase());
      if (m) { cmdHits.push({ c, score: m.score, pos: m.positions, idx }); return; }
      const km = fuzzyMatch(query, c.keywords);
      if (km) cmdHits.push({ c, score: km.score - 20000, pos: null, idx });
    });
    cmdHits.sort((a, b) => b.score - a.score || a.idx - b.idx);
    const makers = [
      ...svcHits.map(h => () => quickServiceEntry(h.s, h.pos, h.gPos)),
      ...cmdHits.map(h => () => quickCommandEntry(h.c, h.pos)),
    ].slice(0, QUICK_MAX_RESULTS);
    for (const make of makers) addRow(make());
  }
  if (!quickRows.length) {
    const d = document.createElement("div");
    d.className = "dlEmpty";
    d.textContent = cmdMode ? "Tidak ada perintah yang cocok." : "Tidak ada layanan atau perintah yang cocok.";
    quickList.appendChild(d);
  }
  // Keep the acted-on row selected after an in-palette
  // action re-render; otherwise start on the active service
  // when it is in the list, else the first row.
  let sel = keepId
    ? quickRows.findIndex(r => (r.svc && "svc:" + r.svc.id === keepId) || (r.cmd && "cmd:" + r.cmd.id === keepId))
    : -1;
  if (sel < 0) sel = quickRows.findIndex(r => r.svc && r.svc.id === activeId);
  quickSel = Math.max(0, sel);
  paintQuickSel();
}

function paintQuickSel() {
  quickRows.forEach((r, i) => {
    const on = i === quickSel;
    r.row.classList.toggle("sel", on);
    r.row.setAttribute("aria-selected", on ? "true" : "false");
    if (on) {
      quickSearch.setAttribute("aria-activedescendant", r.row.id);
      r.row.scrollIntoView({ block: "nearest" });
    }
  });
  paintQuickFoot();
}

// Quick-action letters for the selected service row:
// P pin, D nonaktifkan/aktifkan, R muat ulang, S pendamping
// split, E kelola — the same paths as the right-click menu
// and Kelola. The letters are live ONLY while the search
// box is empty: every one of them is also an ordinary query
// character (P in "WhatsApp", E almost everywhere), so any
// scheme where a bare letter both types and acts would eat
// keystrokes unpredictably. With an empty query the panel
// is a browse list — recents first, then every service —
// so each service is reachable by arrows alone and the
// letters can be commands; the moment typing starts, the
// letters are text again and the footer stops offering
// them. R is offered only for the active service:
// reload_service in Rust reloads the active service, and
// there is no per-service reload path without new Rust.
function quickActionKeys(entry) {
  if (!entry || !entry.svc) return null;
  if (quickSearch.value.trim() !== "") return null;
  const s = entry.svc;
  const acts = [
    { key: "p", label: pinned.has(s.id) ? "lepas pin" : "pin" },
    { key: "d", label: disabled.has(s.id) ? "aktifkan" : "nonaktifkan" },
  ];
  if (s.id === activeId) acts.push({ key: "r", label: "muat ulang" });
  if (splitGateOk && !disabled.has(s.id) && s.id !== activeId && !(splitOn && s.id === companionId)) {
    acts.push({ key: "s", label: "pendamping split" });
  }
  acts.push({ key: "e", label: "kelola" });
  return acts;
}

function paintQuickFoot() {
  const acts = quickActionKeys(quickRows[quickSel]);
  if (!acts) { quickActs.hidden = true; quickActs.textContent = ""; return; }
  quickActs.textContent = acts.map(a => a.key.toUpperCase() + " " + a.label).join(" · ");
  quickActs.hidden = false;
}

async function runQuickAction(entry, key) {
  const s = entry.svc;
  if (key === "p") {
    togglePin(s);
    renderQuickList(quickSearch.value, "svc:" + s.id);
  } else if (key === "d") {
    await setServiceDisabled(s, !disabled.has(s.id));
    renderQuickList(quickSearch.value, "svc:" + s.id);
  } else if (key === "r") {
    invoke("reload_service").catch(() => {});
  } else if (key === "s") {
    // The right-click "Buka di panel kanan" path, verbatim.
    await closePanels();
    if (!activeId) { switchTo(s); return; }
    if (!splitOn) await enterSplit(false);
    // R36: same as the menu path — the gate can fail between
    // render and keypress; say so instead of doing nothing.
    if (!splitOn) { showToast("Tampilan split tidak tersedia di ukuran jendela ini."); return; } // the gate failed between render and keypress
    if (companionId !== s.id) await setCompanion(s);
  } else if (key === "e") {
    await closePanels();
    await openEditDialog(s);
  }
}

async function activateQuick(entry) {
  if (!entry) return;
  if (entry.cmd) { await entry.cmd.run(); return; }
  const s = entry.svc;
  await closePanels();
  // Disabled services open their menu instead, like a sidebar click.
  await switchOrOpenCtx(s);
}

quickSearch.addEventListener("input", () => renderQuickList(quickSearch.value));
quickSearch.addEventListener("keydown", (e) => {
  if (e.key === "ArrowDown") {
    e.preventDefault();
    if (quickSel < quickRows.length - 1) { quickSel++; paintQuickSel(); }
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    if (quickSel > 0) { quickSel--; paintQuickSel(); }
  } else if (e.key === "Enter") {
    e.preventDefault();
    activateQuick(quickRows[quickSel]);
  } else if (!e.ctrlKey && !e.metaKey && !e.altKey && !e.isComposing && e.key.length === 1) {
    // Quick-action letters (see quickActionKeys): keydown
    // runs before the character lands in the input, so the
    // empty-query check still sees the pre-keystroke value.
    const entry = quickRows[quickSel];
    const acts = quickActionKeys(entry);
    const key = e.key.toLowerCase();
    if (acts && acts.some(a => a.key === key)) {
      e.preventDefault();
      runQuickAction(entry, key);
    }
  }
});

window.__TAURI__.event.listen("quick-switch", () => { if (!appLocked) openQuickSwitch(); });

// Export / import the whole configuration (services, groups, pins,
// zoom, settings) as one JSON file — the same snapshot shape that
// config.json uses. Login sessions live in the per-service profile
// folders and deliberately do NOT travel with it.
el("exportBtn").addEventListener("click", exportConfig);
el("importBtn").addEventListener("click", importConfig);
// Restore the pre-import backup (T5): backupCurrentConfig
// writes sodium.preImportBackup on every confirmed import, and
// until now nothing ever read it back — the dialog's promise
// of a backup had no path to redeem it. The button lives in
// Data & Tentang and is only enabled while a backup exists.
function readPreImportBackup() {
  try {
    const b = JSON.parse(localStorage.getItem("lokana.preImportBackup") || "null");
    if (!b || typeof b !== "object" || !b.data || typeof b.data !== "object") return null;
    return b;
  } catch { return null; }
}
function paintRestoreBackupBtn() {
  const b = readPreImportBackup();
  const btn = el("restoreBackupBtn");
  btn.disabled = !b;
  btn.title = b ? "Cadangan dari " + new Date(b.at).toLocaleString("id-ID") : "Belum ada cadangan impor";
}
el("restoreBackupBtn").addEventListener("click", () => {
  const b = readPreImportBackup();
  if (!b) { showToast("Belum ada cadangan impor."); return; }
  const when = b.at ? new Date(b.at).toLocaleString("id-ID") : "";
  openConfirm({
    title: "Pulihkan cadangan sebelum impor",
    body: "Mengembalikan konfigurasi ke keadaan sebelum impor terakhir" + (when ? " (" + when + ")" : "") + ". Konfigurasi saat ini akan diganti. Sesi login di tiap layanan tidak berubah. Lanjutkan?",
    okLabel: "Pulihkan",
    returnTo: settingsPanel,
    onOk: async () => {
      try { await applyImport({ rev: b.rev, data: b.data }); }
      catch { showToast("Pemulihan cadangan gagal."); return; }
      await openSettings("data");
      showToast("Cadangan sebelum impor dipulihkan.");
    },
  });
});

async function exportConfig() {
  const data = {};
  for (const k of CFG_KEYS) {
    const v = localStorage.getItem(k);
    if (v !== null) data[k] = v;
  }
  try {
    const done = await invoke("export_config", { data: JSON.stringify({ rev: cfgRev, data }) });
    if (done) showToast("Konfigurasi diekspor.");
  } catch { showToast("Gagal mengekspor konfigurasi."); }
}

// Import hardening (v0.12.0, from the external plan review):
// an imported file replaces EVERYTHING, so it is validated
// before the confirm dialog — snapshot shape, a numeric rev
// when present, and per-service: id matching ^[a-z0-9-]+$, a
// non-empty name, and an http/https URL only. Colour fields
// are coerced to safe hex values instead of rejected: they
// feed innerHTML in iconVisual, so a malformed one is a
// markup-injection hole, not a cosmetic issue (iconVisual
// also sanitises at render, as defence in depth). The file
// size is capped here and again in Rust's import_config.
const IMPORT_MAX_CHARS = 16 * 1024 * 1024;
function validateImport(snap) {
  if (!snap || typeof snap !== "object" || Array.isArray(snap)) throw new Error("shape");
  if (!snap.data || typeof snap.data !== "object" || Array.isArray(snap.data)) throw new Error("data");
  if (snap.rev !== undefined && typeof snap.rev !== "number") throw new Error("rev");
  const raw = snap.data["lokana.services"];
  if (typeof raw !== "string") throw new Error("services");
  const list = JSON.parse(raw);
  if (!Array.isArray(list) || !list.length) throw new Error("services list");
  const hex = /^#[0-9a-fA-F]{3,8}$/;
  for (const s of list) {
    if (!s || typeof s !== "object" || Array.isArray(s)) throw new Error("entry");
    if (typeof s.id !== "string" || !/^[a-z0-9-]+$/.test(s.id)) throw new Error("id");
    if (typeof s.name !== "string" || !s.name.trim()) throw new Error("name");
    if (typeof s.url !== "string" || !/^https?:\/\//i.test(s.url)) throw new Error("url");
    // R43: the import path used to skip the URL validator the
    // add/edit paths use — a host-less or userinfo URL slipped
    // through. And s.img rode in unchecked (a file:// or a
    // tracking pixel would load on every sidebar render).
    if (!validateServiceUrl(s.url).ok) throw new Error("url");
    if (s.img !== undefined) {
      const img = String(s.img);
      const imgOk = (img.startsWith("data:image/") && img.includes(";base64,") && img.length <= 700 * 1024)
        || /^https:\/\//i.test(img);
      if (!imgOk) delete s.img;
    }
    if (s.color !== undefined && !hex.test(String(s.color))) s.color = "#262a33";
    if (s.iconColor !== undefined && !hex.test(String(s.iconColor))) s.iconColor = "#ffffff";
  }
  // Duplicate ids inside the file are healed, not rejected
  // (v0.16.6) — the same coercive style as the colour fields
  // above: the first occurrence keeps its id, later twins are
  // minted fresh ones before the list is stored.
  healDuplicateIds(list);
  // M1 (5 Des 2026): drop any adblock script the file carries.
  // The script key is not in CFG_KEYS, so applyImport would
  // ignore it — but strip it here too, so no later code path
  // can ever pick it up from the snapshot.
  delete snap.data["lokana.ytAdblockScript"];
  // Group names are stored title-cased (v0.17.0): an old export
  // carrying lowercase names is normalised on import, in the
  // services and in the group list alike.
  for (const s of list) {
    if (s.group) s.group = normalizeGroupName(s.group);
  }
  try {
    const importedGroups = JSON.parse(snap.data["lokana.groups"] || "[]");
    if (Array.isArray(importedGroups)) {
      snap.data["lokana.groups"] = JSON.stringify(importedGroups.map(g => normalizeGroupName(g)).filter(Boolean));
    }
  } catch { /* leave the group list as the file has it */ }
  // The sanitised list is what applyImport will store.
  snap.data["lokana.services"] = JSON.stringify(list);
  // sodium.maxAlive must be one of the values the settings
  // select can hold ("0" is ∞). Anything else in the file is
  // coerced to the current value, like the colour fields
  // above: a hand-edited "abc" would otherwise become NaN on
  // its way into set_max_alive (a usize parameter) and fail
  // silently at the serde bridge — Rust would keep its old
  // limit while the UI believes the imported one applies.
  const MAX_ALIVE_VALUES = ["1", "2", "3", "5", "0"];
  if (snap.data["lokana.maxAlive"] !== undefined
      && !MAX_ALIVE_VALUES.includes(String(snap.data["lokana.maxAlive"]))) {
    const curMax = localStorage.getItem("lokana.maxAlive");
    snap.data["lokana.maxAlive"] = MAX_ALIVE_VALUES.includes(String(curMax)) ? String(curMax) : "5";
  }
  // S1 (v0.17.2): the keys below used to ride the import
  // unvalidated. A wild zoom ("abc" or 999) failed serde in
  // Rust and the service could not be opened at all; wild
  // pinned/disabled/split values could do the same elsewhere.
  // Coercive style, like the colour and maxAlive fields above:
  // drop what cannot be trusted, keep the rest.
  const serviceIds = new Set(list.map(s => s.id));
  try {
    const rawZoom = snap.data["lokana.zoomByService"];
    if (rawZoom !== undefined) {
      const parsedZoom = JSON.parse(rawZoom);
      if (!parsedZoom || typeof parsedZoom !== "object" || Array.isArray(parsedZoom)) {
        delete snap.data["lokana.zoomByService"];
      } else {
        const cleanZoom = {};
        for (const [id, v] of Object.entries(parsedZoom)) {
          if (serviceIds.has(id) && typeof v === "number" && ZOOM_STEPS.includes(v)) cleanZoom[id] = v;
        }
        snap.data["lokana.zoomByService"] = JSON.stringify(cleanZoom);
      }
    }
  } catch { delete snap.data["lokana.zoomByService"]; }
  for (const key of ["lokana.pinned", "lokana.disabled"]) {
    try {
      const rawIds = snap.data[key];
      if (rawIds !== undefined) {
        const parsed = JSON.parse(rawIds);
        snap.data[key] = JSON.stringify(
          Array.isArray(parsed) ? [...new Set(parsed.filter(x => typeof x === "string" && serviceIds.has(x)))] : []);
      }
    } catch { snap.data[key] = "[]"; }
  }
  // The pinned notification panel (v0.19.0): only the exact
  // value "1" pins; anything else in the file is dropped, so
  // a hand-edited value can never pin by accident.
  if (snap.data["lokana.inboxPinned"] !== undefined
      && snap.data["lokana.inboxPinned"] !== "1") {
    delete snap.data["lokana.inboxPinned"];
  }
  const splitR = parseFloat(snap.data["lokana.splitRatio"]);
  if (snap.data["lokana.splitRatio"] !== undefined && !(Number.isFinite(splitR) && splitR > 0 && splitR < 1)) {
    delete snap.data["lokana.splitRatio"];
  }
  if (snap.data["lokana.splitCompanion"] !== undefined) {
    // R38: the companion must exist, not be disabled, and not be
    // the imported last-active service — otherwise it is dropped
    // here instead of being cleaned up at the next split entry.
    const comp = String(snap.data["lokana.splitCompanion"]);
    let compBad = !list.some(s => s.id === comp);
    if (!compBad) {
      try {
        const dis = JSON.parse(snap.data["lokana.disabled"] || "[]");
        if (Array.isArray(dis) && dis.includes(comp)) compBad = true;
      } catch { /* treated as not disabled */ }
      if (String(snap.data["lokana.lastActive"] || "") === comp) compBad = true;
    }
    if (compBad) delete snap.data["lokana.splitCompanion"];
  }
  // Grid bottom panes ride the same rule as the companion: the
  // service must exist in the file and not be disabled there,
  // otherwise the imported pane2/pane3 choice is dropped here
  // instead of being zoomed/restored as a stale pane.
  for (const key of ["lokana.pane2", "lokana.pane3"]) {
    if (snap.data[key] === undefined) continue;
    const paneId = String(snap.data[key]);
    let paneBad = !list.some(s => s.id === paneId);
    if (!paneBad) {
      try {
        const dis = JSON.parse(snap.data["lokana.disabled"] || "[]");
        if (Array.isArray(dis) && dis.includes(paneId)) paneBad = true;
      } catch { /* treated as not disabled */ }
    }
    if (paneBad) delete snap.data[key];
  }
  // S29 (v0.17.2): the global zoom and icon size also ride the
  // import unvalidated — a wild zoom ("999") breaks every
  // service view, a wild icon size blows up the sidebar.
  if (snap.data["lokana.zoom"] !== undefined) {
    const z = parseFloat(snap.data["lokana.zoom"]);
    if (!ZOOM_STEPS.includes(z)) delete snap.data["lokana.zoom"];
  }
  if (snap.data["lokana.iconSize"] !== undefined) {
    const iz = parseInt(snap.data["lokana.iconSize"], 10);
    if (!(iz >= 32 && iz <= 56)) delete snap.data["lokana.iconSize"];
  }
  for (const k of Object.keys(snap.data)) {
      if (k.startsWith("sodium.") && snap.data["lokana." + k.slice(7)] === undefined) {
        snap.data["lokana." + k.slice(7)] = snap.data[k];
      }
    }
    if (snap.data["lokana.theme"] !== undefined) {
    if (!THEMES.includes(snap.data["lokana.theme"])) delete snap.data["lokana.theme"];
  }
  // S5 (v0.17.2): lock settings never ride an import — the
  // user's own lock stays exactly as it is. Overwrite with
  // the current values (or drop the keys when no lock is set,
  // so applyImport leaves them untouched either way).
  for (const k of ["lokana.lockTrigger", "lokana.lockAuto"]) {
    const cur = localStorage.getItem(k);
    if (cur === null) delete snap.data[k];
    else snap.data[k] = cur;
  }
  // Download history rides the import (T8): an imported entry
  // can point open_file / run_installer at any local file, so
  // entries must be well-shaped and their source must be one
  // the file itself knows — a service it carries, the updater,
  // or blank. Anything else is dropped, never rejected whole:
  // the coercive style of the colour and maxAlive fields above.
  // (Path existence cannot be checked here — that is the
  // session gate at open/install time.)
  const DL_STATUSES = ["completed", "failed", "cancelled"];
  try {
    const rawDl = snap.data["lokana.downloads"];
    if (rawDl !== undefined) {
      const parsedDl = JSON.parse(rawDl);
      if (!Array.isArray(parsedDl)) {
        snap.data["lokana.downloads"] = "[]";
      } else {
        const knownSources = new Set(list.map(s => s.id));
        knownSources.add("lokana-update");
        knownSources.add("");
        const cleanDl = parsedDl.filter(d => {
          if (!d || typeof d !== "object" || Array.isArray(d)) return false;
          if (typeof d.name !== "string" || typeof d.path !== "string") return false;
          if (typeof d.time !== "number") return false;
          if (d.status !== undefined && !DL_STATUSES.includes(d.status)) return false;
          if (d.source !== undefined && !knownSources.has(String(d.source))) return false;
          return true;
        });
        // R38: the download history is capped at 50 like the live
        // store (saveDownloads) — an import must not grow it
        // without bound.
        snap.data["lokana.downloads"] = JSON.stringify(cleanDl.slice(0, 50));
      }
    }
  } catch { snap.data["lokana.downloads"] = "[]"; }
  // R44: a hand-edited version newer than the bundled script
  // freezes adblock updates forever (nothing is ever "newer"),
  // and a lastCheck in the future skips the 24h check — drop
  // the whole record so the next check starts from the bundle.
  if (snap.data["lokana.ytAdblockInfo"] !== undefined) {
    try {
      const info = JSON.parse(snap.data["lokana.ytAdblockInfo"]);
      const verOk = info && typeof info.version === "string"
        && /^\d+\.\d+\.\d+$/.test(info.version)
        && !versionNewer(info.version, ADBLOCK_BUNDLED_VERSION);
      const checkOk = !info || typeof info.lastCheck !== "number" || info.lastCheck <= Date.now();
      if (!verOk || !checkOk) delete snap.data["lokana.ytAdblockInfo"];
    } catch { delete snap.data["lokana.ytAdblockInfo"]; }
  }
  return list;
}

// Snapshot of the configuration as it is right now, kept in
// localStorage (deliberately NOT a CFG_KEYS entry: it must
// not ride exports or the config.json mirror). Overwritten
// by every import; the recovery path if an import goes wrong.
function backupCurrentConfig() {
  const data = {};
  for (const k of CFG_KEYS) {
    const v = localStorage.getItem(k);
    if (v !== null) data[k] = v;
  }
  try {
    localStorage.setItem("lokana.preImportBackup", JSON.stringify({ rev: cfgRev, data, at: Date.now() }));
    return true;
  } catch {
    // R35: the caller now knows the backup failed, so the
    // dialog's promise ("a backup is saved first") is corrected
    // instead of failing silently. The import itself still
    // proceeds — it validates first.
    return false;
  }
}

async function importConfig() {
  let text;
  try { text = await invoke("import_config"); }
  catch { showToast("File konfigurasi tidak bisa dibaca (atau terlalu besar)."); return; }
  if (!text) return; // dialog cancelled
  if (text.length > IMPORT_MAX_CHARS) { showToast("File konfigurasi terlalu besar (maks 16 MB)."); return; }
  let snap;
  let importedServices;
  try {
    snap = JSON.parse(text);
    importedServices = validateImport(snap);
  } catch { showToast("File konfigurasi tidak valid."); return; }

  // The confirm dialog summarises what the file carries, so
  // the user confirms contents, not just a filename (v0.12.0).
  const grpNames = new Set();
  for (const s of importedServices) {
    const g = (s.group ? String(s.group) : "").trim().toLowerCase();
    if (g) grpNames.add(g);
  }
  try {
    for (const g of JSON.parse(snap.data["lokana.groups"] || "[]")) {
      const n = String(g || "").trim().toLowerCase();
      if (n) grpNames.add(n);
    }
  } catch { /* the services' own groups already counted */ }

  // Replacing the whole configuration is destructive enough to
  // ask first (v0.8.6): the file was validated above, and only a
  // confirmed import proceeds to applyImport. Cancelling returns
  // to the Kelola panel with the current configuration untouched.
  openConfirm({
    title: "Impor konfigurasi",
    body: "Impor akan mengganti seluruh konfigurasi Lokana saat ini — daftar layanan, pin, kelompok, zoom, dan pengaturan — dengan isi file ini: " + importedServices.length + " layanan dan " + grpNames.size + " kelompok. Sesi login di tiap layanan tidak berubah. Cadangan konfigurasi saat ini disimpan otomatis sebelum impor. Lanjutkan?",
    okLabel: "Impor",
    fromManage: true,
    onOk: async () => {
      // R35: a failed pre-import backup must not stay silent —
      // the import still runs (it validates first), but the
      // user is told there is no backup to roll back to.
      if (!backupCurrentConfig()) {
        showToast("Cadangan konfigurasi gagal disimpan (penyimpanan penuh) — impor tetap lanjut tanpa cadangan.");
      }
      try { await applyImport(snap); }
      catch { showToast("Impor gagal — konfigurasi lama dipulihkan."); }
    },
  });
}

async function applyImport(snap) {
  const oldUrls = new Map(services.map(s => [s.id, s.url]));
  const oldPinned = new Set(pinned);
  // Snapshot the current configuration before touching it
  // (T5): if anything fails mid-way, the stored config rolls
  // back to this snapshot instead of ending up half-old,
  // half-new — and the in-memory state is reloaded from it.
  const prevSnap = snapshotConfigData();
  const restorePrevConfig = () => restoreConfigSnapshot(prevSnap.data, prevSnap.rev);
  applyingConfig = true;
  try {
    for (const k of CFG_KEYS) {
      if (k in snap.data) localStorage.setItem(k, snap.data[k]);
      else localStorage.removeItem(k);
    }
    if (typeof snap.rev === "number") cfgRev = snap.rev;
    localStorage.setItem("lokana.cfgRev", String(cfgRev));
    applyingConfig = false;
    scheduleConfigSave();
    await reloadImportedState(oldUrls, oldPinned);
  } catch (err) {
    applyingConfig = false;
    // Roll the stored configuration back, re-mirror it, and
    // reload the in-memory state from it — the app ends up on
    // the old configuration, not a half-applied mix. Webviews
    // the failed run already closed stay closed (their
    // sessions survive in the profile folders; re-clicking the
    // service recreates them).
    restorePrevConfig();
    scheduleConfigSave();
    try { await reloadImportedState(oldUrls, oldPinned); } catch {}
    throw err;
  }
  showToast("Konfigurasi diimpor.");
}

// Snapshot / restore of the stored configuration (T5): the
// rollback pair for applyImport. Kept as named helpers so the
// logic is testable on its own (see /tmp/test-audit-01700.js).
function snapshotConfigData() {
  const data = {};
  for (const k of CFG_KEYS) {
    const v = localStorage.getItem(k);
    if (v !== null) data[k] = v;
  }
  return { data, rev: cfgRev };
}
function restoreConfigSnapshot(prevData, prevRev) {
  for (const k of CFG_KEYS) {
    try {
      if (k in prevData) localStorage.setItem(k, prevData[k]);
      else localStorage.removeItem(k);
    } catch {}
  }
  cfgRev = prevRev;
  try { localStorage.setItem("lokana.cfgRev", String(cfgRev)); } catch {}
}

// Reload the in-memory state from localStorage after an import
// (or after a rollback): services, pins, groups, prefs, and the
// Rust-side settings. Split out of applyImport so a failed
// import can run it a second time against the restored config.
async function reloadImportedState(oldUrls, oldPinned) {
  services = store.load();
  if (healDuplicateIds(services) > 0) store.save(services);
  pinned = store.pinned();
  disabled = store.disabled();
  loadGroups();
  reloadSplitPrefs();
  showNames = localStorage.getItem("lokana.showNames") !== "0";
  iconSize = Math.max(32, Math.min(56, parseInt(localStorage.getItem("lokana.iconSize") || "40", 10) || 40));
  applyIconSize();
  theme = localStorage.getItem("lokana.theme") || "obsidian";
  if (!THEMES.includes(theme)) theme = "obsidian";
  applyTheme();
  batik = localStorage.getItem("lokana.batik") === "mati" ? "mati" : "halus";
  applyBatik();
  try { const zv = JSON.parse(localStorage.getItem("lokana.zoomByService") || "{}"); zoomByService = zv && typeof zv === "object" && !Array.isArray(zv) ? zv : {}; } catch { zoomByService = {}; }
  try { const dv = JSON.parse(localStorage.getItem("lokana.downloads") || "[]"); downloads = Array.isArray(dv) ? dv.filter(x => x && typeof x === "object") : []; } catch { downloads = []; }
  renderDlBtn();
  el("showNamesToggle").checked = showNames;
  el("themeSel").value = theme;
  el("batikSel").value = batik;
  el("maxAlive").value = localStorage.getItem("lokana.maxAlive") || "1";
  el("updateSourceSel").value = getUpdateSource();
  await setSidebarHidden(localStorage.getItem("lokana.sidebarHidden") === "1", { skipSave: true });

  // Push the restored settings into Rust. The maxAlive value
  // goes through parseInt with a hard fallback so a corrupt
  // stored string can never reach set_max_alive as NaN.
  const importedMax = parseInt(localStorage.getItem("lokana.maxAlive") || "5", 10);
  invoke("set_max_alive", { max: Number.isNaN(importedMax) ? 5 : importedMax });
  resyncMute();
  pushAgentConfig();
  for (const id of pinned) invoke("set_pinned", { id, pinned: true });
  for (const s of services) { pushNotifPolicy(s); pushMediaPolicy(s); }
  for (const id of oldPinned) {
    if (!pinned.has(id)) invoke("set_pinned", { id, pinned: false });
  }

  // Webviews of services that vanished or changed URL must stop;
  // close_webview keeps their profile folders (sessions survive).
  let activeGone = false;
  for (const [id, url] of oldUrls) {
    const now = svcById(id);
    if (!now || now.url !== url) {
      await invoke("close_webview", { id });
      if (activeId === id) activeGone = true;
    }
  }
  if (activeId && !services.some(s => s.id === activeId)) activeGone = true;
  if (activeGone) {
    activeId = null;
    el("activeName").textContent = "Lokana";
    syncWelcome();
    showZoom();
  }
  // A service the import disabled must not stay alive behind
  // its parked icon (v0.19.0): close its webview (profile
  // kept), clear crash state, and hand the screen back to the
  // welcome view if it was the active one. Split slots are
  // not touched here — reconcileImportedSplit below settles
  // companion/bottom panes/layout mode against Rust in one
  // pass, including a disabled companion or bottom pane.
  for (const s of services) {
    if (!disabled.has(s.id)) continue;
    crashedServices.delete(s.id);
    await invoke("close_webview", { id: s.id }).catch(() => {});
    if (activeId === s.id) {
      activeId = null;
      el("activeName").textContent = "Lokana";
      syncWelcome();
      showZoom();
    }
  }
  // Split view follows the imported snapshot in Rust too,
  // not just in JS memory: imported splitOn/layoutMode are
  // pushed (layout_set_mode), the companion and — in mode 4
  // — both bottom slots are re-pushed through
  // setCompanion/setGridPane including null, changed, and
  // re-URLed choices, and a split that ends up off empties
  // the Rust slots while the stored choices survive.
  await reconcileImportedSplit();
  layoutSplitChrome();
  // The import replaced the zoom map wholesale: push the
  // (possibly new) scale to every visible pane so the
  // webviews match what is now persisted.
  await syncVisiblePaneZoom();
  showZoom();

  render();
  renderManage();
  // The pinned notification panel follows the imported
  // preference (v0.19.0); a modal still up keeps it suspended
  // until it closes.
  await applyInboxPinnedPref();
}

// Keyboard: Escape closes the link popup or any open panel;
// Ctrl/Cmd + 1..9 switches services; Alt+Space opens the quick
// switcher (fallback for when focus sits in this UI webview —
// inside a service webview the Rust global shortcut covers it).
window.addEventListener("keydown", async (e) => {
  // App lock (v0.15.0): every UI-side shortcut fallback below
  // is dead while locked; the lock screen's own PIN field has
  // its own key handler and is unaffected.
  if (appLocked) return;
  if (e.altKey && e.code === "Space") {
    e.preventDefault();
    openQuickSwitch();
    return;
  }
  if (e.key === "Escape") {
    // Replace-picking has its own Esc: back to the companion
    // that is parked behind the picker (v0.9.1).
    if (splitPicking) { await cancelSplitPick(); return; }
    if (!groupMenu.hidden) { hideGroupMenu(); return; }
    if (!inboxMenu.hidden) { hideInboxMenu(); return; }
    if (!dlMenu.hidden) { hideDlMenu(); return; }
    if (!agentMenu.hidden) { hideAgentMenu(); return; }
    if (linkPopupOpen) { await closeLinkPopup(); return; }
    const open = allPanels.find(p => !p.hidden);
    if (open) {
      // Same implicit-dismiss guards as the outside-click path:
      // Escape on the discard confirmation cancels back to the
      // edit dialog; Escape on a dirty edit draft asks first.
      if (open === confirmPanel && confirmReturnTo) { await cancelConfirm(); return; }
      if (open === editPanel && editIsDirty()) { confirmDiscardEdit(); return; }
      // R34: Escape on a typed group name asks first, like edit.
      if (open === groupNamePanel && groupNameIsDirty()) { askDiscardGroupName(); return; }
      if (open === settingsPanel && settingsReturnEditId) { await closeSettingsOrReturn(); return; }
      if (open === quickPanel) { await dismissQuickSwitch(); return; }
      await closePanels();
      return;
    }
    // No modal: Escape is an outside press for the drawer
    // (v0.19.0) — downloads over the pin fall back to the
    // pinned notifications, a temporary drawer closes, and
    // the pinned panel itself ignores Escape.
    if (drawerState !== "closed" && drawerState !== "inboxPinned") {
      drawerOutsidePress();
      return;
    }
  }
  if ((e.ctrlKey || e.metaKey) && /^[1-9]$/.test(e.key)) {
    // Ctrl+1..9 follows the main rail (v0.19.0): parked
    // disabled services are not on it, so they hold no number.
    const s = railServices()[Number(e.key) - 1];
    if (s) switchOrOpenCtx(s);
  }
  // Ctrl+, opens Settings (v0.12.0) — same fallback role as
  // Alt+Space above: inside a service webview the Rust global
  // shortcut ("shortcut-settings") covers it instead.
  if ((e.ctrlKey || e.metaKey) && e.key === ",") {
    e.preventDefault();
    openSettings();
  }
  // Ctrl+B sembunyi/tampil sidebar total. Sengaja UI-only,
  // BUKAN global shortcut Rust seperti Ctrl+1..9: global akan
  // mencuri Ctrl+B = bold di Excel/WA saat pane native fokus.
  // Di chrome Lokana sendiri tidak ada konflik (tidak ada
  // handler Ctrl+B lain); field editable dilewati supaya
  // mengetik tidak pernah terganggu.
  if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey &&
      (e.key === "b" || e.key === "B")) {
    const t = e.target;
    const editable = t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" ||
      t.tagName === "SELECT" || t.isContentEditable);
    if (!editable) { e.preventDefault(); toggleSidebar(); }
  }
});

// Zoom for the service view (browser-style page zoom), remembered PER
// SERVICE: WhatsApp can sit at 125% while Gmail stays at 100%. The old
// single "lokana.zoom" value remains as the default for services that
// have never been adjusted individually. In a 2/4-pane layout the
// top-bar control instead sets ONE shared scale for every visible
// pane (persisted per service, see applyZoomToVisiblePanes).
const ZOOM_STEPS = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];
function getDefaultZoom() { return parseFloat(localStorage.getItem("lokana.zoom") || "1") || 1; }
let zoomByService = {};
try { const zv = JSON.parse(localStorage.getItem("lokana.zoomByService") || "{}"); zoomByService = zv && typeof zv === "object" && !Array.isArray(zv) ? zv : {}; } catch { zoomByService = {}; }
function zoomFor(id) { return (id && zoomByService[id]) || getDefaultZoom(); }
function zoomIdxFor(id) {
  const i = ZOOM_STEPS.indexOf(zoomFor(id));
  return i < 0 ? ZOOM_STEPS.indexOf(1.0) : i;
}
function showZoom() { el("zoomLabel").textContent = Math.round(zoomFor(activeId) * 100) + "%"; }
// Apply one scale to EVERY visible pane (mode 2/4), not just
// the main one: the top-bar control is a layout zoom while
// panes sit side by side, so shrinking only pane 1 left the
// others at their old scale and the grid looked lopsided.
// Each visible service persists the scale as its own
// per-service zoom and gets its own set_service_zoom invoke;
// duplicates collapse via visiblePaneIds. One invoke failing
// must not strand the remaining panes at the old scale.
async function applyZoomToVisiblePanes(scale) {
  // Last line of defence: a bottom-pane choice that went stale
  // by any path not covered above is pruned here, and every
  // target must be a service that still exists and is not
  // disabled — never persist/invoke zoom for a dead pane.
  await clearStaleGridPanes();
  const ids = visiblePaneIds(layoutMode, splitOn, activeId, companionId, paneIds)
    .filter(id => livePaneService(id));
  if (!ids.length) return ids;
  for (const id of ids) zoomByService[id] = scale;
  localStorage.setItem("lokana.zoomByService", JSON.stringify(zoomByService)); scheduleConfigSave();
  await Promise.all(ids.map(id => invoke("set_service_zoom", { id, scale }).catch(() => {})));
  return ids;
}
// Align every visible pane to the main pane's current zoom
// (what the top-bar label shows). Used when a layout is
// entered or a pane joins, so a service arriving with its
// own older scale never sits at a different size than its
// neighbours. Returns true when a multi-pane layout is
// actually on screen; callers fall back to pushing the
// joining service's own zoom when it is not.
async function syncVisiblePaneZoom() {
  if (!activeId) return false;
  await applyZoomToVisiblePanes(zoomFor(activeId));
  return splitOn && layoutMode >= 2;
}
async function setZoomIdx(idx) {
  const scale = ZOOM_STEPS[idx];
  if (activeId) {
    await applyZoomToVisiblePanes(scale);
  } else {
    // No service open: the buttons adjust the default for new services.
    localStorage.setItem("lokana.zoom", String(scale)); scheduleConfigSave();
  }
  showZoom();
}
el("zoomIn").addEventListener("click", () => { const i = zoomIdxFor(activeId); if (i < ZOOM_STEPS.length - 1) setZoomIdx(i + 1); });
el("zoomOut").addEventListener("click", () => { const i = zoomIdxFor(activeId); if (i > 0) setZoomIdx(i - 1); });
el("zoomLabel").addEventListener("click", () => setZoomIdx(ZOOM_STEPS.indexOf(1.0)));
showZoom();

// Lokana AI Agent (v0.17.0 Fase 1): drawer kanan + integrasi Telegram.
const agentList = el("agentList");
const agentInput = el("agentInput");
const agentStatusDot = el("agentStatusDot");
const agentStatusText = el("agentStatusText");
const agentAbortBtn = el("agentAbortBtn");
let agentMessages = [];
let agentStatusState = "idle";

function hideAgentMenu() {
  if (!agentMenu.hidden) {
    agentMenu.hidden = true;
    el("agentMenuBtn").setAttribute("aria-expanded", "false");
  }
}

function agentAllowedSet() {
  try {
    const raw = localStorage.getItem("lokana.agent.allowedServices");
    if (raw) return new Set(JSON.parse(raw));
  } catch {}
  return new Set();
}

let agentSecrets = { tgToken: "", apiKey: "" };
let agentSecretsReady = false;

async function initAgentSecrets() {
  if (agentSecretsReady) return;
  const legacyTg = localStorage.getItem("lokana.agent.tgToken") || "";
  const legacyApi = localStorage.getItem("lokana.agent.apiKey") || "";
  if (legacyTg || legacyApi) {
    await invoke("agent_save_secrets", { tgToken: legacyTg, apiKey: legacyApi }).catch(() => {});
    localStorage.removeItem("lokana.agent.tgToken");
    localStorage.removeItem("lokana.agent.apiKey");
  }
  try {
    const sec = await invoke("agent_load_secrets");
    agentSecrets.tgToken = (sec && sec.tg_token) || "";
    agentSecrets.apiKey = (sec && sec.api_key) || "";
  } catch {}
  agentSecretsReady = true;
}

function agentCfg() {
  return {
    enabled: localStorage.getItem("lokana.agent.enabled") === "1",
    tgToken: agentSecrets.tgToken,
    tgChatId: localStorage.getItem("lokana.agent.tgChatId") || "",
    apiBase: localStorage.getItem("lokana.agent.apiBase") || "",
    apiKey: agentSecrets.apiKey,
    model: localStorage.getItem("lokana.agent.model") || "",
    pollEnabled: localStorage.getItem("lokana.agent.pollEnabled") !== "0",
    allowed: agentAllowedSet(),
  };
}

async function pushAgentConfig() {
  await initAgentSecrets();
  const c = agentCfg();
  el("agentDot").hidden = !c.enabled;
  paintAgentStatus();
  const svcList = services.map(s => ({
    id: s.id,
    name: s.name,
    url: s.url,
    allowed: c.allowed.has(s.id),
  }));
  return invoke("agent_set_config", {
    enabled: c.enabled,
    tgToken: c.tgToken || null,
    tgChatId: c.tgChatId || null,
    apiBase: c.apiBase || null,
    apiKey: c.apiKey || null,
    model: c.model || null,
    pollEnabled: c.pollEnabled,
    services: svcList,
  }).catch(() => {});
}

let agentModelOptions = [];
function paintAgentModelSelect(selected) {
  const sel = el("agentModelSel");
  sel.innerHTML = "";
  const list = [...agentModelOptions];
  if (selected && !list.includes(selected)) list.unshift(selected);
  if (!list.length) {
    const opt = document.createElement("option");
    opt.value = "";
    opt.textContent = "— Belum ada model —";
    sel.appendChild(opt);
    return;
  }
  for (const id of list) {
    const opt = document.createElement("option");
    opt.value = id;
    opt.textContent = id;
    sel.appendChild(opt);
  }
  if (selected) sel.value = selected;
}

function agentPlatformLabel(url) {
  const h = hostOf(url).toLowerCase();
  if (h.includes("shopee")) return "Shopee";
  if (h.includes("tokopedia")) return "Tokopedia";
  if (h.includes("whatsapp")) return "WhatsApp";
  if (h.includes("telegram")) return "Telegram";
  return h || "Web";
}

function paintAgentServicesList(allowed) {
  const box = el("agentServicesList");
  box.innerHTML = "";
  if (!services.length) {
    const d = document.createElement("div");
    d.className = "setHelp";
    d.textContent = "Belum ada layanan terdaftar.";
    box.appendChild(d);
    return;
  }
  for (const s of services) {
    const row = document.createElement("label");
    row.className = "agentSvcRow";
    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = allowed.has(s.id);
    cb.addEventListener("change", () => {
      const next = agentAllowedSet();
      if (cb.checked) next.add(s.id);
      else next.delete(s.id);
      localStorage.setItem("lokana.agent.allowedServices", JSON.stringify([...next]));
      scheduleConfigSave();
      pushAgentConfig();
    });
    const nm = document.createElement("span");
    nm.className = "agentSvcName";
    nm.textContent = s.name;
    const tag = document.createElement("span");
    tag.className = "agentSvcTag";
    tag.textContent = agentPlatformLabel(s.url);
    row.append(cb, nm, tag);
    box.appendChild(row);
  }
}

function paintAgentSettings() {
  const c = agentCfg();
  el("agentEnabledToggle").checked = c.enabled;
  el("agentTgToken").value = c.tgToken;
  if (c.tgToken) scheduleAgentTokenCheck(c.tgToken);
  el("agentTgChatId").value = c.tgChatId;
  el("agentApiBase").value = c.apiBase;
  el("agentApiKey").value = c.apiKey;
  el("agentPollToggle").checked = c.pollEnabled;
  paintAgentModelSelect(c.model);
  paintAgentServicesList(c.allowed);
  refreshAgentSkills();
}

async function refreshAgentSkills() {
  const box = el("agentSkillsList");
  let list = [];
  try { list = await invoke("agent_list_skills"); } catch { list = []; }
  box.innerHTML = "";
  if (!list.length) {
    const d = document.createElement("div");
    d.className = "setHelp";
    d.textContent = "Belum ada file skill.";
    box.appendChild(d);
    return;
  }
  for (const sk of list) {
    const row = document.createElement("div");
    row.className = "agentSvcRow";
    const nm = document.createElement("span");
    nm.className = "agentSvcName";
    nm.textContent = sk.name;
    const sz = document.createElement("span");
    sz.className = "agentSvcTag";
    // Skill bawaan ikut terinstal (bundle resources skills/<nama>/SKILL.md,
    // dimuat backend dari resource_dir) — ditandai Bawaan + deskripsi
    // frontmatter, dan tidak bisa dihapus dari UI.
    sz.textContent = (sk.builtin ? "Bawaan · " : "") + fmtBytes(sk.size);
    if (sk.description) row.title = sk.description;
    row.append(nm, sz);
    if (sk.description) {
      const desc = document.createElement("span");
      desc.className = "agentSkillDesc";
      desc.textContent = sk.description;
      row.appendChild(desc);
    }
    if (!sk.builtin) {
      const del = document.createElement("button");
      del.type = "button";
      del.className = "agentSkillDel";
      del.textContent = "Hapus";
      del.addEventListener("click", async () => {
        await invoke("agent_delete_skill", { name: sk.name }).catch(() => {});
        refreshAgentSkills();
      });
      row.appendChild(del);
    }
    box.appendChild(row);
  }
}

function paintAgentStatus(detail) {
  const c = agentCfg();
  agentStatusDot.classList.remove("on", "busy");
  if (!c.enabled) {
    agentStatusText.textContent = "Agent nonaktif (aktifkan di Pengaturan → Agent)";
    agentAbortBtn.hidden = true;
    return;
  }
  if (agentStatusState === "thinking") {
    agentStatusDot.classList.add("busy");
    agentStatusText.textContent = detail || "Memproses perintah…";
    agentAbortBtn.hidden = false;
  } else {
    agentStatusDot.classList.add("on");
    agentStatusText.textContent = detail || "Menunggu perintah";
    agentAbortBtn.hidden = true;
  }
}

function appendFormattedAgentText(container, text) {
  const parts = String(text || "").split(/```([a-zA-Z0-9_-]*)\r?\n([\s\S]*?)```/g);
  for (let i = 0; i < parts.length; i += 3) {
    const plain = parts[i];
    if (plain && plain.trim()) {
      const span = document.createElement("span");
      span.textContent = plain.trim();
      container.appendChild(span);
    }
    if (i + 2 < parts.length) {
      const lang = parts[i + 1] || "text";
      const code = parts[i + 2].replace(/\r?\n$/, "");
      const wrap = document.createElement("div");
      wrap.className = "agentCodeWrap";
      const head = document.createElement("div");
      head.className = "agentCodeHead";
      const lbl = document.createElement("span");
      lbl.textContent = lang;
      const copyBtn = document.createElement("button");
      copyBtn.type = "button";
      copyBtn.className = "agentCodeCopy";
      copyBtn.textContent = "Salin";
      copyBtn.addEventListener("click", async () => {
        try {
          await navigator.clipboard.writeText(code);
          copyBtn.textContent = "Tersalin";
          setTimeout(() => { copyBtn.textContent = "Salin"; }, 1400);
        } catch {
          showToast("Gagal menyalin teks.");
        }
      });
      head.append(lbl, copyBtn);
      const pre = document.createElement("pre");
      pre.className = "agentCode";
      const codeEl = document.createElement("code");
      codeEl.textContent = code;
      pre.appendChild(codeEl);
      wrap.append(head, pre);
      container.appendChild(wrap);
    }
  }
}

function renderAgentMessages() {
  agentList.innerHTML = "";
  if (!agentMessages.length) {
    const empty = document.createElement("div");
    empty.className = "dlEmpty";
    empty.className = "agentEmpty"; empty.textContent = "Tanya Muse tentang Excel ini.";
    agentList.appendChild(empty);
    return;
  }
  for (const m of agentMessages) {
    const b = document.createElement("div");
    b.className = "agentBubble " + (m.role === "user" ? "user" : "agent");
    if (m.role === "user") b.textContent = m.text;
    else appendFormattedAgentText(b, m.text);
    const meta = document.createElement("div");
    meta.className = "agentMeta";
    const srcLabel = m.source === "telegram" ? "Telegram" : m.source === "panel" ? "Panel" : "Agent";
    let tokTxt = m.tokens && m.tokens.total ? " · " + m.tokens.total.toLocaleString("id-ID") + " token (" + m.tokens.prompt + " in / " + m.tokens.completion + " out)" : "";
    meta.textContent = srcLabel + " · " + relTimeNotif(m.time) + tokTxt;
    b.appendChild(meta);
    agentList.appendChild(b);
  }
  agentList.scrollTop = agentList.scrollHeight;
}

let openAgentDrawerBusy = false;
async function openAgentDrawer() {
  // Guard reentrancy: pin + jendela <1100 membuat strip drawer
  // tersuspensi (agentPanel tetap hidden), dan museLoginShow
  // yang melihat panel hidden memanggil openAgentDrawer lagi
  // tanpa akhir. Satu pembukaan saja yang jalan.
  if (openAgentDrawerBusy) return;
  openAgentDrawerBusy = true;
  try { await openAgentDrawerInner(); }
  finally { openAgentDrawerBusy = false; }
}
async function openAgentDrawerInner() {
  try { agentMessages = await invoke("agent_history"); } catch { agentMessages = []; }
  renderAgentMessages();
  paintAgentStatus();
  paintTokenBudget(); refreshMcpInfo();
  await showDrawer(inboxPinnedPref && window.innerWidth >= INBOX_PIN_MIN_W ? "museOverPin" : "muse", { focus: true });
  if (aiMode === "Muse") {
    // Sudah login: panel langsung jadi chat Muse (webview
    // persisten). Belum login: kartu Login Muse saja, tanpa
    // chat agent lokal.
    // Panel masih hidden (pin tersuspensi jendela sempit/modal):
    // jangan lahirkan login yang akan memanggil balik ke sini.
    if (!museLoginOpen && !agentPanel.hidden) museLoginShow();
  } else {
    agentInput.focus();
  }
}

function toggleMuseSidePanel() {
  if (!agentPanel.hidden) {
    if (museLoginOpen) museLoginHide();
    drawerOutsidePress();
    if (drawerState === "muse") closeDrawer();
    return;
  }
  openAgentDrawer();
}
el("agentBtn").addEventListener("click", toggleMuseSidePanel);
// v0.3.8: ikon Muse di sidebar kiri (sejajar WA/YouTube/Excel)
// men-toggle side-panel kanan gaya ekstensi; Excel refit lewat
// syncDrawerStrip di showDrawer/closeDrawer.
el("aiBurgerBtn")?.addEventListener("click", toggleMuseSidePanel);
el("agentClose").addEventListener("click", () => { if (drawerState === "museOverPin") showDrawer("inboxPinned", { noAnim: true }); else closeDrawer(); });
// v0.3.0 sidebar Muse BARU khusus Excel. Sidebar layanan lama tidak
// diubah dan Muse tidak ditambah sebagai layanan. Login resmi dibuka
// sebagai popup muse.ai; Lokana tidak membaca/menyimpan password.
function paintMuseLogin() {
  const st = el("museLoginStatus");
  if (st) st.textContent = "Login resmi muse.ai di panel ini — setelah login panel ini jadi chat Muse, sesi tersimpan.";
}
// v0.3.8 login Muse gaya ekstensi: TIDAK ada modal tengah dan
// tidak ada tombol Selesai/Tutup. Webview muse.ai resmi dibuka
// DI DALAM side-panel kanan (profil persisten di backend, sesi
// tetap login), Excel tetap terlihat dan refit ke pane tersisa.
// Backend mendeteksi navigasi selesai login (auth -> muse.ai)
// dan mengirim event muse-login-done: panel login otomatis
// tertutup + status refresh. Password tidak dibaca/disimpan.
let museLoginOpen = false;
let museLoginGen = 0;
let museLoggedIn = localStorage.getItem("lokana.museLoggedIn") === "1";
function paintMuseLoginBtn() {
  const b = el("museLoginBtn");
  if (b) b.textContent = museLoggedIn ? "Chat Muse" : "Login Muse";
}
function museLoginRect() {
  const r = el("museLoginBody").getBoundingClientRect();
  // v0.3.23-2: body belum ter-layout (h kecil) membuat webview
  // Muse melayang sempit di bawah panel. Jatuh ke rect panel
  // kanan di bawah header-nya.
  if (r.height < 200 || r.width < 200) {
    const p = agentPanel.getBoundingClientRect();
    return { x: p.left, y: p.top + 120, w: p.width, h: Math.max(200, p.height - 120) };
  }
  return { x: r.left, y: r.top, w: r.width, h: r.height };
}
let museLoginShowBusy = false;
async function museLoginShow() {
  if (museLoginShowBusy) return;
  museLoginShowBusy = true;
  try { await museLoginShowInner(); }
  finally { museLoginShowBusy = false; }
}
async function museLoginShowInner() {
  const gen = ++museLoginGen;
  const st = el("museLoginStatus");
  const dst = el("museLoginDialogStatus");
  if (agentPanel.hidden) await openAgentDrawer();
  // Masih hidden sesudah usaha buka (pin + <1100 / modal):
  // berhenti, jangan rekursi dan jangan lahirkan webview yatim.
  if (agentPanel.hidden) return;
  aiMode = "Muse"; applyAiMode();
  el("museLoginRetry").hidden = true;
  el("museLoginBody").hidden = false;
  el("museLoginPanelRow").hidden = false;
  museLoginOpen = true;
  // Satu status saja: kartu login sembunyi saat webview
  // Muse membuka/terbuka, status spinner yang bicara.
  applyAiMode(); window.__museLoginOpen = true;
  await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
  if (gen !== museLoginGen || agentPanel.hidden) return; // panel ditutup saat menunggu: jangan lahirkan webview yatim
  if (dst) dst.textContent = "Membuka login Muse di panel ini…";
  try {
    const msg = await invoke("open_muse_login", { rect: museLoginRect() });
    if (gen !== museLoginGen || agentPanel.hidden) { invoke("close_muse_login").catch(() => {}); return; }
    setTimeout(() => { if (gen === museLoginGen && museLoginOpen && !agentPanel.hidden) invoke("muse_login_resize", { rect: museLoginRect() }).catch(() => {}); }, 230);
    if (dst) dst.textContent = msg || "Login langsung ke Meta di panel ini; setelah berhasil panel ini jadi chat Muse.";
    // Satu status saja: sesudah webview Muse tampil, baris
    // status Lokana sembunyi supaya tidak dobel dengan
    // status di dalam webview (Warming up/login/chat).
    setTimeout(() => {
      if (gen === museLoginGen && museLoginOpen && !agentPanel.hidden) {
        el("museLoginPanelRow").hidden = true;
        invoke("muse_login_resize", { rect: museLoginRect() }).catch(() => {});
      }
    }, 1200);
    // Batas waktu Warming up: bila 15 detik belum login/chat,
    // status Bahasa Indonesia + Coba lagi muncul lagi.
    setTimeout(() => {
      if (gen === museLoginGen && museLoginOpen && !museLoggedIn && !agentPanel.hidden) {
        const dst2 = el("museLoginDialogStatus");
        if (dst2) dst2.textContent = "Muse masih membuka… bila lama, klik Coba lagi.";
        el("museLoginPanelRow").hidden = false;
        el("museLoginRetry").hidden = false;
        invoke("muse_login_resize", { rect: museLoginRect() }).catch(() => {});
      }
    }, 15000);
    if (st) st.textContent = museLoggedIn ? "Chat Muse terbuka di panel kanan." : "Login Muse terbuka di panel kanan.";
    xlEmbedSync(false);
  } catch (e) {
    const detail = "Muse gagal dibuka di panel: " + e + " Klik Coba lagi. (Screenshot baris ini bila tetap gagal.)";
    if (dst) dst.textContent = detail;
    if (st) st.textContent = detail;
    el("museLoginRetry").hidden = false;
    showToast(detail);
  }
}
async function museLoginHide(auto) {
  museLoginGen++;
  if (!museLoginOpen) { invoke("close_muse_login").catch(() => {}); return; }
  museLoginOpen = false; window.__museLoginOpen = false;
  try { await invoke("close_muse_login"); } catch (_) {}
  el("museLoginBody").hidden = true;
  el("museLoginPanelRow").hidden = true;
  applyAiMode();
  const st = el("museLoginStatus");
  if (st) st.textContent = auto
    ? "Sudah login Muse — sesi tersimpan di panel ini."
    : "Login resmi muse.ai di panel ini — sesi tersimpan, otomatis tertutup setelah login.";
  if (auto) showToast("Login Muse berhasil — sesi tersimpan.");
  // Refresh: Excel refit ke pane yang sama, panel tetap terbuka.
  await xlEmbedSync(false);
  [200, 600].forEach(ms => setTimeout(() => xlEmbedSync(false), ms));
  el("museLoginBtn")?.focus();
}
el("museLoginBtn")?.addEventListener("click", museLoginShow);
el("museLoginRetry")?.addEventListener("click", museLoginShow);
window.__museLoginHide = () => museLoginHide(false);
window.__TAURI__.event.listen("muse-login-done", () => {
  // v0.3.10: login selesai -> webview TIDAK ditutup; panel ini
  // jadi chat Muse (sesi persisten profiles/muse-login).
  museLoggedIn = true;
  localStorage.setItem("lokana.museLoggedIn", "1");
  paintMuseLoginBtn();
  const dst = el("museLoginDialogStatus");
  if (dst) dst.textContent = "Sudah login — chat Muse di panel ini. Sesi tersimpan, tetap login setelah restart.";
  el("museLoginPanelRow").hidden = true;
  const st = el("museLoginStatus");
  if (st) st.textContent = "Sudah login Muse — chat di panel ini.";
  showToast("Login Muse berhasil — chat Muse di panel ini.");
  if (museLoginOpen) invoke("muse_login_resize", { rect: museLoginRect() }).catch(() => {});
  xlEmbedSync(false);
});
window.__TAURI__.event.listen("muse-login-needed", () => {
  museLoggedIn = false;
  localStorage.removeItem("lokana.museLoggedIn");
  paintMuseLoginBtn();
});
window.addEventListener("resize", () => {
  if (museLoginOpen) invoke("muse_login_resize", { rect: museLoginRect() }).catch(() => {});
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && museLoginOpen) museLoginHide(false);
});
paintMuseLogin();
paintMuseLoginBtn();
// Switch Muse | API Key (tersimpan): mode terpilih saja yang
// tampil, backend keduanya tetap ada, tidak bertumpuk.
let aiMode = localStorage.getItem("lokana.aiMode") === "apikey" ? "apikey" : "Muse";
function applyAiMode() {
  const Muse = aiMode === "Muse";
  el("aiModeClaude")?.setAttribute("aria-selected", Muse ? "true" : "false");
  el("aiModeApiKey")?.setAttribute("aria-selected", Muse ? "false" : "true");
  const login = document.querySelector(".museLoginCard");
  if (login) login.style.display = Muse && !museLoginOpen ? "" : "none";
  // v0.3.10 routing tegas: mode Muse = webview muse.ai saja.
  // Chat agent lokal (list/input/quick) hanya milik mode API
  // Key; di mode Muse elemen itu disembunyikan supaya tidak
  // ada jalur kirim ke agent API key (error API Base URL).
  for (const sel of ["#agentList", "#agentForm", "#agentAttachPill"]) {
    const n = document.querySelector(sel);
    if (n) n.style.display = Muse ? "none" : "";
  }
  const row = el("apiKeyRow");
  if (row) row.hidden = Muse;
  if (!Muse) {
    // Veto korektor iterasi 2: beralih ke API Key saat login Muse
    // terbuka harus menutup login UTUH — webview native (bukan DOM,
    // tidak ikut hilang saat kartu disembunyikan) + body + row.
    // museLoginHide memanggil close_muse_login di backend dan
    // menyembunyikan body/row; sembunyikan eksplisit juga di sini
    // supaya tidak ada sisa terlihat walau state sudah tertutup.
    if (museLoginOpen) museLoginHide(false);
    const body = el("museLoginBody");
    if (body) body.hidden = true;
    const panelRow = el("museLoginPanelRow");
    if (panelRow) panelRow.hidden = true;
  }
  if (Muse) { const adv = el("museAdvanced"); if (adv) { adv.hidden = true; adv.open = false; } }
  localStorage.setItem("lokana.aiMode", aiMode);
}
el("aiModeClaude")?.addEventListener("click", () => { aiMode = "Muse"; applyAiMode(); });
el("aiModeApiKey")?.addEventListener("click", () => { aiMode = "apikey"; applyAiMode(); });
el("apiKeySettingsBtn")?.addEventListener("click", async () => { await openSettings("agent"); });
applyAiMode();


el("agentMenuBtn").addEventListener("click", (e) => {
  e.stopPropagation();
  const open = agentMenu.hidden;
  agentMenu.hidden = !open;
  el("agentMenuBtn").setAttribute("aria-expanded", open ? "true" : "false");
});
el("agentOpenSkills").addEventListener("click", async () => {
  hideAgentMenu();
  await openSettings("agent");
  el("agentAddFileBtn").scrollIntoView({ block: "center" });
});
el("agentOpenSettings").addEventListener("click", async () => {
  hideAgentMenu();
  await openSettings("agent");
});
el("agentOpenAdvanced")?.addEventListener("click", () => {
  hideAgentMenu();
  const adv = el("museAdvanced");
  if (adv) { adv.hidden = !adv.hidden; adv.open = !adv.hidden; }
});
el("agentClearBtn").addEventListener("click", async () => {
  hideAgentMenu();
  await invoke("agent_clear_history").catch(() => {});
  agentMessages = [];
  renderAgentMessages();
});
agentAbortBtn.addEventListener("click", () => {
  invoke("agent_abort").catch(() => {});
});
let agentAttachment = null; // { name, text, rows }

async function unzipReadEntry(view, bytes, entry) {
  const lfhOffset = entry.offset;
  if (view.getUint32(lfhOffset, true) !== 0x04034b50) throw new Error("ZIP header invalid");
  const fnLen = view.getUint16(lfhOffset + 26, true);
  const exLen = view.getUint16(lfhOffset + 28, true);
  const dataStart = lfhOffset + 30 + fnLen + exLen;
  const slice = bytes.subarray(dataStart, dataStart + entry.csize);
  if (entry.method === 0) return new TextDecoder("utf-8").decode(slice);
  if (entry.method === 8) {
    const ds = new DecompressionStream("deflate-raw");
    const stream = new Blob([slice]).stream().pipeThrough(ds);
    return await new Response(stream).text();
  }
  throw new Error("Metode kompresi ZIP tidak didukung: " + entry.method);
}

async function parseXlsxToCsv(buffer) {
  const bytes = new Uint8Array(buffer);
  const view = new DataView(buffer);
  let eocd = -1;
  for (let i = bytes.length - 22; i >= Math.max(0, bytes.length - 65557); i--) {
    if (view.getUint32(i, true) === 0x06054b50) { eocd = i; break; }
  }
  if (eocd < 0) throw new Error("File Excel (.xlsx) tidak valid");
  const cdOffset = view.getUint32(eocd + 16, true);
  const totalEntries = view.getUint16(eocd + 10, true);
  const entries = new Map();
  let ptr = cdOffset;
  const dec = new TextDecoder("utf-8");
  for (let i = 0; i < totalEntries; i++) {
    if (view.getUint32(ptr, true) !== 0x02014b50) break;
    const method = view.getUint16(ptr + 10, true);
    const csize = view.getUint32(ptr + 20, true);
    const fnLen = view.getUint16(ptr + 28, true);
    const exLen = view.getUint16(ptr + 30, true);
    const cmLen = view.getUint16(ptr + 32, true);
    const offset = view.getUint32(ptr + 42, true);
    const name = dec.decode(bytes.subarray(ptr + 46, ptr + 46 + fnLen));
    entries.set(name, { name, method, csize, offset });
    ptr += 46 + fnLen + exLen + cmLen;
  }
  const shared = [];
  if (entries.has("xl/sharedStrings.xml")) {
    const xml = await unzipReadEntry(view, bytes, entries.get("xl/sharedStrings.xml"));
    const doc = new DOMParser().parseFromString(xml, "text/xml");
    for (const si of doc.getElementsByTagName("si")) {
      let s = "";
      for (const t of si.getElementsByTagName("t")) s += t.textContent || "";
      shared.push(s);
    }
  }
  const sheetNames = [...entries.keys()].filter(k => /^xl\/worksheets\/sheet\d+\.xml$/i.test(k)).sort();
  if (!sheetNames.length) throw new Error("Tidak ada worksheet di file Excel");
  const csvEsc = (v) => (/[",\n\r]/.test(v) ? '"' + v.replace(/"/g, '""') + '"' : v);
  const parts = [];
  let totalRows = 0;
  for (const sname of sheetNames) {
    const xml = await unzipReadEntry(view, bytes, entries.get(sname));
    const doc = new DOMParser().parseFromString(xml, "text/xml");
    const lines = [];
    for (const row of doc.getElementsByTagName("row")) {
      const cells = [];
      for (const c of row.getElementsByTagName("c")) {
        const ref = c.getAttribute("r") || "";
        const colMatch = /^([A-Z]+)/.exec(ref);
        let colIdx = cells.length;
        if (colMatch) {
          colIdx = 0;
          for (const ch of colMatch[1]) colIdx = colIdx * 26 + (ch.charCodeAt(0) - 64);
          colIdx -= 1;
        }
        while (cells.length < colIdx) cells.push("");
        const t = c.getAttribute("t") || "";
        let val = "";
        if (t === "inlineStr") {
          for (const it of c.getElementsByTagName("t")) val += it.textContent || "";
        } else {
          const vEl = c.getElementsByTagName("v")[0];
          const raw = vEl ? (vEl.textContent || "") : "";
          val = t === "s" ? (shared[parseInt(raw, 10)] ?? raw) : raw;
        }
        cells.push(csvEsc(String(val).trim()));
      }
      if (cells.some(x => x !== "")) { lines.push(cells.join(",")); totalRows++; }
    }
    const shortName = sname.replace(/^xl\/worksheets\//i, "").replace(/\.xml$/i, "");
    parts.push("=== " + shortName + " ===\n" + lines.join("\n"));
  }
  return { text: parts.join("\n\n"), rows: totalRows };
}

function clearAgentAttachment() {
  agentAttachment = null;
  el("agentFileInput").value = "";
  el("agentAttachPill").hidden = true;
  el("agentAttachName").textContent = "";
}

el("agentAttachBtn").addEventListener("click", () => el("agentFileInput").click());
el("agentAttachClear").addEventListener("click", clearAgentAttachment);
el("agentFileInput").addEventListener("change", async (e) => {
  const file = e.target.files && e.target.files[0];
  if (!file) return;
  try {
    let text = "";
    let rows = 0;
    if (/\.xlsx$/i.test(file.name)) {
      const buf = await file.arrayBuffer();
      const parsed = await parseXlsxToCsv(buf);
      text = parsed.text;
      rows = parsed.rows;
    } else {
      text = await file.text();
      rows = text.split(/\r?\n/).filter(Boolean).length;
    }
    if (!text.trim()) { showToast("File kosong."); clearAgentAttachment(); return; }
    agentAttachment = { name: file.name, text: text.slice(0, 200000), rows };
    el("agentAttachName").textContent = file.name + " (" + rows + " baris)";
    el("agentAttachPill").hidden = false;
    agentInput.focus();
  } catch (err) {
    showToast("Gagal membaca file: " + (err && err.message ? err.message : "format tidak didukung"));
    clearAgentAttachment();
  }
});


// Token budget + MCP status (v0.1.2). Estimate is local chars/4 with
// safety margin; provider usage events are the source of truth.
function tokenDayKey() { return new Date().toISOString().slice(0, 10); }
function tokenBudget() { return Math.max(1000, parseInt(localStorage.getItem("lokana.tokenBudget") || "100000", 10) || 100000); }
function tokenUsedToday() {
  try { const u = JSON.parse(localStorage.getItem("lokana.tokenUsage") || "{}"); return u.day === tokenDayKey() ? Number(u.used || 0) : 0; } catch { return 0; }
}
function addTokenUsage(n) {
  if (!n) return;
  localStorage.setItem("lokana.tokenUsage", JSON.stringify({ day: tokenDayKey(), used: tokenUsedToday() + n }));
  scheduleConfigSave(); paintTokenBudget();
}
function estimateTaskTokens() {
  const text = agentInput.value || "";
  const att = agentAttachment ? Math.min(agentAttachment.text.length, 6000) : 0;
  const history = agentMessages.slice(-8).reduce((a, m) => a + String(m.text || "").length, 0);
  return Math.ceil((text.length + att + Math.min(history, 8000)) / 4 * 1.15) + 800;
}
function paintTokenBudget() {
  const budget = tokenBudget(), used = tokenUsedToday(), est = estimateTaskTokens();
  const pct = Math.min(100, Math.round(used / budget * 100));
  el("tokenBudgetInput").value = budget;
  el("tokenUsageText").textContent = used.toLocaleString("id-ID") + " / " + budget.toLocaleString("id-ID") + " token (" + pct + "%)";
  const fill = el("tokenBarFill");
  fill.style.width = pct + "%";
  fill.className = pct >= 90 ? "danger" : pct >= 70 ? "warn" : "";
  fill.parentElement.setAttribute("aria-valuenow", String(pct));
  const remain = Math.max(0, budget - used);
  el("tokenEstimateText").textContent = "Estimasi tugas ini ±" + est.toLocaleString("id-ID") + " token · sisa " + remain.toLocaleString("id-ID") + (est > remain ? " · MELEBIHI sisa budget" : pct >= 70 ? " · sudah boros, pertimbangkan model kecil/range sempit" : " · model kecil untuk ringkas/draft, model besar untuk analisis sulit");
}
el("tokenBudgetInput").addEventListener("change", (e) => {
  localStorage.setItem("lokana.tokenBudget", String(Math.max(1000, parseInt(e.target.value, 10) || 100000)));
  scheduleConfigSave(); paintTokenBudget();
});
agentInput.addEventListener("input", paintTokenBudget);
let mcpInfoCache = null;
async function refreshMcpInfo() {
  try {
    mcpInfoCache = await invoke("mcp_info");
    try { aiMcpEnabledKnown = !!mcpInfoCache.enabled; } catch {} // deklarasi di bawah, sesudah boot aman
    el("mcpStatus").textContent = "MCP lokal: " + (mcpInfoCache.enabled ? "AKTIF (baca + draft; tulis wajib consent)" : "mati");
    el("mcpToggleBtn").textContent = mcpInfoCache.enabled ? "Matikan" : "Aktifkan";
    if (typeof aiPollSchedule === "function") aiPollSchedule(!!mcpInfoCache.enabled);
  } catch { el("mcpStatus").textContent = "MCP lokal: tidak tersedia"; }
}
el("mcpToggleBtn").addEventListener("click", async () => {
  try { mcpInfoCache = await invoke("mcp_set_enabled", { enabled: !(mcpInfoCache && mcpInfoCache.enabled) }); await refreshMcpInfo(); showToast(mcpInfoCache.enabled ? "MCP aktif. Salin config ke client MCP." : "MCP dimatikan."); if (typeof aiPollOnce === "function") { const st = await aiPollOnce(true); aiPollSchedule(!!(st && st.mcp_enabled)); } } catch (err) { showToast(typeof err === "string" ? err : "MCP gagal diubah."); }
});
el("mcpCopyBtn").addEventListener("click", async () => {
  if (!mcpInfoCache) await refreshMcpInfo();
  if (mcpInfoCache) { await navigator.clipboard.writeText(mcpInfoCache.config_json).catch(() => {}); showToast("Config MCP disalin (berisi token, jangan dibagikan)."); }
});
el("mcpRotateBtn").addEventListener("click", async () => {
  try { await invoke("mcp_rotate_token"); await refreshMcpInfo(); showToast("Token MCP diganti. Salin config baru."); } catch {}
});
el("copilotExcelBtn").addEventListener("click", () => showExcelMain());

el("agentForm").addEventListener("submit", async (e) => {
  e.preventDefault();
  // v0.3.10: mode Muse TIDAK PERNAH memanggil agent API key.
  // Chat Muse adalah webview muse.ai di panel; bila belum
  // login arahkan login, bukan error API Base URL/Model.
  if (aiMode !== "apikey") {
    showToast(museLoggedIn ? "Chat Muse ada di panel ini — ketik di sana." : "Login Muse dulu di panel ini untuk chat.");
    museLoginShow();
    return;
  }
  let text = agentInput.value.trim();
  const att = agentAttachment;
  if (!text && !att) return;
  if (!text && att) text = "Tolong analisis isi file ini.";
  const est = estimateTaskTokens();
  if (est > Math.max(0, tokenBudget() - tokenUsedToday()) && !confirm("Estimasi ±" + est.toLocaleString("id-ID") + " token melebihi sisa budget hari ini. Tetap kirim?")) return;
  agentInput.value = "";
  clearAgentAttachment();
  try {
    if (att) {
      const safeName = ("data_" + att.name).replace(/[^a-zA-Z0-9._ -]/g, "_").replace(/\.xlsx$/i, ".csv");
      await invoke("agent_save_skill", { name: safeName, content: att.text }).catch(() => {});
      refreshAgentSkills();
      const preview = att.text.slice(0, 6000);
      const extra = att.text.length > 6000 ? "\n...(data dipotong; gunakan read_skill('" + safeName + "') untuk membaca lengkap)" : "";
      text = text + "\n\n[Lampiran file: " + att.name + " -> disimpan sebagai skill '" + safeName + "']\n" + preview + extra;
    }
    await invoke("agent_send", { text });
  } catch (err) {
    showToast(typeof err === "string" ? err : "Agent belum diaktifkan.");
  }
});

// Settings → Agent handlers
el("agentEnabledToggle").addEventListener("change", () => {
  localStorage.setItem("lokana.agent.enabled", el("agentEnabledToggle").checked ? "1" : "0");
  scheduleConfigSave();
  pushAgentConfig();
});
el("agentPollToggle").addEventListener("change", () => {
  localStorage.setItem("lokana.agent.pollEnabled", el("agentPollToggle").checked ? "1" : "0");
  scheduleConfigSave();
  pushAgentConfig();
});
let agentTokenCheckTimer = null;
function scheduleAgentTokenCheck(tok) {
  clearTimeout(agentTokenCheckTimer);
  const msgEl = el("agentTgTokenCheck");
  const clean = (tok || "").trim();
  if (!clean) {
    msgEl.textContent = "Tempel token dari @BotFather — Lokana otomatis cek koneksinya.";
    return;
  }
  if (!/^\d+:[A-Za-z0-9_-]{20,}$/.test(clean)) {
    msgEl.textContent = "Format token belum lengkap (contoh: 123456789:ABCdef…).";
    return;
  }
  msgEl.textContent = "Memeriksa token bot…";
  agentTokenCheckTimer = setTimeout(async () => {
    try {
      const bot = await invoke("agent_test_telegram", { token: clean });
      if (el("agentTgToken").value.trim() === clean) {
        msgEl.textContent = "Token valid · Terhubung ke " + bot;
      }
    } catch (err) {
      if (el("agentTgToken").value.trim() === clean) {
        msgEl.textContent = "Token tidak valid: " + (typeof err === "string" ? err : "gagal terhubung");
      }
    }
  }, 450);
}

el("agentTgToken").addEventListener("input", () => {
  const val = el("agentTgToken").value.trim();
  agentSecrets.tgToken = val;
  invoke("agent_save_secrets", { tgToken: agentSecrets.tgToken, apiKey: agentSecrets.apiKey }).catch(() => {});
  pushAgentConfig();
  scheduleAgentTokenCheck(val);
});
el("agentTgChatId").addEventListener("input", () => {
  localStorage.setItem("lokana.agent.tgChatId", el("agentTgChatId").value.trim());
  scheduleConfigSave();
  pushAgentConfig();
});
el("agentTgTokenShow").addEventListener("click", () => {
  const inp = el("agentTgToken");
  const show = inp.type === "password";
  inp.type = show ? "text" : "password";
  el("agentTgTokenShow").textContent = show ? "Tutup" : "Lihat";
});
el("agentTgTestBtn").addEventListener("click", async () => {
  const st = el("agentTgStatus");
  const tok = el("agentTgToken").value.trim();
  const cid = el("agentTgChatId").value.trim();
  st.textContent = cid ? "Mengirim pesan tes ke Telegram…" : "Menguji token bot…";
  try {
    if (cid) {
      const bot = await invoke("agent_test_telegram_send", { token: tok, chatId: cid });
      st.textContent = "Terkirim lewat " + bot + " — cek Telegram kamu!";
    } else {
      const bot = await invoke("agent_test_telegram", { token: tok });
      st.textContent = "Bot " + bot + " valid (isi Chat ID untuk tes kirim pesan)";
    }
  } catch (err) {
    st.textContent = "" + (typeof err === "string" ? err : "Gagal terhubung");
  }
});
el("agentTgDetectBtn").addEventListener("click", async () => {
  const btn = el("agentTgDetectBtn");
  const st = el("agentTgStatus");
  btn.disabled = true;
  st.textContent = "Menunggu pesan /start di Telegram (maks 25 dtk)…";
  try {
    const res = await invoke("agent_detect_chat_id", { token: el("agentTgToken").value });
    el("agentTgChatId").value = res.chat_id;
    localStorage.setItem("lokana.agent.tgChatId", res.chat_id);
    scheduleConfigSave();
    pushAgentConfig();
    st.textContent = "Chat ID ditemukan (" + res.label + ")";
  } catch (err) {
    st.textContent = typeof err === "string" ? err : "Gagal mengambil Chat ID";
  } finally {
    btn.disabled = false;
  }
});

el("agentApiBase").addEventListener("input", () => {
  localStorage.setItem("lokana.agent.apiBase", el("agentApiBase").value.trim());
  scheduleConfigSave();
  pushAgentConfig();
});
el("agentApiKey").addEventListener("input", () => {
  agentSecrets.apiKey = el("agentApiKey").value.trim();
  invoke("agent_save_secrets", { tgToken: agentSecrets.tgToken, apiKey: agentSecrets.apiKey }).catch(() => {});
  pushAgentConfig();
});
el("agentApiKeyShow").addEventListener("click", () => {
  const inp = el("agentApiKey");
  const show = inp.type === "password";
  inp.type = show ? "text" : "password";
  el("agentApiKeyShow").textContent = show ? "Tutup" : "Lihat";
});
el("agentModelSel").addEventListener("change", () => {
  localStorage.setItem("lokana.agent.model", el("agentModelSel").value);
  scheduleConfigSave();
  pushAgentConfig();
});
el("agentModelRefreshBtn").addEventListener("click", async () => {
  const btn = el("agentModelRefreshBtn");
  const st = el("agentModelStatus");
  btn.disabled = true;
  st.textContent = "Memuat daftar model…";
  try {
    const models = await invoke("agent_fetch_models", {
      apiBase: el("agentApiBase").value,
      apiKey: el("agentApiKey").value,
    });
    agentModelOptions = models;
    const prev = localStorage.getItem("lokana.agent.model") || "";
    const chosen = models.includes(prev) ? prev : models[0];
    localStorage.setItem("lokana.agent.model", chosen);
    scheduleConfigSave();
    paintAgentModelSelect(chosen);
    pushAgentConfig();
    st.textContent = "Model tersedia: " + models.length + " model";
  } catch (err) {
    st.textContent = typeof err === "string" ? err : "Gagal memuat model";
  } finally {
    btn.disabled = false;
  }
});

window.__TAURI__.event.listen("agent-confirm", (e) => {
  const c = e.payload;
  if (!c) return;
  const card = document.createElement("div");
  card.className = "agentConfirmCard";
  const title = document.createElement("div");
  title.className = "agentConfirmTitle";
  title.textContent = "Konfirmasi aksi";
  const desc = document.createElement("div");
  desc.className = "agentConfirmDesc";
  desc.textContent = c.description || "";
  card.append(title, desc);
  if (c.details) {
    const det = document.createElement("div");
    det.className = "agentConfirmDetails";
    det.textContent = c.details;
    card.appendChild(det);
  }
  const btns = document.createElement("div");
  btns.className = "agentConfirmBtns";
  const ok = document.createElement("button");
  ok.type = "button";
  ok.className = "btnPrimary";
  ok.textContent = "Ya, lakukan";
  const no = document.createElement("button");
  no.type = "button";
  no.className = "btnGhost";
  no.textContent = "Batalkan";
  const finish = (approved) => {
    ok.disabled = true;
    no.disabled = true;
    invoke("agent_confirm", { id: c.id, approved }).catch(() => {});
  };
  ok.addEventListener("click", () => finish(true));
  no.addEventListener("click", () => finish(false));
  btns.append(ok, no);
  card.appendChild(btns);
  agentList.appendChild(card);
  agentList.scrollTop = agentList.scrollHeight;
});

el("agentAddFileBtn").addEventListener("click", async () => {
  try {
    const added = await invoke("agent_add_skill_file");
    if (added) { showToast("Skill ditambahkan: " + added); refreshAgentSkills(); }
  } catch (err) {
    showToast(typeof err === "string" ? err : "Gagal menambahkan skill.");
  }
});
el("agentNewSkillBtn").addEventListener("click", () => {
  el("agentSkillName").value = "";
  el("agentSkillContent").value = "";
  el("agentSkillForm").hidden = false;
  el("agentSkillName").focus();
});
el("agentSkillCancelBtn").addEventListener("click", () => {
  el("agentSkillForm").hidden = true;
});
el("agentSkillSaveBtn").addEventListener("click", async () => {
  try {
    const saved = await invoke("agent_save_skill", {
      name: el("agentSkillName").value,
      content: el("agentSkillContent").value,
    });
    el("agentSkillForm").hidden = true;
    showToast("Skill disimpan: " + saved);
    refreshAgentSkills();
  } catch (err) {
    showToast(typeof err === "string" ? err : "Gagal menyimpan skill.");
  }
});

window.__TAURI__.event.listen("agent-message", (e) => {
  const m = e.payload;
  if (!m) return;
  agentMessages.push(m);
  if (m.tokens && m.tokens.total) addTokenUsage(m.tokens.total);
  if (agentMessages.length > 100) agentMessages.shift();
  if (!agentPanel.hidden) renderAgentMessages();
});
window.__TAURI__.event.listen("agent-status", (e) => {
  const s = e.payload;
  if (!s) return;
  agentStatusState = s.status || "idle";
  paintAgentStatus(s.detail);
});
window.__TAURI__.event.listen("agent-poll-status", (e) => {
  if (typeof e.payload === "string") el("agentPollStatus").textContent = e.payload;
});

el("printBtn").addEventListener("click", () => {
  invoke("print_active_service").catch((err) => showToast(typeof err === "string" ? err : "Belum ada layanan aktif."));
});
el("linkPrint").addEventListener("click", () => {
  invoke("print_link_popup").catch(() => {});
});

// Startup: a newer config.json (Rust side) replaces the local
// working copy first; only then are settings pushed to Rust and
// the last session restored.
init();
// Boot-restore note (S18, v0.17.2): when the last service
// cannot be restored, say why instead of showing a bare
// welcome screen. Pure, so the logic test can cover it.
function bootRestoreNote(last, isDisabled) {
  if (!last) return "Layanan terakhir sudah tidak ada — pilih layanan di sidebar.";
  if (isDisabled) return "Layanan terakhir (" + last.name + ") nonaktif dan parkir di tombol layanan nonaktif di bawah sidebar.";
  return "";
}

async function init() {
  await applyConfigFromRust();
  // Sidebar tersembunyi dari sesi/config sebelumnya: terapkan
  // + push ke Rust sebelum webview layanan pertama dibuat,
  // supaya pane pertama langsung melebar (bukan refit belakangan).
  sidebarHidden = localStorage.getItem("lokana.sidebarHidden") === "1";
  await setSidebarHidden(sidebarHidden, { skipSave: true });

  // Split gate, asked once up front; Rust recomputes it on
  // resize / move / scale changes and reports flips as
  // "split-gate" events.
  try { splitGateOk = await invoke("split_gate"); } catch { splitGateOk = false; }
  refreshSplitBtn();

  // Adblock state goes to Rust before any service webview is
  // created below: the script and the switch only apply at
  // webview-creation time.
  ytAdblockEnabled = localStorage.getItem("lokana.ytAdblock") !== "0";
  await pushAdblockToRust();

  // "Hidup bareng" setting: how many non-pinned services may stay
  // alive. Stored locally, pushed to Rust on startup and on change.
  const maxAliveSel = el("maxAlive");
  // Lazy tapi cached: default lama 1 membuat setiap pindah
  // layanan menghancurkan webview sebelumnya lalu membuat
  // ulang (terasa reload terus). Migrasi sekali ke 5; pilihan
  // manual sesudahnya (termasuk kembali ke 1) dihormati.
  if (!localStorage.getItem("lokana.maxAliveV2")) {
    const legacyMax = parseInt(localStorage.getItem("lokana.maxAlive") || "1", 10);
    if (Number.isNaN(legacyMax) || legacyMax <= 1) localStorage.setItem("lokana.maxAlive", "5");
    localStorage.setItem("lokana.maxAliveV2", "1");
  }
  const savedMax = localStorage.getItem("lokana.maxAlive") || "5";
  maxAliveSel.value = savedMax;
  const savedMaxParsed = parseInt(savedMax, 10);
  invoke("set_max_alive", { max: Number.isNaN(savedMaxParsed) ? 5 : savedMaxParsed });
  maxAliveSel.addEventListener("change", () => {
    localStorage.setItem("lokana.maxAlive", maxAliveSel.value); localStorage.setItem("lokana.maxAliveV2", "1"); scheduleConfigSave();
    invoke("set_max_alive", { max: Number(maxAliveSel.value) });
  });

  // WhatsApp harus tetap hidup agar notifikasi masuk walau
  // tidak aktif: pin sekali (pilihan unpin manual sesudahnya
  // dihormati karena flag migrasi sudah terpasang).
  if (!localStorage.getItem("lokana.waNotifPinV1")) {
    for (const s of services) if (hostOf(s.url) === "web.whatsapp.com") pinned.add(s.id);
    store.savePinned(pinned);
    localStorage.setItem("lokana.waNotifPinV1", "1");
  }
  // Restore pinned flags into the Rust side on startup
  for (const id of pinned) invoke("set_pinned", { id, pinned: true });

  // Notification and media policies go to Rust too, before any
  // service webview is created below: the permission handler on
  // each webview reads them on every request.
  for (const s of services) { pushNotifPolicy(s); pushMediaPolicy(s); }
  // Mode Senyap (v0.13.0): config.json may have replaced the
  // stored model during applyConfigFromRust, so reload it and
  // push the effective bool before any webview exists.
  resyncMute();
  pushAgentConfig();
  render();
  renderDlBtn();

  // App lock gate (v0.15.0): if a PIN credential exists, the
  // app starts locked — lock screen up, services hidden —
  // BEFORE anything below can show content. The session
  // restore further down is deferred until the first unlock.
  await initLockGate();

  pushPowerHints();
  // One-time favicon fetch, deferred to idle (v0.1.3 lazy
  // startup): first paint and pinned services never wait.
  deferIdle(() => { for (const s of services) fetchFaviconFor(s); });

  // Pinned services start hidden so their notifications work from
  // boot; the visible restore below reuses the webview if the
  // restored service is the pinned one.
  for (const id of pinned) {
    const s = svcById(id);
    if (s && !disabled.has(id)) {
      try { await invoke("start_service_hidden", { id: s.id, url: s.url }); } catch {}
    }
  }

  // First run: show the service picker once. Otherwise reopen the
  // service that was active when Sodium was closed, like Ferdium
  // does, instead of landing on the welcome screen. When the
  // boot gate locked the app, the whole restore is deferred and
  // runs on unlock (pinned services above still start hidden —
  // they are parked, never shown, while locked).
  const restoreSession = async () => {
    if (!localStorage.getItem("lokana.onboarded")) {
      openPicker();
    } else {
      const lastId = localStorage.getItem("lokana.lastActive");
      const last = svcById(lastId);
      let mainRestored = false;
      if (last && !disabled.has(last.id)) { await switchTo(last); mainRestored = true; }
      else if (lastId) {
        // S18 (v0.17.2): say why the welcome screen is showing
        // instead of the last service.
        el("ramNote").textContent = bootRestoreNote(last, last ? disabled.has(last.id) : false);
      }
      // Split view restore: the mode only comes back when it
      // was still ON when Sodium was closed — the
      // persisted sodium.splitOn flag (v0.15.1) decides, not
      // the mere existence of a stored companion (the choice
      // is kept across exits on purpose, so re-entering split
      // restores the same companion). enterSplit additionally
      // checks the gate right now and that the stored
      // companion is still usable next to the restored main.
      // R37: split can only come back with a main service — if
      // the main restore failed, say so instead of silently
      // leaving the flag set for next boot.
      if (localStorage.getItem("lokana.splitOn") === "1") {
        if (mainRestored) await enterSplit();
        else el("ramNote").textContent += " Tampilan split tidak dipulihkan karena layanan terakhir tidak bisa dibuka.";
      }
    }
  };
  if (appLocked) deferredRestore = restoreSession;
  else await restoreSession();
  // A pinned notification panel reopens now (v0.19.0): config
  // is loaded and the last session restored, so it never
  // flashes over the welcome screen or steals focus. Behind
  // the lock or the first-run picker it stays suspended and
  // returns when they close.
  drawerBootReady = true;
  await applyInboxPinnedPref();
  deferIdle(() => { scheduleAutoUpdateChecks(); scheduleYtAdblockCheck(); });
}

async function applyConfigFromRust() {
  try {
    // load_config settles fast with null when config.json does
    // not exist yet (first run: the local snapshot then seeds
    // it via scheduleConfigSave) — but a null produced by the
    // race timer while the invoke is STILL in flight means
    // Rust is merely slow, and the on-disk config may be newer
    // than the local snapshot: pushing the snapshot in that
    // case (the old behaviour) could roll the user's settings
    // back. A settled flag tells the two nulls apart; a slow
    // load gets one longer chance, and if it still has not
    // answered, this cycle applies nothing and saves nothing.
    let loadSettled = false;
    const loadP = invoke("load_config").then(v => { loadSettled = true; return v; });
    let text = await Promise.race([
      loadP,
      new Promise(r => setTimeout(() => r(null), 800)),
    ]);
    if (!loadSettled) {
      text = await Promise.race([
        loadP,
        new Promise(r => setTimeout(() => r(null), 2500)),
      ]);
      if (!loadSettled) return;
    }
    if (!text) { scheduleConfigSave(); return; }
    const snap = JSON.parse(text);
    if (!snap || typeof snap !== "object" || !snap.data || typeof snap.data !== "object"
      || Array.isArray(snap.data) || typeof snap.rev !== "number"
      || !Number.isFinite(snap.rev) || !(snap.rev > cfgRev)) return;
    applyingConfig = true;
    for (const k of CFG_KEYS) {
      // Mirror rusak: nilai non-string tidak boleh jadi
      // "[object Object]" di localStorage; kunci itu dilewati
      // (nilai lokal sehat dipertahankan, save berikut
      // menimpa mirror). Layanan disanitasi store.load().
      if (k in snap.data && typeof snap.data[k] === "string") localStorage.setItem(k, snap.data[k]);
      else if (!(k in snap.data)) localStorage.removeItem(k);
    }
    cfgRev = snap.rev;
    localStorage.setItem("lokana.cfgRev", String(cfgRev));
    applyingConfig = false;
    services = store.load();
    if (healDuplicateIds(services) > 0) store.save(services);
    pinned = store.pinned();
    disabled = store.disabled();
    loadGroups();
    reloadSplitPrefs();
    await clearStaleGridPanes();
    showNames = localStorage.getItem("lokana.showNames") !== "0";
    iconSize = Math.max(32, Math.min(56, parseInt(localStorage.getItem("lokana.iconSize") || "40", 10) || 40));
    applyIconSize();
    theme = localStorage.getItem("lokana.theme") || "obsidian";
    if (!THEMES.includes(theme)) theme = "obsidian";
    applyTheme();
    batik = localStorage.getItem("lokana.batik") === "mati" ? "mati" : "halus";
    applyBatik();
    try { const zv = JSON.parse(localStorage.getItem("lokana.zoomByService") || "{}"); zoomByService = zv && typeof zv === "object" && !Array.isArray(zv) ? zv : {}; } catch { zoomByService = {}; }
    el("showNamesToggle").checked = showNames;
    el("themeSel").value = theme;
    el("batikSel").value = batik;
    sidebarHidden = localStorage.getItem("lokana.sidebarHidden") === "1";
    applySidebarChrome();
  } catch { applyingConfig = false; }
}

// ---- Excel & Workspace berizin ----
const xlState = { workspaces: [], stopped: false, wsId: null, rel: null, sheet: null, preview: null, edits: new Map(), sel: null };
function xlColName(c) { let s = ""; while (c > 0) { s = String.fromCharCode(65 + ((c - 1) % 26)) + s; c = Math.floor((c - 1) / 26); } return s || "A"; }
// v0.3.18: backend memisah pesan layperson dari diag teknis
// (|||LOKANA_DETAIL|||). Banner/toast hanya layperson; diag
// (attach/hwnd/attachErr) hanya di Detail teknis. Stack
// PowerShell mentah tidak pernah tampil.
function xlSplitError(e) {
  const msg = typeof e === "string" ? e : (e && e.message) || String(e);
  const at = msg.indexOf("|||LOKANA_DETAIL|||");
  if (at < 0) return { lay: msg, detail: "" };
  return { lay: msg.slice(0, at).trim(), detail: msg.slice(at + "|||LOKANA_DETAIL|||".length).trim() };
}
function xlErr(e) { const parts = xlSplitError(e); xlState.lastError = parts.lay; xlState.lastErrorDetail = parts.detail; xlDiag(); showToast("Gagal: " + parts.lay); }
let xlEmbedDiagText = "";
async function xlEmbedDiagRefresh() {
  try { xlEmbedDiagText = await invoke("xl_excel_embed_diag"); } catch (_) {}
  xlDiag();
}
function xlDiag(extra) {
  const d = el("wsDiag"); if (!d) return;
  const ws = xlState.workspaces.find(w => w.id === xlState.wsId) || xlState.workspaces[0];
  const r = xlState.scan;
  const files = xlState.files || [];
  const excel = files.filter(f => ["xlsx","xlsm","xlsb","xls","csv","ods"].includes(f.ext)).length;
  const lines = [
    "Path backend: " + (r ? r.root : (ws ? ws.path : "(belum dipilih)")),
    "ada: " + (r ? String(r.exists) : "-") + " · folder: " + (r ? String(r.is_dir) : "-") + " · canonical: " + (r && r.canonical ? r.canonical : "-"),
    "izin baca: " + (ws ? (ws.permissions.read ? "ON" : "OFF") : "-") + " · STOP: " + (xlState.stopped ? "AKTIF" : "mati"),
    "entri level pertama: " + (r ? r.first_level_entries : "-") + " · total discan: " + (r ? r.total_entries : files.length) + " · file: " + (r ? r.file_count : "-") + " · folder: " + (r ? r.dir_count : "-"),
    "Excel/CSV: " + (r ? r.excel_count : excel) + " · siap dibuka: " + (r ? r.supported_count : "-") + " · kedalaman: " + (r ? r.max_depth_reached : "-") + (r && r.truncated ? " · TERPOTONG batas entri" : ""),
    "ekstensi ditemukan: " + (r ? JSON.stringify(r.extensions || {}) : "-"),
  ];
  if (r && r.errors && r.errors.length) lines.push("Error/alasan: " + r.errors.join(" | "));
  if (r && r.rejected && r.rejected.length) lines.push("Ditolak: " + r.rejected.slice(0, 8).join(" | "));
  if (xlState.lastError) lines.push("Error terakhir: " + xlState.lastError);
  if (xlState.lastErrorDetail) lines.push("Detail teknis error: " + xlState.lastErrorDetail);
  if (xlEmbedDiagText) lines.push(xlEmbedDiagText);
  if (extra) lines.push(extra);
  d.textContent = lines.join("\n");
}
function xlEditsArray() { return [...xlState.edits.entries()].map(([cell, value]) => ({ cell, value })); }
function xlPaintButtons() {
  const hasFile = !!xlState.rel;
  const setDisabled = (id, value) => { const n = el(id); if (n) n.disabled = value; };
  setDisabled("xlEmbedDetachBtn", !window.__xlEmbedded);
  setDisabled("xlEmbedCloseBtn", !window.__xlEmbedded);
  const note = el("wsStoppedNote"); if (note) note.hidden = !xlState.stopped;
  const banner = el("wsStoppedBanner"); if (banner) banner.hidden = !xlState.stopped;
  setDisabled("excelStopBtn", xlState.stopped);
  const welcome = el("xlWelcome"); if (welcome) welcome.hidden = hasFile;
}
async function xlRefreshWorkspaces(autoScan) {
  try {
    const st = await invoke("ws_list");
    xlState.workspaces = st.workspaces || [];
    xlState.stopped = !!st.stopped;
  } catch (e) { xlErr(e); return; }
  const list = el("wsList");
  list.textContent = "";
  if (!xlState.workspaces.length) {
    const d = document.createElement("div");
    d.className = "wsEmptyState";
    d.textContent = "Belum ada folder dipilih. Klik Pilih folder, lalu pilih folder berisi file Anda.";
    list.appendChild(d);
  }
  for (const ws of xlState.workspaces) {
    const card = document.createElement("div"); card.className = "wsCard";
    const head = document.createElement("div"); head.className = "wsCardHead";
    card.dataset.wsId = ws.id;
    const titleWrap = document.createElement("div"); titleWrap.className = "wsTitleWrap";
    const title = document.createElement("b"); title.textContent = ws.name; title.title = ws.path;
    const pathEl = document.createElement("span"); pathEl.className = "wsPath"; pathEl.textContent = ws.path; pathEl.title = ws.path;
    titleWrap.append(title, pathEl);
    const openBtn = document.createElement("button"); openBtn.type = "button"; openBtn.className = "btnGhost"; openBtn.textContent = "Buka";
    openBtn.addEventListener("click", () => xlListFiles(ws, card));
    const removeBtn = document.createElement("button"); removeBtn.type = "button"; removeBtn.className = "btnGhost"; removeBtn.innerHTML = msIcon("close", "msIcon msIconSm"); removeBtn.setAttribute("aria-label", "Cabut izin folder"); removeBtn.title = "Cabut izin folder";
    removeBtn.addEventListener("click", () => {
      openConfirm({
        title: "Cabut izin workspace?",
        body: "Lokana langsung berhenti mengakses folder '" + ws.name + "'.",
        okLabel: "Cabut izin",
        returnTo: excelPanel,
        onOk: async () => { await invoke("ws_remove", { id: ws.id }); xlRefreshWorkspaces(); },
      });
    });
    head.append(titleWrap, openBtn, removeBtn);
    const perms = document.createElement("div"); perms.className = "wsPerms";
    for (const op of ["create", "read", "edit", "delete"]) {
      const label = document.createElement("label");
      const box = document.createElement("input"); box.type = "checkbox"; box.checked = !!ws.permissions[op];
      box.addEventListener("change", () => {
        // Serial per workspace: dua checkbox cepat tidak boleh
        // saling menimpa dari snapshot izin basi.
        const checkedNow = box.checked;
        ws._permChain = (ws._permChain || Promise.resolve()).then(async () => {
        const next = { ...ws.permissions, [op]: checkedNow };
        try {
          await invoke("ws_set_permissions", { id: ws.id, create: next.create, read: next.read, edit: next.edit, delete: next.delete });
          ws.permissions = next;
          showToast("Izin " + op + " " + (checkedNow ? "dinyalakan" : "dimatikan") + " untuk " + ws.name);
        } catch (e) { box.checked = !checkedNow; xlErr(e); }
        }).catch(() => {});
      });
      label.append(box, document.createTextNode({ create: "Buat", read: "Baca", edit: "Edit", delete: "Hapus" }[op] || op));
      perms.appendChild(label);
    }
    card.append(head, perms);
    list.appendChild(card);
  }
  xlPaintButtons(); xlDiag();
  // Folder tersimpan langsung dipindai saat panel dibuka /
  // setelah resume, tanpa klik tambahan (v0.1.5 hotfix).
  if (autoScan && !xlState.stopped && xlState.workspaces.length) {
    const ws = xlState.workspaces.find(w => w.id === xlState.wsId) || xlState.workspaces[xlState.workspaces.length - 1];
    const card = list.querySelector('[data-ws-id="' + ws.id + '"]');
    if (card) await xlListFiles(ws, card);
  }
}
function xlFmtSize(n) { return n >= 1048576 ? (n / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1024)) + " KB"; }
function xlFmtDate(ms) { return ms ? new Date(ms).toLocaleDateString("id-ID", { day: "numeric", month: "short", year: "numeric" }) : ""; }
async function xlListFiles(ws, card) {
  xlState.wsId = ws.id;
  xlState.scan = null; xlState.files = []; xlState.lastError = "";
  el("wsDiag").textContent = "Memindai path backend: " + ws.path + " …";
  const count = el("wsFileCount");
  count.textContent = "Memindai folder dan subfolder…";
  let files;
  try {
    const report = await invoke("ws_scan_files", { id: ws.id, subdir: "" });
    xlState.scan = report;
    files = report.files || [];
  }
  catch (e) {
    count.textContent = "Gagal membaca folder: " + (typeof e === "string" ? e : (e && e.message) || e); xlDiag();
    xlErr(e); return;
  }
  xlState.files = files || []; xlState.lastError = ""; xlDiag();
  const excel = xlState.files.filter(f => ["xlsx", "xlsm", "xlsb", "xls", "csv", "ods"].includes(f.ext));
  const supported = excel.filter(f => f.supported);
  count.textContent = supported.length + " file Excel siap dibuka.";
  card.querySelectorAll(".wsFiles").forEach(n => n.remove());
  const box = document.createElement("div"); box.className = "wsFiles";
  const filter = el("wsFileFilter") ? el("wsFileFilter").value : "excel";
  const query = (el("wsFileSearch") ? el("wsFileSearch").value : "").trim().toLowerCase();
  const shown = xlState.files.filter(f => {
    if (query && !f.rel.toLowerCase().includes(query)) return false;
    if (f.is_dir) return filter === "all";
    if (filter === "excel") return ["xlsx", "xlsm", "xlsb", "xls", "csv", "ods"].includes(f.ext);
    if (filter === "docs") return ["pdf", "doc", "docx", "txt", "md", "json", "rtf", "odt", "ppt", "pptx"].includes(f.ext);
    if (filter === "images") return ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"].includes(f.ext);
    if (filter === "other") return !["xlsx","xlsm","csv","pdf","doc","docx","txt","md","json","png","jpg","jpeg","gif","webp"].includes(f.ext);
    return true;
  }).sort((a, b) => (b.modified_ms || 0) - (a.modified_ms || 0));
  if (!shown.length) {
    box.textContent = filter === "excel"
      ? "Folder terdaftar dan izin baca aktif, tetapi tidak ada .xlsx/.xlsm/.xlsb/.xls/.csv sampai subfolder. Periksa folder yang dipilih atau tekan Refresh/rescan."
      : "Tidak ada file untuk filter ini.";
  }
  for (const f of shown) {
    const b = document.createElement("button"); b.type = "button"; b.className = "wsFile";
    const isSheet = ["xlsx", "xlsm", "xlsb", "xls", "csv", "ods"].includes(f.ext);
    const icon = document.createElement("span"); icon.className = "wsFileIcon"; icon.innerHTML = msIcon(f.is_dir ? "folder" : isSheet ? "table_chart" : "description");
    const nameWrap = document.createElement("span"); nameWrap.className = "wsFileMain";
    const name = document.createElement("span"); name.className = "wsFileName"; name.textContent = f.name;
    name.title = f.rel + (f.status ? " — " + f.status : "");
    const meta = document.createElement("span"); meta.className = "wsFileMeta";
    const dir = f.rel.includes("/") ? f.rel.slice(0, f.rel.lastIndexOf("/")) : ws.name;
    meta.textContent = f.is_dir ? "Folder" : [xlFmtDate(f.modified_ms), xlFmtSize(f.size), dir].filter(Boolean).join(" · ");
    nameWrap.append(name, meta);
    const open = document.createElement("span"); open.className = "wsFileOpen"; open.textContent = f.is_dir ? "" : isSheet && f.supported ? "Buka" : "";
    b.append(icon, nameWrap, open);
    b.addEventListener("click", () => {
      if (f.is_dir) { showToast("Folder " + f.rel + " — file Excel di dalamnya sudah ikut terdaftar di daftar ini."); return; }
      if (isSheet && !f.supported) { showToast(f.status || "Format ini belum didukung preview."); return; }
      if (isSheet) xlOpenFile(ws.id, f.rel, null);
      else if (["png","jpg","jpeg","webp","bmp"].includes(f.ext)) showToast("Gambar: gunakan OCR lokal di bawah untuk membaca teksnya. " + f.rel);
      else if (["txt","md","json"].includes(f.ext)) showToast("File teks terdaftar: " + f.rel + " (" + xlFmtSize(f.size) + "). Preview teks penuh menyusul; file tetap tampil dan tercatat.");
      else if (f.ext === "pdf") showToast("PDF terdaftar: " + f.rel + " (" + xlFmtSize(f.size) + "). Preview PDF belum tersedia di panel ini.");
      else showToast((f.status || "File terdaftar, preview belum didukung") + ": " + f.rel);
    });
    box.appendChild(b);
  }
  card.appendChild(box);
  xlPaintButtons();
}
function xlRecentRender() {
  const box = el("xlRecent"); if (!box) return;
  let items = [];
  try { items = JSON.parse(localStorage.getItem("lokana.xlRecent") || "[]"); } catch (_) {}
  box.innerHTML = items.length ? '<span class="setHelp">Terakhir dibuka:</span>' : "";
  items.slice(0, 6).forEach(it => {
    const b = document.createElement("button");
    b.type = "button"; b.className = "btnGhost xlRecentBtn"; b.textContent = it.name; b.title = it.rel;
    b.addEventListener("click", () => xlOpenFile(it.wsId, it.rel, null));
    box.appendChild(b);
  });
}
// Antrean serial buka/aktivasi/tutup workbook (veto PR #27
// blocker 5): multi-pick/drop/restore/klik tab tidak lagi
// balapan xlState/xlEmbedBusy — tiap operasi menunggu
// operasi sebelumnya selesai, semua file jadi tab dengan
// urutan deterministik sesuai urutan masuk antrean.
// Operasi internal *Now tidak mengantre lagi (anti deadlock
// batch multi-pick yang mengantre sebagai satu job).
let xlOpenChain = Promise.resolve();
function xlEnqueueOpen(job) {
  const run = xlOpenChain.then(job, job);
  xlOpenChain = run.catch(() => {});
  return run;
}
function xlOpenFile(wsId, rel, sheet) {
  return xlEnqueueOpen(() => xlOpenFileNow(wsId, rel, sheet));
}
async function xlOpenFileNow(wsId, rel, sheet) {
  // Pilihan eksplisit user menang atas target restore.
  xlTabsRestoreTargetPath = null;
  try {
    let items = JSON.parse(localStorage.getItem("lokana.xlRecent") || "[]");
    items = items.filter(it => !(it.wsId === wsId && it.rel === rel));
    items.unshift({ wsId, rel, name: rel.split("/").pop() });
    localStorage.setItem("lokana.xlRecent", JSON.stringify(items.slice(0, 12)));
    xlRecentRender();
  } catch (_) {}
  xlFilePopupToggle(false, { returnFocus: false });
  xlState.wsId = wsId; xlState.rel = rel; xlState.edits.clear(); xlState.sel = null; xlPaintButtons();
  // v0.2.1: auto-embed real Excel immediately, no extra click,
  // dan TUNGGU selesai (blocker 5):
  // file berikut di multi-pick/drop baru dibuka sesudah tab
  // ini benar-benar jadi, bukan rAF yang balapan xlState.
  // Preview parse jalan sesudahnya; dedupe openKey menjaga
  // tidak ada invoke ganda untuk file yang sama.
  if (/\.(xlsx|xlsm|xlsb|xls|csv)$/i.test(rel) && typeof xlEmbedOpen === "function") {
    await xlEmbedOpen(false);
  }
  try {
    const preview = await invoke("xl_open", { id: wsId, rel, sheet, search: el("xlSearch") ? el("xlSearch").value || null : null });
    xlState.preview = preview; xlState.sheet = preview.sheet;
    if (el("xlFileName")) el("xlFileName").textContent = rel + " · sheet " + preview.sheet + " · " + preview.max_row + " baris × " + preview.max_col + " kolom" + (preview.truncated ? " (preview dipotong, pakai pencarian/range)" : "");
    xlStatusUpdate();
  } catch (e) { xlErr(e); }
  xlPaintButtons();
}

let XL_ROW_H = 26;
// v0.1.8 hideable Excel chrome + focus mode + zoom (persisted)
const xlViewDefaults = { muse: true, ribbon: true, formula: true, tools: true, status: true, header: true, sidebar: true, focus: false, zoom: 100, colWidths: {} };
let xlView = { ...xlViewDefaults };
try { xlView = { ...xlViewDefaults, ...JSON.parse(localStorage.getItem("lokana.xlView") || "{}") }; } catch (_) {}
function xlViewSave() { try { localStorage.setItem("lokana.xlView", JSON.stringify(xlView)); } catch (_) {} }
function xlApplyView() {
  const panel = el("excelPanel"); if (!panel) return;
  panel.classList.toggle("hide-muse", !xlView.muse || !!xlView.focus);
  panel.classList.toggle("hide-ribbon", !xlView.ribbon);
  panel.classList.toggle("hide-formula", !xlView.formula);
  panel.classList.toggle("hide-tools", !xlView.tools);
  panel.classList.toggle("hide-status", !xlView.status);
  panel.classList.toggle("xlFocus", !!xlView.focus);
  // v0.1.9: Lokana header + sidebar hideable; focus hides both
  const hideHeader = excelMainOpen && (!xlView.header || !!xlView.focus);
  const hideSidebar = excelMainOpen && (!xlView.sidebar || !!xlView.focus);
  document.body.classList.toggle("xlHideHeader", hideHeader);
  document.body.classList.toggle("xlHideSidebar", hideSidebar);
  const restore = el("xlChromeRestore");
  if (restore) restore.hidden = !(excelMainOpen && (hideHeader || hideSidebar));
  panel.style.setProperty("--xl-zoom", String((xlView.zoom || 100) / 100));
  XL_ROW_H = Math.round(26 * ((xlView.zoom || 100) / 100));
  document.querySelectorAll("[data-xl-view]").forEach(b => b.setAttribute("aria-pressed", xlView[b.dataset.xlView] ? "true" : "false"));
  const fb = el("xlFocusBtn"); if (fb) fb.setAttribute("aria-pressed", xlView.focus ? "true" : "false");
  const z = el("xlZoom"); if (z) z.value = String(xlView.zoom || 100);
  const zl = el("xlZoomLabel"); if (zl) zl.textContent = (xlView.zoom || 100) + "%";
  if (typeof xlEmbedSync === "function") requestAnimationFrame(() => xlEmbedSync(false));
}
function xlToggleView(key) { xlView[key] = !xlView[key]; xlViewSave(); xlApplyView(); }
document.querySelectorAll("[data-xl-view]").forEach(b => b.addEventListener("click", () => xlToggleView(b.dataset.xlView)));
el("xlFocusBtn").addEventListener("click", () => { xlView.focus = !xlView.focus; xlViewSave(); xlApplyView(); });
// v0.3.1: no left file sidebar. Small button opens a file popup only.
function xlFilePopupToggle(show, opts) {
  const pop = el("xlFilePopup"); if (!pop) return;
  const wasHidden = pop.hidden;
  pop.hidden = show === undefined ? !pop.hidden : !show;
  // Pintu popup adalah tab + (xlOpenFileBtn redundant hidden).
  el("xlTabAddBtn")?.setAttribute("aria-expanded", pop.hidden ? "false" : "true");
  el("xlOpenFileBtn")?.setAttribute("aria-expanded", pop.hidden ? "false" : "true");
  if (!pop.hidden) {
    xlRecentRender(); xlRefreshWorkspaces(false);
    el("wsPickFileBtn")?.focus();
    if (typeof xlEmbedDiagRefresh === "function") xlEmbedDiagRefresh();
  } else if (!wasHidden && !(opts && opts.returnFocus === false)) {
    // Tutup popup: fokus kembali ke tab + (focus trap benar),
    // kecuali file baru dibuka (fokus ke pane Excel).
    el("xlTabAddBtn")?.focus();
  }
  if (typeof xlEmbedSync === "function") requestAnimationFrame(() => xlEmbedSync(false));
}
el("xlOpenFileBtn")?.addEventListener("click", () => xlFilePopupToggle());
el("xlFilePopupClose")?.addEventListener("click", () => xlFilePopupToggle(false));

el("xlChromeRestore").addEventListener("click", () => { xlView.header = true; xlView.sidebar = true; xlView.focus = false; xlViewSave(); xlApplyView(); });
for (const [edgeId, peekClass] of [["xlEdgeTop", "xlPeekHeader"], ["xlEdgeLeft", "xlPeekSidebar"]]) {
  const edge = el(edgeId); if (!edge) continue;
  edge.addEventListener("mouseenter", () => document.body.classList.add(peekClass));
  edge.addEventListener("mouseleave", (e) => {
    const to = e.relatedTarget;
    if (to && to.closest && (to.closest("#topbar") || to.closest("#sidebar"))) return;
    document.body.classList.remove(peekClass);
  });
}
for (const [chromeId, peekClass] of [["topbar", "xlPeekHeader"], ["sidebar", "xlPeekSidebar"]]) {
  const chrome = el(chromeId); if (!chrome) continue;
  // Masuk chrome menahan peek (dulu hanya mouseleave: gerak dari
  // strip tepi ke tombol = peek mati sebelum bisa diklik).
  chrome.addEventListener("mouseenter", () => {
    if (document.body.classList.contains("xlHideHeader") || document.body.classList.contains("xlHideSidebar")) {
      document.body.classList.add(peekClass);
    }
  });
  chrome.addEventListener("mouseleave", () => document.body.classList.remove(peekClass));
}
el("xlZoom")?.addEventListener("input", () => { xlView.zoom = Number(el("xlZoom").value); xlViewSave(); xlApplyView(); });
el("xlZoomIn")?.addEventListener("click", () => { xlView.zoom = Math.min(160, (xlView.zoom || 100) + 10); xlViewSave(); xlApplyView(); });
el("xlZoomOut")?.addEventListener("click", () => { xlView.zoom = Math.max(60, (xlView.zoom || 100) - 10); xlViewSave(); xlApplyView(); });
document.addEventListener("keydown", (e) => {
  if (!excelMainOpen) return;
  if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "m") { e.preventDefault(); xlView.focus = !xlView.focus; xlViewSave(); xlApplyView(); return; }
  if (e.key === "Escape" && (xlView.focus || !xlView.header || !xlView.sidebar)) { xlView.focus = false; xlView.header = true; xlView.sidebar = true; xlViewSave(); xlApplyView(); return; }
  if (e.altKey && ["1","2","3","4","5","6","7"].includes(e.key)) {
    e.preventDefault();
    xlToggleView(["muse","ribbon","formula","tools","status","header","sidebar"][Number(e.key) - 1]);
  }
});
function xlRefParts(ref) { const m = /^([A-Z]+)(\d+)$/.exec(ref || ""); return m ? { col: m[1].split("").reduce((a, ch) => a * 26 + ch.charCodeAt(0) - 64, 0), row: Number(m[2]) } : null; }
function xlStatusUpdate() {
  const sel = el("xlStatusSel"), file = el("xlStatusFile"), ready = el("xlStatusReady");
  if (ready) ready.textContent = xlState.edits.size ? xlState.edits.size + " perubahan belum disimpan" : "Siap";
  if (sel) sel.textContent = xlState.range && xlState.range.anchor !== xlState.range.focus
    ? "Terpilih " + xlState.range.anchor + ":" + xlState.range.focus
    : (xlState.sel ? "Kotak " + xlState.sel : "Belum ada kotak terpilih");
  if (file) file.textContent = xlState.rel ? xlState.rel + (xlState.sheet ? " · " + xlState.sheet : "") : "";
}
function xlSelectCell(col, row, extend) {
  const preview = xlState.preview; if (!preview) return;
  const maxCol = Math.max(...preview.rows.map(r => r.length), 1);
  col = Math.max(1, Math.min(maxCol, col)); row = Math.max(1, Math.min(preview.rows.length, row));
  const ref = xlColName(col) + row;
  if (extend && xlState.range) xlState.range.focus = ref;
  else xlState.range = { anchor: ref, focus: ref };
  xlState.sel = ref; xlState.selCol = col; xlState.selRow = row;
  xlStatusUpdate();
}
xlApplyView();
el("xlSearch")?.addEventListener("change", () => { if (xlState.rel) xlOpenFile(xlState.wsId, xlState.rel, xlState.sheet); });
el("xlSaveBtn")?.addEventListener("click", () => {
  openConfirm({
    title: "Simpan perubahan?",
    body: xlState.edits.size + " kotak berubah. Backup dibuat dulu sebelum disimpan.",
    okLabel: "Simpan",
    returnTo: excelPanel,
    onOk: async () => {
      const res = await invoke("xl_apply_edit", { id: xlState.wsId, rel: xlState.rel, sheet: xlState.sheet, edits: xlEditsArray() });
      showToast("Excel tersimpan. Backup: " + res.backup_name);
      xlOpenFile(xlState.wsId, xlState.rel, xlState.sheet);
    },
  });
});
el("xlSummaryBtn")?.addEventListener("click", async () => {
  try {
    const s = await invoke("xl_summary", { id: xlState.wsId, rel: xlState.rel });
    const out = el("xlSummaryOut"); out.hidden = false;
    const lines = [];
    for (const sh of s.sheets) {
      lines.push("Sheet " + sh.sheet + ": " + sh.rows + " baris × " + sh.cols + " kolom, " + sh.formula_cells + " cell formula, " + sh.error_cells + " cell error");
      lines.push("Header: " + sh.headers.filter(Boolean).join(" | "));
      for (const [k, v] of Object.entries(sh.numeric_totals)) lines.push("Total " + k + ": " + v.toLocaleString("id-ID"));
    }
    if (s.kongsi && s.kongsi.length) lines.push("", "Analisis admin kongsi (lokal):", ...s.kongsi);
    out.textContent = lines.join("\n");
    xlPaintChart(s.charts || []);
  } catch (e) { xlErr(e); }
});
el("xlBackupsBtn")?.addEventListener("click", async () => {
  try {
    const backups = await invoke("xl_list_backups", { id: xlState.wsId });
    const box = el("xlAuxList"); box.textContent = "";
    if (!backups.length) { box.textContent = "Belum ada backup Excel."; return; }
    for (const b of backups.slice(0, 20)) {
      const row = document.createElement("div"); row.className = "wsCardHead";
      const name = document.createElement("b"); name.textContent = b.backup_name;
      const btn = document.createElement("button"); btn.type = "button"; btn.className = "btnGhost"; btn.textContent = "Restore ke file terbuka";
      btn.disabled = !xlState.rel;
      btn.addEventListener("click", () => {
        openConfirm({
          title: "Restore backup Excel?",
          body: "Backup ini dipulihkan ke " + xlState.rel + ". File saat ini dibackup dulu.",
          okLabel: "Restore",
          returnTo: excelPanel,
          onOk: async () => {
            await invoke("xl_restore_backup", { id: xlState.wsId, rel: xlState.rel, backupName: b.backup_name });
            showToast("Backup dipulihkan.");
            xlOpenFile(xlState.wsId, xlState.rel, xlState.sheet);
          },
        });
      });
      row.append(name, btn); box.appendChild(row);
    }
  } catch (e) { xlErr(e); }
});
el("xlTrashBtn")?.addEventListener("click", async () => {
  try {
    const trash = await invoke("ws_list_trash", { id: xlState.wsId });
    const box = el("xlAuxList"); box.textContent = "";
    if (!trash.length) { box.textContent = "Trash kosong."; return; }
    for (const t of trash) {
      const row = document.createElement("div"); row.className = "wsCardHead";
      const name = document.createElement("b"); name.textContent = t.original_rel || t.trash_name;
      const btn = document.createElement("button"); btn.type = "button"; btn.className = "btnGhost"; btn.textContent = "Pulihkan";
      btn.addEventListener("click", async () => {
        try { await invoke("ws_restore_trash", { id: xlState.wsId, trashName: t.trash_name }); showToast("File dipulihkan dari trash."); el("xlTrashBtn")?.click(); } catch (e) { xlErr(e); }
      });
      row.append(name, btn); box.appendChild(row);
    }
  } catch (e) { xlErr(e); }
});
el("wsPickBtn").addEventListener("click", async () => {
  try {
    const ws = await invoke("ws_pick_folder");
    if (ws) {
      xlState.wsId = ws.id; xlState.scan = null; xlState.files = [];
      xlState.stopped = false; xlPaintButtons();
      showToast("Folder " + ws.name + " dibuka. Sedang mencari file…");
      await xlRefreshWorkspaces(false);
      const cards = [...document.querySelectorAll(".wsCard")];
      const card = cards[xlState.workspaces.findIndex(w => w.id === ws.id)] || cards[cards.length - 1];
      if (card) await xlListFiles(ws, card);
    }
  } catch (e) { xlErr(e); }
});
async function xlAddPickedNow(picked) {
  if (!picked) return;
  xlState.stopped = false; xlPaintButtons();
  await xlRefreshWorkspaces(false);
  const ws = picked.workspace;
  const card = document.querySelector('[data-ws-id="' + ws.id + '"]');
  if (card) await xlListFiles(ws, card);
  if (!picked.is_dir && picked.rel) await xlOpenFileNow(ws.id, picked.rel, null);
}
function xlAddPicked(picked) {
  return xlEnqueueOpen(() => xlAddPickedNow(picked));
}
el("wsPickFileBtn").addEventListener("click", async () => {
  try {
    const picked = await invoke("ws_pick_files");
    if (!picked.length) return;
    // Banyak file = banyak tab workbook: satu job antrean
    // serial, tiap file ditunggu sampai tab-nya jadi
    // (blocker 5, tanpa polling xlEmbedBusy).
    await xlEnqueueOpen(async () => {
      for (const item of picked) await xlAddPickedNow(item);
    });
    if (picked.length > 1) showToast(picked.length + " workbook dibuka sebagai tab.");
  } catch (e) { xlErr(e); }
});
el("wsExampleBtn")?.addEventListener("click", async () => {
  try { await xlAddPicked(await invoke("ws_open_example")); } catch (e) { xlErr(e); }
});
el("wsManualBtn").addEventListener("click", async () => {
  const path = el("wsManualPath").value.trim();
  if (!path) { showToast("Tempel path folder/file dulu, misalnya D:\\HMJTI"); return; }
  try { await xlAddPicked(await invoke("ws_add_path", { path })); } catch (e) { xlErr(e); }
});
el("wsManualPath").addEventListener("keydown", (e) => { if (e.key === "Enter") el("wsManualBtn").click(); });
window.__TAURI__.event.listen("tauri://drag-drop", async (e) => {
  const paths = (e.payload && e.payload.paths) || [];
  if (!paths.length || excelPanel.hidden) return;
  try {
    // Drop banyak file: satu job serial yang sama dengan
    // multi-pick; drop kedua antre di belakang drop pertama.
    await xlEnqueueOpen(async () => {
      for (const path of paths) {
        await xlAddPickedNow(await invoke("ws_add_path", { path }));
      }
    });
  } catch (err) { xlErr(err); }
});
el("excelStopBtn").addEventListener("click", async () => {
  try { await invoke("ws_stop"); xlState.stopped = true; xlPaintButtons(); showToast("STOP aktif: akses workspace dihentikan."); } catch (e) { xlErr(e); }
});
el("wsResumeBtn").addEventListener("click", async () => {
  try { await invoke("ws_resume"); xlState.stopped = false; xlPaintButtons(); showToast("Akses workspace dibuka lagi. Memindai ulang…"); await xlRecentRender(); xlRefreshWorkspaces(true); } catch (e) { xlErr(e); }
});
function paintExcelMainState() {
  el("excelBtn").setAttribute("aria-expanded", excelMainOpen ? "true" : "false");
  const side = el("excelSideBtn");
  if (side) { side.setAttribute("aria-pressed", excelMainOpen ? "true" : "false"); side.classList.toggle("active", excelMainOpen); }
  document.body.classList.toggle("excelOpen", excelMainOpen);
}
async function showExcelMain() {
  if (appLocked) return;
  if (allPanels.some(p => !p.hidden)) await closePanels();
  excelMainOpen = true;
  excelPanel.hidden = false;
  syncWelcome();
  el("activeName").innerHTML = msIcon("table_chart", "msIcon");
  paintExcelMainState(); xlApplyView();
  if (typeof xlEmbedSync === "function") xlEmbedSync(false);
  // Di split WA+Excel, WA separuh kiri TIDAK diparkir; klik tab
  // Excel saat split dulu memarkir WA = separuh kiri kosong.
  if (!waExcelSplitOn()) await invoke("set_services_parked", { parked: true }).catch(() => {});
  else await invoke("set_services_parked", { parked: false }).catch(() => {});
  renderTabs(); render();
  xlRecentRender();
  xlRefreshWorkspaces(true);
  xlTabsRestore();
  if (xlView.muse && agentPanel.hidden) openAgentDrawer();
  const first = el("xlTabAddBtn"); if (first) first.focus();
}
async function hideExcelMain(restoreService = true) {
  if (!excelMainOpen) return;
  excelMainOpen = false;
  // Keluar Excel = keluar split WA+Excel juga: flag Rust dan
  // body class tidak boleh bocor membuat layanan separuh lebar.
  if (typeof clearWaExcelSplit === "function") await clearWaExcelSplit();
  // v0.3.3: Excel owned window wajib hide dan DITUNGGU sebelum
  // layanan lain (WA/YouTube/dll) tampil, agar tidak tembus.
  if (typeof xlEmbedHideNow === "function") await xlEmbedHideNow();
  excelPanel.hidden = true;
  document.body.classList.remove("xlHideHeader", "xlHideSidebar", "xlPeekHeader", "xlPeekSidebar");
  const _r = el("xlChromeRestore"); if (_r) _r.hidden = true;
  paintExcelMainState();
  const svc = svcById(activeId);
  el("activeName").textContent = svc ? svc.name : "Lokana";
  if (!svc) syncWelcome();
  if (restoreService && !appLocked && !allPanels.some(p => !p.hidden)) {
    await invoke("set_services_parked", { parked: false }).catch(() => {});
  }
  paintLoadBars();
  renderTabs(); render();
}
async function toggleExcelMain() {
  if (excelMainOpen) await hideExcelMain(true);
  else await showExcelMain();
}
el("excelBtn").addEventListener("click", toggleExcelMain);
el("excelSideBtn").addEventListener("click", toggleExcelMain);
el("excelClose").addEventListener("click", () => hideExcelMain(true));
el("xlEmptyOpen").addEventListener("click", () => el("wsPickFileBtn").click());
el("xlEmptyFolder").addEventListener("click", () => el("wsPickBtn").click());


// ---- v0.1.4 chart panel (native SVG, accessible, theme-aware) ----
let xlCharts = [];
const XL_CHART_COLORS = ["#38bdf8", "#2dd4bf", "#a3e635", "#f59e0b", "#fb7185", "#818cf8", "#f472b6", "#94a3b8"];
function xlEsc(t) { return String(t).replace(/[&<>"']/g, c => ({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c])); }
function xlPaintChart(charts) {
  xlCharts = charts || [];
  const box = el("xlChartBox");
  const type = (el("xlChartType") ? el("xlChartType").value : "bar");
  const series = xlCharts[0];
  if (!series || !series.points || series.points.length < 2) { box.hidden = true; box.textContent = ""; return; }
  const pts = series.points.slice(0, 12);
  const max = Math.max(...pts.map(p => Math.abs(p.value)), 1);
  const W = 640, H = 300, base = 252, top = 28;
  let svg = "";
  if (type === "pie") {
    const total = pts.reduce((a, p) => a + Math.max(0, p.value), 0) || 1;
    let ang = -Math.PI / 2;
    pts.forEach((p, i) => {
      const frac = Math.max(0, p.value) / total, sweep = frac * Math.PI * 2;
      const x1 = 320 + 105 * Math.cos(ang), y1 = 150 + 105 * Math.sin(ang);
      ang += sweep;
      const x2 = 320 + 105 * Math.cos(ang), y2 = 150 + 105 * Math.sin(ang);
      svg += `<path d="M320 150 L${x1.toFixed(1)} ${y1.toFixed(1)} A105 105 0 ${sweep > Math.PI ? 1 : 0} 1 ${x2.toFixed(1)} ${y2.toFixed(1)} Z" fill="${XL_CHART_COLORS[i % XL_CHART_COLORS.length]}"><title>${xlEsc(p.label)}: ${p.value.toLocaleString("id-ID")}</title></path>`;
    });
  } else if (type === "line") {
    const step = pts.length > 1 ? 560 / (pts.length - 1) : 0;
    const coords = pts.map((p, i) => [40 + i * step, base - (Math.abs(p.value) / max) * (base - top)]);
    svg += `<line class="xlChartAxis" x1="32" y1="${base}" x2="612" y2="${base}"/>`;
    svg += `<polyline class="xlChartLine" points="${coords.map(c => c.map(n => n.toFixed(1)).join(",")).join(" ")}"/>`;
    coords.forEach((c, i) => {
      svg += `<circle class="xlChartDot" cx="${c[0]}" cy="${c[1]}" r="4"><title>${xlEsc(pts[i].label)}: ${pts[i].value.toLocaleString("id-ID")}</title></circle>`;
      svg += `<text class="xlChartLabel" x="${c[0]}" y="${base + 18}" text-anchor="middle">${xlEsc(String(pts[i].label).slice(0, 12))}</text>`;
      svg += `<text class="xlChartValue" x="${c[0]}" y="${c[1] - 9}" text-anchor="middle">${pts[i].value.toLocaleString("id-ID")}</text>`;
    });
  } else {
    const bw = Math.min(64, 560 / pts.length - 10);
    svg += `<line class="xlChartAxis" x1="32" y1="${base}" x2="612" y2="${base}"/>`;
    pts.forEach((p, i) => {
      const x = 40 + i * (560 / pts.length), h = (Math.abs(p.value) / max) * (base - top);
      svg += `<rect class="xlChartBar" x="${x}" y="${base - h}" width="${bw}" height="${h}" rx="5" fill="${XL_CHART_COLORS[i % XL_CHART_COLORS.length]}"><title>${xlEsc(p.label)}: ${p.value.toLocaleString("id-ID")}</title></rect>`;
      svg += `<text class="xlChartLabel" x="${x + bw / 2}" y="${base + 18}" text-anchor="middle">${xlEsc(String(p.label).slice(0, 12))}</text>`;
      svg += `<text class="xlChartValue" x="${x + bw / 2}" y="${base - h - 7}" text-anchor="middle">${p.value.toLocaleString("id-ID")}</text>`;
    });
  }
  const legend = pts.map((p, i) => `<span><i style="background:${XL_CHART_COLORS[i % XL_CHART_COLORS.length]}"></i>${xlEsc(p.label)}: <b>${p.value.toLocaleString("id-ID")}</b></span>`).join("");
  const table = `<details><summary>Data chart (tabel aksesibel)</summary><table class="xlGrid"><thead><tr><th>Grup</th><th>Nilai</th></tr></thead><tbody>${pts.map(p => `<tr><td>${xlEsc(p.label)}</td><td>${p.value.toLocaleString("id-ID")}</td></tr>`).join("")}</tbody></table></details>`;
  box.hidden = false;
  box.innerHTML = `<strong>${xlEsc(series.title || "Chart")} · ${type}</strong><svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Chart ${type} ${xlEsc(series.title || "")}: ${pts.map(p => xlEsc(p.label) + " " + p.value).join(", ")}">${svg}</svg><div class="xlChartLegend">${legend}</div>${table}`;
}
el("xlChartType")?.addEventListener("change", () => xlPaintChart(xlCharts));

// ---- v0.1.4 cleaning auto-apply (preview diff, per-change tick, undo) ----
let xlCleaning = [];
el("xlCleaningBtn")?.addEventListener("click", async () => {
  const box = el("xlCleaningBox");
  box.hidden = false; box.textContent = "Menganalisis cleaning…";
  try {
    xlCleaning = await invoke("xl_cleaning_preview", { id: xlState.wsId, rel: xlState.rel, sheet: xlState.sheet });
    if (!xlCleaning.length) { box.textContent = "Tidak ada usulan cleaning. Data sudah rapi."; return; }
    box.textContent = "";
    const head = document.createElement("div");
    head.innerHTML = `<strong>Cleaning preview — ${xlCleaning.length} perubahan</strong><div class="setHelp">Centang yang mau diterapkan. Backup wajib dibuat dulu; undo tersedia setelah apply.</div>`;
    box.appendChild(head);
    xlCleaning.forEach((c, i) => {
      const row = document.createElement("label"); row.className = "xlCleanRow";
      const tick = document.createElement("input"); tick.type = "checkbox"; tick.checked = true; tick.dataset.cleanIdx = String(i);
      tick.setAttribute("aria-label", "Terapkan cleaning " + c.cell);
      const body = document.createElement("span");
      body.innerHTML = `<span class="xlCleanKind">${xlEsc(c.kind || "cleaning")}</span> <b>${xlEsc(c.sheet)}!${xlEsc(c.cell)}</b><br><code>'${xlEsc(c.old)}' → '${xlEsc(c.new)}'</code>`;
      row.append(tick, body); box.appendChild(row);
    });
    const acts = document.createElement("div"); acts.className = "excelRow";
    const apply = document.createElement("button"); apply.type = "button"; apply.className = "btnPrimary"; apply.textContent = "Terapkan yang dicentang (backup dulu)";
    apply.addEventListener("click", async () => {
      const chosen = [...box.querySelectorAll("input[data-clean-idx]:checked")].map(n => xlCleaning[Number(n.dataset.cleanIdx)]);
      if (!chosen.length) { showToast("Tidak ada perubahan yang dicentang."); return; }
      try {
        const res = await invoke("xl_cleaning_apply", { id: xlState.wsId, rel: xlState.rel, sheet: xlState.sheet, changes: chosen });
        box.innerHTML = `<strong>${chosen.length} cleaning diterapkan.</strong><div class="setHelp">Backup: ${xlEsc(res.backup_name)}</div>`;
        const undo = document.createElement("button"); undo.type = "button"; undo.className = "btnGhost"; undo.textContent = "Undo cleaning (restore backup)";
        undo.addEventListener("click", async () => {
          try {
            await invoke("xl_restore_backup", { id: xlState.wsId, rel: xlState.rel, backupName: res.backup_name });
            showToast("Cleaning dibatalkan, backup dipulihkan.");
            xlOpenFile(xlState.wsId, xlState.rel, xlState.sheet);
          } catch (e) { xlErr(e); }
        });
        box.appendChild(undo);
        showToast("Cleaning diterapkan. Backup: " + res.backup_name);
        xlOpenFile(xlState.wsId, xlState.rel, xlState.sheet);
      } catch (e) { xlErr(e); }
    });
    acts.appendChild(apply); box.appendChild(acts);
  } catch (e) { box.textContent = ""; xlErr(e); }
});

// ---- v0.1.4 OCR lokal ----
el("ocrPickBtn")?.addEventListener("click", async () => {
  const out = el("ocrOut"), status = el("ocrStatus");
  status.textContent = "Memilih gambar…";
  try {
    const r = await invoke("ocr_pick_and_read", { language: el("ocrLang").value || null });
    if (!r) { status.textContent = "Dibatalkan."; return; }
    out.hidden = false;
    const fields = r.fields ? "\n\nField terstruktur:\n" + JSON.stringify(r.fields, null, 2) : "";
    out.textContent = `File: ${r.file_name || "-"} · Engine: ${r.engine || "lokal"} · Bahasa: ${r.language || "profil Windows"} · Confidence: ${r.confidence == null ? "tidak disediakan engine" : r.confidence}\n\n${r.text || "(tidak ada teks terbaca)"}${fields}`;
    status.textContent = "OCR selesai lokal.";
  } catch (e) { status.textContent = ""; xlErr(e); }
});
invoke("ocr_status").then(st => {
  if (st && st.available === false && el("ocrStatus")) el("ocrStatus").textContent = st.note || "OCR tidak tersedia di OS ini.";
}).catch(() => {});

// ---- AI parity executor + poll gabungan (v0.3.17) ----
// Muse (MCP) dan API-key agent memakai antrean perintah
// yang sama; executor ini satu-satunya yang menjalankan
// tool lokana_* di GUI. Poll 1 detik dihapus: watcher
// backend meng-emit ai-poll-wake saat signature file
// consent/antrean/STOP berubah, agent lewat event ai-cmd,
// safety poll 30 detik hanya saat MCP aktif+terlihat.
let mcpConsentCurrent = null;
let aiStopped = false;
let aiPollTimer = null;
let aiPollBusy = false;
let aiPollWakeQueued = false;
let aiMcpEnabledKnown = null; // null=belum tahu, bool sesudah poll/info pertama
const aiDrafts = new Map();
function aiContextSnapshot() {
  return {
    active_service_id: activeId,
    services: services.map(x => ({ id: x.id, name: x.name, url: x.url,
      active: x.id === activeId, companion: x.id === companionId,
      disabled: disabled.has(x.id) })),
    layout_mode: layoutMode, split_on: splitOn,
    companion_id: companionId, pane_ids: paneIds,
    zoom: zoomFor(activeId), excel_open: excelMainOpen,
    excel_workbook: xlState.rel ? { workspace_id: xlState.wsId, rel: xlState.rel, sheet: xlState.sheet } : null,
    ai_mode: aiMode, app_locked: appLocked, ai_stopped: aiStopped,
    drawer: drawerState,
  };
}
function aiService(id) {
  const svc = svcById(id);
  if (!svc) throw new Error("Layanan tidak ditemukan: " + id);
  return svc;
}
function aiNormText(t) {
  return String(t || "").replace(/\r/g, "").replace(/[\s\u00a0]+$/, "");
}
// STOP dicek SEGAR ke backend (ai_stop_get membaca file
// STOP langsung, tanpa cache poll) sebelum SETIAP perintah
// batch GUI: variabel aiStopped lokal bisa basi bila STOP
// dinyalakan di tengah batch lewat UI/MCP/agent, jadi tidak
// pernah jadi satu-satunya gerbang. Gagal verifikasi =
// batal (fail-closed), kecuali context yang tetap boleh
// saat STOP. Return status STOP segar.
async function aiStopCheckFresh(tool) {
  let stopped;
  try {
    stopped = await invoke("ai_stop_get");
  } catch (e) {
    if (tool === "lokana_context") return aiStopped;
    throw new Error("STOP AI tidak bisa diverifikasi segar ke backend; perintah dibatalkan, tidak dieksekusi.");
  }
  aiStopped = !!stopped;
  paintAiStop();
  if (aiStopped && tool !== "lokana_context") {
    throw new Error("STOP AI aktif: perintah antrean lama dibatalkan, tidak dieksekusi.");
  }
  return aiStopped;
}
async function executeAiCommand(cmd) {
  const a = cmd.args || {};
  // Gerbang STOP segar backend sebelum perintah ini jalan
  // (batch loop juga mengecek sebelum memanggil executor).
  await aiStopCheckFresh(cmd.tool);
  if (appLocked && cmd.tool !== "lokana_context") throw new Error("Lokana terkunci.");
  if (a.service_id) {
    const svcPol = svcById(a.service_id);
    if (svcPol && notifModeOf(svcPol) === "deny") {
      throw new Error("Layanan " + svcPol.name + " dimatikan untuk AI (policy deny).");
    }
  }
  switch (cmd.tool) {
    case "lokana_context": {
      const tabs = await invoke("xl_workbook_tabs").catch(() => null);
      return JSON.stringify({ ...aiContextSnapshot(), workbook_tabs: tabs });
    }
    case "lokana_list_services":
      return JSON.stringify(aiContextSnapshot().services);
    case "lokana_switch_service":
      await switchTo(aiService(a.service_id));
      return JSON.stringify({ active_service_id: activeId, excel_open: excelMainOpen });
    case "lokana_read_page":
      return await invoke("ai_page", { action: "read", serviceId: a.service_id, selector: a.selector || null, text: null, url: null, replace: false });
    case "lokana_click":
      return await invoke("ai_page", { action: "click", serviceId: a.service_id, selector: a.selector, text: null, url: null, replace: false });
    case "lokana_type_text": {
      const r = JSON.parse(await invoke("ai_page", { action: "type", serviceId: a.service_id, selector: a.selector, text: a.text, url: null, replace: !!a.replace }));
      if (!r.ok) throw new Error(r.error + (r.existing_preview ? " Isi lama: \"" + r.existing_preview + "\"" : ""));
      return JSON.stringify({ typed: true, target_label: r.target_label, url: r.url });
    }
    case "lokana_navigate":
      return await invoke("ai_page", { action: "navigate", serviceId: a.service_id, selector: null, text: null, url: a.url, replace: false });
    case "lokana_nav_action":
      if (a.action === "back") await invoke("service_go_back");
      else if (a.action === "forward") await invoke("service_go_forward");
      else await invoke("reload_service");
      return JSON.stringify({ action: a.action, active_service_id: activeId });
    case "lokana_zoom": {
      const scale = Math.min(2, Math.max(0.5, Number(a.scale) || 1));
      if (activeId) await applyZoomToVisiblePanes(scale);
      else localStorage.setItem("lokana.zoom", String(scale));
      showZoom();
      return JSON.stringify({ zoom: scale });
    }
    case "lokana_layout":
      await setLayoutMode(Number(a.mode));
      return JSON.stringify({ layout_mode: layoutMode, split_on: splitOn });
    case "lokana_pane_assign": {
      const svc = a.service_id ? aiService(a.service_id) : null;
      if (a.slot === "companion") {
        if (svc) await setCompanion(svc); else await clearCompanion();
      } else {
        await setGridPane(Number(a.slot), svc, true);
      }
      return JSON.stringify({ companion_id: companionId, pane_ids: paneIds });
    }
    case "lokana_panel":
      if (a.panel === "ai") await openAgentDrawer();
      else if (a.panel === "inbox") await showDrawer("inbox");
      else if (a.panel === "downloads") await showDrawer("downloads");
      else if (a.panel === "settings") await openPanel(settingsPanel);
      else if (a.panel === "excel") await showExcelMain();
      else { await closePanels(); await closeDrawer(); }
      return JSON.stringify({ panel: a.panel, drawer: drawerState, excel_open: excelMainOpen });
    case "lokana_workbook_list": {
      const st = await invoke("xl_workbook_tabs");
      xlTabsRender(st);
      return JSON.stringify(st);
    }
    case "lokana_excel_read_active": {
      const st = await invoke("xl_workbook_tabs");
      const wanted = String(a.path || "").replace(/\//g, "\\").toLowerCase();
      const active = (st.tabs || []).find(t => t.active);
      if (!active || String(active.path || "").replace(/\//g, "\\").toLowerCase() !== wanted) {
        throw new Error("Workbook yang diminta bukan tab aktif; panggil lokana_workbook_list lalu pilih path aktif.");
      }
      return await invoke("xl_excel_com_read_active", {
        path: active.path, sheet: a.sheet, range: a.range,
      });
    }
    case "lokana_workbook_activate": {
      await showExcelMain();
      const st = await invoke("xl_workbook_tabs");
      const tab = (st.tabs || []).find(t => t.path === a.path);
      if (!tab) throw new Error("Tab workbook tidak ditemukan: " + a.path);
      const ok = await xlTabActivate(tab);
      return JSON.stringify({ activated: tab.path, embedded: !!ok });
    }
    case "lokana_workbook_close": {
      const st = await invoke("xl_workbook_tabs");
      const tab = (st.tabs || []).find(t => t.path === a.path);
      if (!tab) throw new Error("Tab workbook tidak ditemukan: " + a.path);
      const out = await invoke("xl_workbook_close", {
        path: tab.path,
        save: typeof a.save === "boolean" ? a.save : null,
        rect: xlEmbedRect(),
      });
      if (out.needs_confirm) throw new Error("Workbook kotor: ulangi dengan save=true/false setelah konfirmasi user.");
      xlTabsRender(out);
      if (!out.tabs.length) xlTabsEmptyState();
      return JSON.stringify(out);
    }
    case "lokana_file_open":
      await showExcelMain();
      xlOpenFile(a.workspace_id, a.rel, null);
      return JSON.stringify({ opening: a.rel, workspace_id: a.workspace_id });
    case "lokana_excel_save": {
      if (!xlState.wsId || !xlState.rel) throw new Error("Tidak ada workbook aktif untuk disimpan.");
      // Target consent wajib persis tab aktif: path argumen
      // diverifikasi ke tab aktif backend, bukan ditebak.
      const tabsSt = await invoke("xl_workbook_tabs");
      xlTabsRender(tabsSt);
      const activeTab = (tabsSt.tabs || []).find(t => t.active);
      const normPath = (x) => String(x || "").replace(/\//g, "\\").toLowerCase();
      if (!activeTab || normPath(activeTab.path) !== normPath(a.path)) {
        throw new Error("Tab aktif bukan " + a.path + " (aktif: " + (activeTab ? activeTab.path : "tidak ada") + "). Simpan dibatalkan; aktifkan tab yang benar dulu.");
      }
      const out = await invoke("xl_excel_com_action", {
        id: xlState.wsId, rel: xlState.rel, sheet: xlState.sheet,
        range: xlState.sel || "A1", action: "calculate_save", value: "",
      });
      return JSON.stringify({ saved: xlState.rel, detail: String(out || "") });
    }
    case "lokana_draft_chat": {
      await switchTo(aiService(a.service_id));
      // replace=false selalu: composer berisi teks lain
      // ditolak backend eval, tidak ditimpa diam-diam.
      const r = JSON.parse(await invoke("ai_page", { action: "draft", serviceId: a.service_id, selector: a.selector, text: a.text, url: null, replace: false }));
      if (!r.ok) throw new Error(r.error + (r.existing_preview ? " Isi lama: \"" + r.existing_preview + "\"" : ""));
      if (aiNormText(r.composer_text) !== aiNormText(a.text)) {
        throw new Error("Composer tidak berisi teks draft persis sesudah ketik; draft tidak didaftarkan.");
      }
      // Ikatan tujuan wajib lengkap sejak draft dibuat:
      // label/URL kosong = tidak didaftarkan (teks tetap di
      // composer untuk ditinjau manual, tidak terkirim).
      if (!String(r.target_label || "").trim() || !String(r.url || "").trim()) {
        throw new Error("Chat tujuan draft tidak terdeteksi (label/URL kosong); draft tidak didaftarkan. Teks tetap di composer, belum dikirim.");
      }
      const draftId = "draft-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 8);
      // Ikatan backend: teks+hash+chat tujuan (label+URL).
      const bound = await invoke("ai_draft_register", {
        id: draftId, serviceId: a.service_id, selector: a.selector,
        sendSelector: a.send_selector || null, text: a.text,
        targetLabel: r.target_label || "", targetUrl: r.url || "",
      });
      aiDrafts.set(draftId, { service_id: a.service_id, selector: a.selector,
        send_selector: a.send_selector || null, text: a.text,
        text_hash: bound.text_hash, target_label: bound.target_label,
        target_url: bound.target_url, at: Date.now() });
      showToast("Draft AI siap ditinjau — belum dikirim.");
      return JSON.stringify({ draft_id: draftId, target_label: bound.target_label,
        target_url: bound.target_url, text_hash: bound.text_hash,
        note: "Belum dikirim. Kirim hanya via lokana_send_chat + konfirmasi user; composer/chat diverifikasi ulang sebelum kirim." });
    }
    case "lokana_send_chat": {
      // Sumber kebenaran draft terikat = backend store
      // (hash diverifikasi backend saat get).
      const bound = await invoke("ai_draft_get", { id: a.draft_id }).catch(() => null);
      const d = bound || aiDrafts.get(a.draft_id);
      if (!d) throw new Error("Draft tidak ditemukan/kedaluwarsa. Buat draft baru.");
      const serviceId = d.service_id, selector = d.selector;
      const sendSelector = d.send_selector || null;
      await switchTo(aiService(serviceId));
      // Verifikasi sebelum kirim: composer masih berisi teks
      // draft persis DAN chat tujuan masih sama. Beda =
      // batal, draft dipertahankan untuk ditinjau user.
      const now = JSON.parse(await invoke("ai_page", { action: "read_composer", serviceId, selector, text: null, url: null, replace: false }));
      if (!now.ok) throw new Error(now.error || "Composer draft tidak ditemukan; tidak dikirim.");
      if (aiNormText(now.composer_text) !== aiNormText(d.text)) {
        throw new Error("Isi composer berubah dari draft terikat; kirim dibatalkan. Tinjau composer lalu buat draft baru.");
      }
      // Label DAN URL wajib sama persis dengan ikatan draft;
      // salah satu kosong (di ikatan atau sekarang) = batal,
      // tidak pernah lolos sebagai "tidak bisa dibandingkan".
      const boundLabel = String(d.target_label || "").trim();
      const nowLabel = String(now.target_label || "").trim();
      if (!boundLabel || !nowLabel || boundLabel !== nowLabel) {
        throw new Error("Chat tujuan berubah dari draft (" + (boundLabel || "(kosong)") + " -> " + (nowLabel || "(kosong)") + "); kirim dibatalkan.");
      }
      const boundUrl = String(d.target_url || "").trim();
      const nowUrl = String(now.url || "").trim();
      if (!boundUrl || !nowUrl || boundUrl !== nowUrl) {
        throw new Error("URL chat berubah dari draft (" + (boundUrl || "(kosong)") + " -> " + (nowUrl || "(kosong)") + "); kirim dibatalkan.");
      }
      const r = await invoke("ai_page", { action: "send", serviceId, selector: sendSelector, text: selector, url: null, replace: false });
      if (String(r).startsWith("ERROR")) throw new Error(r);
      aiDrafts.delete(a.draft_id);
      await invoke("ai_draft_delete", { id: a.draft_id }).catch(() => {});
      return JSON.stringify({ sent: true, target_label: boundLabel, detail: r });
    }
    default:
      throw new Error("Tool AI tidak dikenal di executor: " + cmd.tool);
  }
}
function paintAiStop() {
  const b = el("aiStopBtn");
  if (!b) return;
  b.innerHTML = msIcon("stop_circle", "msIcon msIconSm") + (aiStopped ? " AI STOP — Lanjutkan" : " STOP AI");
  b.classList.toggle("on", aiStopped);
  b.setAttribute("aria-pressed", aiStopped ? "true" : "false");
}
el("aiStopBtn")?.addEventListener("click", async () => {
  try {
    aiStopped = await invoke("ai_stop_set", { stopped: !aiStopped });
    paintAiStop();
    showToast(aiStopped ? "STOP AI aktif: semua tool AI diblokir." : "AI dilanjutkan manual.");
  } catch (e) { xlErr(e); }
});
async function aiPollOnce(force) {
  // Terkunci: nol poll, nol panel consent, nol eksekusi antrean
  // di belakang layar kunci. Wake tidak diantrekan (unlock
  // mem-poll paksa sekali).
  if (appLocked) return null;
  // MCP mati + agent mati = nol poll idle (fokus/visibility/
  // wake/safety). Jalur eksplisit (ai-cmd agent, toggle MCP,
  // boot, unlock, keputusan consent) memakai force=true.
  if (!force && aiMcpEnabledKnown === false
    && localStorage.getItem("lokana.agent.enabled") !== "1") return null;
  if (aiPollBusy) { aiPollWakeQueued = true; return null; }
  aiPollBusy = true;
  try {
    const st = await invoke("ai_poll");
    aiMcpEnabledKnown = !!(st && st.mcp_enabled);
    if (appLocked) return null; // terkunci selama poll: jangan tampilkan consent/eksekusi
    aiStopped = !!st.stopped;
    paintAiStop();
    const pending = st.consent || [];
    const box = el("mcpConsentBox");
    if (pending.length) {
      box.hidden = false;
      box.textContent = pending.length + " permintaan izin tool AI menunggu keputusan Anda.";
      if (!mcpConsentCurrent) {
        mcpConsentCurrent = pending[0];
        el("mcpConsentBody").textContent = mcpConsentCurrent.summary || mcpConsentCurrent.tool;
        el("mcpConsentPanel").hidden = false;
        // Panel izin bukan anggota allPanels: parkir layanan +
        // sembunyikan Excel supaya tidak tembus di atasnya.
        invoke("set_services_parked", { parked: true }).catch(() => {});
        if (typeof xlEmbedSync === "function") xlEmbedSync(false);
        el("mcpConsentDeny").focus();
      }
    } else {
      box.hidden = true;
      if (mcpConsentCurrent) { mcpConsentCurrent = null; el("mcpConsentPanel").hidden = true; }
    }
    for (const cmd of (st.commands || [])) {
      if (appLocked) break;
      // STOP dicek segar ke backend sebelum TIAP perintah
      // batch (bukan status poll di awal batch / variabel
      // lokal): STOP yang dinyalakan selagi perintah
      // sebelumnya jalan membatalkan perintah berikutnya.
      try {
        await aiStopCheckFresh(cmd.tool);
      } catch (e) {
        await invoke("ai_cmd_result", { id: cmd.id, ok: false, result: String(e && e.message || e) }).catch(() => {});
        continue;
      }
      try {
        const result = await executeAiCommand(cmd);
        await invoke("ai_cmd_result", { id: cmd.id, ok: true, result: String(result) });
      } catch (e) {
        await invoke("ai_cmd_result", { id: cmd.id, ok: false, result: String(e && e.message || e) }).catch(() => {});
      }
    }
    return st;
  } catch { return null; } finally {
    aiPollBusy = false;
    // Wake yang datang saat executor sibuk tidak hilang.
    if (aiPollWakeQueued) {
      aiPollWakeQueued = false;
      setTimeout(() => aiPollOnce(true), 0);
    }
  }
}
function aiPollSchedule(enabled) {
  if (aiPollTimer) { clearTimeout(aiPollTimer); aiPollTimer = null; }
  if (!enabled) return; // MCP mati = nol poll idle
  // Safety poll 30 detik saja; jalur utama event
  // ai-poll-wake (watcher signature backend) + ai-cmd agent.
  // Poll 1 detik/60 IPC per menit sudah dihapus.
  const tick = async () => {
    if (!document.hidden) {
      const st = await aiPollOnce();
      if (st && !st.mcp_enabled) { aiPollSchedule(false); return; }
    }
    aiPollTimer = setTimeout(tick, 30000);
  };
  aiPollTimer = setTimeout(tick, 30000);
}
async function mcpConsentDecide(approve) {
  if (!mcpConsentCurrent) return;
  const id = mcpConsentCurrent.id;
  mcpConsentCurrent = null;
  el("mcpConsentPanel").hidden = true;
  if (!appLocked && (!excelMainOpen || waExcelSplitOn())) invoke("set_services_parked", { parked: false }).catch(() => {});
  if (typeof xlEmbedSync === "function") xlEmbedSync(false);
  try {
    await invoke("mcp_consent_decide", { id, approve });
    showToast(approve ? "Diizinkan sekali." : "Ditolak. Tidak dieksekusi.");
  } catch (e) { xlErr(e); }
  aiPollOnce(true);
}
el("mcpConsentApprove").addEventListener("click", () => mcpConsentDecide(true));
el("mcpConsentDeny").addEventListener("click", () => mcpConsentDecide(false));
window.__TAURI__.event.listen("ai-cmd", () => { aiPollOnce(true); });
window.__TAURI__.event.listen("ai-poll-wake", () => { aiPollOnce(); });
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) aiPollOnce();
});
window.addEventListener("focus", () => { aiPollOnce(); });
aiPollOnce(true).then(st => aiPollSchedule(!!(st && st.mcp_enabled)));

el("wsRescanBtn").addEventListener("click", async () => {
  await xlRefreshWorkspaces(false);
  const ws = xlState.workspaces.find(w => w.id === xlState.wsId) || xlState.workspaces[0];
  if (!ws) { showToast("Belum ada folder berizin. Pilih folder dulu."); return; }
  const cards = [...document.querySelectorAll(".wsCard")];
  const card = cards[xlState.workspaces.findIndex(w => w.id === ws.id)] || cards[0];
  if (card) await xlListFiles(ws, card);
});
el("wsFileFilter")?.addEventListener("change", () => el("wsRescanBtn").click());
el("wsFileSearch")?.addEventListener("input", () => {
  const ws = xlState.workspaces.find(w => w.id === xlState.wsId) || xlState.workspaces[0];
  const card = ws && document.querySelector('[data-ws-id="' + ws.id + '"]');
  if (ws && card && xlState.files) xlListFiles(ws, card);
});


// v0.2.0: Excel di dalam Lokana (modul embed di bawah) + COM write
el("xlComEditBtn")?.addEventListener("click", () => {
  if (!xlState.sel) { showToast("Pilih kotak dulu."); return; }
  openConfirm({
    title: "Tulis lewat Excel?",
    body: "Lokana meminta Microsoft Excel menulis " + xlState.sel + " lalu menyimpan. Backup dibuat dulu dan dicatat di audit.",
    okLabel: "Tulis via Excel",
    returnTo: excelPanel,
    onOk: async () => {
      const res = await invoke("xl_excel_com_edit", {
        id: xlState.wsId, rel: xlState.rel, sheet: xlState.sheet,
        cell: xlState.sel, value: (el("xlFormulaInput") ? el("xlFormulaInput").value : ""),
      });
      showToast("Excel menulis " + xlState.sel + ". Backup: " + res.backup_name);
      xlOpenFile(xlState.wsId, xlState.rel, xlState.sheet);
    },
  });
});


// v0.1.9 deep real-Excel COM: detect, chart, pivot refresh (consent + backup + audit in backend)
el("xlExcelStatusBtn")?.addEventListener("click", async () => {
  try { const s = await invoke("xl_excel_status"); showToast(xlSplitError(s.detail).lay); }
  catch (e) { xlErr(e); }
});
function xlComAction(action, label) {
  if (!xlState.rel) { showToast("Buka file dulu."); return; }
  openConfirm({
    title: label + " lewat Excel?",
    body: "Lokana meminta Microsoft Excel menjalankan " + label + " pada " + (xlState.sel || "A1") + ". Backup dibuat dulu dan dicatat di audit. Fitur penuh Excel ada di Excel; grid Lokana pendamping terkontrol.",
    okLabel: label,
    returnTo: excelPanel,
    onOk: async () => {
      const range = xlState.range && xlState.range.anchor !== xlState.range.focus
        ? xlState.range.anchor + ":" + xlState.range.focus : (xlState.sel || "A1");
      const out = await invoke("xl_excel_com_action", {
        id: xlState.wsId, rel: xlState.rel, sheet: xlState.sheet,
        range, action, value: (el("xlFormulaInput") ? el("xlFormulaInput").value : ""),
      });
      showToast(label + " selesai di Excel: " + out);
      xlOpenFile(xlState.wsId, xlState.rel, xlState.sheet);
    },
  });
}
el("xlComChartBtn")?.addEventListener("click", () => xlComAction("chart", "Grafik"));
el("xlComPivotBtn")?.addEventListener("click", () => xlComAction("pivot_refresh", "Refresh pivot"));


// ---- v0.2.0 Microsoft Excel ASLI di dalam Lokana ----
// Tengah: jendela Excel ditempel backend pada rect host ini.
// Sidebar Muse tetap bisa dibuka; rect Excel menyusut menyisakan
// ruang drawer Muse. Tidak ada grid buatan; gagal = error + coba lagi.
window.__xlEmbedded = false;
let xlEmbedBusy = false;
let xlEmbedOpenKey = ""; // dedupe: file sama sudah tertempel, auto-open tidak invoke lagi
function xlEmbedRect() {
  // v0.3.4 top-align: Excel rect = the pane rect itself, ribbon at
  // the very top of the pane and grid to the very bottom. Measuring
  // the host box let welcome/error siblings push the host (and
  // Excel) down, leaving the green host slab above the formula bar
  // after login/modal/service switches.
  const panel = el("excelPanel").getBoundingClientRect();
  // Tab bar workbook (40px) di atas pane: Excel mulai di
  // bawahnya, ribbon utuh tidak tertutup tab Lokana.
  const tab_h = XL_TAB_H;
  // v0.3.5: Excel rect = WA service pane rect exactly
  // (Rust service_bounds: x=sidebar_w() 0/208, y=TOPBAR_H 44, to the
  // drawer/window edge and window bottom; 0 when header/sidebar
  // hidden). Panel Muse open, closed, or drag-resized: Excel
  // always fits the remaining pane, no gap, no offset.
  let w = window.innerWidth - panel.left;
  const h = window.innerHeight - panel.top - tab_h;
  // v0.3.6: occupied right strip = ANY visible drawer (Muse,
  // notifikasi, unduhan), measured at its real left edge (drag
  // width included). Backend recomputes the pane from this strip
  // exactly like the WA service pane; x/y/w/h here are diagnostics.
  // v0.3.23-2: SATU sumber kebenaran strip kanan =
  // drawerWidthPx() (state drawer), bukan memindai elemen
  // !hidden. Panel tersuspensi/hidden tidak boleh mencadangkan
  // ruang kosong; panel terbuka mencadangkan persis lebarnya.
  healDrawerSuspension();
  let drawer_w = drawerWidthPx();
  if (drawer_w > 0) w = Math.max(320, window.innerWidth - drawer_w - panel.left);
  return { x: panel.left, y: panel.top + tab_h, w, h, scale: window.devicePixelRatio || 1, vw: window.innerWidth, vh: window.innerHeight,
    drawer_w, pane_left: document.body.classList.contains("waExcelSplit") ? panel.left : 0,
    hide_sidebar: sidebarHidden || (!waExcelSplitOn() && document.body.classList.contains("xlHideSidebar")),
    hide_header: document.body.classList.contains("xlHideHeader"), tab_h };
}
function xlEmbedModalOpen() {
  return [...document.querySelectorAll(".picker")].some(n => !n.hidden)
    || !el("scrim").hidden
    || !(el("xlFilePopup")?.hidden ?? true)
    || !(el("cmdPalette")?.hidden ?? true)
    || !(el("mcpConsentPanel")?.hidden ?? true);
}
// Iterasi 2 B1/B2: ONE serialized queue for hide + resize.
// xlEmbedHideNow used to invoke the backend directly, outside
// the sync serialization: a resize already in flight (or queued)
// could land AFTER the hide and show Excel over a modal/service
// (tembus), and a queued forceHide OR-ed with a later show-sync
// could hide Excel the user had just asked to show. Now:
// - every hide/resize job runs in enqueue order on xlEmbedChain;
// - consecutive syncs coalesce into one queued job whose
//   forceHide is the LAST value seen (never OR), and which reads
//   the current rect/DOM state at execution time;
// - hide jobs are never coalesced away, and the caller awaiting
//   xlEmbedHideNow() resumes before any job enqueued after it,
//   so the modal/service it is about to show is already in the
//   DOM state the next sync reads.
let xlEmbedChain = Promise.resolve();
let xlEmbedQueuedSync = null; // { forceHide, promise, resolve }
let xlEmbedLastSent = null; // rect terakhir yang benar-benar di-invoke
let xlEmbedHiddenSent = false;
function xlEmbedRectChanged(a, b) {
  if (!a || !b) return true;
  if (a.hide_sidebar !== b.hide_sidebar || a.hide_header !== b.hide_header) return true;
  return ["x", "y", "w", "h", "vw", "vh", "drawer_w", "tab_h", "pane_left"].some(k => Math.abs((a[k] || 0) - (b[k] || 0)) > 1)
    || Math.abs((a.scale || 1) - (b.scale || 1)) > 0.001;
}
function xlEmbedEnqueue(job) {
  const run = xlEmbedChain.then(job, job);
  xlEmbedChain = run.catch(() => {});
  return run;
}
async function xlEmbedHideInvoke() {
  // Hide pertama selalu invoke (Excel tidak boleh tembus);
  // hide berulang saat sudah hidden tidak invoke lagi.
  // Veto ronde 2: tandai terkirim HANYA sesudah invoke
  // sukses; gagal = keadaan tidak nyangkut, sync berikut
  // mencoba lagi.
  if (xlEmbedHiddenSent) return;
  try {
    await invoke("xl_excel_embed_hide");
    xlEmbedHiddenSent = true;
    xlEmbedLastSent = null;
  } catch (_) {
    xlEmbedHiddenSent = false;
  }
}
function xlEmbedHideNow() {
  return xlEmbedEnqueue(xlEmbedHideInvoke);
}
// Audit hang v0.3.12: dedupe geometry di titik EKSEKUSI
// antrean serial (bukan sebelum invoke seperti bug B2 lama):
// interval 450ms + ResizeObserver mengirim rect sama terus
// = invoke resize 2,22x/dtk saat diam, tiap invoke glue+diag
// penuh di backend dan force melewati backoff SetWindowPos.
// Rect berubah <=1px / hide berulang tidak invoke lagi;
// perubahan >1px, transisi visible, dan hide pertama tetap
// jalan. Kunci dibersihkan saat hide/open supaya show
// berikut selalu invoke segar.
function xlEmbedSync(forceHide) {
  if (xlEmbedQueuedSync) {
    xlEmbedQueuedSync.forceHide = !!forceHide; // last value wins
    return xlEmbedQueuedSync.promise;
  }
  const queued = { forceHide: !!forceHide, promise: null, resolve: null };
  queued.promise = new Promise(r => { queued.resolve = r; });
  xlEmbedQueuedSync = queued;
  xlEmbedEnqueue(async () => {
    if (xlEmbedQueuedSync === queued) xlEmbedQueuedSync = null;
    try {
      const visible = !queued.forceHide && !appLocked && excelMainOpen && !excelPanel.hidden && !xlEmbedModalOpen() && !linkPopupOpen; // lockScreen: Excel owned tidak boleh tembus/resume saat terkunci // v0.3.8 login Muse di side-panel: Excel tetap tampil + refit
      if (!visible) { if (window.__xlEmbedded || queued.forceHide) await xlEmbedHideInvoke(); return; }
      if (!window.__xlEmbedded) return;
      const rect = xlEmbedRect();
      if (!xlEmbedRectChanged(xlEmbedLastSent, rect)) return; // diam: tanpa invoke
      await invoke("xl_excel_embed_resize", { rect, visible });
      // Veto ronde 2: lastSent hanya sesudah sukses. Lama
      // ditandai sebelum invoke, invoke gagal = rect sama
      // tidak pernah dicoba lagi (nyangkut).
      xlEmbedLastSent = rect;
      xlEmbedHiddenSent = false;
    } catch (_) {
      xlEmbedLastSent = null;
    } finally {
      queued.resolve();
    }
  });
  return queued.promise;
}
// Drag panel throttle (veto ronde 2): pointermove bisa
// 60-120/dtk; sync di-throttle rAF + interval minimum
// 50ms dengan trailing call, rect akhir selalu terkirim.
let xlDragRaf = 0;
let xlDragLastMs = 0;
let xlDragTrailing = false;
function xlEmbedDragSync() {
  const now = Date.now();
  const wait = 50 - (now - xlDragLastMs);
  if (wait > 0) {
    if (!xlDragTrailing) {
      xlDragTrailing = true;
      setTimeout(() => {
        xlDragTrailing = false;
        xlEmbedDragSync();
      }, wait);
    }
    return;
  }
  if (xlDragRaf) return;
  xlDragRaf = requestAnimationFrame(() => {
    xlDragRaf = 0;
    xlDragLastMs = Date.now();
    xlEmbedSync(false);
    if (window.__museLoginOpen) {
      invoke("muse_login_resize", { rect: museLoginRect() }).catch(() => {});
    }
  });
}
// Pulih UI dari state backend sesudah error Fresh/aktivasi/
// tutup (veto PR #27 blocker 1): backend me-rollback tab
// lama, jadi UI tidak boleh memaksa __xlEmbedded=false dan
// menyembunyikan host — baca tab+status nyata, aktifkan
// openKey tab aktif, sync rect. Klik tab aktif sesudahnya
// juga mencoba lagi bila belum tertempel (bukan no-op).
async function xlTabsRecoverUi() {
  try {
    const st = await invoke("xl_workbook_tabs");
    xlTabsRender(st);
    window.__xlEmbedded = !!st.embedded;
    xlEmbedLastSent = null; xlEmbedHiddenSent = false;
    const active = st.tabs.find(t => t.active);
    if (active) {
      xlState.wsId = active.ws_id; xlState.rel = active.rel;
      xlEmbedOpenKey = window.__xlEmbedded ? active.ws_id + "|" + active.rel : "";
    } else {
      xlEmbedOpenKey = "";
    }
    excelPanel.classList.toggle("xlEmbedded", window.__xlEmbedded);
    el("xlExcelHost").hidden = !window.__xlEmbedded && !st.tabs.length;
    if (window.__xlEmbedded) el("xlEmbedError").hidden = true;
    xlEmbedSync(false);
    return st;
  } catch (_) {
    return null;
  }
}
async function xlEmbedOpen(manual) {
  if (!xlState.wsId || !xlState.rel || xlEmbedBusy) return;
  // Dedupe (akar read-only): xlOpenFile memanggil auto-open
  // dua kali (rAF + sesudah preview); panggilan kedua untuk
  // file yang sama yang sudah tertempel tidak boleh invoke
  // lagi. Manual (tombol coba lagi) selalu jalan.
  const openKey = xlState.wsId + "|" + xlState.rel;
  if (!manual && window.__xlEmbedded && xlEmbedOpenKey === openKey) return;
  xlEmbedBusy = true;
  const host = el("xlExcelHost");
  host.hidden = false;
  el("xlEmbedStatus").textContent = "Membuka di dalam Lokana…";
  try {
    const st = await invoke("xl_excel_embed_open", {
      id: xlState.wsId, rel: xlState.rel, rect: xlEmbedRect(),
    });
    window.__xlEmbedded = !!st.embedded;
    xlEmbedLastSent = null; xlEmbedHiddenSent = false;
    xlEmbedOpenKey = window.__xlEmbedded ? openKey : "";
    if (appLocked || !excelMainOpen || xlEmbedModalOpen() || linkPopupOpen) await xlEmbedHideNow();
    if (window.__xlEmbedded) el("xlEmbedError").hidden = true;
    excelPanel.classList.toggle("xlEmbedded", window.__xlEmbedded);
    const stParts = xlSplitError(st.detail);
    el("xlEmbedStatus").textContent = stParts.lay;
    if (stParts.detail) xlState.lastErrorDetail = stParts.detail;
      xlEmbedSync(false);
    xlEmbedDiagRefresh();
    xlTabsRefresh();
    if (manual) showToast(stParts.lay);
  } catch (e) {
    // Blocker 1: tab lama sudah di-rollback backend —
    // pulihkan UI dari state nyata dulu, baru tampilkan
    // alasan. Host hanya disembunyikan bila memang tidak
    // ada Excel tertempel dan tidak ada tab.
    const recovered = await xlTabsRecoverUi();
    if (!recovered || !window.__xlEmbedded) {
      window.__xlEmbedded = false;
      xlEmbedOpenKey = "";
      excelPanel.classList.remove("xlEmbedded");
      if (!recovered || !recovered.tabs.length) host.hidden = true;
    }
    const errParts = xlSplitError(e);
    xlState.lastError = errParts.lay; xlState.lastErrorDetail = errParts.detail; xlDiag();
    el("xlEmbedErrorText").textContent = errParts.lay;
    el("xlEmbedErrorDetail").textContent = errParts.detail;
    el("xlEmbedErrorDetail").hidden = true;
    el("xlEmbedDetailBtn").hidden = !errParts.detail;
    el("xlEmbedDetailBtn").setAttribute("aria-expanded", "false");
    el("xlEmbedError").hidden = false;
    showToast("Excel belum muncul di dalam Lokana. Alasan dan tombol Coba lagi ada di panel Excel.");
  } finally {
    xlEmbedBusy = false;
    xlPaintButtons();
  }
}
// ---- Multi-workbook tabs ----
// Tab bar TERLIHAT di atas pane Excel (tinggi tetap 40px =
// .xlTabBar CSS = tab_h rect embed): pane Excel mulai di
// bawah tab bar, jadi tab tidak pernah menutup title/
// ribbon/formula bar Excel. Satu tab per file workbook;
// switch menampilkan window workbook itu, yang lain tetap
// terbuka tersembunyi di instance Excel yang sama.
const XL_TAB_H = 40;
let xlTabsState = { tabs: [], active_path: "" };
let xlCloseTabPending = null;
let xlTabsRestored = false;
// Target aktif sesi restore (veto2 V2): aktivasi tab
// pending di tengah restore menggeser active_path
// backend, jadi aktif sesi asli diingat antar-resume
// sampai restore tuntas. Pilihan eksplisit user
// (buka file / klik tab) membatalkannya.
let xlTabsRestoreTargetPath = null;
function xlTabsRender(state) {
  if (state && Array.isArray(state.tabs)) xlTabsState = state;
  const box = el("xlTabs");
  if (!box) return;
  box.textContent = "";
  for (const tab of xlTabsState.tabs) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "xlTab";
    b.setAttribute("role", "tab");
    b.setAttribute("aria-selected", tab.active ? "true" : "false");
    b.title = tab.path + (tab.exists ? "" : " (file tidak ditemukan)");
    const name = document.createElement("span");
    name.className = "xlTabName";
    name.textContent = tab.name;
    b.appendChild(name);
    if (!tab.exists) {
      const miss = document.createElement("span");
      miss.className = "xlTabMissing";
      miss.textContent = "hilang";
      b.appendChild(miss);
    }
    const x = document.createElement("span");
    x.className = "xlTabClose";
    x.innerHTML = msIcon("close", "msIcon msIconSm");
    x.title = "Tutup " + tab.name;
    x.setAttribute("aria-label", "Tutup " + tab.name);
    x.setAttribute("role", "button");
    x.tabIndex = 0;
    x.addEventListener("click", (e) => { e.stopPropagation(); xlTabClose(tab, null); });
    x.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); xlTabClose(tab, null); } });
    b.appendChild(x);
    if (tab.detached) {
      const det = document.createElement("span");
      det.className = "xlTabMissing";
      det.textContent = "lepas";
      det.title = "Jendela Excel normal; klik tab untuk menempelkan lagi";
      b.appendChild(det);
    }
    // Klik tab aktif BUKAN no-op bila belum tertempel
    // (rollback gagal/detach/tetangga gagal dibuka):
    // aktivasi dicoba lagi (blocker 1+2).
    b.addEventListener("click", () => {
      if (!tab.active || !window.__xlEmbedded || tab.detached) xlTabActivate(tab);
    });
    box.appendChild(b);
    if (tab.active) b.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
}
async function xlTabsRefresh() {
  try { xlTabsRender(await invoke("xl_workbook_tabs")); } catch (_) {}
}
function xlTabsEmptyState() {
  window.__xlEmbedded = false;
  xlEmbedOpenKey = "";
  excelPanel.classList.remove("xlEmbedded");
  el("xlExcelHost").hidden = true;
  el("xlEmbedError").hidden = true;
  xlState.rel = null;
  xlPaintButtons();
}
function xlTabActivate(tab) {
  // Klik tab eksplisit user menang atas target restore;
  // restore internal memakai xlTabActivateNow langsung.
  xlTabsRestoreTargetPath = null;
  return xlEnqueueOpen(() => xlTabActivateNow(tab));
}
async function xlTabActivateNow(tab) {
  // Return sukses/gagal nyata (veto2 V2): restore atomik
  // memakai ini untuk memutuskan flag restored + resume.
  if (xlEmbedBusy) return false;
  xlEmbedBusy = true;
  xlState.wsId = tab.ws_id; xlState.rel = tab.rel;
  const host = el("xlExcelHost");
  host.hidden = false;
  el("xlEmbedStatus").textContent = "Membuka " + tab.name + "…";
  try {
    const st = await invoke("xl_workbook_activate", { path: tab.path, rect: xlEmbedRect() });
    xlTabsRender(st);
    window.__xlEmbedded = !!st.embedded;
    xlEmbedLastSent = null; xlEmbedHiddenSent = false;
    xlEmbedOpenKey = window.__xlEmbedded ? tab.ws_id + "|" + tab.rel : "";
    if (window.__xlEmbedded) el("xlEmbedError").hidden = true;
    excelPanel.classList.toggle("xlEmbedded", window.__xlEmbedded);
    if (appLocked || !excelMainOpen || xlEmbedModalOpen() || linkPopupOpen) await xlEmbedHideNow();
    xlEmbedSync(false);
    xlEmbedDiagRefresh();
    return !!st.embedded;
  } catch (e) {
    xlErr(e);
    await xlTabsRecoverUi();
    return false;
  } finally {
    xlEmbedBusy = false;
    xlPaintButtons();
  }
}
function xlTabClose(tab, save) {
  return xlEnqueueOpen(() => xlTabCloseNow(tab, save));
}
async function xlTabCloseNow(tab, save) {
  try {
    const st = await invoke("xl_workbook_close", { path: tab.path, save, rect: xlEmbedRect() });
    if (st.needs_confirm) {
      xlCloseTabPending = tab;
      el("xlCloseTabBody").textContent = st.confirm_name + " ada perubahan belum disimpan. Simpan dulu sebelum tab ditutup?";
      el("xlCloseTabPanel").hidden = false;
      xlEmbedSync(false);
      el("xlCloseTabSave").focus();
      return;
    }
    xlTabsRender(st);
    window.__xlEmbedded = !!st.embedded;
    xlEmbedLastSent = null; xlEmbedHiddenSent = false;
    if (!st.tabs.length) {
      xlTabsEmptyState();
    } else {
      const active = st.tabs.find(t => t.active);
      if (active) { xlState.wsId = active.ws_id; xlState.rel = active.rel; xlEmbedOpenKey = active.ws_id + "|" + active.rel; }
      excelPanel.classList.toggle("xlEmbedded", window.__xlEmbedded);
      xlEmbedSync(false);
    }
    if (st.detail) { const dParts = xlSplitError(st.detail); if (dParts.detail) { xlState.lastErrorDetail = dParts.detail; xlDiag(); } showToast(dParts.lay); }
    xlEmbedDiagRefresh();
  } catch (e) { xlErr(e); await xlTabsRecoverUi(); }
  xlPaintButtons();
}
function xlCloseTabDialogDone(save) {
  el("xlCloseTabPanel").hidden = true;
  const tab = xlCloseTabPending;
  xlCloseTabPending = null;
  xlEmbedSync(false);
  if (tab && save !== null) xlTabClose(tab, save);
}
el("xlCloseTabSave")?.addEventListener("click", () => xlCloseTabDialogDone(true));
el("xlCloseTabDiscard")?.addEventListener("click", () => xlCloseTabDialogDone(false));
el("xlCloseTabCancel")?.addEventListener("click", () => xlCloseTabDialogDone(null));
// Tab + membuka popup Buka file lama (file/folder/terakhir/
// daftar/Lainnya), bukan langsung native picker.
el("xlTabAddBtn")?.addEventListener("click", () => xlFilePopupToggle(true));
// Restore sesi ATOMIK (veto2 V2): SATU job xlEnqueueOpen
// yang memanggil xlTabActivateNow langsung (anti-deadlock,
// bukan xlTabActivate yang mengantre lagi per tab). Lama:
// flag restored diset sebelum kerja + tiap tab antre
// terpisah, jadi pick user bisa menyela di tengah restore
// (aktif akhir salah) dan restore terputus/gagal tidak
// pernah dilanjutkan show berikut. Sekarang pick/klik tab
// yang masuk sesudah show antre di BELAKANG seluruh
// restore, lalu aktif akhir = pilihan user itu; flag
// restored hanya diset bila restore benar-benar tuntas
// (terverifikasi state backend), terputus (panel ditutup)
// atau ada tab gagal = show berikut me-resume tab yang
// belum terbuka saja, aktif sesi tetap terakhir.
let xlTabsRestoreJob = null;
function xlTabsRestore() {
  if (xlTabsRestored) return xlTabsRefresh();
  if (xlTabsRestoreJob) return xlTabsRestoreJob;
  const job = xlEnqueueOpen(() => xlTabsRestoreNow());
  xlTabsRestoreJob = job;
  const clear = () => { if (xlTabsRestoreJob === job) xlTabsRestoreJob = null; };
  job.then(clear, clear);
  return job;
}
async function xlTabsRestoreNow() {
  if (xlTabsRestored) { await xlTabsRefresh(); return true; }
  if (!excelMainOpen) return false;
  let st;
  try { st = await invoke("xl_workbook_tabs"); } catch (_) { return false; }
  xlTabsRender(st);
  const existing = st.tabs.filter(t => t.exists);
  if (!existing.length) {
    xlTabsRestored = true;
    xlTabsRestoreTargetPath = null;
    return true;
  }
  // Target aktif sesi diingat antar-resume: aktivasi
  // pending di attempt terputus/gagal menggeser
  // active_path backend, target asli tidak boleh hilang.
  if (!xlTabsRestoreTargetPath
    || !existing.some(t => t.path === xlTabsRestoreTargetPath)) {
    const sessionActive = existing.find(t => t.active) || null;
    xlTabsRestoreTargetPath = sessionActive ? sessionActive.path : null;
  }
  const active = existing.find(t => t.path === xlTabsRestoreTargetPath) || null;
  // Tab yang belum terbuka dibuka; tab open+detached
  // (dilepas user jadi jendela normal) tidak dipaksa
  // menempel lagi. Aktif sesi selalu terakhir supaya
  // aktif akhir benar, termasuk bila aktif sudah terbuka
  // tapi belum tertempel (resume sesudah terputus).
  const order = existing.filter(t => !t.open && t.path !== xlTabsRestoreTargetPath);
  // Aktif didorong terakhir juga bila tab pending dibuka
  // di resume: membuka pending menggeser aktif backend,
  // jadi aktif sesi harus diaktifkan ulang paling akhir.
  if (active && !active.detached
    && (order.length > 0 || !active.open || !st.embedded || !active.active)) {
    order.push(active);
  } else if (!active && !st.embedded && !order.length) {
    const showable = existing.filter(t => !t.detached);
    if (showable.length) order.push(showable[showable.length - 1]);
  }
  let complete = true;
  for (const tab of order) {
    if (!excelMainOpen) { complete = false; break; }
    const ok = await xlTabActivateNow(tab);
    if (!ok) complete = false;
  }
  if (complete) {
    // Verifikasi tuntas dari state nyata, bukan asumsi:
    // semua tab file-ada terbuka + ada yang tertempel
    // (atau aktif memang detached pilihan user).
    try {
      const fin = await invoke("xl_workbook_tabs");
      xlTabsRender(fin);
      const finExisting = fin.tabs.filter(t => t.exists);
      const finActive = finExisting.find(t => t.active) || null;
      complete = finExisting.every(t => t.open)
        && (!!fin.embedded || !finActive || !!finActive.detached
          || !finExisting.some(t => !t.detached));
      if (complete && fin.embedded) xlEmbedSync(false);
    } catch (_) {
      complete = false;
    }
  }
  if (complete) {
    xlTabsRestored = true;
    xlTabsRestoreTargetPath = null;
  }
  return complete;
}
el("xlEmbedBtn")?.addEventListener("click", () => xlEnqueueOpen(() => xlEmbedOpen(true)));
el("xlEmbedRetryBtn").addEventListener("click", () => xlEnqueueOpen(() => xlEmbedOpen(true)));
el("xlEmbedDetailBtn").addEventListener("click", () => {
  const d = el("xlEmbedErrorDetail");
  d.hidden = !d.hidden;
  el("xlEmbedDetailBtn").setAttribute("aria-expanded", String(!d.hidden));
});
el("xlEmbedDetachBtn")?.addEventListener("click", () => xlEnqueueOpen(async () => {
  try {
    await invoke("xl_excel_embed_detach");
    window.__xlEmbedded = false;
    xlEmbedOpenKey = "";
    excelPanel.classList.remove("xlEmbedded");
    el("xlExcelHost").hidden = true;
    showToast("Excel dilepas jadi jendela normal. Klik tab untuk menempelkan lagi, × untuk menutup workbook.");
    await xlTabsRefresh();
  } catch (e) { xlErr(e); }
  xlPaintButtons();
}));
el("xlEmbedCloseBtn")?.addEventListener("click", () => xlEnqueueOpen(async () => {
  try {
    await invoke("xl_excel_embed_close");
    await xlTabsRecoverUi();
    showToast("Excel ditutup. Bila ada perubahan, Excel bertanya simpan dulu.");
  } catch (e) { xlErr(e); await xlTabsRecoverUi(); }
}));
el("xlCopilotBtn").addEventListener("click", async () => {
  xlView.muse = agentPanel.hidden; xlViewSave(); xlApplyView();
  if (xlView.muse) await openAgentDrawer(); else await closeDrawer();
  setTimeout(() => xlEmbedSync(false), 180);
});
function aiBridgeDraft(text) {
  // Jembatan AI menyatu di panel kanan: chip beralih ke mode
  // API Key (agent lokal) lalu hanya mengisi draft. Anda yang
  // memeriksa dan menekan Kirim; tidak pernah auto-send.
  if (aiMode !== "apikey") { aiMode = "apikey"; applyAiMode(); }
  el("agentInput").value = text;
  el("agentInput").focus();
}
el("aiSumServiceBtn")?.addEventListener("click", () => {
  const svc = svcById(activeId);
  aiBridgeDraft(svc
    ? "Baca layanan aktif " + svc.name + " lalu ringkas isinya. Baca saja; jangan klik, ketik, atau kirim apa pun tanpa izin saya."
    : "Ringkas layanan yang sedang aktif. Baca saja; jangan klik, ketik, atau kirim apa pun tanpa izin saya.");
});
el("aiSumChatsBtn")?.addEventListener("click", () => {
  aiBridgeDraft("Ringkas chat WhatsApp yang belum dibaca dari panel notifikasi: siapa, perlu dibalas apa, urut prioritas. Siapkan draft saja; jangan kirim tanpa izin saya.");
});
el("xlMuseAnalyzeBtn")?.addEventListener("click", async () => {
  await openAgentDrawer();
  aiBridgeDraft("Analisis file Excel yang sedang terbuka dan beri ringkasan.");
});
onResizeCoalesced("excel", () => xlEmbedSync(false));
// v0.3.23-2: klik area Excel (sheet tab/ribbon/sel) memaksa
// refit + glue ulang supaya Excel di depan dan menerima klik,
// bukan tertutup overlay geometri lama.
el("excelPanel")?.addEventListener("pointerdown", (e) => {
  if (!excelMainOpen || !window.__xlEmbedded) return;
  if (e.target.closest("button,input,select,textarea,a")) return;
  xlEmbedLastSent = null;
  xlEmbedSync(false);
});
// v0.3.23-2 watchdog invariant geometri (ringan, 2 dtk, hanya
// cek flag; invoke hanya bila keadaan tidak konsisten):
// strip dicadangkan <=> panel kanan benar-benar tampil atau
// sedang menutup/modal nyata. Mismatch = paint+sync+refit Excel.
setInterval(() => {
  const healed = healDrawerSuspension();
  const occupied = drawerStripOccupied();
  const anyPanelShown = !agentPanel.hidden || !inboxPanel.hidden || !dlPanel.hidden;
  const mismatch = healed || occupied !== drawerStripSent ||
    (occupied && !drawerClosing && !drawerHiddenByModal && !anyPanelShown) ||
    (!occupied && anyPanelShown && !drawerClosing);
  if (mismatch) { paintDrawer(); syncDrawerStrip(); }
  else if (excelMainOpen) xlEmbedSync(false);
}, 2000);
if (window.ResizeObserver) {
  new ResizeObserver(() => xlEmbedSync(false)).observe(el("xlExcelHost"));
}
// Tanpa polling interval (veto korektor): sync hanya dari
// event — ResizeObserver, window resize, drag panel, dan
// perubahan DOM modal/popup (MutationObserver, coalesce rAF,
// dedupe geometry di xlEmbedSync membuat invoke diam = 0).
// Observer modal dipersempit (veto ronde 2): hanya elemen
// modal dikenal (.picker, #scrim, #xlFilePopup) dengan
// hidden/class/style + childList langsung, bukan subtree
// seluruh body yang spam tiap mutasi DOM. Body hanya
// childList anak langsung untuk menangkap modal baru yang
// ditambahkan dinamis, lalu elemen barunya diobserve.
// Sync hanya bila keadaan modal benar-benar berubah.
function xlEmbedObserveModals() {
  if (!window.MutationObserver) return null;
  let xlModalRaf = 0;
  let xlModalSig = null;
  const observed = new WeakSet();
  const schedule = () => {
    if (xlModalRaf) return;
    xlModalRaf = requestAnimationFrame(() => {
      xlModalRaf = 0;
      const sig = xlEmbedModalOpen() ? "modal" : "bebas";
      if (sig === xlModalSig) return;
      xlModalSig = sig;
      xlEmbedSync(false);
    });
  };
  const observer = new MutationObserver((mutations) => {
    for (const m of mutations) {
      if (m.type === "childList") observeKnown();
    }
    schedule();
  });
  function observeKnown() {
    document.querySelectorAll(".picker, #scrim, #xlFilePopup").forEach((n) => {
      if (observed.has(n)) return;
      observed.add(n);
      observer.observe(n, {
        attributes: true,
        attributeFilter: ["hidden", "class", "style"],
        childList: true,
        subtree: false,
      });
    });
  }
  observeKnown();
  if (document.body) {
    observer.observe(document.body, { childList: true, subtree: false });
  }
  return observer;
}
xlEmbedObserveModals();
try {
  window.__TAURI__.event.listen("xl-excel-embed-closed", async () => {
    window.__xlEmbedded = false;
    xlEmbedOpenKey = "";
    excelPanel.classList.remove("xlEmbedded");
    el("xlExcelHost").hidden = true;
    showToast("Workbook ditutup.");
    // Tab tetangga diaktifkan; tidak ada tab = state kosong
    // dengan pilihan Buka file terlihat.
    try {
      const st = await invoke("xl_workbook_tabs");
      xlTabsRender(st);
      // Tetangga kanan/kiri dipilih backend (blocker 6):
      // aktifkan tab AKTIF baru itu, bukan tab pertama.
      const next = st.tabs.find(t => t.active && t.exists);
      if (next && excelMainOpen) await xlTabActivate(next);
      else if (!st.tabs.length) xlTabsEmptyState();
      else await xlTabsRecoverUi();
    } catch (_) {}
    xlPaintButtons();
  });
} catch (_) {}

// v0.3.1 responsive AI controller: drag-resize right panel, persisted,
// Excel rect follows via xlEmbedSync. Collapse via Muse toggle/agentClose.
(function(){
  const panel=el("agentPanel"), handle=el("agentResize"); if(!panel||!handle) return;
  handle.hidden=false;
  const clampW=w=>Math.max(300,Math.min(560,Math.min(w,Math.max(300,window.innerWidth-sidebarW()-420))));
  const applyW=(w,save)=>{ agentPanelW=clampW(w); panel.style.width=agentPanelW+"px";
    document.documentElement.style.setProperty("--agent-w",agentPanelW+"px");
    handle.setAttribute("aria-valuenow",String(agentPanelW));
    if(save){ try{localStorage.setItem("lokana.agentW",String(agentPanelW));}catch(_){} }
    syncDrawerStrip();
    if(window.__museLoginOpen) invoke("muse_login_resize",{rect:museLoginRect()}).catch(()=>{});
  };
  applyW(agentPanelW,false);
  let drag=null;
  handle.addEventListener("pointerdown",e=>{drag={x:e.clientX,w:agentPanelW};handle.setPointerCapture(e.pointerId);e.preventDefault();});
  handle.addEventListener("pointermove",e=>{if(drag)applyW(drag.w+(drag.x-e.clientX),false);});
  handle.addEventListener("pointerup",()=>{if(drag){applyW(agentPanelW,true);drag=null;}});
  handle.addEventListener("dblclick",()=>applyW(380,true));
  handle.tabIndex=0; handle.setAttribute("role","slider");
  handle.setAttribute("aria-valuemin","300"); handle.setAttribute("aria-valuemax","560");
  handle.addEventListener("keydown",e=>{ if(e.key==="ArrowLeft"){applyW(agentPanelW+16,true);e.preventDefault();}
    if(e.key==="ArrowRight"){applyW(agentPanelW-16,true);e.preventDefault();} });
})();

// ===== v0.3.19-10: tab layanan, Ctrl+K, split WA+Excel, tema =====
// Tutup tab (x) = berhenti total: webview dihancurkan, media
// pause, tidak ada audio latar. Pindah layanan biasa tetap
// jalan di latar. Buka lagi dari sidebar/tab memunculkan lagi.
const closedTabs = new Set();
async function closeTabService(s) {
  closedTabs.add(s.id);
  try { await invoke("close_webview", { id: s.id }); } catch {}
  // Tutup tab yang sedang jadi companion/pane grid/WA split:
  // slotnya wajib dibersihkan, kalau tidak pane kosong dengan
  // header nama layanan yang sudah berhenti total.
  if (splitOn && companionId === s.id) await clearCompanion();
  for (const slot of [2, 3]) {
    if (paneIds[slot] === s.id) await setGridPane(slot, null);
  }
  if (waExcelSplitOn() && (activeId === s.id || /whatsapp/i.test(s.name) || /whatsapp/i.test(s.url || ""))) {
    await clearWaExcelSplit();
    if (excelMainOpen) {
      await invoke("set_services_parked", { parked: true }).catch(() => {});
      xlEmbedSync(false);
    }
  }
  if (activeId === s.id) {
    activeId = null;
    el("activeName").textContent = excelMainOpen ? "" : "Lokana";
    if (excelMainOpen) el("activeName").innerHTML = msIcon("table_chart", "msIcon");
    syncWelcome();
  }
  renderTabs(); render();
}
function renderTabs() {
  const box = el("tabList"); if (!box) return;
  const sig = services.map(s => s.id + s.name + (unread.get(s.id) || 0)).join(";")
    + "|" + activeId + "|" + excelMainOpen + "|" + muteOnNow() + "|" + [...disabled].join(",") + "|" + [...closedTabs].join(",");
  if (box.dataset.sig === sig && box.children.length) return;
  const savedScrollLeft = box.scrollLeft;
  box.innerHTML = "";
  for (const s of services) {
    if (disabled.has(s.id) || closedTabs.has(s.id)) continue;
    const b = document.createElement("button");
    b.type = "button"; b.className = "svcTab" + (!excelMainOpen && s.id === activeId ? " active" : "");
    b.setAttribute("role", "tab");
    b.setAttribute("aria-selected", (!excelMainOpen && s.id === activeId) ? "true" : "false");
    b.title = s.name;
    const nm = document.createElement("span"); nm.textContent = s.name; b.appendChild(nm);
    const n = unread.get(s.id);
    if (n && !muteOnNow()) {
      const bd = document.createElement("span"); bd.className = "tabBadge";
      bd.textContent = n > 99 ? "99+" : String(n); b.appendChild(bd);
    }
    const x = document.createElement("span"); x.className = "tabClose";
    x.textContent = "\u00d7"; x.title = "Tutup " + s.name + " (berhenti total)";
    x.setAttribute("aria-label", "Tutup " + s.name);
    x.addEventListener("click", (e) => { e.stopPropagation(); closeTabService(s); });
    b.appendChild(x);
    attachSidebarDrag(b, s);
    b.addEventListener("click", () => { if (Date.now() - sidebarDragSuppressClick > 250) switchTo(s); });
    box.appendChild(b);
  }
  const xb = document.createElement("button");
  xb.type = "button"; xb.className = "svcTab" + (excelMainOpen ? " active" : "");
  xb.setAttribute("role", "tab"); xb.setAttribute("aria-selected", excelMainOpen ? "true" : "false");
  xb.title = "Excel";
  const xn = document.createElement("span"); xn.textContent = "Excel"; xb.appendChild(xn);
  xb.addEventListener("click", () => showExcelMain());
  box.appendChild(xb);
  box.scrollLeft = savedScrollLeft;
  // Signature sesudah build tuntas (lihat panelChanged).
  box.dataset.sig = sig;
}
// Split WA + Excel berdampingan
let waExcelSplit = false;
let waExcelSplitChain = Promise.resolve();
async function clearWaExcelSplitNow() {
  document.body.classList.remove("waExcelSplitEntering");
  if (!waExcelSplitOn()) { waExcelSplit = false; return; }
  waExcelSplit = false;
  document.body.classList.remove("waExcelSplit");
  el("waExcelSplitBtn")?.setAttribute("aria-pressed", "false");
  try { await invoke("set_wa_excel_split", { on: false }); } catch {}
}
// Clear dari luar (switch layanan lain, tutup tab) masuk chain
// yang sama dengan setWaExcelSplit: tidak balapan dengan
// transisi masuk/keluar yang sedang berjalan. Jalur di dalam
// chain memakai clearWaExcelSplitNow (anti-deadlock antrean
// menunggu dirinya sendiri).
function clearWaExcelSplit() {
  const run = waExcelSplitChain.then(() => clearWaExcelSplitNow());
  waExcelSplitChain = run.catch(() => {});
  return run;
}
function setWaExcelSplit(on) {
  const run = waExcelSplitChain.then(() => setWaExcelSplitInner(on));
  waExcelSplitChain = run.catch(() => {});
  return run;
}
async function setWaExcelSplitInner(on) {
  if (!on) {
    await clearWaExcelSplitNow();
    // Matikan split saat Excel terbuka: WA wajib parkir lagi,
    // kalau tidak WA native melebar menimpa panel Excel.
    if (excelMainOpen) await invoke("set_services_parked", { parked: true }).catch(() => {});
    else if (!appLocked) await invoke("set_services_parked", { parked: false }).catch(() => {});
    if (typeof xlEmbedSync === "function") xlEmbedSync(false);
    renderTabs(); render();
    return;
  }
  waExcelSplit = true;
  document.body.classList.toggle("waExcelSplit", waExcelSplit);
  // State transisi: selama masuk split, switch ke WA (Excel
  // belum terbuka) tidak boleh membatalkan split ini lewat
  // aturan keluar-split di switchToInner.
  document.body.classList.add("waExcelSplitEntering");
  el("waExcelSplitBtn").setAttribute("aria-pressed", waExcelSplit ? "true" : "false");
  try {
    try { await invoke("set_wa_excel_split", { on: waExcelSplit }); } catch {}
    if (waExcelSplit) {
      if (splitOn) await exitSplit();
      const wa = services.find(s => /whatsapp/i.test(s.name) || /whatsapp/i.test(s.url || ""));
      if (wa && activeId !== wa.id) await switchTo(wa);
      await showExcelMain();
      // showExcelMain memarkir layanan; buka lagi WA separuh kiri.
      try { await invoke("set_services_parked", { parked: false }); } catch {}
      try { await invoke("set_wa_excel_split", { on: true }); } catch {}
    }
  } finally {
    document.body.classList.remove("waExcelSplitEntering");
  }
  if (typeof xlEmbedSync === "function") xlEmbedSync(false);
  renderTabs();
}
el("waExcelSplitBtn").addEventListener("click", () => setWaExcelSplit(!waExcelSplit));
// Pencarian global Ctrl+K: layanan, file Excel, chat (notifikasi), perintah
let cmdSel = 0, cmdItems = [];
function cmdData(q) {
  q = (q || "").trim().toLowerCase();
  const out = [];
  for (const s of services) if (!disabled.has(s.id))
    out.push({ label: s.name, kind: "Layanan", run: () => switchTo(s) });
  out.push({ label: "Excel", kind: "Layanan", run: () => showExcelMain() });
  for (const t of (xlTabsState.tabs || []))
    out.push({ label: t.name || t.path || "Workbook", kind: "File Excel terbuka", run: () => showExcelMain() });
  for (const f of (xlState.files || []))
    if (f.supported) out.push({ label: f.name || f.rel, kind: "File Excel", run: async () => { await showExcelMain(); xlOpenFile(xlState.wsId, f.rel, null); } });
  const seenChat = new Set();
  for (const n of inboxItems) {
    const key = n.service_id + "|" + n.title;
    if (seenChat.has(key)) continue; seenChat.add(key);
    const s = svcById(n.service_id);
    if (s) out.push({ label: n.title || s.name, kind: "Chat · " + s.name, run: () => switchTo(s) });
  }
  out.push({ label: "WA + Excel berdampingan", kind: "Perintah", run: () => setWaExcelSplit(!waExcelSplit) });
  out.push({ label: "Sembunyikan / tampilkan sidebar", kind: "Perintah", run: () => toggleSidebar() });
  out.push({ label: "Tanya AI tentang Excel aktif", kind: "Perintah", run: () => aiExcelAsk("Analisis file Excel yang sedang terbuka dan beri ringkasan.") });
  out.push({ label: "Pengaturan", kind: "Perintah", run: () => openSettings() });
  const scored = out.map(x => ({ x, i: (x.label + " " + x.kind).toLowerCase().indexOf(q) }))
    .filter(o => !q || o.i >= 0).sort((a, b) => a.i - b.i).slice(0, 30);
  return scored.map(o => o.x);
}
function renderCmd() {
  cmdItems = cmdData(el("cmdInput").value);
  cmdSel = Math.min(cmdSel, Math.max(0, cmdItems.length - 1));
  const box = el("cmdResults"); box.innerHTML = "";
  cmdItems.forEach((it, i) => {
    const b = document.createElement("button");
    b.type = "button"; b.className = "cmdItem" + (i === cmdSel ? " sel" : "");
    b.setAttribute("role", "option");
    const t = document.createElement("span"); t.textContent = it.label;
    const k = document.createElement("small"); k.textContent = it.kind;
    b.append(t, k);
    b.addEventListener("click", () => runCmd(i));
    box.appendChild(b);
  });
  if (!cmdItems.length) box.innerHTML = '<div class="cmdItem">Tidak ditemukan</div>';
}
async function openCmd() {
  if (appLocked) return;
  el("cmdPalette").hidden = false;
  try { await invoke("set_services_parked", { parked: true }); } catch {}
  if (excelMainOpen && typeof xlEmbedHideNow === "function") xlEmbedHideNow();
  el("cmdInput").value = ""; cmdSel = 0; renderCmd();
  el("cmdInput").focus();
}
async function closeCmd() {
  el("cmdPalette").hidden = true;
  if (!appLocked && (!excelMainOpen || waExcelSplitOn())) { try { await invoke("set_services_parked", { parked: false }); } catch {} }
  if (excelMainOpen && typeof xlEmbedSync === "function") xlEmbedSync(false);
}
async function runCmd(i) {
  const it = cmdItems[i]; if (!it) return;
  await closeCmd(); await it.run();
}
el("tabSearchBtn").addEventListener("click", openCmd);
el("cmdInput").addEventListener("input", () => { cmdSel = 0; renderCmd(); });
el("cmdPalette").addEventListener("click", (e) => { if (e.target === el("cmdPalette")) closeCmd(); });
el("cmdInput").addEventListener("keydown", (e) => {
  if (e.key === "ArrowDown") { e.preventDefault(); cmdSel = Math.min(cmdSel + 1, cmdItems.length - 1); renderCmd(); }
  else if (e.key === "ArrowUp") { e.preventDefault(); cmdSel = Math.max(cmdSel - 1, 0); renderCmd(); }
  else if (e.key === "Enter") { e.preventDefault(); runCmd(cmdSel); }
  else if (e.key === "Escape") { e.preventDefault(); closeCmd(); }
});
document.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && (e.key === "k" || e.key === "K")) {
    // Terkunci / sedang mengetik di field chrome: jangan curi
    // Ctrl+K (sama seperti Ctrl+B). Di pane WA/Excel handler ini
    // memang tidak sampai; tombol cari di tab strip jalurnya.
    if (appLocked) return;
    const t = e.target;
    const editable = t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" ||
      t.tagName === "SELECT" || t.isContentEditable);
    if (editable && el("cmdPalette").hidden) return;
    e.preventDefault();
    if (el("cmdPalette").hidden) openCmd(); else closeCmd();
  }
});
// AI baca Excel aktif: baca dulu, ubah hanya dengan izin
// (preview diff + backup + audit + STOP sudah di tool AI).
async function aiExcelAsk(prompt) {
  await openAgentDrawer();
  aiBridgeDraft(prompt + " Baca dulu saja; kalau perlu mengubah sel, minta izin saya dulu dan tampilkan preview perubahannya.");
}
el("xlAiTotalBtn")?.addEventListener("click", () => aiExcelAsk("Hitung total kolom yang sedang aktif di Excel ini dan jelaskan dari sel mana saja."));
el("xlAiAnomaliBtn")?.addEventListener("click", () => aiExcelAsk("Cari data yang aneh atau tidak konsisten di sheet Excel yang sedang terbuka."));
// Preview tema di Pengaturan (klik = langsung terapkan + tersimpan)
const THEME_LABELS = { obsidian: "Gelap", light: "Terang", auto: "Otomatis", jepang: "Jepang anime", "anime-malam": "Anime Malam", cyberpunk: "Cyberpunk", kawaii: "Kawaii Pastel", pastoral: "Pastoral Anime", retro: "Retro Arcade", galaksi: "Galaksi", kopi: "Kopi Kafe", batik: "Batik Modern", hutan: "Hutan", senja: "Senja", glass: "Glass" };
function renderThemePreview() {
  const box = el("themePreview"); if (!box) return;
  box.innerHTML = "";
  for (const t of THEMES) {
    const b = document.createElement("button");
    b.type = "button"; b.className = "themeCard" + (t === theme ? " sel" : "");
    b.setAttribute("aria-pressed", t === theme ? "true" : "false");
    const sw = document.createElement("div"); sw.className = "themeSwatch " + t;
    const lb = document.createElement("div"); lb.textContent = THEME_LABELS[t];
    b.append(sw, lb);
    b.addEventListener("click", () => {
      theme = t; localStorage.setItem("lokana.theme", theme); scheduleConfigSave();
      el("themeSel").value = theme; applyTheme(); renderThemePreview();
    });
    box.appendChild(b);
  }
}
renderThemePreview();
renderTabs();
