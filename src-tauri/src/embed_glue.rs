// Lokana: rect glue for the real Microsoft Excel window.
//
// HANG/BERAT AUDIT (v0.3.12, screenshot Papah 19 Dec: Excel
// Not Responding, blank, ribbon hilang): idle path lama
// menjalankan glue()+diag penuh 8,33x/dtk (monitor 120ms) +
// 2,22x/dtk (frontend interval 450ms invoke resize force),
// EnumChildWindows ~25x/dtk, dan bila rect tidak pernah fit
// persis, SetWindowPos+FRAMECHANGED sampai ~13x/dtk tanpa
// henti (force frontend melewati backoff monitor). Glue juga
// menyentuh jendela Excel yang hung (SetWindowPos/style =
// pesan sinkron ke thread Excel) sambil memegang lock state,
// dan COM PowerShell output tanpa timeout. Fix di
// file ini + workspace.rs + ui/main.js: dedupe geometry
// >1px, monitor adaptif, watchdog maks 2 attempt backoff
// 4s->20s, circuit breaker IsHungAppWindow (glue/watchdog
// berhenti menyentuh Excel hung), COM timeout+kill. Belum
// terbukti di PC Papah; CI tidak punya Excel berlisensi.
//
// MODEL KOLAPS RIBBON — SKENARIO TERPISAH (veto corrector
// PR #29, jangan dicampur jadi satu akar):
// A. Caption-strip: Office menggambar caption+QAT+tab ribbon
//    di strip non-client yang hanya ada selama WS_CAPTION
//    dipertahankan; mencabut caption mengkolapskan strip itu
//    (bukti PC Papah v0.3.9/v0.3.10, langsung Name Box).
// B. SW_HIDE/show: menyembunyikan XLMAIN lalu menampilkannya
//    lagi mengkolapskan host ribbon saat kembali (bukti
//    sejenis VirtuaWin + regresi switch WA->Excel v0.3.16),
//    walau caption utuh.
// C. Reparent child lintas proses: risiko crash/input/fokus
//    tersendiri, hanya PC Papah yang membuktikan.
// Memperbaiki B (move-hide) TIDAK memberi izin melakukan A
// (strip caption): child-embed wajib menghindari A dan B
// sekaligus — caption+QAT dipertahankan di dalam child,
// switch memakai move-hide. Harness dummy memodelkan A dan
// B secara terpisah dan gagal bila glue memicu salah satu;
// itu konsistensi model, BUKAN bukti ribbon Excel asli.
//
// FREE-NATIVE (arsitektur baru, belum terbukti di PC Papah):
// COM ribbon sehat (Height~178 Visible True HideRibbon False)
// tapi child MsoCommandBar h=0 = layout docking atas kolaps,
// bukan HideRibbon/minimize/DWM/DPI. Deviasi bersama kedua tab:
// owner transfer GWLP_HWNDPARENT post-create, strip max/min
// state+box live, SW_HIDE inactive, show NOACTIVATE, WindowState
// paksa, reassert window hidden. Default sekarang free native:
// Excel top-level TANPA owner/parent transfer, TANPA strip
// style/exstyle, hanya rect position-sync intent/geometri,
// settled idle zero-touch. Legacy owned hanya fallback eksplisit
// LOKANA_EXCEL_NO_OWNER=0. Lihat docs/REVIEW-free-native-ribbon.md.
//
// RIBBON + READ-ONLY + KEDIP (sesudah v0.3.11, belum terbukti
// di PC Papah): frame caption kembali di v0.3.10 tapi host
// MsoCommandBar tetap h=0. Deviasi glue dari native yang belum
// pernah A/B — cabut WS_POPUP, strip WS_EX_APPWINDOW, DWM
// corner donotround — dihapus: style native dipertahankan
// persis (termasuk WS_POPUP), hanya maximize/minimize
// (state + box) yang dicabut supaya pane tidak ditinggalkan.
// Owner + SWP_NOACTIVATE dipertahankan karena fungsional
// (hide/minimize/z-order/fokus), aktivasi Excel sekali saat
// open. Diag kini memuat PID + jumlah proses EXCEL.EXE,
// orig_style, glueFight. Lihat
// docs/REVIEW-ribbon-readonly-kedip.md.
//
// v0.3.11 RIBBON STILL 0 (Papah's PC v0.3.10: Excel title bar
// VISIBLE, then straight to Name Box, no File/Home/Insert, sheet
// tabs visible): caption restore worked, so v0.3.10's root cause
// was necessary but NOT sufficient. Title bar present + tabs
// absent = ribbon host height 0 / Visible=false / HideRibbon /
// auto-hide display option, not geometry, not minimized (tabs
// would remain), not Protected View or Read-Only (ribbon + tabs
// remain there). Why v0.3.10 restore missed it: (1) SHOW.TOOLBAR
// + Visible were GATED on COM Height<40 — Height is the logical
// command-bar height, not the measured MsoCommandBar child rect,
// so a nominal Height (or a throwing probe) skipped restore
// exactly when the child rect was 0; (2) the one-shot post-glue
// reassert used GetActiveObject, which returns the OLDEST ROT
// instance, not necessarily the glued one, and a mismatch was
// only noted while restore hit the wrong instance; (3) the
// monitor only rect-glued, never re-checked ribbon health after
// resize/panel/switch, and fit could certify OK over ribbon 0.
// Fix: ungated restore + settle re-probe (workspace.rs COM),
// correct-instance reassert via EXCEL7 native OM, ribbon
// watchdog in the monitor, verdict from the TOP MsoCommandBar
// child (h>=100, visible, wide), fit unverified while ribbon 0,
// orig_style/deviation/fight inventory in diag. Still NOT
// proven on Papah's PC; CI has no licensed Excel.
//
// v0.3.10 RIBBON ROOT CAUSE (Papah's PC v0.3.9: topbar Lokana,
// lalu langsung Name Box E14/formula bar, File/Home/Insert TIDAK
// ADA): glue STRIPPED WS_CAPTION|WS_THICKFRAME|WS_SYSMENU|min/max
// boxes and added WS_POPUP. Office draws caption + ribbon tabs +
// ribbon body in the extended NON-CLIENT frame that only exists
// while the window keeps its caption frame; removing WS_CAPTION
// collapses that NC strip entirely, so the client (Name Box)
// starts at the window top and there is no ribbon left to
// position. v0.3.8's top-inset fix was correct geometry for a
// ribbon that the style strip had already deleted, and the COM
// un-minimize ran BEFORE the strip. The harness dummy hid this:
// its WM_NCCALCSIZE added the 96px NC strip unconditionally,
// even after the strip, modelling the opposite of Office.
// Fix: the Excel frame stays INTACT (glued_style keeps/restores
// WS_CAPTION|WS_THICKFRAME|WS_SYSMENU|min/max boxes, clears
// WS_POPUP|WS_CHILD|WS_MAXIMIZE|WS_MINIMIZE state), DWM bounds
// (title bar + tabs + ribbon + client) land flush on the pane,
// and a window stripped by v0.3.9 gets its caption restored by
// the next glue tick. Trade-off, deliberate: Excel's own title
// bar + min/max/close show at the pane top, exactly like Excel
// asli; hiding it by offset would need separating caption from
// ribbon tabs inside one NC strip, which no API measures, and
// guessing that offset is what cut the ribbon in v0.3.7.
//
// v0.3.8 RIBBON FIX (Papah's PC: menu/ribbon hilang terpotong,
// langsung Name Box): Office draws caption + ribbon tabs + ribbon
// body in the NON-CLIENT area above the client rect (the client
// top is the Name Box / formula bar). v0.3.7 visible_bounds
// intersected DWM bounds with the client rect and compensated
// the resulting TOP inset, which pushed the whole Excel window
// UP by that inset so the client top sat flush on the pane and
// the caption/ribbon strip landed above the pane, hidden under
// Lokana's topbar. Fix: visible bounds are the DWM extended
// frame bounds ONLY (every visible pixel incl. ribbon), the
// client rect is diagnostics-only (client_top_inset), and
// compensation NEVER touches the top inset
// (compensation_insets forces t=0) so the window top always
// lands exactly on the pane top with the full ribbon inside.
//
// This module is the ONE production path that positions the glued
// Excel window, extracted from workspace.rs so the Windows CI
// harness (src-tauri/tests/embed_glue_harness.rs) drives the exact
// same code against a dummy window that imitates Excel's frame.
// No duplicated rect logic in tests.
//
// Audit findings fixed here (v0.3.6 -> v0.3.7):
// 1. Edge rounding: v0.3.6 rounded x and w separately, so the
//    right/bottom edge could land 1px short of (or past) the pane
//    edge at fractional CSS viewports (125%/150% DPI). Now the
//    left/right and top/bottom EDGES are rounded and w/h derived,
//    so a closed drawer ends flush with the owner client edge.
// 2. Invisible-border compensation: v0.3.6 iterated SetWindowPos
//    and trusted DWM extended frame bounds read back immediately,
//    which can be one composition frame stale; a stale read makes
//    the cumulative delta over-correct. Now compensation uses the
//    insets measured BEFORE the move (visible vs window rect,
//    sanity-clamped to 0..=64px per side) in a single
//    SetWindowPos, then verifies. A correction retry only runs
//    when the re-measured insets are still plausible; otherwise
//    the 120ms monitor tick re-glues from settled bounds.
// 3. No 200px floor on the logical pane: on a narrow window the
//    floor made Excel overlap the drawer instead of fitting the
//    remaining pane. Excel's own minimum tracking size may still
//    clamp; the diagnostics then show target != sesudah honestly.
// 4. Iterasi 2 (veto korektor B3): anti-churn memory is only
//    trusted when fit was achieved or a minimum-size clamp was
//    VERIFIED (stable window rect across a confirming attempt,
//    miss fully explained by the clamp). Any other miss (stale
//    inset, rejected SetWindowPos, Excel shifting itself) is
//    retried on a backoff schedule, never locked permanently;
//    a verified clamp is rechecked slowly in case it clears.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct EmbedRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    #[serde(default)]
    pub vw: f64,
    #[serde(default)]
    pub vh: f64,
    // v0.3.6: backend computes the pane itself (same geometry as
    // the WA service pane: sidebar 76, topbar 44, minus the
    // occupied right drawer strip). JS x/y/w/h are diagnostics.
    #[serde(default)]
    pub drawer_w: f64,
    #[serde(default)]
    pub hide_sidebar: bool,
    #[serde(default)]
    pub hide_header: bool,
    // Multi-workbook: tinggi tab bar Lokana (CSS px) yang
    // TERLIHAT di atas pane Excel. Pane Excel mulai DI BAWAH
    // tab bar, jadi tab tidak pernah menutup title/ribbon/
    // formula bar Excel; rect embed memuat ketiganya utuh.
    #[serde(default)]
    pub tab_h: f64,
    // Split WA+Excel: tepi kiri pane Excel (CSS px). 0 = pane
    // penuh mulai sesudah sidebar seperti biasa.
    #[serde(default)]
    pub pane_left: f64,
}

/// Physical pane target plus the logical pane and mapping that
/// produced it (for Detail teknis diagnostics).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneTarget {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub lx: f64,
    pub ly: f64,
    pub lw: f64,
    pub lh: f64,
    pub sx: f64,
    pub sy: f64,
}

/// Sidebar width when shown; 0 while hidden (hide_sidebar).
/// Same 208 as SIDEBAR_W in lib.rs and sidebarW() in the UI.
pub const SIDEBAR_W: f64 = 208.0;

/// Pure rect math: logical WA service pane (sidebar 208/0, topbar 44,
/// minus the occupied drawer strip) mapped to physical pixels by
/// owner-client / CSS-viewport scale, edges rounded so the pane
/// ends flush with the client right/bottom edge.
pub fn pane_target(
    rect: &EmbedRect,
    origin_x: i32,
    origin_y: i32,
    client_w: i32,
    client_h: i32,
) -> PaneTarget {
    let fallback = if rect.scale > 0.0 { rect.scale } else { 1.0 };
    let sx = if client_w > 0 && rect.vw > 0.0 {
        client_w as f64 / rect.vw
    } else {
        fallback
    };
    let sy = if client_h > 0 && rect.vh > 0.0 {
        client_h as f64 / rect.vh
    } else {
        fallback
    };
    let base_lx = if rect.hide_sidebar { 0.0 } else { SIDEBAR_W };
    let lx = if rect.pane_left > base_lx { rect.pane_left } else { base_lx };
    // Tab bar workbook Lokana duduk di antara topbar Lokana
    // dan jendela Excel: pane Excel digeser turun sebesar
    // tab_h (clamp 0..=80 supaya rect rusak tidak menelan
    // pane), tinggi pane berkurang sama besar. Ribbon Excel
    // tetap utuh di dalam rect embed, di bawah tab bar.
    let tab_h = rect.tab_h.clamp(0.0, 80.0);
    let ly = (if rect.hide_header { 0.0 } else { 80.0 }) + tab_h; // 44 topbar + 36 tab layanan
    let drawer = rect.drawer_w.max(0.0);
    let lw = if rect.vw > 0.0 {
        (rect.vw - lx - drawer).max(1.0)
    } else {
        rect.w.max(1.0)
    };
    let lh = if rect.vh > 0.0 {
        (rect.vh - ly).max(1.0)
    } else {
        (rect.h - tab_h).max(1.0)
    };
    let left = origin_x + (lx * sx).round() as i32;
    let right = origin_x + ((lx + lw) * sx).round() as i32;
    let top = origin_y + (ly * sy).round() as i32;
    let bottom = origin_y + ((ly + lh) * sy).round() as i32;
    PaneTarget {
        x: left,
        y: top,
        w: (right - left).max(1),
        h: (bottom - top).max(1),
        lx,
        ly,
        lw,
        lh,
        sx,
        sy,
    }
}

/// Invisible-frame insets: how far the VISIBLE bounds sit inside
/// the window rect on each side (l, t, r, b). Returns None when
/// any inset is implausible (negative or > 64px), which is how a
/// stale DWM read after a move presents; callers must not
/// compensate from implausible insets.
pub fn frame_insets(
    win: (i32, i32, i32, i32),
    vis: (i32, i32, i32, i32),
) -> Option<(i32, i32, i32, i32)> {
    let l = vis.0 - win.0;
    let t = vis.1 - win.1;
    let r = win.2 - vis.2;
    let b = win.3 - vis.3;
    if [l, t, r, b].iter().all(|v| (0..=64).contains(v)) {
        Some((l, t, r, b))
    } else {
        None
    }
}

/// Insets that may be compensated by overshooting the window
/// rect: left/right/bottom invisible resize border only. The
/// TOP inset is forced to 0 (v0.3.8): Excel's caption+ribbon
/// live in the non-client strip above the client rect, so
/// compensating a top inset pushes the ribbon above the pane
/// (menu terpotong, langsung Name Box). Window top must land
/// exactly on the pane top.
pub fn compensation_insets(insets: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    (insets.0, 0, insets.2, insets.3)
}

// Win32 style bits (values fixed by the API; kept as plain
// constants so glued_style is unit-testable off Windows).
pub const WS_POPUP_BIT: isize = 0x8000_0000u32 as i32 as isize;
pub const WS_CHILD_BIT: isize = 0x4000_0000;
pub const WS_MINIMIZE_BIT: isize = 0x2000_0000;
pub const WS_MAXIMIZE_BIT: isize = 0x0100_0000;
pub const WS_CAPTION_BIT: isize = 0x00C0_0000;
pub const WS_SYSMENU_BIT: isize = 0x0008_0000;
pub const WS_THICKFRAME_BIT: isize = 0x0004_0000;
pub const WS_MINIMIZEBOX_BIT: isize = 0x0002_0000;
pub const WS_MAXIMIZEBOX_BIT: isize = 0x0001_0000;

pub const WS_VISIBLE_BIT: isize = 0x1000_0000;

/// Style for glued Excel: native frame dipertahankan PERSIS,
/// termasuk WS_POPUP bila Excel memilikinya. Satu-satunya
/// cabutan: maximize/minimize state + box, supaya Excel tidak
/// meninggalkan pane. Caption/thickframe/sysmenu/popup dan
/// bit lain tidak ditambah, tidak dicabut — deviasi v0.3.10
/// (cabut WS_POPUP, paksa caption) belum pernah A/B terhadap
/// host ribbon h=0, jadi dihapus sebagai variabel.
///
/// Satu pengecualian sempit: sisa strip versi lama (orig
/// native punya caption, cur kehilangan caption) dipulihkan
/// dari orig, karena itu kerusakan Lokana sendiri, bukan
/// pilihan Excel. WS_VISIBLE selalu dari cur (show/hide
/// dikendalikan SWP_SHOWWINDOW/HIDEWINDOW, bukan style).
pub fn glued_style(cur: isize, orig: isize) -> isize {
    let stripped_leftover =
        orig != 0 && orig & WS_CAPTION_BIT != 0 && cur & WS_CAPTION_BIT == 0;
    let base = if stripped_leftover { orig } else { cur };
    (base
        & !(WS_MAXIMIZE_BIT
            | WS_MINIMIZE_BIT
            | WS_MAXIMIZEBOX_BIT
            | WS_MINIMIZEBOX_BIT
            | WS_VISIBLE_BIT))
        | (cur & WS_VISIBLE_BIT)
}

/// Screenshot-able ribbon verdict from the measured NC strip
/// (client_top_inset = caption+tabs+ribbon height above the
/// Name Box). Full ribbon measures roughly 100-150px, tabs-only
/// (minimized) roughly 60px, caption alone roughly 31px, and a
/// collapsed NC (v0.3.9 caption strip) ~0px. Below 40px there
/// are not even ribbon tabs: say so loudly in Detail teknis
/// instead of reporting a green fit over a missing ribbon.
pub fn ribbon_verdict(client_top_inset: Option<i32>, caption: bool) -> String {
    match client_top_inset {
        Some(v) if v >= 40 => format!(
            "ribbon: strip NC {v}px di dalam pane (caption+tab+ribbon di atas Name Box, caption={})",
            if caption { "ada" } else { "TIDAK ADA" }
        ),
        Some(v) => format!(
            "ribbon: HILANG? strip NC hanya {v}px (caption={}) — tab File/Home/Insert tidak muat di strip sekecil ini; kirim screenshot Detail teknis ini",
            if caption { "ada" } else { "TIDAK ADA" }
        ),
        None => "ribbon: strip NC tidak terbaca — kirim screenshot Detail teknis ini".to_string(),
    }
}

/// v0.3.11 verdict source of truth (corrector veto): the TOP
/// MsoCommandBar child rect, NOT client_top_inset (diag only)
/// and NOT COM Height (logical, can read nominal while the host
/// child is 0). Full ribbon: h>=100, visible, at least half the
/// window wide. 40..100 = tabs-only/single-line (belum penuh),
/// <40 or invisible or absent = HILANG.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RibbonHealth {
    Full,
    BelumPenuh,
    Hilang,
}

pub fn ribbon_health(top_mso: Option<(i32, i32, bool)>, win_w: i32) -> RibbonHealth {
    // top_mso = (height, width, visible) of the topmost
    // MsoCommandBar child (status bar is also MsoCommandBar,
    // at the bottom — caller picks the topmost).
    match top_mso {
        Some((h, w, true)) if h >= 100 && w * 2 >= win_w.max(1) => RibbonHealth::Full,
        Some((h, _, true)) if h >= 40 => RibbonHealth::BelumPenuh,
        _ => RibbonHealth::Hilang,
    }
}

pub fn ribbon_health_line(health: RibbonHealth, top_mso: Option<(i32, i32, bool)>) -> String {
    let (h, w, vis) = top_mso
        .map(|(h, w, v)| (h.to_string(), w.to_string(), (v as u8).to_string()))
        .unwrap_or_else(|| ("absent".into(), "absent".into(), "0".into()));
    match health {
        RibbonHealth::Full => format!(
            "RIBBON: OK penuh (MsoCommandBar atas h={h} w={w} vis={vis}, syarat h>=100 vis lebar)"
        ),
        RibbonHealth::BelumPenuh => format!(
            "RIBBON: BELUM PENUH (MsoCommandBar atas h={h} w={w} vis={vis}; tabs-only/single-line/minimized, syarat penuh h>=100)"
        ),
        RibbonHealth::Hilang => format!(
            "RIBBON: HILANG (MsoCommandBar atas h={h} w={w} vis={vis}; tab File/Home/Insert tidak ada — kirim screenshot Detail teknis ini)"
        ),
    }
}

/// Fit verdict (veto): rect landing exactly on the pane does NOT
/// verify fit while the ribbon host is 0 — v0.3.10 certified
/// "fit OK" over a missing ribbon and anti-churn locked it.
pub fn fit_verdict(rect_fits: bool, health: RibbonHealth) -> &'static str {
    match (rect_fits, health) {
        (true, RibbonHealth::Full) => "fit: OK persis pane + ribbon penuh",
        (true, _) => "fit: TIDAK TERVERIFIKASI (rect persis pane tapi ribbon belum penuh/hilang)",
        (false, _) => "fit: TIDAK BISA FIT",
    }
}

/// Ribbon watchdog decision (pure, unit-tested): reassert COM
/// restore while the ribbon is not full, throttled, capped per
/// open/visible-transition so a user-chosen tabs-only ribbon is
/// not fought forever.
pub const RIBBON_REASSERT_COOLDOWN_MS: u64 = 15_000;
/// Maks 2 attempt per open/transisi visible (audit hang
/// v0.3.12): restore COM berulang ke Excel yang lambat/hung
/// adalah beban layout + risiko lock, bukan pemulihan.
/// Sesudah 2x gagal: diam + diag, user coba lagi manual.
pub const RIBBON_REASSERT_MAX: u32 = 2;
/// Backoff eksponensial watchdog: attempt ke-0 sesudah 15s,
/// attempt ke-1 sesudah +30s, sesudah itu tidak due lagi.
pub fn ribbon_backoff_ms(attempts: u32) -> Option<u64> {
    match attempts {
        0 => Some(RIBBON_REASSERT_COOLDOWN_MS),
        1 => Some(30_000),
        _ => None,
    }
}
pub fn ribbon_reassert_due(
    health: RibbonHealth,
    attempts: u32,
    last_ms: u64,
    now_ms: u64,
) -> bool {
    health != RibbonHealth::Full
        && ribbon_backoff_ms(attempts)
            .map(|wait| now_ms.saturating_sub(last_ms) >= wait)
            .unwrap_or(false)
}

/// Circuit breaker Excel hung (murni): 2 deteksi hung
/// beruntun = berhenti menyentuh Excel (glue/watchdog/COM)
/// sampai ia responsif lagi / open berikutnya. Satu deteksi
/// bisa Excel sibuk hitung/modal sesaat.
pub const HUNG_CIRCUIT_THRESHOLD: u32 = 2;
pub fn hung_circuit_open(consecutive_hung: u32) -> bool {
    consecutive_hung >= HUNG_CIRCUIT_THRESHOLD
}

/// Geometry berubah berarti (murni): ada tepi bergerak >1px.
/// Perubahan <=1px (rounding DPI/frontend interval) tidak
/// boleh memicu invoke/glue/SetWindowPos baru.
pub fn geometry_changed(prev: (i32, i32, i32, i32), next: (i32, i32, i32, i32)) -> bool {
    (prev.0 - next.0).abs() > 1
        || (prev.1 - next.1).abs() > 1
        || (prev.2 - next.2).abs() > 1
        || (prev.3 - next.3).abs() > 1
}

/// EmbedRect berubah berarti (murni, dedupe apply_resize):
/// field geometri/viewport bergerak >1 (logis), flag chrome
/// berubah, atau scale berubah nyata.
pub fn embed_rect_changed(prev: &EmbedRect, next: &EmbedRect) -> bool {
    prev.hide_sidebar != next.hide_sidebar
        || prev.hide_header != next.hide_header
        || (prev.tab_h - next.tab_h).abs() > 0.5
        || (prev.scale - next.scale).abs() > 0.001
        || geometry_changed(
            (prev.x.round() as i32, prev.y.round() as i32, prev.w.round() as i32, prev.h.round() as i32),
            (next.x.round() as i32, next.y.round() as i32, next.w.round() as i32, next.h.round() as i32),
        )
        || (prev.vw - next.vw).abs() > 1.0
        || (prev.vh - next.vh).abs() > 1.0
        || (prev.drawer_w - next.drawer_w).abs() > 1.0
        || (prev.pane_left - next.pane_left).abs() > 1.0
}

/// Interval monitor adaptif (murni, veto ronde 2): 120ms saat
/// belum stabil (open/resize/recovery), 1000ms sesudah stabil
/// eksplisit (settled teramati, bukan substring diag; 500ms
/// lama = 2/dtk dan melanggar maks 1/dtk), 2000ms saat
/// circuit hung terbuka (jangan ganggu Excel).
pub fn monitor_sleep_ms(stable: bool, hung_circuit: bool) -> u64 {
    if hung_circuit {
        2000
    } else if stable {
        1000
    } else {
        120
    }
}

/// Diag penuh (EnumChildWindows + EnumWindows dialog + DPI)
/// maks 1/dtk (veto ronde 2): tick glue lebih rapat memakai
/// diag murah dari bacaan rect/style saja, tanpa enumerasi.
pub fn full_diag_due(last_full_ms: Option<u64>, now_ms: u64) -> bool {
    last_full_ms.map(|t| now_ms.saturating_sub(t) >= 1000).unwrap_or(true)
}
/// Probe watchdog dialog modal (veto ronde 3 blocker 4):
/// ribbon_health_of (EnumChildWindows) + excel_dialogs
/// (EnumWindows) maks 1/dtk. Lama tick monitor 120ms
/// meng-enumerasi 8,3/dtk tanpa throttle selama dialog
/// modal terbuka (jalur dialog tidak memperbarui
/// LAST_MS/attempts, jadi due terus tiap tick).
pub fn watchdog_probe_due(last_probe_ms: Option<u64>, now_ms: u64) -> bool {
    full_diag_due(last_probe_ms, now_ms)
}

/// Satu monitor per hwnd (veto ronde 2): hwnd yang sudah
/// punya monitor tidak di-spawn lagi; hwnd dipakai ulang
/// Excel baru dilayani monitor lama yang membaca state
/// terbaru, bukan dua monitor balapan glue/diag.
pub fn monitor_spawn_decision(already_registered: bool) -> bool {
    !already_registered
}

/// Lock poison-recovery (veto ronde 2): thread yang panic
/// sambil memegang lock tidak boleh membuat semua lock
/// berikutnya panic selamanya (unwrap). Ambil isi mutex
/// dari PoisonError; data counter/state tetap dipakai.
pub fn lock_recover<'a, T>(
    m: &'a std::sync::Mutex<T>,
) -> std::sync::MutexGuard<'a, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Guard RAII untuk flag inflight (veto ronde 2): Drop
/// selalu melepas flag, termasuk saat thread panic
/// (unwind), jadi inflight tidak nyangkut permanen.
pub struct BoolGuard<'a>(pub &'a std::sync::atomic::AtomicBool);
impl Drop for BoolGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Churn jendela geser 60 detik (veto ronde 2): laju per
/// menit = jumlah event dalam 60dtk terakhir, BUKAN total
/// kumulatif dibagi umur (yang menyembunyikan churn baru
/// sesudah idle lama dan melebihkan churn lama).
pub fn churn_window_count(events_ms: &[u64], now_ms: u64) -> u32 {
    events_ms
        .iter()
        .filter(|&&t| now_ms.saturating_sub(t) < 60_000)
        .count() as u32
}

/// Fight gate (veto ronde 2 blocker 1): SEMUA sentuhan
/// koreksi target sama — rect, style, owner, zoomed,
/// visibility — masuk token bucket yang sama. Lama style/
/// owner/vis berubah membuat skip gugur sehingga Excel yang
/// mengembalikan max/min/owner tiap tick diglue 8,3->2/dtk
/// selamanya dan fails reset tiap landed_fit sehingga
/// circuit tidak pernah engage. Sekarang: revert terdeteksi
/// (keadaan benar teramati -> salah lagi pada target/show
/// sama) dihitung episode; koreksi revert pertama jalan,
/// berikutnya maks 1 per 2dtk; revert ke-3 beruntun =
/// circuit 30dtk berhenti menyentuh + diag "Excel melawan".
/// Geometri baru (resize/drag user) bukan retry dan jalan
/// segera, KECUALI circuit fight sedang terbuka. Transisi
/// hide DAN show/open intent user (veto ronde 3 blocker 1)
/// dikecualikan circuit SATU sentuhan seperti hide: Excel
/// yang melawan lalu user pindah layanan/modal dan kembali
/// tidak boleh terkunci tak terlihat sampai circuit 30dtk
/// habis. Circuit + reverts TIDAK direset oleh sentuhan
/// show itu; koreksi berikutnya tetap kena bucket/circuit.
/// Recheck clamp minimum terverifikasi BUKAN episode
/// revert: rect memang tidak pernah persis pane, dan
/// note_settled menandai clamp-settled teramati ok, jadi
/// menghitung recheck 5dtk sebagai revert membuat 3 siklus
/// clamp = circuit + diag salah tuduh "Excel melawan"
/// selamanya di pane sempit.
/// Reverts hanya reset sesudah stabil teramati >=5dtk
/// (fight_reset_due), bukan oleh landed_fit sesaat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FightDecision {
    Settled,
    Allow,
    SkipBackoff { wait_ms: u64 },
    SkipCircuit { wait_ms: u64 },
}
#[derive(Clone, Copy, Debug)]
pub struct FightInput {
    pub has_memory: bool,
    pub same_target: bool,
    pub same_show: bool,
    pub needs_touch: bool,
    pub hide_transition: bool,
    /// Transisi hidden->visible intent user (show/open):
    /// satu sentuhan dikecualikan circuit, circuit tetap.
    pub show_transition: bool,
    /// Recheck clamp minimum terverifikasi (rect mismatch
    /// hanya karena minimum Excel, style/owner/vis ok):
    /// bukan episode revert.
    pub verified_clamp_recheck: bool,
    /// Sisa tunggu recheck clamp terverifikasi (ms), bila ada.
    pub verified_clamp_wait_ms: Option<u64>,
    pub last_observed_ok: bool,
    pub reverts: u32,
    pub now_ms: u64,
    pub next_retry_ms: u64,
    pub circuit_until_ms: u64,
}
pub const FIGHT_CIRCUIT_MS: u64 = 30_000;
pub const FIGHT_REVERT_LIMIT: u32 = 3;
pub fn fight_gate(i: &FightInput) -> (FightDecision, u32, u64) {
    if !i.needs_touch {
        return (FightDecision::Settled, i.reverts, i.circuit_until_ms);
    }
    if i.hide_transition || i.show_transition {
        // Satu sentuhan transisi user; reverts/circuit
        // dipertahankan apa adanya untuk koreksi berikut.
        return (FightDecision::Allow, i.reverts, i.circuit_until_ms);
    }
    if let Some(wait) = i.verified_clamp_wait_ms {
        if wait > 0 {
            return (FightDecision::SkipBackoff { wait_ms: wait }, i.reverts, i.circuit_until_ms);
        }
    }
    let episode = i.has_memory && i.same_target && i.same_show
        && i.last_observed_ok && !i.verified_clamp_recheck;
    let reverts = i.reverts + episode as u32;
    if episode && reverts >= FIGHT_REVERT_LIMIT {
        return (
            FightDecision::SkipCircuit { wait_ms: FIGHT_CIRCUIT_MS },
            reverts,
            i.now_ms + FIGHT_CIRCUIT_MS,
        );
    }
    if i.circuit_until_ms > i.now_ms {
        return (
            FightDecision::SkipCircuit { wait_ms: i.circuit_until_ms - i.now_ms },
            reverts,
            i.circuit_until_ms,
        );
    }
    if !i.has_memory || !i.same_target || !i.same_show {
        return (FightDecision::Allow, reverts, 0);
    }
    if i.now_ms < i.next_retry_ms {
        return (
            FightDecision::SkipBackoff { wait_ms: i.next_retry_ms - i.now_ms },
            reverts,
            0,
        );
    }
    (FightDecision::Allow, reverts, 0)
}
/// Reverts/fails fight hanya reset sesudah keadaan settled
/// teramati terus-menerus >=5dtk. Settled sesaat sesudah
/// koreksi (Excel belum sempat revert) tidak mereset.
/// Reverts sesudah landing sukses: target/show BARU yang
/// landing bersih membuktikan Excel tidak melawan
/// konfigurasi itu, hitungan fight lama tidak dibawa.
/// Target sama tetap mempertahankan reverts (landed_fit
/// sesaat bukan bukti berhenti melawan).
pub fn reverts_after_success(reverts: u32, same_target: bool, same_show: bool) -> u32 {
    if same_target && same_show { reverts } else { 0 }
}
pub fn fight_reset_due(settled_since_ms: Option<u64>, now_ms: u64) -> bool {
    settled_since_ms
        .map(|t| now_ms.saturating_sub(t) >= 5_000)
        .unwrap_or(false)
}

/// Recovery watchdog hung (veto ronde 2 blocker 8): hung
/// circuit bukan BERHENTI permanen. Sesudah cooldown, bila
/// Excel responsif lagi watchdog hidup lagi TANPA reset
/// budget attempts (show/open tetap satu-satunya reset
/// budget); bila masih hung, cooldown diperpanjang.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HungRecovery {
    NotStopped,
    WaitCooldown,
    Recovered,
    ExtendCooldown,
}
pub const HUNG_RECOVERY_COOLDOWN_MS: u64 = 30_000;
pub fn hung_recovery_decision(
    hung_stopped: bool,
    recover_after_ms: u64,
    now_ms: u64,
    is_hung_now: bool,
) -> HungRecovery {
    if !hung_stopped {
        return HungRecovery::NotStopped;
    }
    if now_ms < recover_after_ms {
        return HungRecovery::WaitCooldown;
    }
    if is_hung_now {
        HungRecovery::ExtendCooldown
    } else {
        HungRecovery::Recovered
    }
}

/// RPC rejected (veto ronde 2 blocker 8): Excel menolak
/// panggilan COM (modal/dialog/sibuk, RPC_E_CALL_REJECTED
/// 0x80010001 = -2147418111). Attempt berikutnya menembak
/// COM yang sama hanya memperparah; watchdog berhenti/
/// backoff panjang + diag jujur.
pub fn com_rpc_rejected(result: &str) -> bool {
    result.contains("0x80010001")
        || result.contains("-2147418111")
        || result.contains("RPC_E_CALL_REJECTED")
        || result.to_lowercase().contains("call was rejected by callee")
        || result.to_lowercase().contains("panggilan ditolak")
}

/// Alasan watchdog berhenti spawn (murni): timeout, RPC
/// rejected, atau COM sehat tapi child tetap 0.
pub fn watchdog_stop_reason(
    result: &str,
    health: RibbonHealth,
) -> Option<&'static str> {
    if result.contains("COM Excel timeout") {
        Some("COM timeout (Excel hung/dialog)")
    } else if com_rpc_rejected(result) {
        Some("RPC_E_CALL_REJECTED (Excel menolak panggilan COM)")
    } else if watchdog_should_stop(result, health) {
        Some("COM ribbon sehat tapi child MsoCommandBar tetap h=0")
    } else {
        None
    }
}

/// Cache DLL Oleacc (veto ronde 2 blocker 6): nama file
/// membawa hash konten sumber, compile ke file temp unik
/// lalu rename, load gagal = hapus + compile ulang SEKALI.
/// DLL parsial/stale/pre-plant dengan nama prediktabel lama
/// tidak pernah dimuat buta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DllCacheAction {
    Load,
    CompileTempRenameThenLoad,
    DeleteRecompileOnceThenLoad,
    GiveUpFallback,
}
pub fn dll_cache_decision(
    exists: bool,
    load_ok: Option<bool>,
    already_recompiled: bool,
) -> DllCacheAction {
    match (exists, load_ok, already_recompiled) {
        (false, _, _) => DllCacheAction::CompileTempRenameThenLoad,
        (true, None, _) => DllCacheAction::Load,
        (true, Some(true), _) => DllCacheAction::Load,
        (true, Some(false), false) => DllCacheAction::DeleteRecompileOnceThenLoad,
        (true, Some(false), true) => DllCacheAction::GiveUpFallback,
    }
}
pub fn oleacc_dll_name(content_hash_hex: &str) -> String {
    let short: String = content_hash_hex.chars().take(16).collect();
    format!("LokanaOleacc-{short}.dll")
}


/// Token bucket retry glue target sama (murni, veto
/// korektor): retry SetWindowPos untuk target yang sama
/// maks 1 per 2 detik; 3 gagal beruntun = circuit breaker
/// 30 detik tanpa menyentuh Excel. Perubahan geometri
/// baru (force dari resize user) bukan retry dan tidak
/// kena token ini, tapi tetap maks 1-2 SetWindowPos.
pub fn glue_retry_wait_ms(consecutive_fails: u32) -> u64 {
    if consecutive_fails >= 3 {
        30_000
    } else {
        2_000
    }
}

/// Free-native style (murni): style Excel native PERSIS,
/// termasuk max/min box DAN state maximize/minimize — tidak
/// ada strip style sama sekali. Satu-satunya perbaikan:
/// sisa strip Lokana versi lama dipulihkan, karena itu
/// kerusakan Lokana sendiri. Dua tanda tangan strip lama:
/// (a) orig punya caption, cur kehilangan caption -> basis
/// orig; (b) caption ada tapi max/min box hilang (strip
/// legacy hanya mencabut box+state, caption utuh) dan
/// (c) caption hilang di cur DAN orig (orig tertangkap
/// sesudah strip, mis. adopsi orphan pasca-crash/upgrade:
/// fresh_orig = style ter-strip) -> frame overlapped
/// native dipulihkan (caption/thickframe/sysmenu/box,
/// popup strip dicabut). XLMAIN native selalu punya
/// caption+box; tanpa pemulihan (b)/(c) window adopsi
/// tetap ter-strip selamanya dan settled mengunci-nya.
/// WS_VISIBLE selalu dari cur. Un-maximize untuk
/// position-sync TIDAK lewat style: glue memakai
/// SW_RESTORE sekali pada intent eksplisit (open/klik
/// tab), dan maximize oleh user sesudah settled =
/// detached, tidak dilawan (lihat detached_decision).
pub fn free_native_style(cur: isize, orig: isize) -> isize {
    let stripped_leftover =
        orig != 0 && orig & WS_CAPTION_BIT != 0 && cur & WS_CAPTION_BIT == 0;
    let base = if stripped_leftover { orig } else { cur };
    let mut want = (base & !WS_VISIBLE_BIT) | (cur & WS_VISIBLE_BIT);
    if want & WS_CAPTION_BIT == 0 {
        want = (want & !WS_POPUP_BIT)
            | WS_CAPTION_BIT
            | WS_THICKFRAME_BIT
            | WS_SYSMENU_BIT
            | WS_MINIMIZEBOX_BIT
            | WS_MAXIMIZEBOX_BIT;
    } else {
        want |= WS_MINIMIZEBOX_BIT | WS_MAXIMIZEBOX_BIT;
    }
    want
}

/// Mode window (murni): free-native adalah DEFAULT.
/// Env lama LOKANA_EXCEL_NO_OWNER kompatibel: unset/=1 =
/// free-native (no-op, memang default), =0 = fallback
/// legacy owned+strip berdampingan bila PC gagal.
pub fn free_native_from_env(v: Option<&str>) -> bool {
    v != Some("0")
}

/// Style per mode: free-native tanpa strip; legacy fallback
/// memakai glued_style lama (strip max/min state+box).
pub fn glued_style_ab(cur: isize, orig: isize, free_native: bool) -> isize {
    if free_native {
        free_native_style(cur, orig)
    } else {
        glued_style(cur, orig)
    }
}

/// Arsitektur embed (v0.3.17, koreksi Papah: free-native
/// ngambang DITOLAK sebagai pengalaman akhir). Default
/// Child: XLMAIN benar-benar child HWND Lokana (SetParent,
/// WS_CHILD), gerak/resize/minimize menyatu, taskbar/Alt-Tab
/// hanya Lokana. Switch layanan/modal TIDAK SW_HIDE (bukti
/// VirtuaWin: hide XLMAIN = ribbon hilang saat kembali;
/// hide-by-moving menyembuhkan) melainkan move-hide offset
/// di luar clip parent, ribbon layout tidak disentuh.
/// FreeNative/LegacyOwned hanya fallback env eksplisit bila
/// PC membuktikan child crash/input mati (restart wajib).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EmbedMode {
    Child,
    FreeNative,
    LegacyOwned,
}
pub fn embed_mode_from_env(embed: Option<&str>, no_owner: Option<&str>) -> EmbedMode {
    match embed {
        Some("free") | Some("free-native") => EmbedMode::FreeNative,
        Some("legacy") | Some("owned") => EmbedMode::LegacyOwned,
        Some("child") => EmbedMode::Child,
        _ if no_owner == Some("0") => EmbedMode::LegacyOwned,
        _ => EmbedMode::Child,
    }
}
pub const WS_CLIPSIBLINGS_BIT: isize = 0x0400_0000;
pub const WS_EX_TOOLWINDOW_BIT: isize = 0x0000_0080;
pub const WS_EX_APPWINDOW_BIT: isize = 0x0004_0000;
/// Style child-embed (murni): WS_CHILD+CLIPSIBLINGS+VISIBLE,
/// frame native Excel DIPERTAHANKAN UTUH — caption, sysmenu,
/// THICKFRAME, dan min/max box tidak dicabut (v0.3.19-4,
/// screenshot Papah: ribbon hilang lagi, strip atas kosong
/// besar, hanya Name Box). Mencabut thickframe/min-max box
/// adalah deviasi frame keluarga skenario kolaps A yang
/// belum pernah A/B: Office menggambar caption+QAT+tab
/// ribbon di strip non-client frame native, dan free-native
/// (frame utuh) ribbon-nya muncul pada open pertama.
/// Yang dicabut hanya WS_POPUP (wajib child) dan state
/// minimize/maximize (supaya tidak meninggalkan pane);
/// drag caption/resize tepi/min-max dikoreksi glue monitor
/// kembali ke pane. Urutan MSDN SetParent: style diubah
/// SEBELUM SetParent.
pub fn child_embed_style(cur: isize) -> isize {
    (cur | WS_CHILD_BIT | WS_CLIPSIBLINGS_BIT | WS_VISIBLE_BIT
        | WS_CAPTION_BIT | WS_SYSMENU_BIT | WS_THICKFRAME_BIT)
        & !(WS_POPUP_BIT | WS_MINIMIZE_BIT | WS_MAXIMIZE_BIT)
}

/// Eskalasi watchdog ribbon (murni, v0.3.19-4): COM sehat
/// tapi host MsoCommandBar tetap h=0 membuat watchdog
/// BERHENTI permanen sampai switch berikutnya — screenshot
/// Papah membuktikan keadaan itu menetap (strip kosong,
/// Name Box saja). Berhenti spawn COM tetap benar, tetapi
/// satu relayout frame (SWP_FRAMECHANGED + WM_NCCALCSIZE
/// lewat SetWindowPos rect sama) per transisi visible wajib
/// dicoba sebelum menyerah: layout docking Office dibangun
/// ulang dari frame, bukan dari COM. Sesudah relayout,
/// budget COM segar satu putaran; relayout kedua pada
/// transisi yang sama tidak pernah (anti churn/kedip).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WatchdogEscalation {
    /// Belum stopped: jalur watchdog biasa.
    Normal,
    /// Stopped dan relayout belum dicoba transisi ini.
    RelayoutFrame,
    /// Stopped dan relayout sudah dicoba: diam + diag.
    GiveUp,
}
pub fn watchdog_escalation(stopped: bool, relayout_done: bool) -> WatchdogEscalation {
    match (stopped, relayout_done) {
        (false, _) => WatchdogEscalation::Normal,
        (true, false) => WatchdogEscalation::RelayoutFrame,
        (true, true) => WatchdogEscalation::GiveUp,
    }
}

/// Keputusan show(true) (murni, veto PR #29): child yang
/// move-hidden TIDAK cukup di-ShowWindow (tetap di offset
/// -10000, dialog orphan ikut tidak terlihat). Kembali ke
/// target pane terakhir bila diketahui; tanpa target/parent
/// mati, restore jadi jendela normal terlihat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShowTrueAction {
    ShowWindow,
    MoveToPane,
    RestoreTopLevel,
}
pub fn show_true_action(
    child_embedded: bool,
    move_hidden: bool,
    has_pane_target: bool,
    parent_alive: bool,
) -> ShowTrueAction {
    if !child_embedded {
        ShowTrueAction::ShowWindow
    } else if move_hidden && has_pane_target && parent_alive {
        ShowTrueAction::MoveToPane
    } else if move_hidden {
        ShowTrueAction::RestoreTopLevel
    } else {
        ShowTrueAction::ShowWindow
    }
}
pub fn glued_style_mode(cur: isize, orig: isize, mode: EmbedMode) -> isize {
    match mode {
        EmbedMode::Child => child_embed_style(cur),
        EmbedMode::FreeNative => free_native_style(cur, orig),
        EmbedMode::LegacyOwned => glued_style(cur, orig),
    }
}
/// Exstyle per mode (murni): child tidak punya taskbar/
/// Alt-Tab sendiri; APPWINDOW dicabut sebagai sabuk bila
/// shell sempat mendaftarkan tombol sebelum reparent.
/// Free-native fallback: TOOLWINDOW + cabut APPWINDOW
/// (satu taskbar Lokana, tanpa Alt-Tab Excel terpisah).
/// Legacy owned: native utuh (owned tanpa APPWINDOW memang
/// tidak dapat tombol; APPWINDOW native dibiarkan).
pub fn glued_exstyle(cur: isize, mode: EmbedMode) -> isize {
    match mode {
        EmbedMode::Child => cur & !WS_EX_APPWINDOW_BIT,
        EmbedMode::FreeNative => (cur | WS_EX_TOOLWINDOW_BIT) & !WS_EX_APPWINDOW_BIT,
        EmbedMode::LegacyOwned => cur,
    }
}
/// Move-hide offset (koordinat client parent): jauh di luar
/// clip parent, ukuran dipertahankan supaya layout ribbon
/// Excel tidak berubah selama switch WA/modal/lock.
pub const MOVE_HIDE_OFFSET: i32 = -10_000;
pub fn move_hidden_rect(win: (i32, i32, i32, i32)) -> bool {
    win.2 < -5_000 || win.3 < -5_000
}
/// Aktivasi saat kembali (murni): jalur awal open =
/// COM activate + fokus Excel; jalur return lama =
/// SW_SHOWNOACTIVATE + fokus dikembalikan ke Lokana +
/// watchdog reassert activate=false sesudah cooldown 15dtk.
/// Beda jalur itulah regresi ribbon switch. Return/explicit
/// sekarang mengaktivasi Excel sekali (dialog modal Excel
/// terbuka = jangan rebut fokus dari dialog).
pub fn activate_on_return(
    show: bool,
    show_transition: bool,
    explicit: bool,
    dialog_open: bool,
) -> bool {
    show && (show_transition || explicit) && !dialog_open
}
/// Reassert watchdog pertama sesudah return (murni): probe
/// segera, bila ribbon belum Full reassert SEKETIKA dengan
/// aktivasi (meniru jalur open), bukan menunggu cooldown
/// 15dtk. Attempt berikut kembali ke backoff biasa.
pub fn return_reassert_due(
    health: RibbonHealth,
    return_pending: bool,
    attempts: u32,
) -> bool {
    health != RibbonHealth::Full && return_pending && attempts == 0
}

/// Owner cleanup (murni): free-native tidak pernah memasang
/// owner. Window adopsi yang owner-nya Lokana (sisa versi
/// owned) dibersihkan SEKALI ke 0 — termasuk owner Lokana
/// LAMA pasca-restart/upgrade/crash, yang hwnd-nya bukan
/// lagi hwnd Lokana sekarang: pemanggil menandai
/// owner_ours_or_stale bila owner hwnd sudah mati (stale)
/// atau milik proses Lokana sendiri. Owner pihak lain
/// yang masih hidup (Excel user yang memang owned window
/// lain) tidak disentuh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OwnerAction {
    /// Sudah benar: free-native owner bukan Lokana, atau
    /// legacy owner sudah Lokana.
    Keep,
    /// Free-native: bersihkan owner Lokana lama sekali.
    ClearLokanaOwner,
    /// Legacy fallback: pasang owner Lokana.
    SetLokanaOwner,
}
pub fn owner_action(
    free_native: bool,
    cur_owner: isize,
    lokana: isize,
    owner_ours_or_stale: bool,
) -> OwnerAction {
    if free_native {
        if cur_owner != 0
            && ((lokana != 0 && cur_owner == lokana) || owner_ours_or_stale)
        {
            OwnerAction::ClearLokanaOwner
        } else {
            OwnerAction::Keep
        }
    } else if cur_owner != lokana {
        OwnerAction::SetLokanaOwner
    } else {
        OwnerAction::Keep
    }
}

/// Intent glue: rect sync HANYA karena intent/geometri.
/// Monitor = tick berkala (settled zero-touch, detached
/// tidak dilawan). Geometry = pane Lokana berubah (resize/
/// panel drag/service switch). Explicit = open/klik tab/
/// rollback (boleh reattach detached + un-maximize sekali).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GlueIntent {
    Monitor,
    Geometry,
    Explicit,
}

/// User menggeser/resize Excel sendiri? (murni) Top-left
/// bergerak >8px dari rect terakhir yang Lokana pasang =
/// drag user; resize tepi kiri/atas menjaga tepi kanan/
/// bawah tetap. Size-only dengan top-left tetap (clamp
/// minimum / layout Excel) BUKAN gerakan user.
pub fn user_moved_window(
    mem_win: (i32, i32, i32, i32),
    cur_win: (i32, i32, i32, i32),
) -> bool {
    let dx = (cur_win.0 - mem_win.0).abs();
    let dy = (cur_win.1 - mem_win.1).abs();
    if dx <= 8 && dy <= 8 {
        return false;
    }
    // Drag: ukuran kurang-lebih sama, posisi pindah.
    // Resize tepi kiri/atas: tepi seberang tetap.
    let same_size = (cur_win.2 - cur_win.0 - (mem_win.2 - mem_win.0)).abs() <= 8
        && (cur_win.3 - cur_win.1 - (mem_win.3 - mem_win.1)).abs() <= 8;
    let opposite_fixed = (cur_win.2 - mem_win.2).abs() <= 8
        || (cur_win.3 - mem_win.3).abs() <= 8;
    same_size || opposite_fixed
}

/// Keputusan detached (murni): Excel yang sudah settled di
/// pane lalu digeser/maximize/minimize oleh user =
/// detached; monitor/geometri TIDAK melawan (tidak ada
/// fight loop). Reattach hanya intent Explicit (klik tab/
/// open) atau transisi show (kembali dari modal/layanan).
/// Belum pernah verified (open pertama, Excel memang
/// maximized dari sananya) bukan detached: position-sync
/// awal tetap jalan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DetachedDecision {
    Attached,
    /// Baru terdeteksi user melepas Excel dari pane.
    DetachNow,
    /// Sudah detached, jangan sentuh.
    StayDetached,
    /// Intent eksplisit/show: tempel lagi.
    Reattach,
}
pub struct DetachedInput {
    pub intent: GlueIntent,
    pub show: bool,
    pub show_transition: bool,
    pub was_detached: bool,
    pub verified_before: bool,
    pub same_target: bool,
    pub same_show: bool,
    pub user_moved: bool,
    pub zoomed: bool,
    pub iconic: bool,
    /// Berapa lama settled teramati sebelum gerakan ini.
    /// Gerakan <1,5dtk sesudah landing Lokana = self-shift
    /// layout Excel (dikoreksi fight gate), bukan drag
    /// user; drag/maximize user terjadi sesudah idle.
    pub settled_ms: Option<u64>,
}
pub const DETACH_SETTLED_GRACE_MS: u64 = 1_500;
pub fn detached_decision(i: &DetachedInput) -> DetachedDecision {
    if !i.show {
        return DetachedDecision::Attached;
    }
    if i.intent == GlueIntent::Explicit || i.show_transition {
        return if i.was_detached {
            DetachedDecision::Reattach
        } else {
            DetachedDecision::Attached
        };
    }
    if i.was_detached {
        return DetachedDecision::StayDetached;
    }
    if i.verified_before && i.same_target && i.same_show
        && i.settled_ms.map(|ms| ms >= DETACH_SETTLED_GRACE_MS).unwrap_or(false)
        && (i.user_moved || i.zoomed || i.iconic)
    {
        return DetachedDecision::DetachNow;
    }
    DetachedDecision::Attached
}

/// Raise z-order (murni): fokus Lokana (foreground baru
/// jadi Lokana) ATAU Excel terbaca di BAWAH Lokana dalam
/// z-order menaikkan Excel free-native TANPA mencuri fokus
/// (SWP_NOACTIVATE). Cabang below_owner menyembuhkan diri:
/// klik Lokana menaikkan Lokana di atas Excel (pane
/// tertutup window Lokana sendiri = risiko nyata
/// free-native tanpa owner), dan HWND_TOP+NOACTIVATE
/// terbukti CI tidak bisa melewati window foreground
/// (dummy z=13 di bawah owner foreground z=10), jadi
/// raise produk memakai topmost-pulse sesaat
/// (HWND_TOPMOST lalu HWND_NOTOPMOST, tidak menetap
/// topmost). Dialog modal Excel terbuka = jangan raise
/// (dialog tidak boleh tertutup/terganggu),
/// detached/hidden/hung = jangan. Sudah di atas owner +
/// bukan transisi foreground = nol sentuhan (idle churn 0).
pub fn raise_decision(
    owner_foreground: bool,
    was_owner_foreground: bool,
    excel_visible: bool,
    detached: bool,
    dialog_open: bool,
    below_owner: bool,
) -> bool {
    owner_foreground && excel_visible && !detached && !dialog_open
        && (!was_owner_foreground || below_owner)
}

/// Pilih strip MsoCommandBar ATAS saja (murni): ribbon host
/// menempel di atas window (top dalam 200px dari tepi atas
/// window, bottom di paruh atas). Status bar adalah
/// MsoCommandBar kedua di BAWAH dan tidak boleh terpilih
/// saat ribbon host hilang — dulu min(top) memilih status
/// bar h~22 sehingga gate HideRibbon childH tidak pernah 0.
/// rows = (top, bottom, left, right, visible) layar.
pub fn select_top_mso(
    rows: &[(i32, i32, i32, i32, bool)],
    win_top: i32,
    win_bottom: i32,
) -> Option<(i32, i32, bool)> {
    let win_h = (win_bottom - win_top).max(1);
    rows.iter()
        .filter(|r| {
            r.0 - win_top <= 200 && r.0 >= win_top - 8
                && r.1 - win_top <= win_h / 2 + 100
        })
        .min_by_key(|r| r.0)
        .map(|r| (r.1 - r.0, r.3 - r.2, r.4))
}

/// Kriteria tunggu ribbon sebelum glue (murni): Full saja
/// (h>=100, visible, lebar) — h>=40 lama meloloskan
/// tabs-only/belum-penuh ke glue.
pub fn mso_wait_satisfied(top: Option<(i32, i32, bool)>, win_w: i32) -> bool {
    ribbon_health(top, win_w) == RibbonHealth::Full
}

/// COM restore plan (pure mirror of the PowerShell in
/// workspace.rs, veto): restore is NEVER gated on the Height
/// probe. Probe throws, Height nominal-but-child-0, HideRibbon
/// pressed, auto-hide — every path still runs SHOW.TOOLBAR +
/// Visible=true + settle re-probe. Toggles (MinimizeRibbon /
/// HideRibbon) only execute when probed pressed, because
/// ExecuteMso toggles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RibbonProbe {
    pub height: Option<i32>,
    pub visible: Option<bool>,
    pub minimized: Option<bool>,
    pub hide_ribbon: Option<bool>,
    pub fullscreen: Option<bool>,
    /// Tinggi terukur child MsoCommandBar atas; None = belum
    /// terukur (sebelum glue). HideRibbon hanya di-toggle
    /// bila child terukur h=0 — toggle buta bisa justru
    /// menyembunyikan ribbon yang sehat.
    pub child_h: Option<i32>,
    /// Child strip atas terlihat? None = belum terukur.
    /// HideRibbon toggle hanya health Hilang terukur:
    /// child h=0 ATAU child invisible.
    pub child_visible: Option<bool>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RibbonRestorePlan {
    pub show_toolbar: bool,
    pub set_visible: bool,
    pub clear_fullscreen: bool,
    pub toggle_minimize: bool,
    pub toggle_hide_ribbon: bool,
    pub settle_reprobe: bool,
}
pub fn ribbon_restore_plan(probe: RibbonProbe) -> RibbonRestorePlan {
    // Cermin PERSIS PowerShell Restore-LokanaRibbon
    // (workspace.rs RIBBON_PS): set hanya bila probed salah,
    // supaya reassert tidak memicu layout Excel tiap kali.
    // Probe throw (None) diperlakukan "belum terbukti sehat"
    // untuk SHOW.TOOLBAR/Visible, tapi toggle ExecuteMso
    // hanya bila probed pressed + child Hilang terukur.
    RibbonRestorePlan {
        show_toolbar: probe.child_h.map(|h| h <= 0).unwrap_or(true)
            || probe.visible != Some(true)
            || probe.height.map(|h| h < 40).unwrap_or(false),
        set_visible: probe.visible != Some(true),
        clear_fullscreen: probe.fullscreen == Some(true),
        toggle_minimize: probe.minimized == Some(true),
        toggle_hide_ribbon: probe.hide_ribbon == Some(true)
            && (probe.child_h == Some(0)
                || probe.child_visible == Some(false)),
        settle_reprobe: true,
    }
}

/// Reassert acceptance (veto): only the exact glued instance
/// counts. Wrong-instance attach is failure, never success.
pub fn reassert_accepted(attach_hwnd: isize, glued_hwnd: isize) -> bool {
    attach_hwnd != 0 && attach_hwnd == glued_hwnd
}

/// Watchdog berhenti spawn (pure, unit-tested): bila COM
/// melaporkan ribbon sehat (Height akhir >=100 dan
/// Visible akhir True) tapi child MsoCommandBar terukur
/// tetap Hilang (h=0/absent), restore COM berikutnya tidak
/// akan mengubah apa pun — spawn powershell berulang hanya
/// kedip + risiko lock. Berhenti sampai open/transisi
/// visible berikutnya; diag menyebut alasannya.
pub fn com_ribbon_healthy(com_diag: &str) -> bool {
    // Format diag: ribbonHeight={a}->{b} ribbonVisible={a}->{b}
    let height_ok = com_diag
        .split("ribbonHeight=")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|pair| pair.split("->").nth(1))
        .and_then(|b| b.parse::<i32>().ok())
        .map(|h| h >= 100)
        .unwrap_or(false);
    let visible_ok = com_diag
        .split("ribbonVisible=")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .map(|pair| pair.ends_with("->True"))
        .unwrap_or(false);
    height_ok && visible_ok
}

pub fn watchdog_should_stop(com_diag: &str, health: RibbonHealth) -> bool {
    health == RibbonHealth::Hilang && com_ribbon_healthy(com_diag)
}

/// Gate HideRibbon (murni): (childH, childVis) untuk
/// PowerShell. Toggle hanya bila health Hilang TERUKUR:
/// strip atas h=0 atau invisible. Absent (None) = (-1,-1)
/// belum terukur, JANGAN toggle buta. Health Full/
/// BelumPenuh = (-1,-1): ribbon ada, toggle justru bisa
/// menyembunyikannya. Cermin ribbon_restore_plan.
pub fn hide_ribbon_gate(top_mso: Option<(i32, i32, bool)>, health: RibbonHealth) -> (i32, i32) {
    if health != RibbonHealth::Hilang {
        return (-1, -1);
    }
    match top_mso {
        Some((h, _, vis)) => (h, vis as i32),
        None => (-1, -1),
    }
}

/// Keputusan tick watchdog ribbon (murni, unit-tested;
/// korektor iterasi 2). Urutan WAJIB: !visible ditangani
/// SEBELUM stopped. Bug lama: tick memeriksa STOPPED dulu,
/// jadi hide saat stopped tidak pernah mengosongkan
/// was_visible; show berikutnya terlihat "sudah visible"
/// dan budget/stopped tidak pernah reset — watchdog mati
/// permanen sesudah satu kali stop + pindah layanan.
/// Reset (budget baru + stopped dibersihkan pemanggil)
/// hanya pada transisi hidden->visible yang sungguhan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WatchdogTick {
    /// Sedang hidden: was_visible dikosongkan, tidak spawn.
    Hidden,
    /// Visible tapi stopped dan bukan transisi baru.
    Stopped,
    /// Boleh memeriksa ribbon / spawn reassert. reset=true
    /// pada transisi hidden->visible (budget segar).
    Run { reset: bool },
}

pub fn watchdog_tick_decision(
    visible: bool,
    was_visible: bool,
    stopped: bool,
) -> (WatchdogTick, bool) {
    if !visible {
        // SEBELUM stopped: hide selalu mengosongkan
        // was_visible supaya show berikut = transisi baru.
        return (WatchdogTick::Hidden, false);
    }
    if !was_visible {
        // Transisi hidden->visible sungguhan me-reset budget
        // + stopped (watchdog tidak mati permanen sesudah
        // satu stop). Pemanggil memasang LAST=now, jadi
        // spawn COM pertama tetap menunggu backoff penuh —
        // pindah layanan bolak-balik cepat tidak spawn.
        return (WatchdogTick::Run { reset: true }, true);
    }
    if stopped {
        return (WatchdogTick::Stopped, true);
    }
    (WatchdogTick::Run { reset: false }, true)
}

/// Window rect to pass to SetWindowPos so the VISIBLE bounds land
/// exactly on the target, given the frame insets. Top inset is
/// never compensated (see compensation_insets).
pub fn compensated_window_rect(
    target: &PaneTarget,
    insets: (i32, i32, i32, i32),
) -> (i32, i32, i32, i32) {
    let insets = compensation_insets(insets);
    (
        target.x - insets.0,
        target.y - insets.1,
        target.w + insets.0 + insets.2,
        target.h + insets.1 + insets.3,
    )
}

/// Exit-restore sudah mulai (veto2 V3): glue apa pun
/// sesudah ini dilarang menempel/menyembunyikan lagi
/// window yang sedang dipulihkan jadi jendela Excel
/// normal. Flag diset SEBELUM detach/restore exit dan
/// dicek glue DI DALAM serializer yang sama dengan
/// restore: glue yang sudah jalan selesai dulu lalu
/// restore menang; glue yang antre sesudah restore
/// melihat flag dan tidak menyentuh window. Tanpa ini
/// exit di fase glue/reassert/verify bisa kalah urutan
/// dari glue completion yang mendarat sesudah restore.
static EXIT_RESTORE_STARTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn mark_exit_restore_started() {
    EXIT_RESTORE_STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
}

pub fn exit_restore_started() -> bool {
    EXIT_RESTORE_STARTED.load(std::sync::atomic::Ordering::SeqCst)
}

/// Keputusan glue saat exit (murni, veto2 V3).
#[allow(dead_code)]
pub fn glue_allowed_during_exit(exit_restore_started: bool) -> bool {
    !exit_restore_started
}

#[cfg(target_os = "windows")]
pub mod embed_win {
    use super::{compensated_window_rect, frame_insets, pane_target, scale_vs_dpi_suspicious, EmbedRect};
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub fn hwnd(raw: isize) -> HWND {
        HWND(raw as *mut std::ffi::c_void)
    }
    pub fn alive(raw: isize) -> bool {
        raw != 0 && unsafe { IsWindow(Some(hwnd(raw))).as_bool() }
    }
    /// Excel Not Responding? IsHungAppWindow: thread jendela
    /// tidak memproses pesan >5 detik. Glue/watchdog wajib
    /// berhenti menyentuh jendela hung: SetWindowPos/style
    /// mengirim pesan sinkron ke thread Excel dan bisa
    /// memblokir pemanggil sambil memegang lock state.
    pub fn is_hung(raw: isize) -> bool {
        raw != 0 && unsafe { IsHungAppWindow(hwnd(raw)).as_bool() }
    }
    /// Jendela menerima input? Dialog modal Excel
    /// menonaktifkan jendela pemiliknya; dialog modeless
    /// (Find/Replace) tidak. Dipakai fail-fast COM supaya
    /// dialog modeless tidak ikut memblokir operasi.
    pub fn is_enabled(raw: isize) -> bool {
        raw != 0 && (get_long(raw, GWL_STYLE) as u32 & WS_DISABLED.0) == 0
    }
    pub fn owner_usable(raw: isize) -> bool {
        alive(raw)
            && unsafe { IsWindowVisible(hwnd(raw)).as_bool() && !IsIconic(hwnd(raw)).as_bool() }
    }
    #[cfg(target_pointer_width = "64")]
    fn get_long(raw: isize, idx: WINDOW_LONG_PTR_INDEX) -> isize {
        unsafe { GetWindowLongPtrW(hwnd(raw), idx) }
    }
    #[cfg(target_pointer_width = "32")]
    fn get_long(raw: isize, idx: WINDOW_LONG_PTR_INDEX) -> isize {
        unsafe { GetWindowLongW(hwnd(raw), idx) as isize }
    }
    #[cfg(target_pointer_width = "64")]
    fn set_long(raw: isize, idx: WINDOW_LONG_PTR_INDEX, val: isize) {
        unsafe {
            SetWindowLongPtrW(hwnd(raw), idx, val);
        }
    }
    #[cfg(target_pointer_width = "32")]
    fn set_long(raw: isize, idx: WINDOW_LONG_PTR_INDEX, val: isize) {
        unsafe {
            SetWindowLongW(hwnd(raw), idx, val as i32);
        }
    }
    pub fn style(raw: isize) -> isize {
        get_long(raw, GWL_STYLE)
    }
    pub fn ex_style(raw: isize) -> isize {
        get_long(raw, GWL_EXSTYLE)
    }

    /// Effective visible bounds plus its source, for diagnostics
    /// (B9): the DWM extended frame bounds ONLY (v0.3.8).
    /// - DWM bounds are every visible pixel of the window,
    ///   including Excel's caption + ribbon tabs + ribbon body,
    ///   and exclude only the invisible resize border
    ///   (GetWindowRect overstates it -> pane gaps).
    /// - The client rect must NOT be intersected in: Office's
    ///   client top is the Name Box / formula bar, BELOW the
    ///   ribbon, so the v0.3.7 DWM+client intersection treated
    ///   the ribbon strip as an inset to compensate and pushed
    ///   it above the pane (ribbon hilang terpotong). The client
    ///   rect is reported separately via client_top_inset.
    /// Source: "DWM" or "GetWindowRect-fallback".
    pub fn visible_bounds(ex: HWND) -> Option<(RECT, &'static str)> {
        unsafe {
            let mut dwm_r = RECT::default();
            let dwm = windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(
                ex,
                windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut dwm_r as *mut _ as *mut std::ffi::c_void,
                std::mem::size_of::<RECT>() as u32,
            );
            if dwm.is_ok() && dwm_r.right > dwm_r.left && dwm_r.bottom > dwm_r.top {
                return Some((dwm_r, "DWM"));
            }
            let mut r = RECT::default();
            if GetWindowRect(ex, &mut r).is_ok() {
                Some((r, "GetWindowRect-fallback"))
            } else {
                None
            }
        }
    }

    /// Diagnostics only (v0.3.8): how far the client top (Name
    /// Box / formula bar in Excel) sits below the window top —
    /// i.e. the caption+ribbon strip height. A healthy glued
    /// Excel reports roughly the caption+tabs+ribbon height
    /// here while the window top stays flush on the pane top;
    /// this inset is NEVER compensated (compensation_insets).
    pub fn client_top_inset(ex: HWND) -> Option<i32> {
        unsafe {
            let mut origin = POINT { x: 0, y: 0 };
            if !ClientToScreen(ex, &mut origin).as_bool() {
                return None;
            }
            let win = window_rect(ex)?;
            Some(origin.y - win.top)
        }
    }

    /// Veto B7 diag: enumerate Excel's child windows that carry
    /// the ribbon/workspace (MsoCommandBar = ribbon host,
    /// XLDESK = workspace, EXCEL7 = workbook) with screen rect,
    /// height and visibility. Modern Office may host the ribbon
    /// as a client child, in which case client_top_inset ~0 is
    /// healthy and THIS line is the ribbon proof; a missing or
    /// 0-height/invisible MsoCommandBar is the collapse proof.
    /// One enumerated Excel child (class, screen rect, visible,
    /// hwnd). v0.3.11: structured, because the ribbon verdict
    /// and watchdog decide from the TOP MsoCommandBar rect —
    /// a diag string alone cannot drive restore.
    pub struct ChildRow {
        pub class: String,
        pub rect: RECT,
        pub visible: bool,
        pub hwnd: isize,
    }
    pub fn child_rows(ex: HWND) -> Vec<ChildRow> {
        use windows::core::BOOL;
        unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
            unsafe {
                let out = &mut *(lparam.0 as *mut Vec<ChildRow>);
                if out.len() >= 128 {
                    return BOOL(0);
                }
                let mut buf = [0u16; 64];
                let n = GetClassNameW(hwnd, &mut buf);
                if n > 0 {
                    let class = String::from_utf16_lossy(&buf[..n as usize]);
                    if ["MsoCommandBar", "XLDESK", "EXCEL7"].contains(&class.as_str()) {
                        let mut r = RECT::default();
                        let _ = GetWindowRect(hwnd, &mut r);
                        out.push(ChildRow {
                            class,
                            rect: r,
                            visible: IsWindowVisible(hwnd).as_bool(),
                            hwnd: hwnd.0 as isize,
                        });
                    }
                }
                BOOL(1)
            }
        }
        let mut found: Vec<ChildRow> = Vec::new();
        unsafe {
            let _ = EnumChildWindows(
                Some(ex),
                Some(collect),
                LPARAM(&mut found as *mut Vec<ChildRow> as isize),
            );
        }
        found
    }
    pub fn child_diag(ex: HWND) -> String {
        let found = child_rows(ex);
        if found.is_empty() {
            "child Excel: MsoCommandBar/XLDESK/EXCEL7 tidak ditemukan (ribbon host hilang?)"
                .to_string()
        } else {
            format!(
                "child Excel: {}",
                found
                    .iter()
                    .map(|c| format!(
                        "{} ({},{})-({},{}) h={} w={} vis={}",
                        c.class,
                        c.rect.left,
                        c.rect.top,
                        c.rect.right,
                        c.rect.bottom,
                        c.rect.bottom - c.rect.top,
                        c.rect.right - c.rect.left,
                        c.visible as u8
                    ))
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        }
    }
    /// Strip MsoCommandBar ATAS saja (ribbon host) sebagai
    /// (h, w, visible); status bar di bawah tidak terpilih
    /// (select_top_mso murni, unit-tested).
    pub fn top_mso(rows: &[ChildRow], win: &RECT) -> Option<(i32, i32, bool)> {
        let strips: Vec<(i32, i32, i32, i32, bool)> = rows
            .iter()
            .filter(|c| c.class == "MsoCommandBar")
            .map(|c| (c.rect.top, c.rect.bottom, c.rect.left, c.rect.right, c.visible))
            .collect();
        super::select_top_mso(&strips, win.top, win.bottom)
    }
    /// Ribbon health of the glued window right now (watchdog +
    /// verdict). Window width from GetWindowRect.
    pub fn ribbon_health_of(raw: isize) -> (super::RibbonHealth, Option<(i32, i32, bool)>) {
        let rows = child_rows(hwnd(raw));
        let win = window_rect(hwnd(raw)).unwrap_or_default();
        let top = top_mso(&rows, &win);
        (super::ribbon_health(top, win.right - win.left), top)
    }
    /// EXCEL7 workbook child hwnd: AccessibleObjectFromWindow
    /// OBJID_NATIVEOM on THIS window returns the Excel Window
    /// object of the exact glued instance (workspace.rs COM
    /// reassert); XLMAIN itself does not expose it.
    pub fn excel7_child(raw: isize) -> isize {
        child_rows(hwnd(raw))
            .iter()
            .find(|c| c.class == "EXCEL7")
            .map(|c| c.hwnd)
            .unwrap_or(0)
    }
    /// Semua top-level window Excel (kelas XLMAIN) yang hidup:
    /// (hwnd, excel7_child, visible). Dipakai deteksi yatim
    /// sesudah crash Lokana (veto PR #27 blocker 7): tab
    /// tersembunyi milik Lokana yang mati tetap memegang lock
    /// file; sebelum glue/open, workbook dicari di instance
    /// pemilik window ini (nativeOM) dan diadopsi, bukan
    /// dibuka copy kedua read-only.
    pub fn excel_main_windows() -> Vec<(isize, isize, bool)> {
        use windows::core::BOOL;
        unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
            unsafe {
                let out = &mut *(lparam.0 as *mut Vec<isize>);
                if out.len() >= 32 {
                    return BOOL(0);
                }
                let mut buf = [0u16; 64];
                let n = GetClassNameW(hwnd, &mut buf);
                if n > 0
                    && String::from_utf16_lossy(&buf[..n as usize]) == "XLMAIN"
                {
                    out.push(hwnd.0 as isize);
                }
                BOOL(1)
            }
        }
        let mut hwnds: Vec<isize> = Vec::new();
        unsafe {
            let _ = EnumWindows(
                Some(collect),
                LPARAM(&mut hwnds as *mut Vec<isize> as isize),
            );
        }
        hwnds
            .into_iter()
            .filter(|h| alive(*h))
            .map(|h| (h, excel7_child(h), is_visible(h)))
            .collect()
    }
    /// Native (pre-glue) style/ex-style per Excel hwnd, recorded
    /// at open completion, for the bit-per-bit orig + deviation
    /// inventory in diag (veto). 0 = not recorded.
    fn orig_map() -> &'static Mutex<HashMap<isize, (isize, isize)>> {
        static ORIG: OnceLock<Mutex<HashMap<isize, (isize, isize)>>> = OnceLock::new();
        ORIG.get_or_init(|| Mutex::new(HashMap::new()))
    }
    pub fn set_orig(raw: isize, orig_style: isize, orig_ex: isize) {
        orig_map().lock().unwrap_or_else(|e| e.into_inner()).insert(raw, (orig_style, orig_ex));
    }
    pub fn orig_of(raw: isize) -> (isize, isize) {
        orig_map().lock().unwrap_or_else(|e| e.into_inner()).get(&raw).copied().unwrap_or((0, 0))
    }

    /// PID proses pemilik jendela Excel tertempel (diag:
    /// membedakan instance tertempel dari EXCEL.EXE lain).
    /// Kelas jendela (validasi orphan cleanup ronde 3:
    /// marker hwnd bisa dipakai ulang jendela lain sesudah
    /// Excel mati; hanya XLMAIN yang boleh di-WM_CLOSE).
    pub fn window_class(raw: isize) -> String {
        let mut buf = [0u16; 64];
        let n = unsafe { GetClassNameW(hwnd(raw), &mut buf) };
        if n > 0 {
            String::from_utf16_lossy(&buf[..n as usize])
        } else {
            String::new()
        }
    }
    pub fn excel_pid(raw: isize) -> u32 {
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd(raw), Some(&mut pid as *mut u32));
        }
        pid
    }

    /// Jumlah proses EXCEL.EXE berjalan (diag read-only:
    /// instance kedua yang memegang lock file terlihat di
    /// sini). Snapshot ToolHelp di-cache 2 detik supaya tick
    /// monitor 120ms tidak enumerasi proses terus-menerus.
    pub fn count_excel_processes() -> u32 {
        fn count_now() -> u32 {
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::System::Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW,
                PROCESSENTRY32W, TH32CS_SNAPPROCESS,
            };
            unsafe {
                let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                    return 0;
                };
                let mut entry = PROCESSENTRY32W {
                    dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                    ..Default::default()
                };
                let mut n = 0u32;
                if Process32FirstW(snap, &mut entry).is_ok() {
                    loop {
                        let name: String = entry
                            .szExeFile
                            .iter()
                            .take_while(|c| **c != 0)
                            .map(|c| *c as u8 as char)
                            .collect();
                        if name.eq_ignore_ascii_case("EXCEL.EXE") {
                            n += 1;
                        }
                        if Process32NextW(snap, &mut entry).is_err() {
                            break;
                        }
                    }
                }
                let _ = CloseHandle(snap);
                n
            }
        }
        static CACHE: OnceLock<Mutex<(std::time::Instant, u32)>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| {
            Mutex::new((std::time::Instant::now() - std::time::Duration::from_secs(10), 0))
        });
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if guard.0.elapsed() >= std::time::Duration::from_secs(2) {
            *guard = (std::time::Instant::now(), count_now());
        }
        guard.1
    }

    /// Tunggu ribbon Full (h>=100, visible, lebar) sesudah
    /// COM open, SEBELUM glue/position-sync: glue ke pane di
    /// tengah layout docking adalah variabel kolaps strip
    /// atas. Timeout jujur: health akhir apa adanya di diag
    /// (msoPreHealth), glue tetap jalan sesudah timeout
    /// supaya tab tidak kosong selamanya.
    /// Return (health, top, waited_ms, timed_out).
    pub fn wait_top_mso(
        raw: isize,
        timeout_ms: u64,
    ) -> (super::RibbonHealth, Option<(i32, i32, bool)>, u64, bool) {
        let start = std::time::Instant::now();
        loop {
            let (health, top) = ribbon_health_of(raw);
            let waited = start.elapsed().as_millis() as u64;
            if health == super::RibbonHealth::Full {
                return (health, top, waited, false);
            }
            if waited >= timeout_ms {
                return (health, top, waited, true);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    pub fn window_rect(ex: HWND) -> Option<RECT> {
        unsafe {
            let mut r = RECT::default();
            if GetWindowRect(ex, &mut r).is_ok() {
                Some(r)
            } else {
                None
            }
        }
    }

    fn rect_tuple(r: &RECT) -> (i32, i32, i32, i32) {
        (r.left, r.top, r.right, r.bottom)
    }

    /// Anti-churn memory (B3/B6, iterasi 2): last target +
    /// window rect this glue applied per Excel HWND, and whether
    /// that landing was VERIFIED (fit achieved, or a minimum
    /// tracking-size clamp confirmed stable). Only a verified
    /// landing may suppress re-glue. An unverified miss (stale
    /// inset, SetWindowPos rejected once, Excel shifting itself
    /// after glue) retries with backoff (100ms doubling, cap
    /// 1s) and is never locked permanently; a verified clamp is
    /// rechecked every CLAMP_RECHECK_MS in case the minimum
    /// clears while the target is unchanged. A window that moved
    /// away from the remembered rect always retries immediately.
    #[derive(Clone)]
    struct GlueMemory {
        target: (i32, i32, i32, i32),
        win: (i32, i32, i32, i32),
        show: bool,
        verified: bool,
        fails: u32,
        next_retry: std::time::Instant,
        // v0.3.11 fight inventory: cumulative glue-applied
        // style/ex-style/owner changes for this hwnd. If Office
        // re-adds a bit we clear, these climb every tick and
        // FRAMECHANGED thrash can pin the ribbon host at 0;
        // diag proves/disproves it in one screenshot.
        style_changes: u32,
        ex_changes: u32,
        owner_changes: u32,
        // Counter churn (veto): total + laju per menit di diag.
        swp_count: u32,
        frame_count: u32,
        show_count: u32,
        hide_count: u32,
        created: std::time::Instant,
        // Veto ronde 2: fight gate + churn jendela geser +
        // throttle diag penuh. events = (waktu, jenis) jenis
        // 0 style 1 owner 2 swp 3 frame 4 show/hide; diprune
        // >60dtk tiap sentuhan/diag.
        reverts: u32,
        last_observed_ok: bool,
        circuit_until: Option<std::time::Instant>,
        settled_since: Option<std::time::Instant>,
        events: Vec<(std::time::Instant, u8)>,
        last_full_diag: Option<std::time::Instant>,
        last_health: Option<(super::RibbonHealth, Option<(i32, i32, bool)>)>,
        diag_full_current: bool,
        verified_clamp_state: bool,
        // Free-native: user menggeser/maximize/minimize
        // Excel sendiri = detached, monitor tidak melawan.
        detached: bool,
        // Raise sekali saat Lokana baru foreground.
        owner_was_foreground: bool,
        taskbar_delete_count: u32,
        activate_count: u32,
    }
    impl GlueMemory {
        fn fresh(target: (i32, i32, i32, i32), win: (i32, i32, i32, i32), show: bool) -> Self {
            GlueMemory {
                target, win, show, verified: false, fails: 0,
                next_retry: std::time::Instant::now(),
                style_changes: 0, ex_changes: 0, owner_changes: 0,
                swp_count: 0, frame_count: 0,
                show_count: 0, hide_count: 0,
                created: std::time::Instant::now(),
                reverts: 0, last_observed_ok: false, circuit_until: None,
                settled_since: None, events: Vec::new(),
                last_full_diag: None, last_health: None, diag_full_current: false,
                verified_clamp_state: false,
                detached: false, owner_was_foreground: false,
                taskbar_delete_count: 0, activate_count: 0,
            }
        }
        fn record(&mut self, kind: u8) {
            let now = std::time::Instant::now();
            self.events.retain(|(t, _)| now.duration_since(*t).as_secs() < 60);
            self.events.push((now, kind));
        }
        fn window_count(&self, kind: u8) -> u32 {
            let now = std::time::Instant::now();
            self.events.iter()
                .filter(|(t, k)| *k == kind && now.duration_since(*t).as_millis() < 60_000)
                .count() as u32
        }
    }
    /// Serializer glue tunggal (veto ronde 2 blocker 2):
    /// semua sentuhan Win32 cross-process ke Excel (glue,
    /// show, restore, close) serial lewat mutex khusus ini,
    /// di LUAR lock state. Dua glue konkuren tidak lagi
    /// balapan SetWindowPos/style/owner dan counter
    /// read-modify-write tidak hilang. Poison-recovery.
    pub fn glue_serializer() -> &'static Mutex<()> {
        static SER: OnceLock<Mutex<()>> = OnceLock::new();
        SER.get_or_init(|| Mutex::new(()))
    }
    pub fn lock_serializer() -> std::sync::MutexGuard<'static, ()> {
        super::lock_recover(glue_serializer())
    }
    const CLAMP_RECHECK_MS: u64 = 5000;
    /// Free-native DEFAULT; env lama kompatibel:
    /// LOKANA_EXCEL_NO_OWNER unset/=1 = free-native,
    /// =0 = fallback legacy owned+strip (dibaca sekali,
    /// mengubahnya WAJIB restart Lokana).
    pub fn embed_mode() -> super::EmbedMode {
        static MODE: OnceLock<super::EmbedMode> = OnceLock::new();
        *MODE.get_or_init(|| {
            super::embed_mode_from_env(
                std::env::var("LOKANA_EXCEL_EMBED").ok().as_deref(),
                std::env::var("LOKANA_EXCEL_NO_OWNER").ok().as_deref(),
            )
        })
    }
    pub fn free_native() -> bool {
        embed_mode() != super::EmbedMode::LegacyOwned
    }
    pub fn mode_label() -> &'static str {
        match embed_mode() {
            super::EmbedMode::Child => "child-embed",
            super::EmbedMode::FreeNative => "free-native",
            super::EmbedMode::LegacyOwned => "legacy-owned",
        }
    }
    /// Sabuk taskbar: ITaskbarList::DeleteTab sekali per
    /// reparent/show-transition. Child/toolwindow sudah
    /// tidak dapat tombol; DeleteTab menghapus tombol yang
    /// sempat terdaftar shell sebelum style/reparent berlaku
    /// (perubahan style dinamis baru dibaca shell sesudah
    /// hide->show). Gagal = dicatat diag, bukan fatal.
    pub fn delete_taskbar_tab(raw: isize) -> bool {
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize,
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
        unsafe {
            let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let ok = CoCreateInstance::<_, ITaskbarList>(
                &TaskbarList, None, CLSCTX_INPROC_SERVER,
            )
            .and_then(|list| list.HrInit().and_then(|_| list.DeleteTab(hwnd(raw))))
            .is_ok();
            if inited {
                CoUninitialize();
            }
            ok
        }
    }
    pub fn add_taskbar_tab(raw: isize) -> bool {
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize,
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
        unsafe {
            let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let ok = CoCreateInstance::<_, ITaskbarList>(
                &TaskbarList, None, CLSCTX_INPROC_SERVER,
            )
            .and_then(|list| list.HrInit().and_then(|_| list.AddTab(hwnd(raw))))
            .is_ok();
            if inited {
                CoUninitialize();
            }
            ok
        }
    }
    /// Fokus child Excel lintas proses: foreground ke Lokana
    /// (parent), AttachThreadInput sesaat supaya SetFocus ke
    /// EXCEL7 diterima, lalu detach (tidak menempel permanen:
    /// Excel hang tidak menyeret antrean input Lokana).
    pub fn focus_child(excel: isize, owner: isize) {
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
        unsafe {
            let _ = SetForegroundWindow(hwnd(owner));
            let target = {
                let c = excel7_child(excel);
                if c != 0 { c } else { excel }
            };
            let mut excel_tid: u32 = 0;
            GetWindowThreadProcessId(hwnd(target), Some(&mut excel_tid));
            let cur_tid = GetCurrentThreadId();
            let attached = excel_tid != 0 && excel_tid != cur_tid
                && AttachThreadInput(cur_tid, excel_tid, true).as_bool();
            let _ = SetFocus(Some(hwnd(target)));
            if attached {
                let _ = AttachThreadInput(cur_tid, excel_tid, false);
            }
        }
    }
    /// Owner hwnd ini milik Lokana sendiri atau stale (sisa
    /// Lokana lama yang sudah mati pasca-restart/upgrade/
    /// crash)? Owner mati tidak mungkin owner sah; owner
    /// se-proses adalah window Lokana lain. Owner hidup
    /// beda proses = pihak lain, dibiarkan.
    fn owner_ours_or_stale(cur_owner: isize) -> bool {
        cur_owner != 0
            && (!alive(cur_owner) || excel_pid(cur_owner) == std::process::id())
    }
    pub fn owner_action_now(cur_owner: isize, owner: isize) -> super::OwnerAction {
        super::owner_action(
            free_native(),
            cur_owner,
            owner,
            owner_ours_or_stale(cur_owner),
        )
    }
    /// Steady-state settled? Baca saja (tanpa SetWindowPos/
    /// ShowWindow/style/owner/COM): rect persis pane, style
    /// sudah sesuai, owner sesuai, visible sesuai, tidak
    /// zoomed/hung. Monitor memakai ini supaya idle 60dtk
    /// = nol sentuhan ke Excel.
    pub fn settled(excel: isize, owner: isize, rect: EmbedRect, show: bool) -> bool {
        unsafe {
            let ex = hwnd(excel);
            if !alive(excel) || (show && is_hung(excel)) {
                return false;
            }
            let mode = embed_mode();
            // Child move-hide: WS_VISIBLE tetap, yang berubah
            // posisi (offset di luar clip parent). is_visible
            // sudah memperhitungkan move-hide.
            if is_visible(excel) != show {
                return false;
            }
            if !show {
                return true;
            }
            // Detached oleh user = settled zero-touch:
            // monitor tidak melawan geser/maximize user.
            let detached = super::lock_recover(glue_memory())
                .get(&excel).map(|m| m.detached).unwrap_or(false);
            if detached {
                return true;
            }
            if IsZoomed(ex).as_bool() || IsIconic(ex).as_bool() {
                return false;
            }
            let cur = get_long(excel, GWL_STYLE);
            if super::glued_style_mode(cur, orig_of(excel).0, mode) != cur {
                return false;
            }
            if super::glued_exstyle(get_long(excel, GWL_EXSTYLE), mode)
                != get_long(excel, GWL_EXSTYLE)
            {
                return false;
            }
            // Free-native: owner TIDAK boleh Lokana (sisa
            // owned lama dibersihkan glue sekali); owner
            // pihak lain dibiarkan. Legacy: owner = Lokana.
            let cur_owner = get_long(excel, GWLP_HWNDPARENT);
            if mode == super::EmbedMode::Child {
                if cur_owner != owner {
                    return false;
                }
            } else if owner_action_now(cur_owner, owner)
                != super::OwnerAction::Keep
            {
                return false;
            }
            let mut origin = POINT { x: 0, y: 0 };
            if !ClientToScreen(hwnd(owner), &mut origin).as_bool() {
                return false;
            }
            let mut client = RECT::default();
            if GetClientRect(hwnd(owner), &mut client).is_err() {
                return false;
            }
            let target = pane_target(
                &rect, origin.x, origin.y,
                client.right - client.left, client.bottom - client.top,
            );
            // Veto ronde 2: clamp minimum terverifikasi =
            // settled selama masa recheck (rect tidak akan
            // pernah persis pane; lama monitor glue+diag
            // selamanya karena clamp tak pernah settled).
            let clamp_settled = {
                let mem = super::lock_recover(glue_memory());
                match (mem.get(&excel), window_rect(ex)) {
                    (Some(m), Some(win)) => {
                        m.verified && m.verified_clamp_state
                            && m.target == (target.x, target.y, target.w, target.h)
                            && m.win == rect_tuple(&win)
                            && m.show == show
                            && std::time::Instant::now() < m.next_retry
                    }
                    _ => false,
                }
            };
            if clamp_settled {
                return true;
            }
            match visible_bounds(ex) {
                Some((b, _)) => {
                    b.left == target.x && b.top == target.y
                        && b.right - b.left == target.w
                        && b.bottom - b.top == target.h
                }
                None => false,
            }
        }
    }
    /// Dialog modal Excel (veto): jendela #32770 visible
    /// milik PID Excel tertempel — dialog tersembunyi di
    /// belakang Lokana adalah penyebab COM menggantung.
    /// HWND dialog #32770 milik PID Excel (visible maupun
    /// tersembunyi): dialog orphan yang ikut move-hidden/
    /// SW_HIDE harus bisa ditampilkan lagi, bukan hanya
    /// dihitung saat visible.
    pub fn excel_dialog_hwnds(excel: isize) -> Vec<isize> {
        use windows::core::BOOL;
        struct Ctx { pid: u32, out: Vec<isize> }
        unsafe extern "system" fn collect(hwnd_: HWND, lparam: LPARAM) -> BOOL {
            unsafe {
                let ctx = &mut *(lparam.0 as *mut Ctx);
                if ctx.out.len() >= 4 {
                    return BOOL(0);
                }
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(hwnd_, Some(&mut pid as *mut u32));
                if pid == ctx.pid {
                    let mut buf = [0u16; 64];
                    let n = GetClassNameW(hwnd_, &mut buf);
                    let class = if n > 0 {
                        String::from_utf16_lossy(&buf[..n as usize])
                    } else { String::new() };
                    if class == "#32770" {
                        ctx.out.push(hwnd_.0 as isize);
                    }
                }
                BOOL(1)
            }
        }
        let mut ctx = Ctx { pid: excel_pid(excel), out: Vec::new() };
        if ctx.pid == 0 {
            return ctx.out;
        }
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut ctx as *mut Ctx as isize));
        }
        ctx.out
    }
    /// Tampilkan dialog Excel yang tersembunyi/di luar layar
    /// (orphan sesudah move-hide/SW_HIDE): ShowWindow, pindah
    /// ke area terlihat bila rect-nya di offset, foreground
    /// best-effort. Dialog yang sudah terlihat normal hanya
    /// di-raise, tidak digeser.
    pub fn raise_excel_dialogs(excel: isize) {
        for dlg in excel_dialog_hwnds(excel) {
            unsafe {
                let r = window_rect(hwnd(dlg)).unwrap_or_default();
                let offscreen = super::move_hidden_rect((r.left, r.top, r.right, r.bottom))
                    || r.right <= 0 || r.bottom <= 0;
                if offscreen {
                    let _ = SetWindowPos(
                        hwnd(dlg), Some(HWND_TOP), 160, 160,
                        (r.right - r.left).clamp(320, 900),
                        (r.bottom - r.top).clamp(200, 700),
                        SWP_SHOWWINDOW,
                    );
                } else {
                    let _ = ShowWindow(hwnd(dlg), SW_SHOW);
                    let _ = SetWindowPos(
                        hwnd(dlg), Some(HWND_TOP), 0, 0, 0, 0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                    );
                }
                let _ = SetForegroundWindow(hwnd(dlg));
            }
        }
    }
    pub fn excel_dialogs(excel: isize) -> Vec<String> {
        use windows::core::BOOL;
        struct Ctx { pid: u32, out: Vec<String> }
        unsafe extern "system" fn collect(hwnd_: HWND, lparam: LPARAM) -> BOOL {
            unsafe {
                let ctx = &mut *(lparam.0 as *mut Ctx);
                if ctx.out.len() >= 4 {
                    return BOOL(0);
                }
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(hwnd_, Some(&mut pid as *mut u32));
                if pid == ctx.pid && IsWindowVisible(hwnd_).as_bool() {
                    let mut buf = [0u16; 64];
                    let n = GetClassNameW(hwnd_, &mut buf);
                    let class = if n > 0 {
                        String::from_utf16_lossy(&buf[..n as usize])
                    } else { String::new() };
                    if class == "#32770" {
                        let mut tbuf = [0u16; 128];
                        let tn = GetWindowTextW(hwnd_, &mut tbuf);
                        let title = if tn > 0 {
                            String::from_utf16_lossy(&tbuf[..tn as usize])
                        } else { String::new() };
                        ctx.out.push(format!("#32770[{title}]"));
                    }
                }
                BOOL(1)
            }
        }
        let mut ctx = Ctx { pid: excel_pid(excel), out: Vec::new() };
        if ctx.pid == 0 {
            return ctx.out;
        }
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut ctx as *mut Ctx as isize));
        }
        ctx.out
    }
    fn glue_memory() -> &'static Mutex<HashMap<isize, GlueMemory>> {
        static MEM: OnceLock<Mutex<HashMap<isize, GlueMemory>>> = OnceLock::new();
        MEM.get_or_init(|| Mutex::new(HashMap::new()))
    }
    pub fn forget(raw: isize) {
        glue_memory().lock().unwrap_or_else(|e| e.into_inner()).remove(&raw);
        orig_map().lock().unwrap_or_else(|e| e.into_inner()).remove(&raw);
    }
    /// (swp, frame, show+hide) dalam jendela geser 60dtk
    /// terakhir + umur memory detik (veto ronde 2 blocker 7).
    pub fn churn_counts(raw: isize) -> (u32, u32, u32, u64) {
        super::lock_recover(glue_memory())
            .get(&raw)
            .map(|m| (m.window_count(2), m.window_count(3), m.window_count(4), m.created.elapsed().as_secs()))
            .unwrap_or((0, 0, 0, 0))
    }
    /// Catat settled teramati (monitor): settled_since
    /// berjalan; reverts/fails/circuit reset hanya sesudah
    /// stabil >=5dtk (fight_reset_due). Serializer diambil
    /// supaya tidak balapan update memory glue konkuren.
    pub fn note_settled(raw: isize) {
        let _ser = lock_serializer();
        let now = std::time::Instant::now();
        let mut mem = super::lock_recover(glue_memory());
        if let Some(m) = mem.get_mut(&raw) {
            if m.settled_since.is_none() {
                m.settled_since = Some(now);
            }
            m.last_observed_ok = true;
            let since_ms = m.settled_since
                .map(|t| now.duration_since(t).as_millis() as u64);
            // fight_reset_due memakai selisih; settled_since
            // sebagai epoch relatif: due bila durasi >=5dtk.
            if since_ms.map(|d| d >= 5_000).unwrap_or(false) {
                m.reverts = 0;
                m.fails = 0;
                m.circuit_until = None;
            }
        }
    }
    /// Reset fight memory saat open/reopen intent user
    /// (veto ronde 3 blocker 1): reopen file sama pada hwnd
    /// sama tidak boleh kena circuit/reverts lama. Orig
    /// style + counter churn dipertahankan (orig wajib
    /// untuk glued_style; counter untuk diag).
    pub fn reset_fight(raw: isize) {
        let _ser = lock_serializer();
        let mut mem = super::lock_recover(glue_memory());
        if let Some(m) = mem.get_mut(&raw) {
            m.reverts = 0;
            m.fails = 0;
            m.circuit_until = None;
            m.last_observed_ok = false;
            m.settled_since = None;
            m.verified = false;
            m.verified_clamp_state = false;
            m.next_retry = std::time::Instant::now();
        }
    }
    /// Sisa circuit fight (ms) untuk status/diag: user
    /// harus melihat circuit aktif, bukan status hijau
    /// "Terbuka" saat Lokana berhenti menyentuh Excel.
    pub fn circuit_remaining_ms(raw: isize) -> u64 {
        super::lock_recover(glue_memory())
            .get(&raw)
            .and_then(|m| m.circuit_until)
            .map(|t| t.saturating_duration_since(std::time::Instant::now())
                .as_millis() as u64)
            .unwrap_or(0)
    }
    /// Diag penuh terakhir sudah basi? Monitor settled
    /// me-refresh diag penuh maks 1/dtk supaya Detail teknis
    /// tetap lengkap tanpa EnumChild tiap tick.
    pub fn diag_refresh_due(raw: isize) -> bool {
        // Sekali sesudah diag murah, bukan tiap detik idle:
        // diag penuh yang sudah current tidak di-refresh.
        super::lock_recover(glue_memory())
            .get(&raw)
            .map(|m| !m.diag_full_current
                && m.last_full_diag
                    .map(|t| t.elapsed().as_millis() >= 1000)
                    .unwrap_or(true))
            .unwrap_or(false)
    }

    fn dpi_diag(owner: isize, excel: isize, sx: f64) -> String {
        use windows::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        use windows::Win32::UI::HiDpi::{
            AreDpiAwarenessContextsEqual, GetDpiForWindow, GetThreadDpiAwarenessContext,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            DPI_AWARENESS_CONTEXT_SYSTEM_AWARE, DPI_AWARENESS_CONTEXT_UNAWARE,
        };
        unsafe {
            let dpi_owner = GetDpiForWindow(hwnd(owner));
            let dpi_excel = GetDpiForWindow(hwnd(excel));
            let ctx = GetThreadDpiAwarenessContext();
            let awareness = if AreDpiAwarenessContextsEqual(
                ctx,
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            )
            .as_bool()
            {
                "PerMonitorV2"
            } else if AreDpiAwarenessContextsEqual(ctx, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE)
                .as_bool()
            {
                "PerMonitor"
            } else if AreDpiAwarenessContextsEqual(ctx, DPI_AWARENESS_CONTEXT_SYSTEM_AWARE)
                .as_bool()
            {
                "System"
            } else if AreDpiAwarenessContextsEqual(ctx, DPI_AWARENESS_CONTEXT_UNAWARE).as_bool()
            {
                "Unaware"
            } else {
                "?"
            };
            let mon = MonitorFromWindow(hwnd(owner), MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let (mon_rect, work) = if GetMonitorInfoW(mon, &mut info).as_bool() {
                (info.rcMonitor, info.rcWork)
            } else {
                (RECT::default(), RECT::default())
            };
            format!(
                "DPI: owner={} excel={} awareness={} skalaJSvsDPI={}\nmonitor: ({}, {})-({}, {}) work=({}, {})-({}, {})",
                dpi_owner,
                dpi_excel,
                awareness,
                if scale_vs_dpi_suspicious(sx, dpi_owner) {
                    "BEDA (vw basi/virtualisasi?)"
                } else {
                    "cocok"
                },
                mon_rect.left, mon_rect.top, mon_rect.right, mon_rect.bottom,
                work.left, work.top, work.right, work.bottom,
            )
        }
    }

    /// Free-native position-sync: Excel top-level TANPA
    /// owner/parent transfer dan TANPA strip style/exstyle
    /// (legacy owned+strip hanya fallback env =0), hanya
    /// rect disinkronkan ke pane pada intent/geometri.
    /// Settled idle = nol sentuhan. Returns screenshot-able
    /// diagnostics (Detail teknis): mode, owner/style
    /// aktual, target vs sesudah, fit, health pre/post.
    pub fn glue(
        excel: isize,
        owner: isize,
        rect: EmbedRect,
        show: bool,
        seq: u64,
        intent: super::GlueIntent,
    ) -> String {
        let force = intent != super::GlueIntent::Monitor;
        // Serializer tunggal (veto ronde 2 blocker 2): seluruh
        // glue serial, di luar lock state pemanggil. Counter
        // memory tidak balapan read-modify-write.
        let _serializer = lock_serializer();
        // Veto2 V3: exit-restore menang. Cek di dalam
        // serializer yang sama dengan restore exit, jadi
        // tidak ada glue yang mendarat sesudah window
        // dipulihkan normal lalu menempelkannya lagi.
        if !super::glue_allowed_during_exit(super::exit_restore_started()) {
            return format!(
                "Lokana v{} Excel diag seq={} visible={}\nexit-restore: glue dilewati, window Excel dipulihkan normal dan tidak ditempel lagi.",
                env!("CARGO_PKG_VERSION"), seq, show,
            );
        }
        unsafe {
            let ex = hwnd(excel);
            let fg_before = GetForegroundWindow().0 as isize;
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let mut origin = POINT { x: 0, y: 0 };
            let origin_ok = ClientToScreen(hwnd(owner), &mut origin).as_bool();
            let mut client = RECT::default();
            let have_client = GetClientRect(hwnd(owner), &mut client).is_ok()
                && client.right > client.left
                && client.bottom > client.top;
            if !origin_ok || !have_client || rect.vw <= 0.0 || rect.vh <= 0.0 {
                return format!(
                    "Lokana v{} Excel diag seq={} t={} visible={}\nERROR mapping: origin_ok={} client_ok={} vw={:.0} vh={:.0} — Excel tidak dipindah, kirim screenshot ini.",
                    env!("CARGO_PKG_VERSION"), seq, now_ms, show, origin_ok, have_client, rect.vw, rect.vh,
                );
            }
            if show && is_hung(excel) {
                return format!(
                    "Lokana v{} Excel diag seq={} t={} visible={}\nExcel NOT RESPONDING (IsHungAppWindow=1): glue BERHENTI menyentuh Excel (tanpa SetWindowPos/style/COM) sampai Excel responsif lagi. Tunggu Excel selesai, atau tutup Excel dari Task Manager bila macet total; kirim screenshot Detail teknis ini.\nfit: TIDAK TERVERIFIKASI (Excel hung, rect tidak disentuh)",
                    env!("CARGO_PKG_VERSION"), seq, now_ms, show,
                );
            }
            // --- Baca keadaan SEBELUM menyentuh apa pun ---
            // (veto ronde 2 blocker 1: lama style/owner/zoom
            // disentuh dulu, baru skip rect dinilai, sehingga
            // fight style/owner/vis melewati token bucket).
            let client_w = client.right - client.left;
            let client_h = client.bottom - client.top;
            // Authoritative pane: WA service pane minus drawer strip.
            let target = pane_target(&rect, origin.x, origin.y, client_w, client_h);
            let (x, y, w, h) = (target.x, target.y, target.w, target.h);
            let mode = embed_mode();
            let child_mode = mode == super::EmbedMode::Child;
            let cur_style = get_long(excel, GWL_STYLE);
            let style_before = cur_style;
            let want_style = super::glued_style_mode(cur_style, orig_of(excel).0, mode);
            let style_changed = want_style != cur_style;
            let cur_ex = get_long(excel, GWL_EXSTYLE);
            let ex_before = cur_ex;
            let want_ex = super::glued_exstyle(cur_ex, mode);
            let ex_changed = want_ex != cur_ex;
            let cur_owner = get_long(excel, GWLP_HWNDPARENT);
            let owner_act = owner_action_now(cur_owner, owner);
            // Child: parent WAJIB Lokana (SetParent). Mode lain:
            // aturan owner lama (free: bersihkan, legacy: pasang).
            let owner_changed = if child_mode {
                cur_owner != owner
            } else {
                owner_act != super::OwnerAction::Keep
            };
            // Child move-hide: visible di pane = WS_VISIBLE dan
            // tidak di offset move-hide. SW_HIDE tidak dipakai
            // untuk switch (ribbon kolaps saat kembali).
            let vis_now = is_visible(excel);
            let vis_changed = vis_now != show;
            let zoomed = show && !child_mode && IsZoomed(ex).as_bool();
            let iconic = show && !child_mode && IsIconic(ex).as_bool();
            let vis0 = visible_bounds(ex);
            let fits = |b: &RECT| {
                b.left == x && b.top == y && b.right - b.left == w && b.bottom - b.top == h
            };
            let same_rect = vis0.map(|(b, _)| fits(&b)).unwrap_or(false);
            let win0 = window_rect(ex);
            let measured_insets = match (win0, vis0) {
                (Some(win), Some((vis, _))) => frame_insets(rect_tuple(&win), rect_tuple(&vis)),
                _ => None,
            };
            let mem: Option<GlueMemory> =
                super::lock_recover(glue_memory()).get(&excel).cloned();
            let same_target = mem.as_ref()
                .map(|m| m.target == (x, y, w, h)).unwrap_or(false);
            let same_show = mem.as_ref().map(|m| m.show == show).unwrap_or(false);
            let mem_matches_win = match (&mem, win0) {
                (Some(m), Some(win)) => m.win == rect_tuple(&win),
                _ => false,
            };
            let now = std::time::Instant::now();
            let remaining_ms = |t: std::time::Instant| -> u64 {
                t.saturating_duration_since(now).as_millis() as u64
            };
            let verified_clamp_wait = match &mem {
                Some(m) if m.verified && m.verified_clamp_state
                    && same_target && same_show
                    && mem_matches_win && !same_rect && show
                    && !style_changed && !ex_changed && !owner_changed
                    && !vis_changed && !zoomed
                    && now < m.next_retry =>
                {
                    Some(remaining_ms(m.next_retry))
                }
                _ => None,
            };
            let hide_transition = !show && vis_changed
                && mem.as_ref().map(|m| m.show).unwrap_or(true);
            // Show intent user: memory terakhir hidden
            // (modal/layanan/lock) dan sekarang diminta
            // visible. Excel menyembunyikan diri sendiri
            // (mem.show=true, vis hilang) BUKAN transisi
            // user: itu koreksi fight biasa kena bucket.
            let show_transition = show && vis_changed
                && mem.as_ref().map(|m| !m.show).unwrap_or(false);
            // Free-native detached: user menggeser/maximize/
            // minimize Excel sesudah settled = lepas dari
            // pane, monitor/geometri tidak melawan. Hanya
            // intent Explicit (klik tab/open) / show
            // transition yang reattach.
            let user_moved = match (&mem, win0) {
                (Some(mm), Some(win)) => {
                    super::user_moved_window(mm.win, rect_tuple(&win))
                }
                _ => false,
            };
            let detached_decision = super::detached_decision(
                &super::DetachedInput {
                    intent,
                    show,
                    show_transition,
                    was_detached: mem.as_ref().map(|mm| mm.detached).unwrap_or(false),
                    verified_before: mem.as_ref().map(|mm| mm.verified).unwrap_or(false),
                    same_target,
                    same_show,
                    user_moved,
                    zoomed,
                    iconic,
                    settled_ms: mem.as_ref()
                        .and_then(|mm| mm.settled_since)
                        .map(|t| t.elapsed().as_millis() as u64),
                },
            );
            let detached_now = !child_mode && matches!(
                detached_decision,
                super::DetachedDecision::DetachNow
                    | super::DetachedDecision::StayDetached
            );
            let needs_touch = if detached_now {
                false
            } else if show {
                style_changed || ex_changed || owner_changed || vis_changed
                    || zoomed || iconic || !same_rect
            } else {
                vis_changed || ex_changed || owner_changed
            };
            // Recheck clamp terverifikasi: semua selain rect
            // sudah ok dan rect persis rect clamp terverifikasi
            // (mem_matches_win); mismatch hanya minimum Excel.
            let verified_clamp_recheck = match &mem {
                Some(m) => m.verified && m.verified_clamp_state
                    && same_target && same_show && mem_matches_win
                    && show && !same_rect && !style_changed && !ex_changed
                    && !owner_changed && !vis_changed && !zoomed,
                None => false,
            };
            let (decision, new_reverts, new_circuit_until_ms) = super::fight_gate(
                &super::FightInput {
                    has_memory: mem.is_some(),
                    same_target,
                    same_show,
                    needs_touch,
                    hide_transition,
                    show_transition,
                    verified_clamp_recheck,
                    verified_clamp_wait_ms: verified_clamp_wait,
                    last_observed_ok: mem.as_ref()
                        .map(|m| m.last_observed_ok).unwrap_or(false),
                    reverts: mem.as_ref().map(|m| m.reverts).unwrap_or(0),
                    now_ms,
                    next_retry_ms: mem.as_ref()
                        .map(|m| now_ms + remaining_ms(m.next_retry))
                        .unwrap_or(0),
                    circuit_until_ms: mem.as_ref()
                        .and_then(|m| m.circuit_until)
                        .map(|t| now_ms + remaining_ms(t))
                        .unwrap_or(0),
                },
            );
            // Memory kerja: clone lama atau fresh; semua update
            // counter/fight ditulis balik sekali di bawah.
            let mut m = mem.clone().unwrap_or_else(|| {
                GlueMemory::fresh(
                    (x, y, w, h),
                    win0.map(|r| rect_tuple(&r)).unwrap_or((0, 0, 0, 0)),
                    show,
                )
            });
            let mut attempts = 0u32;
            let mut insets_used = measured_insets.unwrap_or((0, 0, 0, 0));
            let mut verified_clamp = verified_clamp_wait.is_some()
                || verified_clamp_recheck;
            let mut retry_note = String::new();
            let mut touched = false;
            let mut focus_restored_early = false;
            match decision {
                super::FightDecision::Settled => {
                    // Nol sentuhan. Stabil >=5dtk mereset fight.
                    if m.settled_since.is_none() {
                        m.settled_since = Some(now);
                    }
                    let stable_ms = m.settled_since
                        .map(|t| now.duration_since(t).as_millis() as u64)
                        .unwrap_or(0);
                    if stable_ms >= 5_000 {
                        m.reverts = 0;
                        m.fails = 0;
                        m.circuit_until = None;
                    }
                    if detached_now {
                        m.detached = true;
                        retry_note = "detached: Excel digeser/maximize/minimize oleh user, Lokana tidak melawan (klik tab untuk menempel lagi)".to_string();
                    } else {
                        m.detached = false;
                        m.target = (x, y, w, h);
                        if let Some(win) = win0 { m.win = rect_tuple(&win); }
                        // Verified HANYA bila parent+geometry+
                        // style+vis semua benar saat ini juga,
                        // bukan rect saja.
                        m.verified = (same_rect || verified_clamp)
                            && !style_changed && !ex_changed
                            && !owner_changed && !vis_changed
                            && !zoomed && !iconic;
                        if same_rect { m.verified_clamp_state = false; }
                    }
                    m.show = show;
                    m.last_observed_ok = true;
                }
                super::FightDecision::SkipBackoff { wait_ms }
                | super::FightDecision::SkipCircuit { wait_ms } => {
                    // Token bucket / circuit: TIDAK menyentuh
                    // style/owner/zoom/vis/rect sama sekali.
                    let circuit = matches!(
                        decision, super::FightDecision::SkipCircuit { .. });
                    m.reverts = new_reverts;
                    if new_circuit_until_ms > now_ms {
                        m.circuit_until = Some(
                            now + std::time::Duration::from_millis(
                                new_circuit_until_ms - now_ms));
                    }
                    m.last_observed_ok = false;
                    m.settled_since = None;
                    retry_note = if circuit && verified_clamp {
                        format!(
                            "clamp minimum terverifikasi (bukan Excel melawan): recheck ditunda circuit breaker {}ms lagi, Excel tetap tampil di ukuran minimumnya; sesudah circuit habis recheck jalan lagi",
                            wait_ms)
                    } else if circuit {
                        format!(
                            "Excel melawan: revert ke-{} beruntun, circuit breaker {}ms lagi — Lokana BERHENTI menyentuh koreksi Excel (tanpa SetWindowPos/style/owner) sampai circuit habis; transisi show/hide intent user tetap satu sentuhan; kirim screenshot Detail teknis ini",
                            m.reverts, wait_ms)
                    } else if verified_clamp {
                        format!(
                            "retry berkala backoff: clamp terverifikasi, recheck ~{}ms lagi, tidak dikunci permanen",
                            wait_ms)
                    } else {
                        format!(
                            "retry berkala backoff: percobaan berikutnya ~{}ms lagi (revert ke-{}, gagal ke-{}), tidak dikunci permanen",
                            wait_ms, m.reverts, m.fails)
                    };
                }
                super::FightDecision::Allow => {
                    touched = true;
                    m.reverts = new_reverts;
                    if !hide_transition && !show_transition {
                        m.circuit_until = None;
                    } // hide/show saat circuit: circuit tetap
                      // berlaku untuk koreksi berikutnya
                    m.settled_since = None;
                    m.detached = false;
                    // Zoomed/iconic pada intent eksplisit/open
                    // awal: SW_RESTORE sekali (bukan strip
                    // style state). Maximize user sesudah
                    // settled sudah jadi detached di atas dan
                    // tidak pernah sampai sini.
                    let mut show_counted = false;
                    if zoomed || iconic {
                        let _ = ShowWindow(ex, SW_RESTORE);
                        m.show_count += 1;
                        m.record(4);
                    }
                    if style_changed {
                        set_long(excel, GWL_STYLE, want_style);
                        m.style_changes += 1;
                        m.record(0);
                    }
                    if ex_changed {
                        set_long(excel, GWL_EXSTYLE, want_ex);
                        m.ex_changes += 1;
                        m.record(0);
                    }
                    if owner_changed {
                        if child_mode {
                            // Urutan MSDN: style WS_CHILD sudah
                            // dipasang di atas, baru SetParent.
                            // Excel sudah ditampilkan + ribbon
                            // Full diverifikasi jalur open
                            // sebelum reparent pertama.
                            let set_parent_ok = SetParent(ex, Some(hwnd(owner))).is_ok()
                                && get_long(excel, GWLP_HWNDPARENT) == owner;
                            if !set_parent_ok {
                                // Rollback: WS_CHILD tanpa parent
                                // Lokana = window yatim/hilang.
                                // Pulihkan style/exstyle sebelum
                                // sentuhan ini; verified tetap
                                // false lewat post_owner_ok.
                                set_long(excel, GWL_STYLE, style_before);
                                set_long(excel, GWL_EXSTYLE, ex_before);
                            }
                        } else {
                            // Free-native: bersihkan owner Lokana
                            // lama SEKALI ke 0. Legacy fallback:
                            // pasang owner Lokana.
                            let new_owner = match owner_act {
                                super::OwnerAction::ClearLokanaOwner => 0,
                                _ => owner,
                            };
                            set_long(excel, GWLP_HWNDPARENT, new_owner);
                        }
                        m.owner_changes += 1;
                        m.record(1);
                    }
                    let need_swp = vis_changed || zoomed || iconic
                        || style_changed || ex_changed || owner_changed
                        || (show && !same_rect);
                    let mut landed_fit = same_rect;
                    let mut pulse_down = false;
                    verified_clamp = false;
                    if need_swp {
                        // Show/hide dihitung SEKALI per transisi
                        // nyata (veto ronde 2 blocker 7: lama
                        // dihitung tiap attempt SWP = dobel, dan
                        // hide tidak konsisten terhitung).
                        if vis_changed || zoomed {
                            if show { m.show_count += 1; } else { m.hide_count += 1; }
                            m.record(4);
                            show_counted = true;
                        }
                        let _ = show_counted;
                        // Raise pane di atas Lokana pada show
                        // transition, un-maximize/un-minimize
                        // reattach, dan intent Explicit
                        // (open/klik tab) yang memang
                        // menyentuh: HWND_TOP+NOACTIVATE tidak
                        // melewati owner foreground (bukti CI
                        // z dummy=13 owner=10), jadi SWP
                        // posisi memakai HWND_TOPMOST lalu
                        // diturunkan HWND_NOTOPMOST sesudah
                        // loop (topmost-pulse sesaat, Excel
                        // TIDAK menetap topmost, fokus tidak
                        // dicuri). Geometry/Monitor rect sync
                        // tetap SWP_NOZORDER (drag panel tidak
                        // pulse berulang); celah di bawah
                        // owner disembuhkan raise_once monitor.
                        let raise = show && (vis_changed || zoomed
                            || iconic
                            || intent == super::GlueIntent::Explicit);
                        // Child: z-order sibling HWND_TOP saja,
                        // tanpa topmost-pulse (child tidak
                        // bersaing dengan window top-level) dan
                        // tanpa SHOW/HIDEWINDOW (move-hide).
                        pulse_down = !child_mode && raise
                            && (get_long(excel, GWL_EXSTYLE) as u32
                                & WS_EX_TOPMOST.0 == 0);
                        let mut flags = SWP_NOACTIVATE
                            | if raise { SET_WINDOW_POS_FLAGS(0) } else { SWP_NOZORDER }
                            | if child_mode {
                                SET_WINDOW_POS_FLAGS(0)
                            } else if show {
                                SWP_SHOWWINDOW
                            } else {
                                SWP_HIDEWINDOW
                            };
                        if style_changed || ex_changed || owner_changed {
                            // SetWindowLongPtr style/owner butuh
                            // SWP_FRAMECHANGED agar berlaku
                            // (docs SetWindowLongPtr); owner-only
                            // cleanup tanpa framechanged bisa
                            // tidak pernah efektif.
                            flags |= SWP_FRAMECHANGED;
                        }
                        let mut insets = measured_insets.unwrap_or((0, 0, 0, 0));
                        let clamp_explained = |b: &RECT| {
                            b.left == x && b.top == y
                                && b.right - b.left >= w
                                && b.bottom - b.top >= h
                                && (b.right - b.left > w || b.bottom - b.top > h)
                        };
                        let mut prev_win: Option<(i32, i32, i32, i32)> = None;
                        landed_fit = false;
                        // Maks 2 SetWindowPos posisi per glue
                        // (+1 pulse-down NOTOPMOST bila raise).
                        for attempt in 0..2 {
                            attempts = attempt + 1;
                            insets_used = insets;
                            let (mut wx, mut wy, ww, wh) =
                                compensated_window_rect(&target, insets);
                            if child_mode {
                                // SetWindowPos child = koordinat
                                // client parent, bukan layar.
                                // Hide = move-hide offset (ukuran
                                // sama, layout ribbon utuh).
                                if show {
                                    wx -= origin.x;
                                    wy -= origin.y;
                                } else {
                                    wx = super::MOVE_HIDE_OFFSET;
                                    wy = super::MOVE_HIDE_OFFSET;
                                }
                            }
                            let insert_after = if pulse_down {
                                Some(HWND_TOPMOST)
                            } else if raise {
                                // Sudah topmost native: cukup
                                // HWND_TOP, status topmost user
                                // tidak dicabut pulse-down.
                                Some(HWND_TOP)
                            } else { None };
                            let _ = SetWindowPos(ex, insert_after, wx, wy, ww, wh, flags);
                            m.swp_count += 1;
                            m.record(2);
                            if flags & SWP_FRAMECHANGED != SET_WINDOW_POS_FLAGS(0) {
                                m.frame_count += 1;
                                m.record(3);
                            }
                            if !show {
                                landed_fit = true;
                                break;
                            }
                            let Some((after, _)) = visible_bounds(ex) else { break };
                            if fits(&after) {
                                landed_fit = true;
                                break;
                            }
                            let Some(win) = window_rect(ex) else { break };
                            let win_t = rect_tuple(&win);
                            if clamp_explained(&after) {
                                if prev_win == Some(win_t) {
                                    verified_clamp = true;
                                    break;
                                }
                                prev_win = Some(win_t);
                                continue;
                            }
                            match frame_insets(win_t, rect_tuple(&after)) {
                                Some(fresh) if fresh != insets => insets = fresh,
                                _ => break,
                            }
                        }
                    }
                    if pulse_down {
                        // Fokus dikembalikan SEBELUM pulse-down:
                        // SW_RESTORE reattach bisa mengaktivasi
                        // Excel, dan SetForegroundWindow(owner)
                        // sesudah pulse menaikkan owner lagi di
                        // atas Excel (bukti CI reattach z
                        // dummy=13 owner=10 padahal show pulse
                        // dummy=10 owner=13). Selagi Excel masih
                        // topmost sesaat, aktivasi owner hanya
                        // menaikkan owner di band non-topmost;
                        // pulse-down sesudahnya menaruh Excel
                        // di puncak band itu, fokus tetap owner.
                        if fg_before != 0 && fg_before != excel
                            && GetForegroundWindow().0 as isize == excel
                            && SetForegroundWindow(hwnd(fg_before)).as_bool()
                            && GetForegroundWindow().0 as isize == fg_before
                        {
                            focus_restored_early = true;
                        }
                        // Turun dari topmost sesaat ke puncak
                        // band non-topmost: tetap di atas
                        // owner foreground, tidak menetap
                        // topmost (tidak menutupi aplikasi
                        // lain), fokus tidak dicuri.
                        let _ = SetWindowPos(
                            ex, Some(HWND_NOTOPMOST), 0, 0, 0, 0,
                            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                        );
                        m.swp_count += 1;
                        m.record(2);
                    }
                    // Aktivasi return/explicit (beda jalur
                    // awal vs return = akar ribbon switch):
                    // fokus ke Excel sekali, dialog modal
                    // Excel tidak direbut. Sabuk taskbar
                    // DeleteTab sekali per transisi/reparent.
                    if super::activate_on_return(
                        show, show_transition,
                        intent == super::GlueIntent::Explicit,
                        show && excel_dialogs(excel).is_empty() == false,
                    ) {
                        if child_mode {
                            focus_child(excel, owner);
                        } else {
                            let _ = SetForegroundWindow(ex);
                        }
                        m.activate_count += 1;
                        focus_restored_early = true;
                    }
                    if show && (vis_changed || owner_changed)
                        && delete_taskbar_tab(excel)
                    {
                        m.taskbar_delete_count += 1;
                    }
                    // Verifikasi pasca-sentuh: rect + style +
                    // owner + vis + zoomed. landed_fit saja
                    // TIDAK mereset reverts (blocker 1).
                    let after_b = visible_bounds(ex);
                    let post_rect_ok = after_b.map(|(b, _)| fits(&b)).unwrap_or(false);
                    let post_style_ok = super::glued_style_mode(
                        get_long(excel, GWL_STYLE), orig_of(excel).0, mode)
                        == get_long(excel, GWL_STYLE)
                        && super::glued_exstyle(get_long(excel, GWL_EXSTYLE), mode)
                            == get_long(excel, GWL_EXSTYLE);
                    let post_owner_ok = if child_mode {
                        get_long(excel, GWLP_HWNDPARENT) == owner
                    } else {
                        owner_action_now(get_long(excel, GWLP_HWNDPARENT), owner)
                            == super::OwnerAction::Keep
                    };
                    let post_vis_ok = is_visible(excel) == show;
                    let post_ok = if show {
                        post_rect_ok && post_style_ok && post_owner_ok
                            && post_vis_ok && (child_mode || (!IsZoomed(ex).as_bool() && !IsIconic(ex).as_bool()))
                    } else {
                        post_vis_ok
                    };
                    let base_fails = if same_target && same_show {
                        mem.as_ref().map(|mm| mm.fails).unwrap_or(0)
                    } else { 0 };
                    m.target = (x, y, w, h);
                    if let Some(win) = window_rect(ex) {
                        m.win = rect_tuple(&win);
                    }
                    m.show = show;
                    // Clamp terverifikasi juga wajib geometry
                    // clamp nyata saat verifikasi (kiri/atas
                    // persis target, ukuran >= target), bukan
                    // hanya flag dari loop SWP.
                    let post_clamp_ok = after_b.map(|(b, _)| {
                        b.left == x && b.top == y
                            && b.right - b.left >= w
                            && b.bottom - b.top >= h
                    }).unwrap_or(false);
                    if verified_clamp && post_clamp_ok && post_style_ok && post_owner_ok
                        && post_vis_ok && (child_mode || (!IsZoomed(ex).as_bool()
                        && !IsIconic(ex).as_bool()))
                    {
                        m.verified = true;
                        m.verified_clamp_state = true;
                        m.fails = 0;
                        m.next_retry = now
                            + std::time::Duration::from_millis(CLAMP_RECHECK_MS);
                        m.last_observed_ok = false;
                    } else if post_ok {
                        m.verified = true;
                        m.verified_clamp_state = false;
                        // Show satu sentuhan saat fight/circuit
                        // (ronde 3): landing bersih TIDAK
                        // mereset reverts (same_show=false lama
                        // mereset lewat reverts_after_success)
                        // dan koreksi berikut tetap bucket 2dtk
                        // + circuit yang masih berlaku.
                        let fight_ongoing = show_transition
                            && (m.reverts > 0 || m.circuit_until
                                .map(|t| t > now).unwrap_or(false));
                        if !fight_ongoing {
                            m.reverts = super::reverts_after_success(
                                m.reverts, same_target, same_show);
                        }
                        m.fails = 0;
                        m.last_observed_ok = true;
                        m.settled_since = Some(now);
                        // Token bucket koreksi revert: koreksi
                        // berikutnya maks 1 per 2dtk. Sentuhan
                        // awal/geometri baru sukses tidak
                        // menunda koreksi revert pertama.
                        m.next_retry = if fight_ongoing
                            || (m.reverts > 0 && same_target && same_show)
                        {
                            now + std::time::Duration::from_millis(2_000)
                        } else {
                            now
                        };
                    } else {
                        m.verified = false;
                        m.verified_clamp_state = false;
                        verified_clamp = false;
                        m.fails = base_fails + 1;
                        m.last_observed_ok = false;
                        let wait = super::glue_retry_wait_ms(m.fails);
                        m.next_retry = now + std::time::Duration::from_millis(wait);
                        let circuit_left_ms = m.circuit_until
                            .map(|t| t.saturating_duration_since(now)
                                .as_millis() as u64)
                            .unwrap_or(0);
                        if m.fails >= 3 {
                            m.circuit_until = Some(
                                now + std::time::Duration::from_millis(
                                    super::FIGHT_CIRCUIT_MS));
                            retry_note = format!(
                                "Excel melawan: gagal ke-{} beruntun, circuit breaker {}ms — Lokana BERHENTI menyentuh koreksi Excel sampai circuit habis (show/hide intent user tetap satu sentuhan)",
                                m.fails, super::FIGHT_CIRCUIT_MS);
                        } else if circuit_left_ms > 0 {
                            // Sentuhan show gagal tapi circuit
                            // lama masih berlaku: jangan janjikan
                            // retry 2dtk yang sebenarnya diblokir.
                            retry_note = format!(
                                "sentuhan show belum landing (gagal ke-{}); circuit breaker lama masih {}ms — koreksi berikutnya menunggu circuit habis, hide/show intent user tetap boleh",
                                m.fails, circuit_left_ms);
                        } else {
                            retry_note = format!(
                                "retry berkala backoff: percobaan berikutnya ~{}ms lagi (gagal ke-{}), tidak dikunci permanen",
                                wait, m.fails);
                        }
                    }
                    let _ = landed_fit;
                }
            }
            // Fokus: kembalikan sekali bila glue mencurinya.
            let focus_restored = focus_restored_early || touched
                && fg_before != 0
                && fg_before != excel
                && GetForegroundWindow().0 as isize == excel
                && SetForegroundWindow(hwnd(fg_before)).as_bool()
                && GetForegroundWindow().0 as isize == fg_before;
            // Diag penuh maks 1/dtk (EnumChild/EnumWindows/DPI);
            // diag murah dari bacaan rect/style saja.
            let full_diag = super::full_diag_due(
                m.last_full_diag.map(|t| {
                    now_ms.saturating_sub(t.elapsed().as_millis() as u64)
                }),
                now_ms,
            );
            let (health, top_mso) = if full_diag {
                let h = ribbon_health_of(excel);
                m.last_health = Some(h);
                m.last_full_diag = Some(now);
                h
            } else {
                m.last_health.unwrap_or((super::RibbonHealth::Hilang, None))
            };
            m.diag_full_current = full_diag;
            // Tulis memory sekali (serializer memegang urutan).
            super::lock_recover(glue_memory()).insert(excel, m.clone());
            let after = visible_bounds(ex);
            let win_rect = window_rect(ex).unwrap_or_default();
            let (client_screen, top_inset) = {
                let mut o = POINT { x: 0, y: 0 };
                let mut cr = RECT::default();
                if ClientToScreen(ex, &mut o).as_bool()
                    && GetClientRect(ex, &mut cr).is_ok()
                {
                    (
                        format!("({},{})-({},{})", o.x, o.y,
                            o.x + (cr.right - cr.left), o.y + (cr.bottom - cr.top)),
                        Some(o.y - win_rect.top),
                    )
                } else {
                    ("?".to_string(), client_top_inset(ex))
                }
            };
            let style_now = get_long(excel, GWL_STYLE) as u32;
            let flag = |bit: u32| if style_now & bit != 0 { 1 } else { 0 };
            let style_flags = format!(
                "caption={} thickframe={} sysmenu={} minbox={} maxbox={} popup={} child={} maximize={} minimize={}",
                flag(WS_CAPTION.0), flag(WS_THICKFRAME.0), flag(WS_SYSMENU.0),
                flag(WS_MINIMIZEBOX.0), flag(WS_MAXIMIZEBOX.0), flag(WS_POPUP.0),
                flag(WS_CHILD.0), flag(WS_MAXIMIZE.0), flag(WS_MINIMIZE.0),
            );
            let ribbon_line =
                super::ribbon_verdict(top_inset, style_now & WS_CAPTION.0 != 0);
            let before_u = style_before as u32;
            let style_before_flags = format!(
                "caption={} popup={} maximize={}",
                (before_u & WS_CAPTION.0 != 0) as u8,
                (before_u & WS_POPUP.0 != 0) as u8,
                (before_u & WS_MAXIMIZE.0 != 0) as u8,
            );
            let raw_insets = match (window_rect(ex), visible_bounds(ex)) {
                (Some(win), Some((vis, _))) => format!(
                    "l={} t={} r={} b={}",
                    vis.left - win.left, vis.top - win.top,
                    win.right - vis.right, win.bottom - vis.bottom
                ),
                _ => "?".to_string(),
            };
            let child_line = if full_diag {
                child_diag(ex)
            } else {
                "child Excel: diag penuh maks 1/dtk (throttle, bukan enumerasi tiap tick)".to_string()
            };
            let health_line = super::ribbon_health_line(health, top_mso);
            let (orig_style, orig_ex) = orig_of(excel);
            let decode = |v: isize| {
                let u = v as u32;
                format!(
                    "caption={} thickframe={} sysmenu={} minbox={} maxbox={} popup={} child={} maximize={} minimize={} visible={}",
                    (u & WS_CAPTION.0 != 0) as u8,
                    (u & WS_THICKFRAME.0 != 0) as u8,
                    (u & WS_SYSMENU.0 != 0) as u8,
                    (u & WS_MINIMIZEBOX.0 != 0) as u8,
                    (u & WS_MAXIMIZEBOX.0 != 0) as u8,
                    (u & WS_POPUP.0 != 0) as u8,
                    (u & WS_CHILD.0 != 0) as u8,
                    (u & WS_MAXIMIZE.0 != 0) as u8,
                    (u & WS_MINIMIZE.0 != 0) as u8,
                    (u & WS_VISIBLE.0 != 0) as u8,
                )
            };
            let orig_line = if orig_style == 0 {
                "orig_style native: belum tercatat (open belum selesai?)".to_string()
            } else {
                format!(
                    "orig_style native: {:#x} [{}] orig_exstyle: {:#x} appwindow={} windowedge={} clientedge={}",
                    orig_style, decode(orig_style), orig_ex,
                    ((orig_ex as u32) & WS_EX_APPWINDOW.0 != 0) as u8,
                    ((orig_ex as u32) & WS_EX_WINDOWEDGE.0 != 0) as u8,
                    ((orig_ex as u32) & WS_EX_CLIENTEDGE.0 != 0) as u8,
                )
            };
            let deviation_line = format!(
                "deviasiDariNative: popup={} maximize={} minimize={} maxbox={} minbox={} appwindow={} toolwindow={} owner={} hideMethod={} taskbarDeleteTab={} activateReturn={} framechanged={}",
                if style_now & WS_POPUP.0 != 0 { "ADA(native)" } else { "tidak-ada" },
                if style_now & WS_MAXIMIZE.0 != 0 { "ADA" } else { "dicabut" },
                if style_now & WS_MINIMIZE.0 != 0 { "ADA" } else { "dicabut" },
                if style_now & WS_MAXIMIZEBOX.0 != 0 { "ADA" } else { "dicabut" },
                if style_now & WS_MINIMIZEBOX.0 != 0 { "ADA" } else { "dicabut" },
                if (get_long(excel, GWL_EXSTYLE) as u32) & WS_EX_APPWINDOW.0 != 0 {
                    "ADA"
                } else { "dicabut(taskbar-satu-Lokana)" },
                if (get_long(excel, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW.0 != 0 {
                    "ADA"
                } else { "tidak-ada" },
                if get_long(excel, GWLP_HWNDPARENT) == owner {
                    if child_mode { "parent-Lokana(child-embed)" } else { "Lokana" }
                } else if get_long(excel, GWLP_HWNDPARENT) == 0 {
                    "tidak-ada(free-native)"
                } else { "pihak-lain(dibiarkan)" },
                if child_mode { "move-offset(bukan-SW_HIDE)" } else { "SW_HIDE" },
                m.taskbar_delete_count,
                m.activate_count,
                if style_changed && touched { "tick-ini" } else { "tidak" },
            );
            // Churn jendela geser 60dtk (blocker 7), bukan
            // kumulatif/umur.
            let fight_line = format!(
                "glueFight: styleChanges={} exChanges={} ownerChanges={} setWindowPos={} frameChanged={} showWindow={} hideWindow={} reverts={} fails={} circuitSisaMs={} churnPerMenit[style={} owner={} swp={} frame={} show={}] jendela60dtk selama={}dtk (steady idle wajib 0/menit)\nexcelPid={} jumlahEXCEL.EXE={} hwndExcel={} hwndLokana={} ownerAktual={} mode={} detached={} ribbonHealthPost={:?} hung={} dialogModalExcel={} envNoOwner={} (free-native default; LOKANA_EXCEL_NO_OWNER=0 = fallback legacy owned+strip, restart wajib) intent={:?} force={} touched={} diagPenuh={}",
                m.style_changes, m.ex_changes, m.owner_changes,
                m.swp_count, m.frame_count, m.show_count, m.hide_count,
                m.reverts, m.fails,
                m.circuit_until
                    .map(|t| t.saturating_duration_since(
                        std::time::Instant::now()).as_millis() as u64)
                    .unwrap_or(0),
                m.window_count(0), m.window_count(1), m.window_count(2),
                m.window_count(3), m.window_count(4),
                m.created.elapsed().as_secs(),
                excel_pid(excel), count_excel_processes(), excel, owner,
                get_long(excel, GWLP_HWNDPARENT),
                mode_label(),
                m.detached as u8, health,
                is_hung(excel) as u8,
                if full_diag {
                    let dialogs = excel_dialogs(excel);
                    if dialogs.is_empty() { "tidak-ada".to_string() } else { dialogs.join(";") }
                } else { "diag-penuh-throttle".to_string() },
                std::env::var("LOKANA_EXCEL_NO_OWNER").unwrap_or_else(|_| "unset".into()),
                intent, force as u8, touched as u8, full_diag as u8
            );
            let inset_line = match measured_insets {
                Some((l, t, r, b)) if attempts == 0 => {
                    format!("inset frame terukur: l={} t={} r={} b={} percobaan=0 (tick skip)", l, t, r, b)
                }
                Some(_) => format!(
                    "inset frame: l={} t={} r={} b={} percobaan={}",
                    insets_used.0, insets_used.1, insets_used.2, insets_used.3, attempts
                ),
                None if attempts == 0 => {
                    "inset frame: tidak plausibel/tidak terbaca (bukan 0) percobaan=0 (tick skip)"
                        .to_string()
                }
                None => format!(
                    "inset frame: l={} t={} r={} b={} percobaan={} (awal tidak plausibel)",
                    insets_used.0, insets_used.1, insets_used.2, insets_used.3, attempts
                ),
            };
            let skipped = matches!(decision,
                super::FightDecision::SkipBackoff { .. }
                | super::FightDecision::SkipCircuit { .. });
            let fit = match after {
                // Tick skip (bucket/circuit/clamp-wait) tidak
                // menyentuh/verifikasi apa pun tick ini:
                // jangan klaim "fit OK terverifikasi" hanya
                // karena rect kebetulan persis saat dibaca.
                Some((b, _)) if fits(&b) && skipped => format!(
                    "fit: rect terbaca persis pane tapi TIDAK diverifikasi tick ini (sentuhan ditunda bucket/circuit); {}{}",
                    &health_line,
                    if retry_note.is_empty() { String::new() }
                    else { format!("; {}", retry_note) }
                ),
                Some((b, _)) if fits(&b) => format!(
                    "{}; {}{}",
                    super::fit_verdict(true, health),
                    &health_line,
                    if retry_note.is_empty() { String::new() }
                    else { format!("; {}", retry_note) }
                ),
                Some((b, _)) => format!(
                    "fit: TIDAK BISA FIT{} target {}x{} sesudah {}x{} (Excel menolak ukuran/posisi, atau minimum jendela Excel > pane){}; {}",
                    if verified_clamp { " terverifikasi clamp" } else { "" },
                    w, h, b.right - b.left, b.bottom - b.top,
                    if retry_note.is_empty() { String::new() }
                    else { format!("; {}", retry_note) },
                    &ribbon_line
                ),
                None => "fit: tidak terbaca".to_string(),
            };
            format!(
                "Lokana v{} Excel diag seq={} t={} visible={}\npane JS: x={:.0} y={:.0} w={:.0} h={:.0} vw={:.0} vh={:.0} drawer={:.0} scaleJS={:.2}\npane backend logis: x={:.0} y={:.0} w={:.0} h={:.0}\nclient owner: {}x{} origin=({}, {})\nskala fisik: sx={:.3} sy={:.3}\ntarget fisik: x={} y={} w={} h={}\nExcel sesudah (terlihat): {} sumber={}\nExcel GetWindowRect: ({}, {})-({}, {})\n{}\n{}\n{}\nstyle Excel: {:#x} exstyle: {:#x} zoomed={} visible={} fokus_dikembalikan={}\n{}",
                env!("CARGO_PKG_VERSION"), seq, now_ms, show,
                rect.x, rect.y, rect.w, rect.h, rect.vw, rect.vh, rect.drawer_w, rect.scale,
                target.lx, target.ly, target.lw, target.lh,
                client_w, client_h, origin.x, origin.y,
                target.sx, target.sy, x, y, w, h,
                after.map(|(b, _)| format!("x={} y={} w={} h={}", b.left, b.top, b.right - b.left, b.bottom - b.top))
                    .unwrap_or_else(|| "-".into()),
                after.map(|(_, src)| src).unwrap_or("-"),
                win_rect.left, win_rect.top, win_rect.right, win_rect.bottom,
                inset_line,
                format!(
                    "client_top_inset={} clientRectLayar={} (caption+ribbon Excel di NC atas client/Name Box; inset atas TIDAK dikompensasi, tepi atas jendela persis tepi atas pane agar File/Home/Insert/Page Layout/Formulas/Data/Review/View utuh)\n{}\nstyle flags: {} (sebelum glue: {})\ninset mentah DWM-vs-window: {}\n{}",
                    top_inset.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
                    client_screen,
                    ribbon_line,
                    style_flags,
                    style_before_flags,
                    raw_insets,
                    format!(
                        "{}\n{}\n{}\n{}\n{}",
                        child_line, health_line, orig_line, deviation_line, fight_line
                    ),
                ),
                fit,
                get_long(excel, GWL_STYLE), get_long(excel, GWL_EXSTYLE),
                IsZoomed(ex).as_bool(), IsWindowVisible(ex).as_bool(), focus_restored,
                if full_diag { dpi_diag(owner, excel, target.sx) }
                else { "DPI: diag penuh maks 1/dtk (throttle)".to_string() },
            )
        }
    }
    /// Terlihat DI PANE: WS_VISIBLE dan tidak move-hidden.
    /// Child switch memakai move-hide (ribbon utuh), jadi
    /// IsWindowVisible saja tidak cukup sebagai kebenaran.
    pub fn is_visible(raw: isize) -> bool {
        if !alive(raw) || !unsafe { IsWindowVisible(hwnd(raw)).as_bool() } {
            return false;
        }
        match window_rect(hwnd(raw)) {
            Some(r) => !super::move_hidden_rect((r.left, r.top, r.right, r.bottom)),
            None => false,
        }
    }
    pub fn is_child_embedded(raw: isize) -> bool {
        alive(raw)
            && get_long(raw, GWL_STYLE) & super::WS_CHILD_BIT != 0
            && get_long(raw, GWLP_HWNDPARENT) != 0
    }
    pub fn show(raw: isize, visible: bool) {
        // Serializer sama dengan glue (blocker 2); hanya
        // transisi nyata yang menyentuh + terhitung churn
        // (blocker 7: hide terhitung, show/hide dobel tidak).
        let _serializer = lock_serializer();
        if !alive(raw) || is_visible(raw) == visible {
            return;
        }
        if visible {
            // Veto PR #29: child move-hidden yang di-show(true)
            // wajib kembali ke pane target terakhir, atau
            // restore top-level bila target/parent tidak ada
            // (orphan). ShowWindow saja meninggalkannya di
            // offset -10000 dan dialog simpan orphan tidak
            // pernah terlihat user.
            let child = is_child_embedded(raw);
            let r = window_rect(hwnd(raw)).unwrap_or_default();
            let move_hidden = super::move_hidden_rect((r.left, r.top, r.right, r.bottom));
            let parent = get_long(raw, GWLP_HWNDPARENT);
            let target = super::lock_recover(glue_memory())
                .get(&raw).map(|m| m.target)
                .filter(|t| t.2 > 0 && t.3 > 0);
            match super::show_true_action(child, move_hidden, target.is_some(), alive(parent)) {
                super::ShowTrueAction::MoveToPane => {
                    let (tx, ty, tw, th) = target.unwrap();
                    unsafe {
                        let mut origin = POINT { x: 0, y: 0 };
                        let _ = ClientToScreen(hwnd(parent), &mut origin);
                        let _ = SetWindowPos(
                            hwnd(raw), Some(HWND_TOP),
                            tx - origin.x, ty - origin.y, tw, th,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                }
                super::ShowTrueAction::RestoreTopLevel => {
                    // Lepas child + pulihkan frame native +
                    // posisi terlihat (jalur restore yang sama
                    // dengan detach/exit, tanpa rebut fokus di
                    // sini; pemanggil orphan memanggil focus).
                    let (orig, orig_ex) = orig_of(raw);
                    // restore_focus mengambil serializer sendiri:
                    // lepas serializer show dulu supaya tidak
                    // deadlock (Mutex tidak reentrant).
                    drop(_serializer);
                    restore_focus(raw, orig, orig_ex, false);
                    raise_excel_dialogs(raw);
                    return;
                }
                super::ShowTrueAction::ShowWindow => unsafe {
                    let _ = ShowWindow(hwnd(raw), SW_SHOWNOACTIVATE);
                },
            }
            raise_excel_dialogs(raw);
        } else {
            unsafe {
                if is_child_embedded(raw) {
                    // Move-hide: offset di luar clip parent,
                    // ukuran sama, TANPA SW_HIDE (skenario
                    // kolaps B: hide XLMAIN = ribbon hilang
                    // saat kembali).
                    let r = window_rect(hwnd(raw)).unwrap_or_default();
                    let _ = SetWindowPos(
                        hwnd(raw), None,
                        super::MOVE_HIDE_OFFSET, super::MOVE_HIDE_OFFSET,
                        (r.right - r.left).max(1), (r.bottom - r.top).max(1),
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                } else {
                    let _ = ShowWindow(hwnd(raw), SW_HIDE);
                }
            }
        }
        let mut mem = super::lock_recover(glue_memory());
        if let Some(m) = mem.get_mut(&raw) {
            if visible { m.show_count += 1; } else { m.hide_count += 1; }
            m.record(4);
            m.show = visible;
            m.last_observed_ok = false;
            m.settled_since = None;
        }
    }
    /// Relayout frame ribbon (v0.3.19-4, eskalasi watchdog
    /// sekali per transisi visible): COM sehat tapi host
    /// MsoCommandBar h=0 = layout docking Office kolaps,
    /// bukan state ribbon. SetWindowPos rect yang SAMA +
    /// SWP_FRAMECHANGED memaksa WM_NCCALCSIZE/layout ulang
    /// dari frame native tanpa mengubah geometri pane,
    /// tanpa SW_HIDE, tanpa rebut fokus. Serializer sama
    /// dengan glue. Return health sesudah relayout.
    pub fn ribbon_relayout(raw: isize) -> (super::RibbonHealth, Option<(i32, i32, bool)>) {
        let _serializer = lock_serializer();
        if alive(raw) && is_visible(raw) && !is_hung(raw) {
            if let Some(r) = window_rect(hwnd(raw)) {
                // Koordinat SetWindowPos child = client
                // parent; top-level = layar. Rect layar
                // dikonversi hanya untuk child.
                let (mut x, mut y) = (r.left, r.top);
                if is_child_embedded(raw) {
                    let parent = get_long(raw, GWLP_HWNDPARENT);
                    let mut origin = POINT { x: 0, y: 0 };
                    if unsafe { ClientToScreen(hwnd(parent), &mut origin) }.as_bool() {
                        x -= origin.x;
                        y -= origin.y;
                    }
                }
                unsafe {
                    let _ = SetWindowPos(
                        hwnd(raw), None, x, y,
                        (r.right - r.left).max(1), (r.bottom - r.top).max(1),
                        SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
                    );
                }
            }
        }
        ribbon_health_of(raw)
    }
    /// Excel di atas Lokana dalam z-order? Baca saja
    /// (rantai GW_HWNDNEXT dari puncak, yang pertama
    /// ketemu menang). Keduanya tidak ketemu = anggap di
    /// atas supaya bacaan rusak tidak memicu pulse tiap
    /// tick (churn); alive/visible dicek pemanggil.
    pub fn z_above_owner(excel: isize, owner: isize) -> bool {
        unsafe {
            let mut cur = match GetTopWindow(None) {
                Ok(h) if !h.0.is_null() => h,
                _ => return true,
            };
            for _ in 0..1000 {
                if cur.0 as isize == excel {
                    return true;
                }
                if cur.0 as isize == owner {
                    return false;
                }
                match GetWindow(cur, GW_HWNDNEXT) {
                    Ok(next) if !next.0.is_null() => cur = next,
                    _ => return true,
                }
            }
            true
        }
    }
    /// Topmost-pulse sesaat: HWND_TOPMOST lalu
    /// HWND_NOTOPMOST, keduanya SWP_NOACTIVATE NOMOVE
    /// NOSIZE. HWND_TOP+NOACTIVATE terbukti CI tidak
    /// melewati owner foreground (z dummy=13 owner=10
    /// sesudah show), sedangkan NOTOPMOST sesudah
    /// TOPMOST menaruh Excel di puncak band non-topmost
    /// (di atas owner foreground) tanpa menetap topmost
    /// dan tanpa mencuri fokus. Sudah topmost native =
    /// nol sentuhan (status user tidak dicabut).
    /// Return jumlah SetWindowPos untuk counter churn.
    fn raise_pulse_noactivate(excel: isize) -> u32 {
        if get_long(excel, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 {
            return 0;
        }
        unsafe {
            let _ = SetWindowPos(
                hwnd(excel), Some(HWND_TOPMOST), 0, 0, 0, 0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
            let _ = SetWindowPos(
                hwnd(excel), Some(HWND_NOTOPMOST), 0, 0, 0, 0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        2
    }
    /// Raise Excel free-native saat Lokana baru jadi
    /// foreground ATAU Excel terbaca di bawah Lokana,
    /// tanpa mencuri fokus (topmost-pulse NOACTIVATE).
    /// Dialog modal Excel terbuka = tidak raise. Sudah
    /// di atas owner dan bukan transisi = nol sentuhan.
    /// Return true bila raise dilakukan.
    pub fn raise_once_if_owner_foreground(excel: isize, owner: isize) -> bool {
        // Child-embed: z-order sibling diatur saat show;
        // monitor idle nol sentuhan.
        if embed_mode() == super::EmbedMode::Child {
            return false;
        }
        let _serializer = lock_serializer();
        if !alive(excel) || is_hung(excel) {
            return false;
        }
        let owner_fg = unsafe { GetForegroundWindow().0 as isize } == owner;
        let (was_fg, detached) = {
            let mem = super::lock_recover(glue_memory());
            match mem.get(&excel) {
                Some(m) => (m.owner_was_foreground, m.detached),
                // Tanpa memory glue tidak ada tempat mencatat
                // transisi: raise di sini akan berulang tiap
                // tick. Glue open selalu membuat memory dulu.
                None => return false,
            }
        };
        let dialog_open = !excel_dialogs(excel).is_empty();
        let below_owner = !z_above_owner(excel, owner);
        let do_raise = super::raise_decision(
            owner_fg, was_fg, is_visible(excel), detached, dialog_open,
            below_owner,
        );
        let mut pulse_swp = 0u32;
        if do_raise {
            pulse_swp = raise_pulse_noactivate(excel);
        }
        let mut mem = super::lock_recover(glue_memory());
        if let Some(m) = mem.get_mut(&excel) {
            // Dialog modal memblokir raise: transisi fg
            // JANGAN dikonsumsi, supaya raise tetap jalan
            // sekali sesudah dialog tutup (Lokana masih fg).
            if !(dialog_open && owner_fg && !was_fg) {
                m.owner_was_foreground = owner_fg;
            }
            if do_raise {
                m.swp_count += pulse_swp;
                for _ in 0..pulse_swp {
                    m.record(2);
                }
            }
        }
        do_raise
    }
    pub fn focus(raw: isize) {
        let parent = get_long(raw, GWLP_HWNDPARENT);
        if is_child_embedded(raw) && parent != 0 {
            focus_child(raw, parent);
        } else {
            unsafe {
                let _ = SetForegroundWindow(hwnd(raw));
            }
        }
    }
    pub fn restore(raw: isize, orig_style: isize, orig_ex: isize) {
        restore_focus(raw, orig_style, orig_ex, true);
    }
    /// Restore tanpa rebut fokus (exit Lokana: semua tab
    /// dipulihkan jadi jendela normal, fokus tidak melompat
    /// antar workbook; veto PR #27 blocker 7).
    pub fn restore_no_focus(raw: isize, orig_style: isize, orig_ex: isize) {
        restore_focus(raw, orig_style, orig_ex, false);
    }
    fn restore_focus(raw: isize, orig_style: isize, orig_ex: isize, focus: bool) {
        let _serializer = lock_serializer();
        forget(raw);
        unsafe {
            let ex = hwnd(raw);
            // Child-embed dilepas sejati: SetParent(NULL)
            // dulu, baru style/exstyle native dipulihkan.
            if get_long(raw, GWL_STYLE) & super::WS_CHILD_BIT != 0 {
                let _ = SetParent(ex, None);
            }
            set_long(raw, GWLP_HWNDPARENT, 0);
            // orig_style 0 (placeholder / stripped capture) must
            // never leave a yatim borderless window: fall back to
            // a normal overlapped Excel frame.
            let style = if orig_style == 0 {
                (WS_OVERLAPPEDWINDOW.0 | WS_VISIBLE.0) as isize
            } else {
                // Orig tertangkap sesudah strip legacy
                // (adopsi orphan) tidak boleh meninggalkan
                // window tanpa max/min box/caption sesudah
                // restore: pulihkan frame native.
                super::free_native_style(orig_style, orig_style)
            };
            set_long(raw, GWL_STYLE, style);
            set_long(raw, GWL_EXSTYLE, orig_ex);
            let _ = SetWindowPos(
                ex,
                None,
                80,
                80,
                1280,
                820,
                SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOZORDER
                    | if focus { SET_WINDOW_POS_FLAGS(0) } else { SWP_NOACTIVATE },
            );
            if focus {
                let _ = SetForegroundWindow(ex);
            }
        }
        // Detach/exit: Excel normal lagi, tombol taskbarnya
        // kembali (DeleteTab sabuk saat tertempel dibatalkan).
        let _ = add_taskbar_tab(raw);
    }
    pub fn close(raw: isize) {
        let _serializer = lock_serializer();
        forget(raw);
        unsafe {
            let _ = PostMessageW(Some(hwnd(raw)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// ---- Multi-workbook tab state (pure, unit-tested) ----
///
/// Excel >= 2013 is SDI: one Excel instance, but every
/// workbook gets its OWN top-level window (own ribbon, own
/// HWND via Workbook.Windows(1).Hwnd). Lokana therefore keeps
/// one tab per workbook file, glues only the ACTIVE tab's
/// window into the pane, and hides the others (hidden owned
/// windows keep their file lock exactly like a minimized
/// Excel window; no second instance, so no read-only copy).
/// This pure state owns dedupe / close-next / restore rules;
/// workspace.rs owns HWNDs, COM and persistence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkbookTab {
    pub ws_id: String,
    pub rel: String,
    pub path: String,
    pub name: String,
}

/// Windows path identity: case-insensitive, slash-agnostic,
/// no trailing separator. Same file via another workspace
/// folder or a differently-cased path is the SAME tab.
pub fn workbook_path_key(path: &str) -> String {
    let mut key = path.trim().replace('/', "\\").to_lowercase();
    while key.len() > 3 && key.ends_with('\\') {
        key.pop();
    }
    key
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WorkbookTabs {
    #[serde(default)]
    pub tabs: Vec<WorkbookTab>,
    #[serde(default)]
    pub active_path: String,
}

impl WorkbookTabs {
    /// Open (or re-activate) a tab. Returns true when the
    /// file already had a tab (dedupe: activate existing,
    /// never open a second copy that would go read-only).
    pub fn open_tab(&mut self, tab: WorkbookTab) -> bool {
        let key = workbook_path_key(&tab.path);
        if let Some(existing) = self
            .tabs
            .iter_mut()
            .find(|t| workbook_path_key(&t.path) == key)
        {
            existing.ws_id = tab.ws_id;
            existing.rel = tab.rel;
            existing.name = tab.name;
            self.active_path = existing.path.clone();
            return true;
        }
        self.active_path = tab.path.clone();
        self.tabs.push(tab);
        false
    }

    pub fn activate(&mut self, path: &str) -> bool {
        let key = workbook_path_key(path);
        match self.tabs.iter().find(|t| workbook_path_key(&t.path) == key) {
            Some(t) => {
                self.active_path = t.path.clone();
                true
            }
            None => false,
        }
    }

    pub fn active_tab(&self) -> Option<&WorkbookTab> {
        let key = workbook_path_key(&self.active_path);
        self.tabs.iter().find(|t| workbook_path_key(&t.path) == key)
    }

    /// Close a tab; returns the tab to activate next (right
    /// neighbour, else left, else None = empty state) when
    /// the closed tab was active. Closing an inactive tab
    /// keeps the active one and returns it.
    pub fn close_tab(&mut self, path: &str) -> Option<WorkbookTab> {
        let key = workbook_path_key(path);
        let Some(idx) = self
            .tabs
            .iter()
            .position(|t| workbook_path_key(&t.path) == key)
        else {
            return self.active_tab().cloned();
        };
        let was_active = workbook_path_key(&self.active_path) == key;
        self.tabs.remove(idx);
        if !was_active {
            return self.active_tab().cloned();
        }
        let next = if idx < self.tabs.len() {
            self.tabs.get(idx)
        } else {
            self.tabs.last()
        }
        .cloned();
        self.active_path = next
            .as_ref()
            .map(|t| t.path.clone())
            .unwrap_or_default();
        next
    }

    /// Neighbour candidates after a tab closes (veto PR #27
    /// blocker 6): right neighbours in order first, then left
    /// neighbours nearest-first, skipping tabs whose file is
    /// missing. Closing from Excel itself must land on the
    /// neighbour, never jump back to the first tab; closing
    /// the active tab via x tries these in order until one
    /// opens (blocker 1: a failing neighbour must not strand
    /// the UI on a dead active tab).
    pub fn neighbour_candidates(
        &self,
        closed_path: &str,
        exists: impl Fn(&str) -> bool,
    ) -> Vec<WorkbookTab> {
        let key = workbook_path_key(closed_path);
        let Some(idx) = self
            .tabs
            .iter()
            .position(|t| workbook_path_key(&t.path) == key)
        else {
            return Vec::new();
        };
        let mut out: Vec<WorkbookTab> = Vec::new();
        for t in self.tabs.iter().skip(idx + 1) {
            if exists(&t.path) {
                out.push(t.clone());
            }
        }
        for t in self.tabs[..idx].iter().rev() {
            if exists(&t.path) {
                out.push(t.clone());
            }
        }
        out
    }

    /// Session restore: keep every saved tab (missing files
    /// stay visible and marked by the caller, never silently
    /// dropped), dedupe by path, and fall back to the first
    /// existing tab when the saved active file is gone.
    pub fn restored(saved: WorkbookTabs, exists: impl Fn(&str) -> bool) -> WorkbookTabs {
        let mut out = WorkbookTabs::default();
        for tab in saved.tabs {
            let key = workbook_path_key(&tab.path);
            if !out.tabs.iter().any(|t| workbook_path_key(&t.path) == key) {
                out.tabs.push(tab);
            }
        }
        let saved_active = workbook_path_key(&saved.active_path);
        let active_ok = out
            .tabs
            .iter()
            .any(|t| workbook_path_key(&t.path) == saved_active && exists(&t.path));
        out.active_path = if active_ok {
            saved.active_path
        } else {
            out.tabs
                .iter()
                .find(|t| exists(&t.path))
                .map(|t| t.path.clone())
                .unwrap_or_default()
        };
        out
    }
}

/// Glued-Excel state shared by commands and the monitor thread.
/// `gen` increments on every resize/hide/open mutation so the
/// diagnostics prove which request won (B1: last writer wins,
/// monitor can never resurrect a hidden Excel or an old rect).
/// Iterasi 2: `opening`/`open_id` placeholder state is installed
/// BEFORE the COM open runs, so a hide/resize landing during the
/// (slow) COM call is recorded in `visible`/`rect`/`gen` and
/// wins when the Excel window finally appears — Excel never
/// tembus to another service/modal after a hide during open.
/// `cancel` records detach/close requested during open.
#[derive(Clone)]
pub struct EmbedState {
    pub excel_hwnd: isize,
    pub owner_hwnd: isize,
    pub orig_style: isize,
    pub orig_ex_style: isize,
    pub rect: EmbedRect,
    pub visible: bool,
    pub path: String,
    pub diag: String,
    pub gen: u64,
    pub com_diag: String,
    pub opening: bool,
    pub open_id: u64,
    pub cancel: String,
    pub diag_hidden: bool,
    pub prev_hwnd: isize,
    pub prev_orig_style: isize,
    pub prev_orig_ex_style: isize,
}

pub enum TickOutcome {
    Running,
    Closed(String),
    Gone,
}
/// Laporan tick monitor (veto ronde 2 blocker 4): stabil
/// EKSPLISIT dari settled teramati / hidden, bukan substring
/// diag. Monitor memakai ini untuk sleep 1000ms.
pub struct TickReport {
    pub outcome: TickOutcome,
    pub stable: bool,
}

fn append_com(st: &mut EmbedState) {
    if !st.com_diag.is_empty() {
        st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
    }
}

/// Diag for a hide / resize-visible=false: seq + visible=false
/// on the FIRST line (iterasi 2), previous rect diag kept below
/// so one screenshot still shows the last measured rect.
fn diag_hidden(st: &mut EmbedState, reason: &str) {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let prev = if st.diag.is_empty() {
        "diag rect terakhir: belum ada pengukuran rect.".to_string()
    } else {
        format!("--- diag rect terakhir ---\n{}", st.diag)
    };
    st.diag = format!(
        "Lokana v{} Excel diag seq={} t={} visible=false ({})\n{}",
        env!("CARGO_PKG_VERSION"),
        st.gen,
        now_ms,
        reason,
        prev
    );
    st.diag_hidden = true;
}

/// Resize/show request (veto korektor: lock TIDAK dipegang
/// selama Win32 cross-process glue). Pola snapshot: mutasi
/// state di bawah lock, lepas lock, glue, ambil lock lagi
/// dan terapkan diag hanya bila gen masih sama. Hide/resize
/// yang mendarat selama glue menaikkan gen, jadi diag basi
/// tidak menimpa dan intent terakhir menang; bila intent
/// terakhir hidden, Excel disembunyikan ulang sesudah glue.
pub fn apply_resize(
    state: &std::sync::Mutex<Option<EmbedState>>,
    rect: EmbedRect,
    visible: bool,
) {
    // Veto ronde 2 blocker 2: lock state hanya untuk mutasi/
    // snapshot; SEMUA Win32 cross-process (owner_usable,
    // glue, show) di luar lock, intent terakhir dicek lagi
    // sesudah glue.
    let (excel, owner, gen, opening) = {
        let mut guard = lock_recover(state);
        let Some(st) = guard.as_mut() else { return };
        if visible
            && st.visible
            && !st.opening
            && !st.diag_hidden
            && !embed_rect_changed(&st.rect, &rect)
        {
            return;
        }
        st.gen += 1;
        st.rect = rect;
        st.visible = visible;
        if st.opening && st.excel_hwnd == 0 && !visible {
            diag_hidden(st, "resize visible=false selama Excel dibuka (COM)");
        }
        #[cfg(not(target_os = "windows"))]
        if !visible {
            diag_hidden(st, "resize visible=false");
        }
        (st.excel_hwnd, st.owner_hwnd, st.gen, st.opening)
    };
    #[cfg(target_os = "windows")]
    {
        if opening && excel == 0 {
            return;
        }
        if visible && embed_win::owner_usable(owner) {
            let diag = embed_win::glue(excel, owner, rect, true, gen, GlueIntent::Geometry);
            let mut hide_hwnd = 0;
            {
                let mut guard = lock_recover(state);
                if let Some(st) = guard.as_mut() {
                    if st.gen == gen && st.excel_hwnd == excel && st.visible {
                        st.diag = diag;
                        st.diag_hidden = false;
                        append_com(st);
                    } else if !st.visible {
                        // Hide mendarat selama glue: intent
                        // terakhir menang, sembunyikan ulang
                        // di luar lock.
                        hide_hwnd = st.excel_hwnd;
                    }
                }
            }
            if hide_hwnd != 0 {
                embed_win::show(hide_hwnd, false);
            }
        } else {
            embed_win::show(excel, false);
            let mut guard = lock_recover(state);
            if let Some(st) = guard.as_mut() {
                if st.gen == gen && !st.diag_hidden {
                    diag_hidden(
                        st,
                        if visible {
                            "owner minimize/tidak terlihat"
                        } else {
                            "resize visible=false"
                        },
                    );
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (excel, owner, gen, opening);
}

/// Hide request: state dicatat di bawah lock, ShowWindow di
/// luar lock, hanya transisi nyata yang menyentuh.
pub fn apply_hide(state: &std::sync::Mutex<Option<EmbedState>>) {
    let hide_hwnd = {
        let mut guard = lock_recover(state);
        let Some(st) = guard.as_mut() else { return };
        if !st.visible && st.diag_hidden && !st.opening {
            return;
        }
        st.gen += 1;
        st.visible = false;
        diag_hidden(
            st,
            if st.opening {
                "hide selama Excel dibuka (COM)"
            } else {
                "hide"
            },
        );
        st.excel_hwnd
    };
    #[cfg(target_os = "windows")]
    if hide_hwnd != 0 {
        embed_win::show(hide_hwnd, false);
    }
}

/// One monitor tick (veto ronde 2 blocker 2+4): lock tidak
/// dipegang selama Win32 apa pun; settled = nol sentuhan;
/// glue monitor maks 1/dtk (allow_glue dari loop monitor,
/// diag/Enum tidak 8,3/dtk); stabil eksplisit di TickReport.
pub fn monitor_tick(
    state: &std::sync::Mutex<Option<EmbedState>>,
    excel_hwnd: isize,
    allow_glue: bool,
) -> TickReport {
    let snapshot = {
        let guard = lock_recover(state);
        match guard.as_ref() {
            Some(st) if st.excel_hwnd == excel_hwnd => st.clone(),
            _ => return TickReport { outcome: TickOutcome::Gone, stable: false },
        }
    };
    #[cfg(target_os = "windows")]
    {
        if snapshot.opening {
            return TickReport { outcome: TickOutcome::Running, stable: false };
        }
        if !embed_win::alive(snapshot.excel_hwnd) {
            embed_win::forget(snapshot.excel_hwnd);
            let mut guard = lock_recover(state);
            if let Some(st) = guard.as_ref() {
                if st.excel_hwnd == excel_hwnd && st.open_id == snapshot.open_id {
                    let path = st.path.clone();
                    *guard = None;
                    return TickReport {
                        outcome: TickOutcome::Closed(path),
                        stable: false,
                    };
                }
            }
            return TickReport { outcome: TickOutcome::Gone, stable: false };
        }
        if snapshot.visible && embed_win::owner_usable(snapshot.owner_hwnd) {
            if embed_win::settled(
                snapshot.excel_hwnd,
                snapshot.owner_hwnd,
                snapshot.rect,
                true,
            ) {
                // Settled: nol sentuhan rect/style/owner.
                // Satu pengecualian z-order: fokus Lokana
                // raise Excel sekali NOACTIVATE (free-native
                // tidak lagi di atas owner secara otomatis).
                embed_win::raise_once_if_owner_foreground(
                    snapshot.excel_hwnd, snapshot.owner_hwnd);
                embed_win::note_settled(snapshot.excel_hwnd);
                if allow_glue && embed_win::diag_refresh_due(snapshot.excel_hwnd) {
                    // Refresh diag penuh sekali (gate settled,
                    // tetap nol sentuhan) maks 1/dtk.
                    let diag = embed_win::glue(
                        snapshot.excel_hwnd, snapshot.owner_hwnd,
                        snapshot.rect, true, snapshot.gen, GlueIntent::Monitor,
                    );
                    let mut guard = lock_recover(state);
                    if let Some(st) = guard.as_mut() {
                        if st.gen == snapshot.gen
                            && st.excel_hwnd == excel_hwnd && st.visible
                        {
                            st.diag = diag;
                            st.diag_hidden = false;
                            append_com(st);
                        }
                    }
                }
                return TickReport { outcome: TickOutcome::Running, stable: true };
            }
            if !allow_glue {
                return TickReport { outcome: TickOutcome::Running, stable: false };
            }
            let diag = embed_win::glue(
                snapshot.excel_hwnd,
                snapshot.owner_hwnd,
                snapshot.rect,
                true,
                snapshot.gen,
                GlueIntent::Monitor,
            );
            let mut hide_hwnd = 0;
            {
                let mut guard = lock_recover(state);
                if let Some(st) = guard.as_mut() {
                    if st.gen == snapshot.gen
                        && st.excel_hwnd == excel_hwnd
                        && st.visible
                    {
                        st.diag = diag;
                        st.diag_hidden = false;
                        append_com(st);
                    } else if !st.visible {
                        hide_hwnd = st.excel_hwnd;
                    }
                }
            }
            if hide_hwnd != 0 {
                embed_win::show(hide_hwnd, false);
            }
            // Stabil eksplisit: settled teramati sesudah glue
            // (termasuk clamp terverifikasi), bukan substring.
            let stable = embed_win::settled(
                snapshot.excel_hwnd, snapshot.owner_hwnd, snapshot.rect, true);
            if stable {
                embed_win::note_settled(snapshot.excel_hwnd);
            }
            return TickReport { outcome: TickOutcome::Running, stable };
        }
        // Hidden / owner minimize: sembunyikan bila perlu,
        // stabil eksplisit.
        embed_win::show(snapshot.excel_hwnd, false);
        let mut guard = lock_recover(state);
        if let Some(st) = guard.as_mut() {
            if st.gen == snapshot.gen && !st.diag_hidden {
                diag_hidden(
                    st,
                    if st.visible {
                        "owner minimize/tidak terlihat"
                    } else {
                        "hide"
                    },
                );
            }
        }
        return TickReport { outcome: TickOutcome::Running, stable: true };
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (snapshot, allow_glue);
        TickReport { outcome: TickOutcome::Running, stable: true }
    }
}

/// True when the JS-derived physical scale disagrees with the
/// owner window DPI by >2%: stale vw snapshot or DPI-unaware
/// virtualization (B4/B5). Diagnostics flag it; mapping still
/// uses client/vw so WebView zoom cannot break the fit.
pub fn scale_vs_dpi_suspicious(sx: f64, dpi: u32) -> bool {
    if dpi == 0 {
        return false;
    }
    let expected = dpi as f64 / 96.0;
    (sx - expected).abs() / expected > 0.02
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(vw: f64, vh: f64, drawer_w: f64) -> EmbedRect {
        EmbedRect {
            x: 208.0,
            y: 80.0,
            w: vw - 208.0 - drawer_w,
            h: vh - 80.0,
            scale: 1.0,
            vw,
            vh,
            drawer_w,
            hide_sidebar: false,
            hide_header: false,
            tab_h: 0.0,
            pane_left: 0.0,
        }
    }

    #[test]
    fn closed_drawer_flush_with_client_edge_all_scales() {
        // Physical client 1920x1040 at 100/125/150%: CSS viewport
        // is fractional at 125/150, edges must still end flush.
        for scale in [1.0, 1.25, 1.5] {
            let (cw, ch) = (1920, 1040);
            let t = pane_target(
                &rect(cw as f64 / scale, ch as f64 / scale, 0.0),
                100,
                50,
                cw,
                ch,
            );
            assert_eq!(t.x + t.w, 100 + cw, "right edge scale {scale}");
            assert_eq!(t.y + t.h, 50 + ch, "bottom edge scale {scale}");
            assert_eq!(t.x, 100 + (208.0 * scale).round() as i32);
            assert_eq!(t.y, 50 + (80.0 * scale).round() as i32);
        }
    }

    #[test]
    fn odd_client_size_no_one_px_gap() {
        // 1919 physical px at 125% => vw 1535.2; v0.3.6 rounded
        // x and w separately and could end 1px short.
        let t = pane_target(&rect(1919.0 / 1.25, 1039.0 / 1.25, 0.0), 0, 0, 1919, 1039);
        assert_eq!(t.x + t.w, 1919);
        assert_eq!(t.y + t.h, 1039);
    }

    #[test]
    fn drawer_strip_shrinks_pane_from_right() {
        for drawer in [260.0, 320.0, 380.0, 480.0, 640.0] {
            let t = pane_target(&rect(1536.0, 864.0, drawer), 0, 0, 1920, 1080);
            // Panel left edge physical = (1536-drawer)*1.25.
            assert_eq!(t.x + t.w, ((1536.0 - drawer) * 1.25).round() as i32);
            assert_eq!(t.y + t.h, 1080);
        }
    }

    #[test]
    fn hidden_chrome_starts_at_origin() {
        let mut r = rect(1280.0, 800.0, 0.0);
        r.hide_sidebar = true;
        r.hide_header = true;
        let t = pane_target(&r, 30, 20, 1280, 800);
        assert_eq!((t.x, t.y, t.w, t.h), (30, 20, 1280, 800));
    }

    #[test]
    fn narrow_window_no_floor_overlap() {
        // vw 700, sidebar 208, drawer 380: remaining pane 112 logical, not the
        // old 200px floor forcing overlap at even narrower sizes.
        let t = pane_target(&rect(700.0, 600.0, 380.0), 0, 0, 700, 600);
        assert_eq!(t.w, 112);
        let t = pane_target(&rect(820.0, 600.0, 380.0), 0, 0, 820, 600);
        assert_eq!(t.x + t.w, 440, "flush with panel edge, no overlap");
    }

    #[test]
    fn insets_plausibility_and_compensation() {
        // Invisible resize border 7px sides/bottom, 0 top.
        assert_eq!(
            frame_insets((93, 44, 1927, 1087), (100, 44, 1920, 1080)),
            Some((7, 0, 7, 7))
        );
        // Stale DWM after a +100 move: negative inset, rejected.
        assert_eq!(
            frame_insets((193, 44, 2027, 1087), (100, 44, 1920, 1080)),
            None
        );
        // Absurd inset rejected.
        assert_eq!(frame_insets((0, 0, 2000, 1000), (100, 0, 1920, 1000)), None);
        let t = pane_target(&rect(1536.0, 864.0, 0.0), 0, 0, 1920, 1080);
        let (wx, wy, ww, wh) = compensated_window_rect(&t, (7, 0, 7, 7));
        // Visible bounds of that window rect land on target.
        assert_eq!(wx + 7, t.x);
        assert_eq!(wy, t.y);
        assert_eq!(wx + ww - 7, t.x + t.w);
        assert_eq!(wy + wh - 7, t.y + t.h);
    }

    #[test]
    fn top_inset_never_compensated_ribbon_stays_in_pane() {
        // v0.3.8 regression (ribbon hilang terpotong, langsung
        // Name Box): a ribbon-height top inset (caption+tabs+
        // ribbon body above the client rect) must NOT push the
        // window above the pane. Window top == pane top exactly,
        // for any measured top inset.
        use super::compensation_insets;
        assert_eq!(compensation_insets((8, 96, 8, 8)), (8, 0, 8, 8));
        assert_eq!(compensation_insets((0, 31, 0, 0)), (0, 0, 0, 0));
        let t = pane_target(&rect(1536.0, 864.0, 380.0), 0, 0, 1920, 1080);
        for top_inset in [0, 6, 31, 62, 96, 140] {
            let (wx, wy, ww, wh) =
                compensated_window_rect(&t, (7, top_inset, 7, 7));
            assert_eq!(wy, t.y, "window top flush pane top, inset {top_inset}");
            assert_eq!(wy + wh - 7, t.y + t.h);
            assert_eq!(wx + 7, t.x);
            assert_eq!(wx + ww - 7, t.x + t.w);
        }
    }

    #[test]
    fn glued_style_preserves_native_exactly() {
        use super::*;
        // Native Excel frame: hanya max/min box dicabut.
        let excel = WS_CAPTION_BIT | WS_THICKFRAME_BIT | WS_SYSMENU_BIT
            | WS_MINIMIZEBOX_BIT | WS_MAXIMIZEBOX_BIT | WS_VISIBLE_BIT;
        let want = glued_style(excel, excel);
        assert_eq!(want & WS_CAPTION_BIT, WS_CAPTION_BIT, "caption native kept");
        assert_eq!(want & WS_THICKFRAME_BIT, WS_THICKFRAME_BIT);
        assert_eq!(want & WS_SYSMENU_BIT, WS_SYSMENU_BIT);
        assert_eq!(want & WS_MAXIMIZEBOX_BIT, 0, "maxbox dicabut");
        assert_eq!(want & WS_MINIMIZEBOX_BIT, 0, "minbox dicabut");
        assert_eq!(want & WS_VISIBLE_BIT, WS_VISIBLE_BIT, "visible dari cur");
        // WS_POPUP native DIPERTAHANKAN (deviasi cabut popup
        // v0.3.10 belum A/B terhadap ribbon host h=0).
        let popup_native = excel | WS_POPUP_BIT;
        assert_eq!(
            glued_style(popup_native, popup_native) & WS_POPUP_BIT,
            WS_POPUP_BIT,
            "popup native tidak dicabut"
        );
        // State maximized/minimized dicabut, bit lain utuh.
        let other = 0x0000_8000isize; // WS_CLIPCHILDREN-ish bit asing
        let maxed = excel | WS_MAXIMIZE_BIT | other;
        let want = glued_style(maxed, excel);
        assert_eq!(want & WS_MAXIMIZE_BIT, 0);
        assert_eq!(want & other, other, "bit asing tidak disentuh");
        // Hidden cur: visible tidak dipaksa dari orig.
        let hidden = excel & !WS_VISIBLE_BIT;
        assert_eq!(glued_style(hidden, excel) & WS_VISIBLE_BIT, 0);
        // Sisa strip versi lama (orig caption ada, cur
        // kehilangan caption): dipulihkan dari orig.
        let stripped = WS_POPUP_BIT | WS_VISIBLE_BIT;
        let fixed = glued_style(stripped, excel);
        assert_eq!(fixed & WS_CAPTION_BIT, WS_CAPTION_BIT, "caption dipulihkan");
        assert_eq!(fixed & WS_POPUP_BIT, 0, "popup sisa strip ikut orig");
        // Orig belum tercatat: cur apa adanya minus max/min.
        assert_eq!(glued_style(popup_native, 0) & WS_POPUP_BIT, WS_POPUP_BIT);
        // Idempotent: tick glue tidak churn style.
        assert_eq!(glued_style(want, excel), want);
        assert_eq!(glued_style(fixed, excel), fixed);
    }

    #[test]
    fn ribbon_verdict_flags_collapsed_nc() {
        use super::ribbon_verdict;
        assert!(ribbon_verdict(Some(124), true).contains("di dalam pane"));
        assert!(ribbon_verdict(Some(62), true).contains("di dalam pane"));
        let hilang = ribbon_verdict(Some(0), false);
        assert!(hilang.contains("HILANG") && hilang.contains("caption=TIDAK ADA"));
        assert!(ribbon_verdict(Some(31), true).contains("HILANG"));
        assert!(ribbon_verdict(None, true).contains("tidak terbaca"));
    }

    #[test]
    fn ribbon_health_from_top_mso_rect_not_inset() {
        use super::{ribbon_health, RibbonHealth};
        // Full ribbon host.
        assert_eq!(ribbon_health(Some((110, 1200, true)), 1280), RibbonHealth::Full);
        assert_eq!(ribbon_health(Some((100, 640, true)), 1280), RibbonHealth::Full);
        // Tabs-only / single-line: belum penuh.
        assert_eq!(ribbon_health(Some((62, 1200, true)), 1280), RibbonHealth::BelumPenuh);
        // Papah v0.3.10: title bar ada, host h=0.
        assert_eq!(ribbon_health(Some((0, 1200, true)), 1280), RibbonHealth::Hilang);
        assert_eq!(ribbon_health(Some((110, 1200, false)), 1280), RibbonHealth::Hilang);
        assert_eq!(ribbon_health(None, 1280), RibbonHealth::Hilang);
        // Narrow host (not the ribbon strip) is not full.
        assert_eq!(ribbon_health(Some((110, 200, true)), 1280), RibbonHealth::BelumPenuh);
    }

    #[test]
    fn fit_unverified_while_ribbon_zero() {
        use super::{fit_verdict, RibbonHealth};
        assert!(fit_verdict(true, RibbonHealth::Full).contains("OK persis pane"));
        let v = fit_verdict(true, RibbonHealth::Hilang);
        assert!(v.contains("TIDAK TERVERIFIKASI"), "{v}");
        assert!(fit_verdict(true, RibbonHealth::BelumPenuh).contains("TIDAK TERVERIFIKASI"));
        assert!(fit_verdict(false, RibbonHealth::Full).contains("TIDAK BISA FIT"));
    }

    #[test]
    fn restore_never_gated_on_height_probe() {
        use super::{ribbon_restore_plan, RibbonProbe};
        // Probe throws entirely (all None): restore still runs.
        let plan = ribbon_restore_plan(RibbonProbe {
            height: None, visible: None, minimized: None,
            hide_ribbon: None, fullscreen: None, child_h: None, child_visible: None,
        });
        assert!(plan.show_toolbar && plan.set_visible && !plan.clear_fullscreen);
        assert!(plan.settle_reprobe);
        assert!(!plan.toggle_minimize && !plan.toggle_hide_ribbon);
        // Height sehat tapi child rect 0 (kasus audit):
        // SHOW.TOOLBAR jalan (child<=0), Visible sudah True
        // tidak di-set ulang (cermin PS, tanpa layout churn).
        let plan = ribbon_restore_plan(RibbonProbe {
            height: Some(178), visible: Some(true), minimized: Some(false),
            hide_ribbon: Some(false), fullscreen: Some(false), child_h: Some(0), child_visible: Some(true),
        });
        assert!(plan.show_toolbar && !plan.set_visible && plan.settle_reprobe);
        // Semua sehat terukur: tidak ada set/toggle sama sekali.
        let plan = ribbon_restore_plan(RibbonProbe {
            height: Some(178), visible: Some(true), minimized: Some(false),
            hide_ribbon: Some(false), fullscreen: Some(false),
            child_h: Some(178), child_visible: Some(true),
        });
        assert!(!plan.show_toolbar && !plan.set_visible
            && !plan.clear_fullscreen && !plan.toggle_minimize
            && !plan.toggle_hide_ribbon && plan.settle_reprobe);
        // HideRibbon pressed + child invisible (health
        // Hilang): toggle boleh walau h nominal.
        let plan = ribbon_restore_plan(RibbonProbe {
            height: Some(178), visible: Some(true), minimized: Some(false),
            hide_ribbon: Some(true), fullscreen: Some(false),
            child_h: Some(178), child_visible: Some(false),
        });
        assert!(plan.toggle_hide_ribbon);
        // HideRibbon pressed: toggle it back; minimized too.
        let plan = ribbon_restore_plan(RibbonProbe {
            height: Some(0), visible: Some(false), minimized: Some(true),
            hide_ribbon: Some(true), fullscreen: Some(true), child_h: Some(0), child_visible: Some(true),
        });
        assert!(plan.toggle_hide_ribbon && plan.toggle_minimize);
        // HideRibbon pressed tapi child terukur sehat/belum
        // terukur: JANGAN toggle (toggle buta bisa
        // menyembunyikan ribbon sehat).
        for child_h in [Some(110), Some(62), None] {
            let plan = ribbon_restore_plan(RibbonProbe {
                height: Some(178), visible: Some(true), minimized: Some(false),
                hide_ribbon: Some(true), fullscreen: Some(false), child_h, child_visible: Some(true),
            });
            assert!(!plan.toggle_hide_ribbon, "child_h={child_h:?} tidak toggle HideRibbon");
        }
    }

    #[test]
    fn wrong_instance_reassert_is_failure() {
        use super::reassert_accepted;
        assert!(reassert_accepted(1234, 1234));
        assert!(!reassert_accepted(9999, 1234), "wrong instance bukan sukses");
        assert!(!reassert_accepted(0, 1234));
    }

    #[test]
    fn watchdog_throttled_and_capped() {
        use super::{ribbon_reassert_due, RibbonHealth, RIBBON_REASSERT_MAX};
        assert!(ribbon_reassert_due(RibbonHealth::Hilang, 0, 0, 20_000));
        assert!(!ribbon_reassert_due(RibbonHealth::Full, 0, 0, 20_000));
        assert!(!ribbon_reassert_due(RibbonHealth::Hilang, 1, 9_000, 20_000), "cooldown");
        assert!(!ribbon_reassert_due(
            RibbonHealth::Hilang, RIBBON_REASSERT_MAX, 0, 999_999
        ), "cap per open");
        assert!(ribbon_reassert_due(RibbonHealth::BelumPenuh, 0, 0, 20_000));
    }

    #[test]
    fn watchdog_stops_when_com_healthy_child_zero() {
        use super::{com_ribbon_healthy, watchdog_should_stop, RibbonHealth};
        let sehat = "ribbonHeight=178->178 ribbonVisible=True->True hideRibbon=False->False";
        assert!(com_ribbon_healthy(sehat));
        assert!(watchdog_should_stop(sehat, RibbonHealth::Hilang),
            "COM sehat + child 0 = berhenti spawn");
        assert!(!watchdog_should_stop(sehat, RibbonHealth::Full));
        assert!(!watchdog_should_stop(sehat, RibbonHealth::BelumPenuh),
            "tabs-only masih boleh dicoba pulihkan");
        let sakit = "ribbonHeight=0->0 ribbonVisible=False->False";
        assert!(!com_ribbon_healthy(sakit));
        assert!(!watchdog_should_stop(sakit, RibbonHealth::Hilang),
            "COM sakit = restore masih masuk akal");
        assert!(!com_ribbon_healthy("attach=gagal restore TIDAK diterapkan"));
        assert!(!com_ribbon_healthy("ribbonHeight=?->? ribbonVisible=?->?"));
    }

    #[test]
    fn hide_ribbon_gate_absent_is_minus_one_not_zero() {
        use super::{hide_ribbon_gate, RibbonHealth};
        // Absent = (-1,-1) belum terukur, jangan toggle buta.
        assert_eq!(hide_ribbon_gate(None, RibbonHealth::Hilang), (-1, -1));
        // Hilang terukur h=0: gate terbuka.
        assert_eq!(hide_ribbon_gate(Some((0, 1200, true)), RibbonHealth::Hilang), (0, 1));
        // Hilang invisible h nominal: gate terbuka via vis=0.
        assert_eq!(hide_ribbon_gate(Some((178, 1200, false)), RibbonHealth::Hilang), (178, 0));
        // Full/BelumPenuh: gate tertutup walau h terbaca.
        assert_eq!(hide_ribbon_gate(Some((178, 1200, true)), RibbonHealth::Full), (-1, -1));
        assert_eq!(hide_ribbon_gate(Some((62, 1200, true)), RibbonHealth::BelumPenuh), (-1, -1));
    }

    #[test]
    fn watchdog_stop_resets_on_hide_then_visible() {
        use super::{watchdog_tick_decision, WatchdogTick};
        // Skenario veto persis: watchdog stopped saat visible,
        // user pindah layanan (hide), lalu kembali (visible).
        // Hide WAJIB mengosongkan was_visible walau stopped,
        // show berikut WAJIB reset budget + bersihkan stopped.
        let (tick, was) = watchdog_tick_decision(false, true, true);
        assert_eq!(tick, WatchdogTick::Hidden, "hide ditangani sebelum stopped");
        assert!(!was, "hide mengosongkan was_visible walau stopped");
        let (tick, was) = watchdog_tick_decision(true, was, true);
        assert_eq!(tick, WatchdogTick::Run { reset: true },
            "show sesudah hide me-reset budget/stopped (tidak mati permanen)");
        assert!(was);
        // Visible terus + stopped (tanpa hide di tengah):
        // tetap stopped, tidak reset diam-diam tiap tick.
        let (tick, was) = watchdog_tick_decision(true, true, true);
        assert_eq!(tick, WatchdogTick::Stopped);
        assert!(was);
        // Visible normal: run tanpa reset; transisi dari
        // hidden: run dengan reset (backoff tetap jalan).
        assert_eq!(watchdog_tick_decision(true, true, false),
            (WatchdogTick::Run { reset: false }, true));
        assert_eq!(watchdog_tick_decision(true, false, false),
            (WatchdogTick::Run { reset: true }, true));
        // Hidden berulang idempotent.
        assert_eq!(watchdog_tick_decision(false, false, true),
            (WatchdogTick::Hidden, false));
        assert_eq!(watchdog_tick_decision(false, false, false),
            (WatchdogTick::Hidden, false));
    }

    #[test]
    fn watchdog_backoff_exponential_and_capped_at_two() {
        use super::{ribbon_backoff_ms, ribbon_reassert_due, RibbonHealth, RIBBON_REASSERT_MAX};
        assert_eq!(RIBBON_REASSERT_MAX, 2, "maks 2 attempt lalu diam");
        assert_eq!(ribbon_backoff_ms(0), Some(15_000));
        assert_eq!(ribbon_backoff_ms(1), Some(30_000));
        assert_eq!(ribbon_backoff_ms(2), None);
        // Attempt 2 tidak due walau menunggu sangat lama.
        assert!(!ribbon_reassert_due(RibbonHealth::Hilang, 2, 0, 999_999_999));
        // Cooldown antar-reassert >=15s (veto): attempt 1
        // butuh 30s sejak attempt 0.
        assert!(!ribbon_reassert_due(RibbonHealth::Hilang, 1, 0, 29_999));
        assert!(ribbon_reassert_due(RibbonHealth::Hilang, 1, 0, 30_000));
        assert!(!ribbon_reassert_due(RibbonHealth::Hilang, 0, 0, 14_999));
        assert!(ribbon_reassert_due(RibbonHealth::Hilang, 0, 0, 15_000));
    }

    #[test]
    fn hung_circuit_breaker_opens_after_two() {
        use super::hung_circuit_open;
        assert!(!hung_circuit_open(0));
        assert!(!hung_circuit_open(1), "satu deteksi bisa Excel sibuk sesaat");
        assert!(hung_circuit_open(2));
        assert!(hung_circuit_open(9));
    }

    #[test]
    fn geometry_debounce_one_px() {
        use super::{embed_rect_changed, geometry_changed};
        assert!(!geometry_changed((100, 44, 1200, 800), (101, 44, 1200, 800)), "<=1px diam");
        assert!(!geometry_changed((100, 44, 1200, 800), (100, 45, 1199, 801)));
        assert!(geometry_changed((100, 44, 1200, 800), (102, 44, 1200, 800)), ">1px jalan");
        assert!(geometry_changed((100, 44, 1200, 800), (100, 44, 1200, 700)));
        let a = rect(1536.0, 864.0, 380.0);
        let mut b = a;
        assert!(!embed_rect_changed(&a, &b), "rect identik dedupe");
        b.drawer_w += 1.0;
        assert!(!embed_rect_changed(&a, &b), "drawer +1px dedupe");
        b.drawer_w += 40.0;
        assert!(embed_rect_changed(&a, &b), "panel drag >1px refit");
        let mut c = a;
        c.hide_sidebar = true;
        assert!(embed_rect_changed(&a, &c), "chrome berubah jalan");
    }

    #[test]
    fn monitor_sleep_adaptive() {
        use super::monitor_sleep_ms;
        assert_eq!(monitor_sleep_ms(false, false), 120, "recovery cepat");
        assert_eq!(monitor_sleep_ms(true, false), 1000, "stabil maks 1/dtk");
        assert_eq!(monitor_sleep_ms(true, true), 2000, "hung circuit diam");
        assert_eq!(monitor_sleep_ms(false, true), 2000);
    }

    #[test]
    fn glue_token_bucket_and_circuit_30s() {
        use super::glue_retry_wait_ms;
        assert_eq!(glue_retry_wait_ms(0), 2_000, "token 1 per 2dtk");
        assert_eq!(glue_retry_wait_ms(2), 2_000);
        assert_eq!(glue_retry_wait_ms(3), 30_000, "3 gagal = circuit 30dtk");
        assert_eq!(glue_retry_wait_ms(9), 30_000);
    }

    #[test]
    fn ab_no_owner_keeps_max_min_box() {
        use super::*;
        // Free-native DEFAULT: tanpa strip apa pun, box +
        // state maximize native utuh persis.
        let excel = WS_CAPTION_BIT | WS_THICKFRAME_BIT | WS_SYSMENU_BIT
            | WS_MINIMIZEBOX_BIT | WS_MAXIMIZEBOX_BIT | WS_VISIBLE_BIT
            | WS_MAXIMIZE_BIT;
        assert_eq!(free_native_style(excel, excel), excel);
        assert_eq!(glued_style_ab(excel, excel, true), excel);
        // Legacy fallback env=0: strip lama tetap tersedia.
        let legacy = glued_style_ab(excel, excel, false);
        assert_eq!(legacy & WS_MAXIMIZEBOX_BIT, 0);
        assert_eq!(legacy & WS_MAXIMIZE_BIT, 0);
        // Env mapping: unset/=1 free-native, =0 legacy.
        assert!(free_native_from_env(None));
        assert!(free_native_from_env(Some("1")));
        assert!(!free_native_from_env(Some("0")));
        // Sisa strip lama dipulihkan, bukan distrip ulang.
        let stripped = WS_POPUP_BIT | WS_VISIBLE_BIT;
        let orig = excel & !WS_MAXIMIZE_BIT;
        assert_eq!(free_native_style(stripped, orig) & WS_CAPTION_BIT,
            WS_CAPTION_BIT);
        // Strip legacy persis (caption utuh, box dicabut):
        // box dipulihkan walau orig = cur ter-strip
        // (adopsi orphan, fresh_orig tertangkap ter-strip).
        let legacy_stripped = excel
            & !(WS_MAXIMIZEBOX_BIT | WS_MINIMIZEBOX_BIT | WS_MAXIMIZE_BIT);
        let fixed = free_native_style(legacy_stripped, legacy_stripped);
        assert_ne!(fixed & WS_MAXIMIZEBOX_BIT, 0, "maxbox sisa strip dipulihkan");
        assert_ne!(fixed & WS_MINIMIZEBOX_BIT, 0, "minbox sisa strip dipulihkan");
        assert_eq!(free_native_style(fixed, fixed), fixed, "idempotent");
        // Caption hilang di cur DAN orig: frame native utuh.
        let fixed = free_native_style(stripped, stripped);
        assert_ne!(fixed & WS_CAPTION_BIT, 0);
        assert_ne!(fixed & WS_MAXIMIZEBOX_BIT, 0);
        assert_eq!(fixed & WS_POPUP_BIT, 0, "popup strip dicabut");
        assert_eq!(free_native_style(fixed, fixed), fixed, "idempotent");
    }

    #[test]
    fn owner_cleanup_once_free_native() {
        use super::{owner_action, OwnerAction};
        // Adopsi owned Lokana lama: bersihkan sekali.
        assert_eq!(owner_action(true, 111, 111, false), OwnerAction::ClearLokanaOwner);
        assert_eq!(owner_action(true, 0, 111, false), OwnerAction::Keep);
        // Owner Lokana lama pasca-restart (hwnd beda, stale/
        // se-proses): tetap dibersihkan, bukan dibiarkan.
        assert_eq!(owner_action(true, 222, 111, true), OwnerAction::ClearLokanaOwner);
        // Owner pihak lain yang hidup dibiarkan.
        assert_eq!(owner_action(true, 222, 111, false), OwnerAction::Keep);
        // Legacy fallback memasang owner Lokana.
        assert_eq!(owner_action(false, 0, 111, false), OwnerAction::SetLokanaOwner);
        assert_eq!(owner_action(false, 111, 111, false), OwnerAction::Keep);
    }

    #[test]
    fn top_mso_only_top_strip_not_status_bar() {
        use super::{mso_wait_satisfied, select_top_mso};
        // Window 100..900; ribbon host 100..278, status bar
        // 878..900. Keduanya MsoCommandBar.
        let rows = [(878, 900, 100, 1300, true), (100, 278, 100, 1300, true)];
        assert_eq!(select_top_mso(&rows, 100, 900), Some((178, 1200, true)));
        // Ribbon host hilang, hanya status bar: absent,
        // BUKAN h=22 status bar.
        let rows = [(878, 900, 100, 1300, true)];
        assert_eq!(select_top_mso(&rows, 100, 900), None);
        // Host kolaps h=0 di atas tetap terpilih (gate).
        let rows = [(100, 100, 100, 1300, true), (878, 900, 100, 1300, true)];
        assert_eq!(select_top_mso(&rows, 100, 900), Some((0, 1200, true)));
        // Wait criteria Full saja.
        assert!(mso_wait_satisfied(Some((178, 1200, true)), 1280));
        assert!(!mso_wait_satisfied(Some((62, 1200, true)), 1280));
        assert!(!mso_wait_satisfied(Some((178, 1200, false)), 1280));
        assert!(!mso_wait_satisfied(None, 1280));
    }

    #[test]
    fn user_detach_not_fought_reattach_explicit() {
        use super::*;
        // Drag user: posisi pindah, ukuran sama.
        assert!(user_moved_window((100, 100, 1300, 900), (300, 200, 1500, 1000)));
        // Resize tepi kiri: kanan tetap.
        assert!(user_moved_window((100, 100, 1300, 900), (200, 100, 1300, 900)));
        // Clamp/layout: top-left tetap, ukuran berubah.
        assert!(!user_moved_window((100, 100, 1300, 900), (100, 100, 1400, 950)));
        assert!(!user_moved_window((100, 100, 1300, 900), (102, 101, 1302, 901)));
        let base = DetachedInput {
            intent: GlueIntent::Monitor, show: true,
            show_transition: false, was_detached: false,
            verified_before: true, same_target: true,
            same_show: true, user_moved: true,
            zoomed: false, iconic: false,
            settled_ms: Some(5_000),
        };
        assert_eq!(detached_decision(&base), DetachedDecision::DetachNow);
        // Maximize user sesudah settled juga detached.
        assert_eq!(detached_decision(&DetachedInput {
            user_moved: false, zoomed: true, ..base
        }), DetachedDecision::DetachNow);
        // Geometri Lokana berubah: tetap detached, tidak dilawan.
        assert_eq!(detached_decision(&DetachedInput {
            intent: GlueIntent::Geometry, was_detached: true,
            same_target: false, ..base
        }), DetachedDecision::StayDetached);
        // Klik tab (Explicit) reattach; show transition juga.
        assert_eq!(detached_decision(&DetachedInput {
            intent: GlueIntent::Explicit, was_detached: true, ..base
        }), DetachedDecision::Reattach);
        assert_eq!(detached_decision(&DetachedInput {
            was_detached: true, show_transition: true, ..base
        }), DetachedDecision::Reattach);
        // Self-shift <1,5dtk sesudah landing: dikoreksi,
        // bukan detached.
        assert_eq!(detached_decision(&DetachedInput {
            settled_ms: Some(120), ..base
        }), DetachedDecision::Attached);
        // Open pertama maximized dari sananya: bukan detached.
        assert_eq!(detached_decision(&DetachedInput {
            verified_before: false, user_moved: false,
            zoomed: true, ..base
        }), DetachedDecision::Attached);
        // Hide selalu boleh (modal/switch).
        assert_eq!(detached_decision(&DetachedInput {
            show: false, was_detached: true, ..base
        }), DetachedDecision::Attached);
    }

    #[test]
    fn raise_once_on_owner_focus_not_over_dialog() {
        use super::raise_decision;
        assert!(raise_decision(true, false, true, false, false, false));
        assert!(!raise_decision(true, true, true, false, false, false),
            "sudah di atas owner + bukan transisi = nol sentuhan");
        assert!(raise_decision(true, true, true, false, false, true),
            "di bawah owner foreground = sembuhkan pane tertutup");
        assert!(!raise_decision(true, false, true, false, true, true),
            "dialog Excel jangan ditutup raise");
        assert!(!raise_decision(true, false, false, false, false, true));
        assert!(!raise_decision(true, false, true, true, false, true),
            "detached tidak di-raise");
        assert!(!raise_decision(false, false, true, false, false, true),
            "Lokana bukan foreground = jangan rebut z-order aplikasi lain");
    }

    #[test]
    fn child_embed_default_move_hide_activate_return() {
        use super::*;
        // Default child-embed; free/legacy hanya env eksplisit.
        assert_eq!(embed_mode_from_env(None, None), EmbedMode::Child);
        assert_eq!(embed_mode_from_env(Some("child"), Some("0")), EmbedMode::Child);
        assert_eq!(embed_mode_from_env(Some("free"), None), EmbedMode::FreeNative);
        assert_eq!(embed_mode_from_env(None, Some("0")), EmbedMode::LegacyOwned);
        let excel = WS_POPUP_BIT | WS_CAPTION_BIT | WS_THICKFRAME_BIT
            | WS_SYSMENU_BIT | WS_MINIMIZEBOX_BIT | WS_MAXIMIZEBOX_BIT
            | WS_VISIBLE_BIT | WS_MAXIMIZE_BIT;
        let child = child_embed_style(excel);
        assert_ne!(child & WS_CHILD_BIT, 0);
        assert_ne!(child & WS_CLIPSIBLINGS_BIT, 0);
        assert_ne!(child & WS_VISIBLE_BIT, 0, "move-hide butuh tetap visible");
        for bit in [WS_POPUP_BIT, WS_MAXIMIZE_BIT, WS_MINIMIZE_BIT] {
            assert_eq!(child & bit, 0, "popup/state dicabut {bit:#x}");
        }
        // v0.3.19-4: frame native UTUH di child — caption,
        // sysmenu, thickframe, min/max box dipertahankan
        // (deviasi frame = keluarga kolaps ribbon A).
        for bit in [WS_CAPTION_BIT, WS_SYSMENU_BIT, WS_THICKFRAME_BIT,
                    WS_MINIMIZEBOX_BIT, WS_MAXIMIZEBOX_BIT] {
            assert_ne!(child & bit, 0, "frame native utuh {bit:#x}");
        }
        // Eskalasi watchdog: stopped -> relayout sekali ->
        // menyerah; tidak stopped = jalur biasa.
        assert_eq!(watchdog_escalation(false, false), WatchdogEscalation::Normal);
        assert_eq!(watchdog_escalation(false, true), WatchdogEscalation::Normal);
        assert_eq!(watchdog_escalation(true, false), WatchdogEscalation::RelayoutFrame);
        assert_eq!(watchdog_escalation(true, true), WatchdogEscalation::GiveUp);
        // Caption yang sudah ter-strip versi lama dipulihkan.
        let stripped = excel & !(WS_CAPTION_BIT | WS_SYSMENU_BIT);
        assert_ne!(child_embed_style(stripped) & WS_CAPTION_BIT, 0,
            "caption ter-strip dipulihkan glue child");
        // show(true) child move-hidden: kembali pane/restore,
        // tidak pernah ShowWindow di offset.
        assert_eq!(show_true_action(true, true, true, true),
            ShowTrueAction::MoveToPane);
        assert_eq!(show_true_action(true, true, false, true),
            ShowTrueAction::RestoreTopLevel);
        assert_eq!(show_true_action(true, true, true, false),
            ShowTrueAction::RestoreTopLevel);
        assert_eq!(show_true_action(true, false, true, true),
            ShowTrueAction::ShowWindow);
        assert_eq!(show_true_action(false, true, false, false),
            ShowTrueAction::ShowWindow);
        assert_eq!(child_embed_style(child), child, "idempotent");
        // Taskbar satu Lokana: APPWINDOW cabut di child/free.
        let ex = WS_EX_APPWINDOW_BIT | 0x200;
        assert_eq!(glued_exstyle(ex, EmbedMode::Child) & WS_EX_APPWINDOW_BIT, 0);
        let free_ex = glued_exstyle(ex, EmbedMode::FreeNative);
        assert_ne!(free_ex & WS_EX_TOOLWINDOW_BIT, 0);
        assert_eq!(free_ex & WS_EX_APPWINDOW_BIT, 0);
        assert_eq!(glued_exstyle(ex, EmbedMode::LegacyOwned), ex);
        // Move-hide terdeteksi, pane normal tidak.
        assert!(move_hidden_rect((-10000, -10000, -8800, -9200)));
        assert!(!move_hidden_rect((76, 44, 1400, 900)));
        assert!(!move_hidden_rect((-500, -200, 700, 600)), "monitor negatif bukan move-hide");
        // Aktivasi return/explicit, dialog tidak direbut.
        assert!(activate_on_return(true, true, false, false));
        assert!(activate_on_return(true, false, true, false));
        assert!(!activate_on_return(true, false, false, false), "geometry biasa nol rebut fokus");
        assert!(!activate_on_return(true, true, false, true), "dialog modal");
        assert!(!activate_on_return(false, true, true, false));
        // Reassert return seketika sekali, lalu backoff biasa.
        assert!(return_reassert_due(RibbonHealth::Hilang, true, 0));
        assert!(!return_reassert_due(RibbonHealth::Full, true, 0));
        assert!(!return_reassert_due(RibbonHealth::Hilang, false, 0));
        assert!(!return_reassert_due(RibbonHealth::Hilang, true, 1));
    }

    #[test]
    fn stale_vw_scale_flagged_against_dpi() {
        // JS snapshot vw=1536 (125%) but window already resized to
        // 1600 physical at 125% (true vw 1280): sx=1.042 vs DPI
        // scale 1.25 -> suspicious, diag must say so (B4).
        let t = pane_target(&rect(1536.0, 864.0, 0.0), 0, 0, 1600, 900);
        assert!(scale_vs_dpi_suspicious(t.sx, 120));
        let t = pane_target(&rect(1280.0, 720.0, 0.0), 0, 0, 1600, 900);
        assert!(!scale_vs_dpi_suspicious(t.sx, 120));
        assert!(!scale_vs_dpi_suspicious(1.25, 0));
    }


    #[test]
    fn fight_style_owner_vis_stops_after_three_reverts() {
        // Perilaku blocker 1: Excel mengembalikan style/
        // owner/vis tiap tick sesudah koreksi. Sentuhan:
        // awal + koreksi revert1 segera + koreksi revert2
        // sesudah token 2dtk, lalu revert3 = circuit 30dtk
        // nol sentuhan, probe sesudah circuit.
        use super::{fight_gate, FightDecision, FightInput};
        let base = FightInput {
            has_memory: true, same_target: true, same_show: true,
            needs_touch: true, hide_transition: false,
            show_transition: false, verified_clamp_recheck: false,
            verified_clamp_wait_ms: None, last_observed_ok: true,
            reverts: 0, now_ms: 0, next_retry_ms: 0, circuit_until_ms: 0,
        };
        // Revert1 terdeteksi 120ms sesudah landing awal.
        let (d, reverts, _) = fight_gate(&FightInput { now_ms: 120, ..base });
        assert_eq!(d, FightDecision::Allow);
        assert_eq!(reverts, 1);
        // Koreksi revert1 memasang token sampai 2120.
        // Revert2 terdeteksi 240: skip, tanpa sentuhan.
        let (d, reverts, _) = fight_gate(&FightInput {
            now_ms: 240, next_retry_ms: 2120, reverts, ..base });
        assert_eq!(d, FightDecision::SkipBackoff { wait_ms: 1880 });
        assert_eq!(reverts, 2);
        // Tick berikutnya keadaan masih salah tapi episode
        // sama (last_observed_ok=false): tidak dihitung lagi.
        let (d, reverts2, _) = fight_gate(&FightInput {
            now_ms: 360, next_retry_ms: 2120, reverts,
            last_observed_ok: false, ..base });
        assert!(matches!(d, FightDecision::SkipBackoff { .. }));
        assert_eq!(reverts2, 2, "episode sama tidak dobel hitung");
        // Token habis: koreksi revert2 jalan.
        let (d, reverts, _) = fight_gate(&FightInput {
            now_ms: 2120, next_retry_ms: 2120, reverts,
            last_observed_ok: false, ..base });
        assert_eq!(d, FightDecision::Allow);
        assert_eq!(reverts, 2);
        // Revert3: circuit 30dtk, berhenti menyentuh.
        let (d, reverts, circuit_until) = fight_gate(&FightInput {
            now_ms: 2240, next_retry_ms: 4120, reverts, ..base });
        assert_eq!(d, FightDecision::SkipCircuit { wait_ms: 30_000 });
        assert_eq!(reverts, 3);
        assert_eq!(circuit_until, 32_240);
        // Selama circuit: geometri baru pun tidak disentuh,
        // hide transisi tetap boleh (modal tidak tembus).
        let (d, _, _) = fight_gate(&FightInput {
            now_ms: 10_000, reverts, circuit_until_ms: circuit_until,
            same_target: false, last_observed_ok: false, ..base });
        assert!(matches!(d, FightDecision::SkipCircuit { .. }),
            "circuit berhenti menyentuh mutlak");
        let (d, _, _) = fight_gate(&FightInput {
            now_ms: 10_000, reverts, circuit_until_ms: circuit_until,
            hide_transition: true, ..base });
        assert_eq!(d, FightDecision::Allow, "hide transisi tetap boleh");
        // Ronde 3: show intent user (kembali dari modal/
        // layanan) satu sentuhan dikecualikan circuit,
        // circuit+reverts dipertahankan untuk koreksi
        // berikutnya (bukan reset diam-diam).
        let (d, reverts2, circuit2) = fight_gate(&FightInput {
            now_ms: 10_000, reverts, circuit_until_ms: circuit_until,
            same_show: false, show_transition: true,
            last_observed_ok: false, ..base });
        assert_eq!(d, FightDecision::Allow,
            "show saat circuit: satu sentuhan boleh");
        assert_eq!(reverts2, reverts, "show tidak reset reverts");
        assert_eq!(circuit2, circuit_until,
            "show tidak menghapus circuit");
        // Koreksi berikutnya (bukan transisi) tetap diblokir
        // circuit sampai habis.
        let (d, _, _) = fight_gate(&FightInput {
            now_ms: 10_120, reverts: reverts2,
            circuit_until_ms: circuit2, last_observed_ok: true,
            ..base });
        assert!(matches!(d, FightDecision::SkipCircuit { .. }),
            "koreksi sesudah show tetap bucket/circuit");
        // Sesudah circuit: satu probe koreksi boleh.
        let (d, _, _) = fight_gate(&FightInput {
            now_ms: 32_240, reverts, circuit_until_ms: circuit_until,
            last_observed_ok: false, ..base });
        assert_eq!(d, FightDecision::Allow, "probe sesudah circuit");
        // Geometri baru tanpa circuit: jalan segera (drag).
        let (d, _, _) = fight_gate(&FightInput {
            now_ms: 500, same_target: false, next_retry_ms: 9_999, ..base });
        assert_eq!(d, FightDecision::Allow);
        // Settled: nol sentuhan; reset fight hanya >=5dtk.
        let (d, _, _) = fight_gate(&FightInput {
            needs_touch: false, ..base });
        assert_eq!(d, FightDecision::Settled);
        assert_eq!(super::reverts_after_success(2, true, true), 2,
            "target sama: landed_fit tidak reset reverts");
        assert_eq!(super::reverts_after_success(2, false, true), 0,
            "target baru landing bersih: fight lama tidak dibawa");
        assert_eq!(super::reverts_after_success(2, true, false), 0);
        assert!(!super::fight_reset_due(Some(0), 4_999));
        assert!(super::fight_reset_due(Some(0), 5_000));
        assert!(!super::fight_reset_due(None, 99_999));
    }

    #[test]
    fn clamp_recheck_cycles_never_become_fight_circuit() {
        // Ronde 3 blocker 1: pane sempit, clamp minimum
        // terverifikasi. Siklus nyata: glue verifikasi clamp
        // (last_observed_ok=false) -> monitor settled-clamp
        // note_settled (last_observed_ok=true) -> recheck
        // 5dtk. Lama tiap recheck dihitung revert: 3 siklus
        // = circuit + diag salah tuduh selamanya. Sekarang
        // recheck bukan episode, berapa siklus pun.
        use super::{fight_gate, FightDecision, FightInput};
        let mut reverts = 0;
        let mut now = 0u64;
        for cycle in 0..6 {
            // Selama masa tunggu clamp: skip backoff, nol
            // sentuhan, reverts tidak bergerak.
            let (d, r, circuit) = fight_gate(&FightInput {
                has_memory: true, same_target: true,
                same_show: true, needs_touch: true,
                hide_transition: false, show_transition: false,
                verified_clamp_recheck: true,
                verified_clamp_wait_ms: Some(5_000),
                last_observed_ok: true, reverts,
                now_ms: now, next_retry_ms: now + 5_000,
                circuit_until_ms: 0,
            });
            assert_eq!(d, FightDecision::SkipBackoff { wait_ms: 5_000 },
                "siklus {cycle}: tunggu recheck clamp");
            assert_eq!((r, circuit), (reverts, 0));
            // Recheck due: Allow verifikasi ulang, BUKAN
            // revert walau last_observed_ok=true dari
            // note_settled clamp-settled.
            let (d, r, circuit) = fight_gate(&FightInput {
                has_memory: true, same_target: true,
                same_show: true, needs_touch: true,
                hide_transition: false, show_transition: false,
                verified_clamp_recheck: true,
                verified_clamp_wait_ms: None,
                last_observed_ok: true, reverts,
                now_ms: now + 5_000, next_retry_ms: now + 5_000,
                circuit_until_ms: 0,
            });
            assert_eq!(d, FightDecision::Allow,
                "siklus {cycle}: recheck clamp jalan");
            assert_eq!(r, 0,
                "siklus {cycle}: recheck clamp bukan revert");
            assert_eq!(circuit, 0, "clamp tidak pernah circuit");
            reverts = r;
            now += 5_000;
        }
        // Tapi Excel benar-benar melawan saat clamp (style
        // dikembalikan: caller verified_clamp_recheck=false
        // karena style_changed) tetap episode fight.
        let (d, r, _) = fight_gate(&FightInput {
            has_memory: true, same_target: true, same_show: true,
            needs_touch: true, hide_transition: false,
            show_transition: false, verified_clamp_recheck: false,
            verified_clamp_wait_ms: None, last_observed_ok: true,
            reverts: 0, now_ms: now, next_retry_ms: 0,
            circuit_until_ms: 0,
        });
        assert_eq!(d, FightDecision::Allow);
        assert_eq!(r, 1, "fight style nyata tetap dihitung");
    }

    #[test]
    fn show_transition_exempt_but_self_hide_correction_bucketed() {
        // Excel menyembunyikan diri (bukan transisi user):
        // caller show_transition=false, koreksi vis tetap
        // kena circuit. Show user tanpa circuit: Allow.
        use super::{fight_gate, FightDecision, FightInput};
        let base = FightInput {
            has_memory: true, same_target: true, same_show: true,
            needs_touch: true, hide_transition: false,
            show_transition: false, verified_clamp_recheck: false,
            verified_clamp_wait_ms: None, last_observed_ok: false,
            reverts: 3, now_ms: 10_000, next_retry_ms: 0,
            circuit_until_ms: 32_240,
        };
        let (d, _, _) = fight_gate(&base);
        assert!(matches!(d, FightDecision::SkipCircuit { .. }),
            "Excel hide sendiri: koreksi tetap circuit");
        let (d, r, c) = fight_gate(&FightInput {
            same_show: false, show_transition: true, ..base });
        assert_eq!(d, FightDecision::Allow);
        assert_eq!((r, c), (3, 32_240),
            "satu sentuhan show, fight memory utuh");
    }

    #[test]
    fn churn_window_is_sliding_sixty_seconds() {
        use super::churn_window_count;
        // Event lama di luar jendela tidak mengencerkan/
        // melebihkan laju sekarang (blocker 7).
        let events = [0, 1_000, 59_000, 60_000];
        assert_eq!(churn_window_count(&events, 60_000), 3,
            "hanya event <60dtk terakhir (event tepat 60dtk lalu keluar)");
        assert_eq!(churn_window_count(&[0, 60_000, 119_000], 120_000), 1);
        assert_eq!(churn_window_count(&[], 120_000), 0);
        assert_eq!(churn_window_count(&[120_000], 120_000), 1);
    }

    #[test]
    fn diag_full_throttle_and_monitor_single() {
        assert!(super::full_diag_due(None, 0));
        assert!(!super::full_diag_due(Some(0), 999));
        assert!(super::full_diag_due(Some(0), 1000));
        // Probe watchdog maks 1/dtk (dialog modal tidak
        // enumerasi 8,3/dtk di tick 120ms).
        assert!(super::watchdog_probe_due(None, 0));
        assert!(!super::watchdog_probe_due(Some(10_000), 10_120));
        assert!(!super::watchdog_probe_due(Some(10_000), 10_999));
        assert!(super::watchdog_probe_due(Some(10_000), 11_000));
        assert!(super::monitor_spawn_decision(false));
        assert!(!super::monitor_spawn_decision(true),
            "satu monitor per hwnd");
    }

    #[test]
    fn hung_watchdog_recovers_after_cooldown_without_budget_reset() {
        use super::{hung_recovery_decision, HungRecovery};
        assert_eq!(hung_recovery_decision(false, 0, 0, true),
            HungRecovery::NotStopped);
        assert_eq!(hung_recovery_decision(true, 30_000, 29_999, false),
            HungRecovery::WaitCooldown);
        assert_eq!(hung_recovery_decision(true, 30_000, 30_000, false),
            HungRecovery::Recovered,
            "responsif lagi = hidup lagi, bukan BERHENTI permanen");
        assert_eq!(hung_recovery_decision(true, 30_000, 30_000, true),
            HungRecovery::ExtendCooldown);
    }

    #[test]
    fn rpc_rejected_stops_watchdog() {
        use super::{com_rpc_rejected, watchdog_stop_reason, RibbonHealth};
        for r in [
            "attachErr=[nativeOM:0x80010001]",
            "Exception calling: -2147418111",
            "RPC_E_CALL_REJECTED",
            "Call was rejected by callee",
        ] {
            assert!(com_rpc_rejected(r), "{r}");
            assert!(watchdog_stop_reason(r, RibbonHealth::Hilang).is_some());
        }
        assert!(!com_rpc_rejected("attach=nativeOM ribbonHeight=0->0"));
        assert!(watchdog_stop_reason(
            "COM Excel timeout 8000ms", RibbonHealth::Hilang).is_some());
    }

    #[test]
    fn dll_cache_corrupt_recompile_once_then_fallback() {
        use super::{dll_cache_decision, oleacc_dll_name, DllCacheAction};
        assert_eq!(dll_cache_decision(false, None, false),
            DllCacheAction::CompileTempRenameThenLoad);
        assert_eq!(dll_cache_decision(true, None, false),
            DllCacheAction::Load);
        assert_eq!(dll_cache_decision(true, Some(true), false),
            DllCacheAction::Load);
        // Korup/parsial/pre-plant: hapus + compile ulang sekali.
        assert_eq!(dll_cache_decision(true, Some(false), false),
            DllCacheAction::DeleteRecompileOnceThenLoad);
        assert_eq!(dll_cache_decision(true, Some(false), true),
            DllCacheAction::GiveUpFallback);
        assert_eq!(oleacc_dll_name("abcdef0123456789deadbeef"),
            "LokanaOleacc-abcdef0123456789.dll",
            "nama membawa hash konten, bukan prediktabel v1");
    }

    #[test]
    fn inflight_guard_releases_on_panic_and_lock_recovers_poison() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let flag = AtomicBool::new(true);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = super::BoolGuard(&flag);
            panic!("simulasi panic watchdog");
        }));
        assert!(result.is_err());
        assert!(!flag.load(Ordering::SeqCst),
            "inflight lepas walau panic, tidak nyangkut");
        let m = std::sync::Mutex::new(41);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _g = m.lock().unwrap();
            panic!("poison");
        }));
        assert_eq!(*super::lock_recover(&m), 41,
            "lock poison pulih, tidak panic selamanya");
    }

    fn tab(path: &str) -> WorkbookTab {
        let name = path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(path)
            .to_string();
        WorkbookTab {
            ws_id: "ws1".into(),
            rel: name.clone(),
            path: path.into(),
            name,
        }
    }

    #[test]
    fn workbook_tabs_dedupe_same_file() {
        let mut tabs = WorkbookTabs::default();
        assert!(!tabs.open_tab(tab(r"D:\Data\Stok.xlsx")));
        assert!(!tabs.open_tab(tab(r"D:\Data\Piutang.xlsx")));
        // Same file, different case/slashes: activate existing.
        assert!(tabs.open_tab(tab("d:/data/stok.xlsx")));
        assert_eq!(tabs.tabs.len(), 2);
        assert_eq!(tabs.active_tab().unwrap().name, "stok.xlsx");
    }

    #[test]
    fn workbook_tabs_close_picks_neighbour_then_empty() {
        let mut tabs = WorkbookTabs::default();
        for p in [r"D:\A.xlsx", r"D:\B.xlsx", r"D:\C.xlsx"] {
            tabs.open_tab(tab(p));
        }
        tabs.activate(r"D:\B.xlsx");
        // Close active middle -> right neighbour.
        assert_eq!(tabs.close_tab(r"D:\B.xlsx").unwrap().name, "C.xlsx");
        // Close inactive -> active unchanged.
        assert_eq!(tabs.close_tab(r"D:\A.xlsx").unwrap().name, "C.xlsx");
        // Close last -> empty state, no active.
        assert!(tabs.close_tab(r"D:\C.xlsx").is_none());
        assert!(tabs.tabs.is_empty() && tabs.active_path.is_empty());
        // Closing unknown path is a no-op.
        assert!(tabs.close_tab(r"D:\X.xlsx").is_none());
    }

    #[test]
    fn workbook_tabs_neighbour_right_then_left_skip_missing() {
        // Blocker 6: workbook ditutup dari Excel -> tetangga
        // kanan dulu, bukan tab pertama.
        let mut tabs = WorkbookTabs::default();
        for p in [r"D:\A.xlsx", r"D:\B.xlsx", r"D:\C.xlsx", r"D:\D.xlsx"] {
            tabs.open_tab(tab(p));
        }
        let names = |v: Vec<WorkbookTab>| {
            v.iter().map(|t| t.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(
            names(tabs.neighbour_candidates(r"D:\B.xlsx", |_| true)),
            vec!["C.xlsx", "D.xlsx", "A.xlsx"],
            "kanan berurutan lalu kiri terdekat"
        );
        assert_eq!(
            names(tabs.neighbour_candidates(r"D:\D.xlsx", |_| true)),
            vec!["C.xlsx", "B.xlsx", "A.xlsx"],
            "tab terakhir ditutup -> tetangga kiri"
        );
        assert_eq!(
            names(tabs.neighbour_candidates(r"D:\A.xlsx", |_| true)),
            vec!["B.xlsx", "C.xlsx", "D.xlsx"]
        );
        // File hilang dilewati, bukan jadi tetangga mati.
        assert_eq!(
            names(tabs.neighbour_candidates(
                r"D:\B.xlsx",
                |p| p != r"D:\C.xlsx"
            )),
            vec!["D.xlsx", "A.xlsx"]
        );
        assert!(tabs
            .neighbour_candidates(r"D:\X.xlsx", |_| true)
            .is_empty());
        assert!(tabs
            .neighbour_candidates(r"D:\B.xlsx", |_| false)
            .is_empty());
    }

    #[test]
    fn workbook_tabs_restore_marks_missing_and_falls_back() {
        let saved = WorkbookTabs {
            tabs: vec![tab(r"D:\A.xlsx"), tab(r"D:\Hilang.xlsx"), tab("d:/a.xlsx")],
            active_path: r"D:\Hilang.xlsx".into(),
        };
        let out = WorkbookTabs::restored(saved, |p| p == r"D:\A.xlsx");
        // Missing tab kept (marked by caller), duplicate dropped.
        assert_eq!(out.tabs.len(), 2);
        assert_eq!(out.active_path, r"D:\A.xlsx");
        // All missing: tabs kept, no active to reopen.
        let saved = WorkbookTabs {
            tabs: vec![tab(r"D:\Hilang.xlsx")],
            active_path: r"D:\Hilang.xlsx".into(),
        };
        let out = WorkbookTabs::restored(saved, |_| false);
        assert_eq!(out.tabs.len(), 1);
        assert!(out.active_path.is_empty());
    }

    #[test]
    fn tab_bar_shifts_excel_pane_down_ribbon_stays_inside() {
        // Tab bar 40 CSS px at 125%: Excel window top lands
        // 50 physical px below the old pane top, bottom edge
        // still flush, so title+ribbon+formula bar are fully
        // inside the embed rect and never under the tab bar.
        let mut r = rect(1536.0, 864.0, 380.0);
        let base = pane_target(&r, 0, 0, 1920, 1080);
        r.tab_h = 40.0;
        let t = pane_target(&r, 0, 0, 1920, 1080);
        assert_eq!(t.y, base.y + 50);
        assert_eq!(t.h, base.h - 50);
        assert_eq!(t.y + t.h, 1080);
        assert_eq!(t.x, base.x);
        assert_eq!(t.w, base.w);
        // Hidden header + tab bar: tab bar at very top.
        r.hide_header = true;
        let t = pane_target(&r, 0, 0, 1920, 1080);
        assert_eq!(t.y, 50);
        // Absurd tab_h clamped, pane never swallowed.
        r.tab_h = 5000.0;
        let t = pane_target(&r, 0, 0, 1920, 1080);
        assert_eq!(t.y, 100);
        assert!(t.h > 0);
    }

    #[test]
    fn embed_rect_roundtrip() {
        let r = EmbedRect {
            x: 10.0,
            y: 20.0,
            w: 800.0,
            h: 600.0,
            scale: 1.25,
            vw: 1536.0,
            vh: 864.0,
            drawer_w: 380.0,
            hide_sidebar: false,
            hide_header: false,
            tab_h: 0.0,
            pane_left: 0.0,
        };
        let j = serde_json::to_string(&r).unwrap();
        let back: EmbedRect = serde_json::from_str(&j).unwrap();
        assert_eq!(back.w, 800.0);
        assert_eq!(back.drawer_w, 380.0);
    }
}
