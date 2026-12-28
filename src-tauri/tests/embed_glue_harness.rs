// Lokana v0.3.8 Windows CI harness for the Excel glue rect.
//
// The dummy "Excel" window runs in a SEPARATE PROCESS (this test
// binary re-invoked with LOKANA_HARNESS_CHILD=1), PerMonitorV2
// DPI aware, starting with Excel's real frame style
// (WS_CAPTION|WS_THICKFRAME|WS_SYSMENU|min/max boxes,
// WS_EX_APPWINDOW|WS_EX_WINDOWEDGE) so production glue must
// strip it exactly as it strips Excel. The owner window lives
// in the parent process. Every positioning call is the
// production sodium_lib::embed_glue::embed_win::glue — no rect
// logic is reimplemented here; targets come from the production
// pane_target too.
//
// Korektor iterasi 2: varian dummy WS_POPUP native (style
// yang dipertahankan glued_style) dijalankan di akhir test
// yang sama (serial, tidak balapan fokus/z-order dengan test
// lain): glue/fit panel, hide/show, z-order di atas owner,
// fokus tidak dicuri, churn nol, popup+captions dipertahankan.
//
// Model kolaps ribbon SKENARIO TERPISAH (veto PR #29):
// A caption-strip -> host MsoCommandBar kolaps h=0 (pulih
//   bila caption dipulihkan glue), B SW_HIDE->show saat
//   switch (sesudah embed awal) -> host kolaps h=0 menetap.
//   Hide/show transisi reparent awal adalah skenario C,
//   dimitigasi aktivasi+reassert jalur open, bukan B.
//   Glue produksi wajib menghindari
//   keduanya (caption dipertahankan + move-hide). Harness
//   membuktikan glue tidak memicu model A/B dan geometri/
//   style/switch/churn benar — BUKAN bukti ribbon Excel
//   asli; itu hanya acceptance PC Papah.
//
// Honest limits: DPI scale 1.25/1.5 scenarios simulate the
// CSS->physical mapping arithmetic (vw = client/scale) on a
// 100% CI display; they do not prove real per-monitor DPI
// behaviour on Papah's PC. If DWM composition is off in CI the
// invisible-border delta measures 0 and the log says
// INCONCLUSIVE for that sub-check instead of passing silently.
#![cfg(target_os = "windows")]

use sodium_lib::embed_glue::embed_win;
use sodium_lib::embed_glue::{
    apply_hide, apply_resize, monitor_tick, pane_target, EmbedRect, EmbedState, GlueIntent,
    TickOutcome,
};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::*;

static POS_CHANGED: AtomicI32 = AtomicI32::new(0);
static STYLE_CHANGED: AtomicI32 = AtomicI32::new(0);
static MIN_W: AtomicI32 = AtomicI32::new(0);
static MIN_H: AtomicI32 = AtomicI32::new(0);
// Iterasi 2 dummy behaviours (veto B3/B5-harness):
// CUSTOM_INSET: WM_NCCALCSIZE insets the client rect after the
// frame strip, so compensation must execute with nonzero inset.
// INSET_ARM: enable CUSTOM_INSET on the NEXT window-pos change,
// so glue attempt 1 measures inset 0 and attempt 2 must
// compensate (percobaan>1 terbukti).
// REJECT: refuse the next N SetWindowPos moves (restore current
// rect in WM_WINDOWPOSCHANGING) — glue must retry on backoff.
// SHIFT_LEFT: shift own window +37,+23 after the next N glue
// moves — glue must recover, then churn zero.
static CUSTOM_INSET: AtomicBool = AtomicBool::new(false);
static INSET_ARM: AtomicBool = AtomicBool::new(false);
static REJECT: AtomicI32 = AtomicI32::new(0);
static SHIFT_LEFT: AtomicI32 = AtomicI32::new(0);
static SHIFTING: AtomicBool = AtomicBool::new(false);
static STATS_FILE: OnceLock<String> = OnceLock::new();
// Model kolaps A/B terpisah (lihat header file).
static MSO_HWND: std::sync::atomic::AtomicIsize =
    std::sync::atomic::AtomicIsize::new(0);
static COLLAPSED_CAPTION: AtomicBool = AtomicBool::new(false);
static COLLAPSED_HIDE: AtomicBool = AtomicBool::new(false);
static WAS_SW_HIDDEN: AtomicBool = AtomicBool::new(false);
static HIDE_MODEL_ARMED: AtomicBool = AtomicBool::new(false);
static MODEL_LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
fn model_log(msg: String) {
    if let Ok(mut log) = MODEL_LOG.lock() {
        if log.len() < 40 { log.push(msg); }
    }
}
fn apply_mso_model() {
    let mso = MSO_HWND.load(Ordering::SeqCst);
    if mso == 0 {
        return;
    }
    let collapsed = COLLAPSED_CAPTION.load(Ordering::SeqCst)
        || COLLAPSED_HIDE.load(Ordering::SeqCst);
    unsafe {
        let _ = SetWindowPos(
            HWND(mso as *mut core::ffi::c_void), None, 0, 0, 2000,
            if collapsed { 0 } else { 110 },
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

const WM_HARNESS_MIN: u32 = WM_APP + 2;
const WM_HARNESS_FRAME: u32 = WM_APP + 3;
const WM_HARNESS_MAXIMIZE: u32 = WM_APP + 4;
const WM_HARNESS_STATS: u32 = WM_APP + 5;
const WM_HARNESS_INSET_ARM: u32 = WM_APP + 6;
const WM_HARNESS_INSET_OFF: u32 = WM_APP + 7;
const WM_HARNESS_REJECT: u32 = WM_APP + 8;
const WM_HARNESS_SHIFT_ARM: u32 = WM_APP + 9;
const WM_HARNESS_FRAMECHANGED: u32 = WM_APP + 10;
const WM_HARNESS_SHIFT: u32 = WM_APP + 11;
const WM_HARNESS_ARM_HIDE: u32 = WM_APP + 12;

#[cfg(target_pointer_width = "64")]
unsafe fn set_long_harness(hwnd: HWND, idx: WINDOW_LONG_PTR_INDEX, val: isize) {
    SetWindowLongPtrW(hwnd, idx, val);
}
#[cfg(target_pointer_width = "32")]
unsafe fn set_long_harness(hwnd: HWND, idx: WINDOW_LONG_PTR_INDEX, val: isize) {
    SetWindowLongW(hwnd, idx, val as i32);
}

fn write_stats() {
    if let Some(path) = STATS_FILE.get() {
        let log = MODEL_LOG.lock().map(|l| l.join(" | ")).unwrap_or_default();
        let _ = std::fs::write(
            path,
            format!(
                "poschanged={} stylechanged={} collapsedCaption={} collapsedHide={} wasSwHidden={} modelLog=[{}]",
                POS_CHANGED.load(Ordering::SeqCst),
                STYLE_CHANGED.load(Ordering::SeqCst),
                COLLAPSED_CAPTION.load(Ordering::SeqCst),
                COLLAPSED_HIDE.load(Ordering::SeqCst),
                WAS_SW_HIDDEN.load(Ordering::SeqCst),
                log
            ),
        );
    }
}

unsafe extern "system" fn dummy_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_WINDOWPOSCHANGED => {
            POS_CHANGED.fetch_add(1, Ordering::SeqCst);
            if !SHIFTING.load(Ordering::SeqCst)
                && SHIFT_LEFT.load(Ordering::SeqCst) > 0
            {
                SHIFT_LEFT.fetch_sub(1, Ordering::SeqCst);
                let _ = PostMessageW(Some(hwnd), WM_HARNESS_SHIFT, WPARAM(0), LPARAM(0));
            }
        }
        WM_NCCALCSIZE => {
            // v0.3.10 Office-faithful NC model (veto): the
            // ribbon strip exists ONLY while WS_CAPTION is
            // present. With caption, total NC top = 96px
            // (caption+tabs+ribbon above Name Box). Without
            // caption the strip COLLAPSES to 0 — the v0.3.9
            // screenshot (langsung Name Box, tanpa tab). The
            // v0.3.8 dummy added 96 unconditionally after the
            // strip, modelling the opposite of Office and
            // certifying the bug as fixed.
            let proposed = if wparam.0 != 0 {
                (*(lparam.0 as *const NCCALCSIZE_PARAMS)).rgrc[0]
            } else {
                *(lparam.0 as *const RECT)
            };
            let r = DefWindowProcW(hwnd, msg, wparam, lparam);
            if CUSTOM_INSET.load(Ordering::SeqCst) {
                let style = embed_win::style(hwnd.0 as isize) as u32;
                let client = if wparam.0 != 0 {
                    &mut (*(lparam.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0]
                } else {
                    &mut *(lparam.0 as *mut RECT)
                };
                // Skenario A: strip NC 96 HANYA selama
                // WS_CAPTION ada. Caption dicabut = strip
                // kolaps ke 0 (model v0.3.10, bukan tautologi
                // strip-tetap-ada era child caption-strip).
                client.top = proposed.top
                    + if style & WS_CAPTION.0 != 0 { 96 } else { 0 };
            }
            return r;
        }
        WM_STYLECHANGED => {
            STYLE_CHANGED.fetch_add(1, Ordering::SeqCst);
            // Skenario A: caption hilang = host ribbon kolaps;
            // caption dipulihkan glue = host pulih (kecuali
            // skenario B sudah mengunci kolaps).
            let style = embed_win::style(hwnd.0 as isize) as u32;
            model_log(format!("stylechanged w={} style={style:#x}", wparam.0));
            COLLAPSED_CAPTION.store(style & WS_CAPTION.0 == 0, Ordering::SeqCst);
            apply_mso_model();
        }
        WM_SHOWWINDOW => {
            // Skenario B: ShowWindow(SW_HIDE) lalu show = host
            // ribbon kolaps menetap walau caption utuh.
            // lparam != 0 = parent closing/opening atau zoom
            // window lain (termasuk recalculation SetParent),
            // BUKAN SW_HIDE XLMAIN, jadi tidak dihitung.
            // Move-hide tidak mengirim WM_SHOWWINDOW false.
            model_log(format!("showwindow w={} l={} armed={}",
                wparam.0, lparam.0, HIDE_MODEL_ARMED.load(Ordering::SeqCst)));
            if !HIDE_MODEL_ARMED.load(Ordering::SeqCst) {
                // Transisi reparent awal (skenario C): Windows
                // hide/show sekali saat style/SetParent; jalur
                // open produksi mengaktivasi+reassert sesudahnya.
            } else if wparam.0 == 0 && lparam.0 == 0 {
                WAS_SW_HIDDEN.store(true, Ordering::SeqCst);
            } else if wparam.0 != 0 && lparam.0 == 0
                && WAS_SW_HIDDEN.load(Ordering::SeqCst) {
                COLLAPSED_HIDE.store(true, Ordering::SeqCst);
                apply_mso_model();
            }
        }
        WM_GETMINMAXINFO => {
            let r = DefWindowProcW(hwnd, msg, wparam, lparam);
            let info = &mut *(lparam.0 as *mut MINMAXINFO);
            // Excel xlNormal clamp simulation (B3): explicit
            // minimum tracking size when the parent sets one.
            info.ptMinTrackSize.x = MIN_W.load(Ordering::SeqCst);
            info.ptMinTrackSize.y = MIN_H.load(Ordering::SeqCst);
            info.ptMaxTrackSize.x = 10000;
            info.ptMaxTrackSize.y = 10000;
            info.ptMaxSize.x = 10000;
            info.ptMaxSize.y = 10000;
            return r;
        }
        WM_WINDOWPOSCHANGING => {
            // SetWindowPos alone does not enforce ptMinTrackSize;
            // an app that clamps its xlNormal size (Excel) does it
            // here. Imitate that clamp explicitly (B3).
            let r = DefWindowProcW(hwnd, msg, wparam, lparam);
            let pos = &mut *(lparam.0 as *mut WINDOWPOS);
            if INSET_ARM.load(Ordering::SeqCst)
                && !pos.flags.contains(SWP_NOMOVE)
                && !pos.flags.contains(SWP_NOSIZE)
            {
                // Inset appears DURING this move: glue measured
                // inset 0 before it, so its first attempt lands
                // content-inset and the retry must compensate.
                INSET_ARM.store(false, Ordering::SeqCst);
                CUSTOM_INSET.store(true, Ordering::SeqCst);
            }
            if REJECT.load(Ordering::SeqCst) > 0
                && !pos.flags.contains(SWP_NOMOVE)
                && !pos.flags.contains(SWP_NOSIZE)
            {
                // SetWindowPos ditolak sekali: window stays where
                // it was. Glue must not lock this wrong landing
                // in anti-churn memory; backoff retry recovers.
                REJECT.fetch_sub(1, Ordering::SeqCst);
                let mut cur = RECT::default();
                if GetWindowRect(hwnd, &mut cur).is_ok() {
                    pos.x = cur.left;
                    pos.y = cur.top;
                    pos.cx = cur.right - cur.left;
                    pos.cy = cur.bottom - cur.top;
                }
                return r;
            }
            if !pos.flags.contains(SWP_NOSIZE) {
                pos.cx = pos.cx.max(MIN_W.load(Ordering::SeqCst));
                pos.cy = pos.cy.max(MIN_H.load(Ordering::SeqCst));
            }
            return r;
        }
        WM_HARNESS_MIN => {
            MIN_W.store(wparam.0 as i32, Ordering::SeqCst);
            MIN_H.store(lparam.0 as i32, Ordering::SeqCst);
            return LRESULT(0);
        }
        WM_HARNESS_FRAME => {
            // v0.3.10: simulate a v0.3.9 stripped leftover
            // (caption/thickframe/sysmenu gone, WS_POPUP set) —
            // glue must RESTORE the frame, not strip further.
            let cur = embed_win::style(hwnd.0 as isize);
            let strip = (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0
                | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) as isize;
            set_long_harness(
                hwnd,
                GWL_STYLE,
                (cur & !strip) | WS_POPUP.0 as isize,
            );
            let cur_ex = embed_win::ex_style(hwnd.0 as isize);
            set_long_harness(
                hwnd,
                GWL_EXSTYLE,
                cur_ex | (WS_EX_APPWINDOW.0 | WS_EX_WINDOWEDGE.0) as isize,
            );
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            return LRESULT(0);
        }
        WM_HARNESS_MAXIMIZE => {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
            return LRESULT(0);
        }
        WM_HARNESS_ARM_HIDE => {
            WAS_SW_HIDDEN.store(false, Ordering::SeqCst);
            COLLAPSED_HIDE.store(false, Ordering::SeqCst);
            HIDE_MODEL_ARMED.store(true, Ordering::SeqCst);
            apply_mso_model();
            return LRESULT(0);
        }
        WM_HARNESS_STATS => {
            write_stats();
            return LRESULT(0);
        }
        WM_HARNESS_INSET_ARM => {
            INSET_ARM.store(true, Ordering::SeqCst);
            return LRESULT(0);
        }
        WM_HARNESS_INSET_OFF => {
            INSET_ARM.store(false, Ordering::SeqCst);
            CUSTOM_INSET.store(false, Ordering::SeqCst);
            let _ = SetWindowPos(
                hwnd, None, 0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            return LRESULT(0);
        }
        WM_HARNESS_REJECT => {
            REJECT.store(wparam.0 as i32, Ordering::SeqCst);
            return LRESULT(0);
        }
        WM_HARNESS_SHIFT_ARM => {
            SHIFT_LEFT.store(wparam.0 as i32, Ordering::SeqCst);
            return LRESULT(0);
        }
        WM_HARNESS_FRAMECHANGED => {
            let _ = SetWindowPos(
                hwnd, None, 0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            return LRESULT(0);
        }
        WM_HARNESS_SHIFT => {
            SHIFTING.store(true, Ordering::SeqCst);
            let mut cur = RECT::default();
            if GetWindowRect(hwnd, &mut cur).is_ok() {
                let _ = SetWindowPos(
                    hwnd, None, cur.left + 37, cur.top + 23, 0, 0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            SHIFTING.store(false, Ordering::SeqCst);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn create_window(
    class: &str,
    ex_style: WINDOW_EX_STYLE,
    style: WINDOW_STYLE,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    title: &str,
) -> HWND {
    unsafe {
        let class_w = wide(class);
        let title_w = wide(title);
        let instance = HINSTANCE(GetModuleHandleW(PCWSTR::null()).unwrap().0);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(dummy_proc),
            hInstance: instance,
            lpszClassName: PCWSTR(class_w.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            ex_style,
            PCWSTR(class_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            style,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(instance),
            None,
        )
        .expect("CreateWindowExW")
    }
}

unsafe extern "system" fn child_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_child(parent: HWND, class: &str, x: i32, y: i32, w: i32, h: i32) -> HWND {
    unsafe {
        let class_w = wide(class);
        let instance = HINSTANCE(GetModuleHandleW(PCWSTR::null()).unwrap().0);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(child_proc),
            hInstance: instance,
            lpszClassName: PCWSTR(class_w.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_w.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE,
            x,
            y,
            w,
            h,
            Some(parent),
            None,
            Some(instance),
            None,
        )
        .expect("CreateWindowExW child")
    }
}

fn child_main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let _ = STATS_FILE.set(std::env::var("LOKANA_HARNESS_STATS_FILE").unwrap());
    // Excel's starting frame: caption + thickframe + sysmenu +
    // min/max boxes, APPWINDOW + WINDOWEDGE ex-style.
    // Korektor iterasi 2: LOKANA_HARNESS_POPUP=1 = varian
    // WS_POPUP native. glued_style mempertahankan WS_POPUP
    // persis, jadi glue/hide/fit/z-order WAJIB terbukti pada
    // dummy popup juga, bukan hanya overlapped — dummy lama
    // tidak pernah punya popup sehingga jalur itu tak teruji.
    let popup = std::env::var("LOKANA_HARNESS_POPUP").is_ok();
    let dummy_style = if popup {
        WS_POPUP | WS_OVERLAPPEDWINDOW | WS_VISIBLE
    } else {
        WS_OVERLAPPEDWINDOW | WS_VISIBLE
    };
    let dummy = create_window(
        "LokanaHarnessDummy",
        WS_EX_APPWINDOW | WS_EX_WINDOWEDGE,
        dummy_style,
        200,
        200,
        900,
        600,
        "DummyExcel",
    );
    // v0.3.11: model Office children — top MsoCommandBar ribbon
    // host h=110 (verdict source) + EXCEL7 workbook below it.
    // Width 2000 so the host stays >= half the pane at every
    // drag width; height is what the verdict measures.
    let mso = create_child(dummy, "MsoCommandBar", 0, 0, 2000, 110);
    MSO_HWND.store(mso.0 as isize, Ordering::SeqCst);
    create_child(dummy, "EXCEL7", 0, 110, 2000, 400);
    let hwnd_file = std::env::var("LOKANA_HARNESS_HWND_FILE").unwrap();
    std::fs::write(&hwnd_file, format!("{}", dummy.0 as isize)).unwrap();
    write_stats();
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn pump() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn owner_client(owner: HWND) -> (POINT, i32, i32) {
    unsafe {
        let mut origin = POINT { x: 0, y: 0 };
        assert!(ClientToScreen(owner, &mut origin).as_bool());
        let mut client = RECT::default();
        GetClientRect(owner, &mut client).unwrap();
        (origin, client.right - client.left, client.bottom - client.top)
    }
}

fn make_rect(owner: HWND, scale: f64, drawer_w: f64) -> EmbedRect {
    let (_, cw, ch) = owner_client(owner);
    EmbedRect {
        x: 208.0,
        y: 80.0,
        w: cw as f64 / scale - 208.0 - drawer_w,
        h: ch as f64 / scale - 80.0,
        scale,
        vw: cw as f64 / scale,
        vh: ch as f64 / scale,
        drawer_w,
        hide_sidebar: false,
        hide_header: false,
        tab_h: 0.0,
        pane_left: 0.0,
    }
}

/// Glue with monitor-tick settle (production monitor re-glues
/// every 120ms; here 60ms), assert every visible edge within
/// 1px of the production target, print the numbers.
fn settle(owner: HWND, dummy: isize, rect: EmbedRect, label: &str) -> String {
    let (origin, cw, ch) = owner_client(owner);
    let target = pane_target(&rect, origin.x, origin.y, cw, ch);
    let mut diag = String::new();
    let mut vis = RECT::default();
    let mut src = "-";
    let mut ticks = 0;
    for tick in 1..=8 {
        ticks = tick;
        diag = embed_win::glue(dummy, owner.0 as isize, rect, true, tick, GlueIntent::Monitor);
        pump();
        std::thread::sleep(std::time::Duration::from_millis(60));
        pump();
        let (v, s) = embed_win::visible_bounds(embed_win::hwnd(dummy)).expect("visible bounds");
        vis = v;
        src = s;
        if (vis.left - target.x).abs() <= 1
            && (vis.top - target.y).abs() <= 1
            && (vis.right - (target.x + target.w)).abs() <= 1
            && (vis.bottom - (target.y + target.h)).abs() <= 1
        {
            break;
        }
    }
    let win = embed_win::window_rect(embed_win::hwnd(dummy)).unwrap();
    println!(
        "HARNESS {label} target=({},{},{}x{}) visible=({},{},{}x{}) win=({},{})-({},{}) inset=({},{},{},{}) src={src} ticks={ticks} edges_d=({},{},{},{}) diag_inset=[{}]",
        target.x, target.y, target.w, target.h,
        vis.left, vis.top, vis.right - vis.left, vis.bottom - vis.top,
        win.left, win.top, win.right, win.bottom,
        vis.left - win.left, vis.top - win.top, win.right - vis.right, win.bottom - vis.bottom,
        vis.left - target.x, vis.top - target.y,
        vis.right - (target.x + target.w), vis.bottom - (target.y + target.h),
        diag.lines().find(|l| l.starts_with("inset frame")).unwrap_or("-"),
    );
    assert!(
        (vis.left - target.x).abs() <= 1
            && (vis.top - target.y).abs() <= 1
            && (vis.right - (target.x + target.w)).abs() <= 1
            && (vis.bottom - (target.y + target.h)).abs() <= 1,
        "{label}: visible {vis:?} != target ({},{},{}x{})\ndiag:\n{diag}",
        target.x, target.y, target.w, target.h
    );
    diag
}

fn move_owner(owner: HWND, x: i32, y: i32, w: i32, h: i32) {
    unsafe {
        SetWindowPos(owner, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
    }
    pump();
    std::thread::sleep(std::time::Duration::from_millis(60));
    pump();
}

fn child_stats(dummy: isize, stats_file: &str) -> (i32, i32) {
    unsafe {
        let _ = PostMessageW(
            Some(embed_win::hwnd(dummy)),
            WM_HARNESS_STATS,
            WPARAM(0),
            LPARAM(0),
        );
    }
    std::thread::sleep(std::time::Duration::from_millis(120));
    let text = std::fs::read_to_string(stats_file).unwrap_or_default();
    let get = |k: &str| {
        text.split_whitespace()
            .find_map(|p| p.strip_prefix(k)?.parse::<i32>().ok())
            .unwrap_or(-1)
    };
    (get("poschanged="), get("stylechanged="))
}

fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Z-order index from the top (0 = topmost), -1 if not found.
fn z_index(target: isize) -> i32 {
    unsafe {
        let mut cur = GetTopWindow(None).unwrap_or(HWND(std::ptr::null_mut()));
        for i in 0..400 {
            if cur.0 as isize == target {
                return i;
            }
            match GetWindow(cur, GW_HWNDNEXT) {
                Ok(next) if !next.0.is_null() => cur = next,
                _ => return -1,
            }
        }
        -1
    }
}

fn post(dummy: isize, msg: u32, w: usize) {
    unsafe {
        let _ = PostMessageW(Some(embed_win::hwnd(dummy)), msg, WPARAM(w), LPARAM(0));
    }
    std::thread::sleep(std::time::Duration::from_millis(120));
}

/// Monitor-tick recovery loop (force=false, 60ms ticks like the
/// 120ms production monitor but faster): glue until visible
/// fits target, return (ticks, last diag). Asserts recovery
/// within max_ticks — a permanently locked wrong landing fails.
fn recover(owner: HWND, dummy: isize, rect: EmbedRect, label: &str, max_ticks: u64) -> (u64, String) {
    let (origin, cw, ch) = owner_client(owner);
    let target = pane_target(&rect, origin.x, origin.y, cw, ch);
    let mut diag = String::new();
    for tick in 1..=max_ticks {
        diag = embed_win::glue(dummy, owner.0 as isize, rect, true, 1000 + tick, GlueIntent::Monitor);
        std::thread::sleep(std::time::Duration::from_millis(60));
        pump();
        let (vis, src) = embed_win::visible_bounds(embed_win::hwnd(dummy)).unwrap();
        let win = embed_win::window_rect(embed_win::hwnd(dummy)).unwrap();
        println!(
            "HARNESS {label} tick={tick} target=({},{},{}x{}) visible=({},{},{}x{}) win=({},{})-({},{}) inset=({},{},{},{}) src={src} edges_d=({},{},{},{}) diag_inset=[{}] fit=[{}]",
            target.x, target.y, target.w, target.h,
            vis.left, vis.top, vis.right - vis.left, vis.bottom - vis.top,
            win.left, win.top, win.right, win.bottom,
            vis.left - win.left, vis.top - win.top, win.right - vis.right, win.bottom - vis.bottom,
            vis.left - target.x, vis.top - target.y,
            vis.right - (target.x + target.w), vis.bottom - (target.y + target.h),
            diag.lines().find(|l| l.starts_with("inset frame")).unwrap_or("-"),
            diag.lines().find(|l| l.starts_with("fit:")).unwrap_or("-"),
        );
        if (vis.left - target.x).abs() <= 1
            && (vis.top - target.y).abs() <= 1
            && (vis.right - (target.x + target.w)).abs() <= 1
            && (vis.bottom - (target.y + target.h)).abs() <= 1
            && embed_win::is_visible(dummy)
        {
            return (tick, diag);
        }
    }
    panic!("{label}: tidak pulih dalam {max_ticks} tick\ndiag terakhir:\n{diag}");
}

/// After recovery, further monitor ticks must churn zero:
/// no WM_WINDOWPOSCHANGED, no style change, no focus steal.
fn assert_churn_zero(owner: HWND, dummy: isize, rect: EmbedRect, stats_path: &str, label: &str) {
    let (pos1, style1) = child_stats(dummy, stats_path);
    let fg1 = foreground();
    for tick in 0..5 {
        let _ = embed_win::glue(dummy, owner.0 as isize, rect, true, 2000 + tick, GlueIntent::Monitor);
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    let (pos2, style2) = child_stats(dummy, stats_path);
    let fg2 = foreground();
    println!("HARNESS {label} churn poschanged {pos1}->{pos2} stylechanged {style1}->{style2} fg {fg1}->{fg2}");
    assert_eq!(pos1, pos2, "{label}: zero poschanged churn after recovery");
    assert_eq!(style1, style2, "{label}: zero style churn after recovery");
    assert_eq!(fg1, fg2, "{label}: glue ticks do not steal focus");
}

#[test]
fn embed_glue_harness_windows() {
    if std::env::var("LOKANA_HARNESS_CHILD").is_ok() {
        child_main();
        return;
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let dir = std::env::temp_dir().join(format!("lokana-harness-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let hwnd_file = dir.join("hwnd.txt");
    let stats_file = dir.join("stats.txt");
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["embed_glue_harness_windows", "--exact", "--nocapture"])
        .env("LOKANA_HARNESS_CHILD", "1")
        .env("LOKANA_HARNESS_HWND_FILE", &hwnd_file)
        .env("LOKANA_HARNESS_STATS_FILE", &stats_file)
        .spawn()
        .expect("spawn dummy child process");
    let dummy: isize = loop {
        if let Ok(text) = std::fs::read_to_string(&hwnd_file) {
            if let Ok(v) = text.trim().parse::<isize>() {
                if v != 0 {
                    break v;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let owner = create_window(
        "LokanaHarnessOwner",
        WINDOW_EX_STYLE(0),
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        60,
        40,
        1400,
        900,
        "DummyLokana",
    );
    pump();
    std::thread::sleep(std::time::Duration::from_millis(150));
    pump();
    unsafe {
        println!(
            "HARNESS screen={}x{} dummy_style={:#x} dummy_exstyle={:#x}",
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
            embed_win::style(dummy),
            embed_win::ex_style(dummy),
        );
    }
    // Invisible border before glue strips the frame.
    let win0 = embed_win::window_rect(embed_win::hwnd(dummy)).unwrap();
    let (vis0, src0) = embed_win::visible_bounds(embed_win::hwnd(dummy)).unwrap();
    let inset0 = (
        vis0.left - win0.left,
        vis0.top - win0.top,
        win0.right - vis0.right,
        win0.bottom - vis0.bottom,
    );
    println!("HARNESS pre-glue inset={inset0:?} src={src0}");
    if inset0 == (0, 0, 0, 0) {
        println!("HARNESS invisible-border INCONCLUSIVE (delta=0, DWM composition off in CI?)");
    }

    // Panel closed / open, drag widths (scale 1.0).
    // v0.3.11: record native orig_style like open completion.
    embed_win::set_orig(
        dummy,
        (WS_OVERLAPPEDWINDOW.0 | WS_VISIBLE.0) as isize,
        (WS_EX_APPWINDOW.0 | WS_EX_WINDOWEDGE.0) as isize,
    );
    move_owner(owner, 60, 40, 1400, 900);
    let diag = settle(owner, dummy, make_rect(owner, 1.0, 0.0), "panel-closed s1.0");
    let _ = child_stats(dummy, &stats_file.to_string_lossy());
    println!("HARNESS model stats: {}",
        std::fs::read_to_string(&stats_file).unwrap_or_default());
    // Embed awal selesai: model B (SW_HIDE switch) di-arm.
    // Switch berikutnya wajib move-hide; SW_HIDE glue akan
    // mengkolapskan host dummy dan harness gagal.
    unsafe {
        let _ = PostMessageW(Some(embed_win::hwnd(dummy)),
            WM_HARNESS_ARM_HIDE, WPARAM(0), LPARAM(0));
    }
    std::thread::sleep(std::time::Duration::from_millis(80));
    println!("HARNESS-DIAG\n{diag}");
    // Frame native persis: caption/thickframe/sysmenu/popup/
    // APPWINDOW/max/min box tidak disentuh (free-native).
    let st = embed_win::style(dummy) as u32;
    let ex = embed_win::ex_style(dummy) as u32;
    println!("HARNESS post-glue style={st:#x} exstyle={ex:#x}");
    assert_ne!(st & WS_CHILD.0, 0, "child-embed: WS_CHILD terpasang");
    assert_ne!(st & WS_CAPTION.0, 0, "child-embed: caption+QAT dipertahankan (skenario A)");
    assert_ne!(st & WS_THICKFRAME.0, 0, "child-embed v0.3.19-4: thickframe native utuh");
    assert_eq!(st & WS_POPUP.0, 0, "child-embed: popup dicabut");
    assert_ne!(st & WS_MAXIMIZEBOX.0, 0, "child-embed v0.3.19-4: maxbox native utuh");
    assert_ne!(st & WS_MINIMIZEBOX.0, 0, "child-embed v0.3.19-4: minbox native utuh");
    assert!(diag.contains("mode=child-embed")
        && diag.contains(&format!("ownerAktual={}", owner.0 as isize)),
        "child-embed parent=Lokana:\n{diag}");
    assert_eq!(ex & WS_EX_APPWINDOW.0, 0, "APPWINDOW dicabut: taskbar hanya Lokana");
    assert!(diag.contains("caption=1"), "diag style flags caption=1:\n{diag}");
    assert!(diag.contains("hideMethod=move-offset"), "hide move-offset:\n{diag}");
    assert!(diag.contains("child Excel:"), "diag child enum:\n{diag}");
    // v0.3.11 veto diag: verdict from top MsoCommandBar h>=100,
    // orig_style native bit-per-bit, deviation + fight lines,
    // fit verified only with full ribbon.
    assert!(diag.contains("RIBBON: OK penuh"), "ribbon verdict full:\n{diag}");
    assert!(diag.contains("MsoCommandBar") && diag.contains("h=110"), "mso child h=110:\n{diag}");
    assert!(diag.contains("orig_style native:"), "orig diag:\n{diag}");
    assert!(diag.contains("deviasiDariNative:"), "deviation diag:\n{diag}");
    assert!(diag.contains("glueFight:"), "fight diag:\n{diag}");
    assert!(diag.contains("excelPid=") && diag.contains("jumlahEXCEL.EXE="),
        "diag PID + jumlah EXCEL.EXE:\n{diag}");
    assert!(diag.contains("fit: OK persis pane + ribbon penuh"), "fit verified:\n{diag}");
    assert_ne!(embed_win::excel7_child(dummy), 0, "EXCEL7 child found for nativeOM");
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "panel-open380 s1.0");
    for drawer in [260.0, 320.0, 480.0, 640.0] {
        settle(owner, dummy, make_rect(owner, 1.0, drawer), &format!("drag{drawer} s1.0"));
    }
    // Drag simulation: 20 steps 260 -> 640, final must win (B2).
    for step in 0..20 {
        let drawer = 260.0 + (640.0 - 260.0) * step as f64 / 19.0;
        let _ = embed_win::glue(dummy, owner.0 as isize, make_rect(owner, 1.0, drawer), true, step, GlueIntent::Geometry);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    settle(owner, dummy, make_rect(owner, 1.0, 640.0), "drag20-final640 s1.0");

    // B8 matrix: window 900/1280/1920 x drawer 0/260/380/640.
    for (ow, oh) in [(900, 800), (1280, 900), (1920, 1000)] {
        move_owner(owner, 0, 0, ow, oh);
        for drawer in [0.0, 260.0, 380.0, 640.0] {
            // Sidebar 208: w900+drawer640 leaves 36px pane,
            // below native window minimum; JS drawer clamp
            // prevents this combination in the real app.
            if ow as f64 - 208.0 - drawer < 160.0 { continue; }
            settle(
                owner,
                dummy,
                make_rect(owner, 1.0, drawer),
                &format!("matrix w{ow} drawer{drawer}"),
            );
        }
    }
    // Window resize + odd width, DPI mapping simulation.
    move_owner(owner, 60, 40, 1401, 901);
    for scale in [1.25, 1.5] {
        for drawer in [260.0, 380.0, 640.0] {
            if 1401.0 / scale - 208.0 - drawer < 160.0 { continue; }
            settle(
                owner,
                dummy,
                make_rect(owner, scale, drawer),
                &format!("odd1401 s{scale} drawer{drawer} (DPI mapping simulation)"),
            );
        }
    }
    // Offset origins, including negative.
    move_owner(owner, 260, 170, 1200, 800);
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "origin260,170");
    move_owner(owner, -60, 80, 1200, 800);
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "origin-60,80");
    move_owner(owner, 60, 40, 1400, 900);
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "origin-back");
    // Target negatif sungguhan (monitor kiri/atas): pane target
    // x AND y negative, visible edges must still match exactly.
    move_owner(owner, -500, -200, 1200, 800);
    {
        let (origin, cw, ch) = owner_client(owner);
        let t = pane_target(&make_rect(owner, 1.0, 380.0), origin.x, origin.y, cw, ch);
        println!("HARNESS negative-target target=({},{},{}x{})", t.x, t.y, t.w, t.h);
        assert!(t.x < 0 && t.y < 0, "target truly negative: {t:?}");
    }
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "negative-target-500,-200");
    move_owner(owner, 60, 40, 1400, 900);
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "negative-back");

    // Hide/show (popup/modal path).
    let rect = make_rect(owner, 1.0, 380.0);
    let _ = embed_win::glue(dummy, owner.0 as isize, rect, false, 90, GlueIntent::Explicit);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!embed_win::is_visible(dummy), "hidden after glue show=false");
    println!("HARNESS hide ok visible=false");
    // Show must not steal focus, and glued Excel sits above its
    // owner in z-order (owned window) without becoming foreground.
    unsafe {
        let _ = SetForegroundWindow(owner);
    }
    pump();
    std::thread::sleep(std::time::Duration::from_millis(120));
    let fg_before = foreground();
    settle(owner, dummy, rect, "show-again");
    let fg_after = foreground();
    let (z_dummy, z_owner) = (z_index(dummy), z_index(owner.0 as isize));
    println!("HARNESS show focus fg {fg_before}->{fg_after} owner={} z dummy={z_dummy} owner={z_owner}", owner.0 as isize);
    assert_eq!(fg_after, owner.0 as isize, "return: foreground Lokana, fokus child Excel");
    assert_eq!(z_dummy, -1, "child Excel tidak ada di rantai top-level/Alt-Tab");
    assert!(z_owner >= 0, "owner tetap top-level");
    assert_eq!(embed_win::ex_style(dummy) as u32 & WS_EX_TOPMOST.0, 0,
        "raise topmost-pulse tidak meninggalkan Excel menetap topmost");

    // Switch WA->Excel 5x (acceptance v0.3.17): hide =
    // move-offset (bukan SW_HIDE), return = fit persis +
    // parent tetap Lokana + ribbon host tetap h=110 +
    // foreground Lokana. Tidak ada detached/ngambang.
    for cycle in 1..=5 {
        let _ = embed_win::glue(dummy, owner.0 as isize, rect, false, 200 + cycle, GlueIntent::Geometry);
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert!(!embed_win::is_visible(dummy), "switch {cycle}: Excel move-hidden, tidak tembus WA");
        let win = embed_win::window_rect(embed_win::hwnd(dummy)).unwrap();
        assert!(win.right < -5_000, "switch {cycle}: move-hide offset, bukan SW_HIDE: {win:?}");
        settle(owner, dummy, rect, &format!("switch-return-{cycle}"));
        assert!(embed_win::is_visible(dummy), "switch {cycle}: kembali visible di pane");
        assert!(embed_win::is_child_embedded(dummy), "switch {cycle}: tetap child Lokana");
        let (health, top) = embed_win::ribbon_health_of(dummy);
        assert_eq!(format!("{health:?}"), "Full", "switch {cycle}: ribbon Full top={top:?}");
    }
    println!("HARNESS switch WA->Excel 5x PASS child+move-hide+model-A/B-tidak-terpicu (bukan bukti ribbon Excel asli)");
    // show(true) child move-hidden kembali ke pane target
    // terakhir (veto PR #29), bukan ShowWindow di offset.
    {
        let _ = embed_win::glue(dummy, owner.0 as isize, rect, false, 300, GlueIntent::Geometry);
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert!(!embed_win::is_visible(dummy), "show-true setup: move-hidden");
        embed_win::show(dummy, true);
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert!(embed_win::is_visible(dummy),
            "show(true) child move-hidden kembali terlihat di pane");
        assert!(embed_win::is_child_embedded(dummy), "show(true) tetap child");
        let win = embed_win::window_rect(embed_win::hwnd(dummy)).unwrap();
        assert!(win.right > 0 && win.bottom > 0,
            "show(true) tidak tertinggal di offset move-hide: {win:?}");
        settle(owner, dummy, rect, "show-true-back-to-pane");
        println!("HARNESS show-true move-hidden -> pane PASS");
    }
    // Orphan: memory glue hilang (target tidak diketahui)
    // saat move-hidden -> show(true) restore top-level
    // terlihat, dialog simpan orphan tidak terjebak offset.
    {
        let _ = embed_win::glue(dummy, owner.0 as isize, rect, false, 310, GlueIntent::Geometry);
        std::thread::sleep(std::time::Duration::from_millis(80));
        embed_win::forget(dummy);
        embed_win::show(dummy, true);
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert!(embed_win::is_visible(dummy), "orphan show(true) terlihat normal");
        assert!(!embed_win::is_child_embedded(dummy),
            "orphan show(true) restore top-level, bukan child offset");
        let st = embed_win::style(dummy) as u32;
        assert_ne!(st & WS_CAPTION.0, 0, "orphan restore caption native");
        embed_win::set_orig(
            dummy,
            (WS_OVERLAPPEDWINDOW.0 | WS_VISIBLE.0) as isize,
            (WS_EX_APPWINDOW.0 | WS_EX_WINDOWEDGE.0) as isize,
        );
        settle(owner, dummy, rect, "orphan-restore-reembed");
        assert!(embed_win::is_child_embedded(dummy), "re-embed sesudah orphan restore");
        println!("HARNESS orphan show-true -> restore terlihat PASS");
    }
    // Gerak Lokana: child menyatu mengikuti tanpa glue baru.
    {
        let before = embed_win::window_rect(embed_win::hwnd(dummy)).unwrap();
        move_owner(owner, 160, 90, 1400, 900);
        let after = embed_win::window_rect(embed_win::hwnd(dummy)).unwrap();
        println!("HARNESS move-owner child {before:?} -> {after:?}");
        assert_eq!(after.left - before.left, 100, "child ikut gerak Lokana x");
        assert_eq!(after.top - before.top, 50, "child ikut gerak Lokana y");
        move_owner(owner, 60, 40, 1400, 900);
        settle(owner, dummy, rect, "move-owner-back");
    }

    // v0.3.9 stripped leftover -> glue restores frame + fits.
    unsafe {
        let _ = PostMessageW(Some(embed_win::hwnd(dummy)), WM_HARNESS_FRAME, WPARAM(0), LPARAM(0));
    }
    std::thread::sleep(std::time::Duration::from_millis(150));
    // Token bucket fight: koreksi revert maks 1/2dtk,
    // pemulihan frame dibuktikan recover (fit persis),
    // bukan settle 8 tick yang mengasumsikan bypass lama.
    recover(owner, dummy, make_rect(owner, 1.0, 380.0), "after-frame-restore", 80);
    assert_eq!(embed_win::ex_style(dummy) as u32 & WS_EX_APPWINDOW.0, 0,
        "APPWINDOW tetap dicabut sesudah frame-restore");
    let st = embed_win::style(dummy) as u32;
    assert_ne!(st & WS_CAPTION.0, 0, "child-embed caption dipulihkan glue sesudah strip sisa lama");
    assert_ne!(st & WS_CHILD.0, 0, "child-embed WS_CHILD dipulihkan glue");
    assert_eq!(st & WS_POPUP.0, 0, "popup sisa strip dicabut glue");

    // ---- Iterasi 2 B3 recovery: wrong landings must recover
    // on monitor ticks (backoff), never lock permanently, and
    // churn zero once recovered.
    let stats_path = stats_file.to_string_lossy().to_string();
    move_owner(owner, 60, 40, 1400, 900);
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "recovery-base380");

    // D1 v0.3.8 RIBBON: NC top inset 96px (caption+tabs+ribbon
    // above client/Name Box) armed to appear on the next glue
    // move. Glue must land the WINDOW top exactly on the pane
    // top with the 96px strip inside the pane — the v0.3.7
    // DWM+client intersection compensated this inset and pushed
    // the ribbon above the pane (menu terpotong). Diag must
    // report client_top_inset=96 and t=0 compensated.
    post(dummy, WM_HARNESS_INSET_ARM, 0);
    let ribbon_rect = make_rect(owner, 1.0, 260.0);
    let (ticks, diag) = recover(owner, dummy, ribbon_rect, "ribbon-nc-top96", 8);
    println!("HARNESS ribbon-nc-top96 recovered ticks={ticks}");
    let (origin, cw, ch) = owner_client(owner);
    let target = pane_target(&ribbon_rect, origin.x, origin.y, cw, ch);
    let win = embed_win::window_rect(embed_win::hwnd(dummy)).unwrap();
    println!(
        "HARNESS ribbon win_top={} pane_top={} client_top_inset={:?}",
        win.top, target.y, embed_win::client_top_inset(embed_win::hwnd(dummy))
    );
    assert!((win.top - target.y).abs() <= 1, "window top flush pane top (win_top={} pane_top={}), ribbon not pushed above pane:\n{diag}", win.top, target.y);
    assert_eq!(
        embed_win::client_top_inset(embed_win::hwnd(dummy)),
        Some(96),
        "ribbon NC strip measured inside pane:\n{diag}"
    );
    assert!(
        diag.contains("client_top_inset=96"),
        "diag reports ribbon strip:\n{diag}"
    );
    assert!(
        diag.contains("inset atas TIDAK dikompensasi"),
        "diag states top inset never compensated:\n{diag}"
    );
    assert!(
        diag.contains("ribbon: strip NC 96px"),
        "fit/diag verdict carries ribbon strip height:\n{diag}"
    );
    // Child-embed: caption dipertahankan glue (skenario A)
    // dan strip NC 96 ada karena caption itu.
    assert_ne!(embed_win::style(dummy) as u32 & WS_CAPTION.0, 0,
        "child-embed caption dipertahankan");
    assert_eq!(
        embed_win::client_top_inset(embed_win::hwnd(dummy)),
        Some(96),
        "strip NC 96 dengan caption (skenario A tidak terpicu)"
    );
    assert_churn_zero(owner, dummy, make_rect(owner, 1.0, 260.0), &stats_path, "inset-custom");
    post(dummy, WM_HARNESS_INSET_OFF, 0);
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "inset-custom-off");

    // D2. SetWindowPos ditolak sekali: first glue to the new
    // target is refused, diag must say TIDAK BISA FIT + retry
    // backoff (not verified clamp), then a later tick recovers.
    move_owner(owner, 120, 90, 1400, 900);
    post(dummy, WM_HARNESS_REJECT, 1);
    let reject_rect = make_rect(owner, 1.0, 260.0);
    let first = embed_win::glue(dummy, owner.0 as isize, reject_rect, true, 3001, GlueIntent::Monitor);
    println!(
        "HARNESS reject-once first fit=[{}] inset=[{}]",
        first.lines().find(|l| l.starts_with("fit:")).unwrap_or("-"),
        first.lines().find(|l| l.starts_with("inset frame")).unwrap_or("-"),
    );
    assert!(first.contains("TIDAK BISA FIT"), "rejected landing reported:\n{first}");
    assert!(first.contains("retry berkala backoff"), "backoff retry scheduled:\n{first}");
    assert!(!first.contains("terverifikasi clamp"), "rejected landing is NOT verified clamp:\n{first}");
    let (ticks, _diag) = recover(owner, dummy, reject_rect, "reject-once-recover", 80);
    println!("HARNESS reject-once recovered ticks={ticks}");
    assert_churn_zero(owner, dummy, reject_rect, &stats_path, "reject-once");
    move_owner(owner, 60, 40, 1400, 900);
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "reject-back380");

    // D3. Dummy geser diri sesudah glue (2x): each glue lands
    // fit, dummy shifts +37,+23, next tick must re-glue; after
    // the shifts stop, fit holds and churn is zero.
    post(dummy, WM_HARNESS_SHIFT_ARM, 2);
    let (ticks, _diag) = recover(owner, dummy, make_rect(owner, 1.0, 260.0), "self-shift-recover", 140);
    println!("HARNESS self-shift recovered ticks={ticks}");
    assert_churn_zero(owner, dummy, make_rect(owner, 1.0, 260.0), &stats_path, "self-shift");
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "self-shift-back380");

    // B3 min-track clamp 480x320, target smaller: defined
    // behaviour = clamped size, diag TIDAK BISA FIT, no churn.
    // Sidebar 208: owner 1200 drawer 640 -> pane 352 (<480).
    move_owner(owner, 60, 40, 1200, 700);
    unsafe {
        let _ = PostMessageW(
            Some(embed_win::hwnd(dummy)),
            WM_HARNESS_MIN,
            WPARAM(480),
            LPARAM(320),
        );
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    let clamp_rect = make_rect(owner, 1.0, 640.0);
    let mut clamp_diag = String::new();
    for tick in 1..=4 {
        clamp_diag = embed_win::glue(dummy, owner.0 as isize, clamp_rect, true, tick, GlueIntent::Monitor);
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    let (cvis, _) = embed_win::visible_bounds(embed_win::hwnd(dummy)).unwrap();
    println!(
        "HARNESS clamp480x320 visible={}x{} diag_fit_line={}",
        cvis.right - cvis.left,
        cvis.bottom - cvis.top,
        clamp_diag.lines().find(|l| l.starts_with("fit:")).unwrap_or("-")
    );
    // v0.3.10 frame utuh: min-track 480 = lebar WINDOW; visible
    // (DWM) lebih kecil sebesar invisible border kiri+kanan
    // (480-14=466), bukan 480 seperti era caption dicabut.
    assert!(cvis.right - cvis.left >= 465, "clamped to min track width");
    assert!(clamp_diag.contains("TIDAK BISA FIT"), "diag reports clamp: {clamp_diag}");
    assert!(clamp_diag.contains("terverifikasi clamp"), "clamp verified, not just stored: {clamp_diag}");
    let stats_path = stats_file.to_string_lossy().to_string();
    let (pos1, style1) = child_stats(dummy, &stats_path);
    let fg1 = unsafe { GetForegroundWindow().0 as isize };
    for tick in 5..=9 {
        let _ = embed_win::glue(dummy, owner.0 as isize, clamp_rect, true, tick, GlueIntent::Monitor);
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    let (pos2, style2) = child_stats(dummy, &stats_path);
    let fg2 = unsafe { GetForegroundWindow().0 as isize };
    println!("HARNESS churn poschanged {pos1}->{pos2} stylechanged {style1}->{style2} fg {fg1}->{fg2}");
    assert_eq!(pos1, pos2, "zero WM_WINDOWPOSCHANGED churn after clamp settle");
    assert_eq!(style1, style2, "zero style churn after settle");
    assert_eq!(fg1, fg2, "glue ticks do not steal focus");
    unsafe {
        let _ = PostMessageW(Some(embed_win::hwnd(dummy)), WM_HARNESS_MIN, WPARAM(0), LPARAM(0));
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    // Minimum cleared, SAME target: verified-clamp memory must
    // not lock forever — the slow recheck (5s) re-glues to fit.
    let (ticks, diag) = recover(owner, dummy, clamp_rect, "clamp-cleared-same-target", 140);
    println!("HARNESS clamp-cleared-same-target recovered ticks={ticks} fit=[{}]",
        diag.lines().find(|l| l.starts_with("fit:")).unwrap_or("-"));
    move_owner(owner, 60, 40, 1400, 900);
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "clamp-cleared");

    // B1 race: monitor thread ticking while hide/resize land.
    let state = std::sync::Arc::new(Mutex::new(Some(EmbedState {
        excel_hwnd: dummy,
        owner_hwnd: owner.0 as isize,
        orig_style: 0,
        orig_ex_style: 0,
        rect: make_rect(owner, 1.0, 380.0),
        visible: true,
        path: "harness".into(),
        diag: String::new(),
        gen: 1,
        com_diag: String::new(),
        opening: false,
        open_id: 0,
        cancel: String::new(),
        diag_hidden: false,
        prev_hwnd: 0,
        prev_orig_style: 0,
        prev_orig_ex_style: 0,
    })));
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let mon = {
        let state = state.clone();
        let stop = stop.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match monitor_tick(&state, dummy, true).outcome {
                    TickOutcome::Running => {}
                    _ => break,
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(250));
    apply_hide(&state);
    for _ in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(!embed_win::is_visible(dummy), "monitor must not resurrect hidden Excel");
    }
    println!("HARNESS race hide-settle hidden=true gen={}", state.lock().unwrap().as_ref().unwrap().gen);
    apply_resize(&state, make_rect(owner, 1.0, 260.0), true);
    std::thread::sleep(std::time::Duration::from_millis(350));
    let (origin, cw, ch) = owner_client(owner);
    let target = pane_target(&make_rect(owner, 1.0, 260.0), origin.x, origin.y, cw, ch);
    let (vis, _) = embed_win::visible_bounds(embed_win::hwnd(dummy)).unwrap();
    let (gen, diag) = {
        let guard = state.lock().unwrap();
        let st = guard.as_ref().unwrap();
        (st.gen, st.diag.clone())
    };
    println!(
        "HARNESS race final drawer260 visible=({},{},{}x{}) target=({},{},{}x{}) gen={gen}",
        vis.left, vis.top, vis.right - vis.left, vis.bottom - vis.top,
        target.x, target.y, target.w, target.h
    );
    assert!((vis.right - (target.x + target.w)).abs() <= 1, "last resize wins");
    assert!(diag.contains(&format!("seq={gen}")), "diag is from last generation: {diag}");
    // Race hammer: hide/resize bergantian melawan monitor tick
    // 10ms. Final hide must stay hidden; final resize must fit
    // exactly with diag seq = final generation.
    for i in 0..60 {
        if i % 2 == 0 {
            apply_hide(&state);
        } else {
            let drawer = if i % 4 == 1 { 260.0 } else { 380.0 };
            apply_resize(&state, make_rect(owner, 1.0, drawer), true);
        }
        std::thread::sleep(std::time::Duration::from_millis(7));
    }
    apply_hide(&state);
    for _ in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(!embed_win::is_visible(dummy), "hammer final hide stays hidden");
    }
    let (gen_h, diag_h) = {
        let guard = state.lock().unwrap();
        let st = guard.as_ref().unwrap();
        (st.gen, st.diag.clone())
    };
    println!("HARNESS race hammer final-hide hidden=true gen={gen_h} diag_first=[{}]",
        diag_h.lines().next().unwrap_or("-"));
    assert!(diag_h.contains(&format!("seq={gen_h}")) && diag_h.contains("visible=false"),
        "hide diag seq/visible updated: {diag_h}");
    apply_resize(&state, make_rect(owner, 1.0, 320.0), true);
    std::thread::sleep(std::time::Duration::from_millis(400));
    let (origin, cw, ch) = owner_client(owner);
    let target = pane_target(&make_rect(owner, 1.0, 320.0), origin.x, origin.y, cw, ch);
    let (vis, _) = embed_win::visible_bounds(embed_win::hwnd(dummy)).unwrap();
    let (gen_h, diag_h) = {
        let guard = state.lock().unwrap();
        let st = guard.as_ref().unwrap();
        (st.gen, st.diag.clone())
    };
    println!(
        "HARNESS race hammer final drawer320 visible=({},{},{}x{}) target=({},{},{}x{}) edges_d=({},{},{},{}) gen={gen_h}",
        vis.left, vis.top, vis.right - vis.left, vis.bottom - vis.top,
        target.x, target.y, target.w, target.h,
        vis.left - target.x, vis.top - target.y,
        vis.right - (target.x + target.w), vis.bottom - (target.y + target.h),
    );
    assert!(embed_win::is_visible(dummy), "hammer final resize visible");
    assert!(
        (vis.left - target.x).abs() <= 1
            && (vis.top - target.y).abs() <= 1
            && (vis.right - (target.x + target.w)).abs() <= 1
            && (vis.bottom - (target.y + target.h)).abs() <= 1,
        "hammer final resize fits exactly"
    );
    assert!(diag_h.contains(&format!("seq={gen_h}")), "hammer diag final generation: {diag_h}");
    // Owner minimize -> tick hides; restore -> tick shows+fits.
    unsafe {
        let _ = ShowWindow(owner, SW_MINIMIZE);
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!embed_win::is_visible(dummy), "owner minimized hides Excel");
    unsafe {
        let _ = ShowWindow(owner, SW_RESTORE);
    }
    std::thread::sleep(std::time::Duration::from_millis(400));
    pump();
    assert!(embed_win::is_visible(dummy), "owner restored shows Excel");
    // Minimize/restore assert FIT, bukan hanya visible.
    let (origin, cw, ch) = owner_client(owner);
    let target = pane_target(&make_rect(owner, 1.0, 320.0), origin.x, origin.y, cw, ch);
    let (vis, _) = embed_win::visible_bounds(embed_win::hwnd(dummy)).unwrap();
    println!(
        "HARNESS minimize/restore visible=({},{},{}x{}) target=({},{},{}x{}) edges_d=({},{},{},{})",
        vis.left, vis.top, vis.right - vis.left, vis.bottom - vis.top,
        target.x, target.y, target.w, target.h,
        vis.left - target.x, vis.top - target.y,
        vis.right - (target.x + target.w), vis.bottom - (target.y + target.h),
    );
    assert!(
        (vis.left - target.x).abs() <= 1
            && (vis.top - target.y).abs() <= 1
            && (vis.right - (target.x + target.w)).abs() <= 1
            && (vis.bottom - (target.y + target.h)).abs() <= 1,
        "owner restored: Excel fits pane exactly, not just visible"
    );
    stop.store(true, Ordering::SeqCst);
    let _ = mon.join();
    // Veto ronde 2 blocker 4+9: settled lewat monitor_tick
    // = nol sentuhan terbukti counter, stabil eksplisit.
    // 20 tick allow_glue=true: churn jendela + pos/style
    // child tidak berubah, stable=true tiap tick.
    {
        let (pos1, style1) = child_stats(dummy, &stats_path);
        let churn1 = embed_win::churn_counts(dummy);
        for _ in 0..20 {
            let report = monitor_tick(&state, dummy, true);
            assert!(report.stable, "settled monitor_tick stable eksplisit");
            assert!(matches!(report.outcome, TickOutcome::Running));
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        let (pos2, style2) = child_stats(dummy, &stats_path);
        let churn2 = embed_win::churn_counts(dummy);
        println!(
            "HARNESS settled-monitor nol-sentuhan pos {pos1}->{pos2} style {style1}->{style2} churn {:?}->{:?}",
            churn1, churn2
        );
        assert_eq!(pos1, pos2, "settled monitor_tick nol SetWindowPos");
        assert_eq!(style1, style2, "settled monitor_tick nol style");
        assert_eq!(
            (churn1.0, churn1.1, churn1.2),
            (churn2.0, churn2.1, churn2.2),
            "settled monitor_tick nol churn swp/frame/show"
        );
    }

    // ---- Korektor iterasi 2: varian dummy WS_POPUP native.
    // Serial di test yang sama sesudah dummy overlapped mati,
    // supaya assert fokus/z-order tidak balapan antar-test.
    // Membuktikan glue/hide/fit/z-order pada style yang
    // benar-benar dipertahankan glued_style (WS_POPUP+captions),
    // bukan hanya dummy overlapped tanpa popup.
    let _ = child.kill();
    let _ = child.wait();
    move_owner(owner, 60, 40, 1400, 900);
    let popup_hwnd_file = dir.join("hwnd-popup.txt");
    let popup_stats_file = dir.join("stats-popup.txt");
    let mut popup_child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["embed_glue_harness_windows", "--exact", "--nocapture"])
        .env("LOKANA_HARNESS_CHILD", "1")
        .env("LOKANA_HARNESS_POPUP", "1")
        .env("LOKANA_HARNESS_HWND_FILE", &popup_hwnd_file)
        .env("LOKANA_HARNESS_STATS_FILE", &popup_stats_file)
        .spawn()
        .expect("spawn popup dummy child process");
    let popup_dummy: isize = loop {
        if let Ok(text) = std::fs::read_to_string(&popup_hwnd_file) {
            if let Ok(v) = text.trim().parse::<isize>() {
                if v != 0 {
                    break v;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    pump();
    std::thread::sleep(std::time::Duration::from_millis(150));
    pump();
    let popup_native_style =
        (WS_POPUP.0 | WS_OVERLAPPEDWINDOW.0 | WS_VISIBLE.0) as isize;
    let st0 = embed_win::style(popup_dummy) as u32;
    println!(
        "HARNESS popup-variant native style={st0:#x} popup={} caption={}",
        (st0 & WS_POPUP.0 != 0) as u8,
        (st0 & WS_CAPTION.0 != 0) as u8
    );
    assert_ne!(st0 & WS_POPUP.0, 0, "dummy popup memang WS_POPUP native");
    assert_ne!(st0 & WS_CAPTION.0, 0, "dummy popup caption native");
    embed_win::set_orig(
        popup_dummy,
        popup_native_style,
        (WS_EX_APPWINDOW.0 | WS_EX_WINDOWEDGE.0) as isize,
    );
    // Glue + fit: panel terbuka 380 lalu drag 260, tepi
    // visible persis target (settle mengassert <=1px).
    let popup_diag = settle(
        owner,
        popup_dummy,
        make_rect(owner, 1.0, 380.0),
        "popup-panel-open380",
    );
    println!("HARNESS-DIAG popup-variant\n{popup_diag}");
    unsafe {
        let _ = PostMessageW(Some(embed_win::hwnd(popup_dummy)),
            WM_HARNESS_ARM_HIDE, WPARAM(0), LPARAM(0));
    }
    std::thread::sleep(std::time::Duration::from_millis(80));
    let st = embed_win::style(popup_dummy) as u32;
    println!("HARNESS popup-variant post-glue style={st:#x}");
    assert_eq!(st & WS_POPUP.0, 0, "child-embed: WS_POPUP dicabut");
    assert_ne!(st & WS_CHILD.0, 0, "child-embed: WS_CHILD terpasang");
    assert_ne!(st & WS_CAPTION.0, 0, "child-embed: caption+QAT dipertahankan (skenario A)");
    assert_ne!(st & WS_THICKFRAME.0, 0, "child-embed v0.3.19-4: thickframe native utuh");
    assert_ne!(st & WS_MAXIMIZEBOX.0, 0, "child-embed v0.3.19-4: maxbox native utuh");
    assert_ne!(st & WS_MINIMIZEBOX.0, 0, "child-embed v0.3.19-4: minbox native utuh");
    assert!(popup_diag.contains("popup=0"), "diag popup=0:\n{popup_diag}");
    assert!(popup_diag.contains("mode=child-embed"),
        "mode child-embed:\n{popup_diag}");
    assert!(popup_diag.contains("RIBBON: OK penuh"),
        "popup ribbon verdict full:\n{popup_diag}");
    assert!(popup_diag.contains("fit: OK persis pane + ribbon penuh"),
        "popup fit terverifikasi:\n{popup_diag}");
    settle(owner, popup_dummy, make_rect(owner, 1.0, 260.0), "popup-drag260");
    settle(owner, popup_dummy, make_rect(owner, 1.0, 0.0), "popup-panel-closed");
    // Hide (service switch/modal): popup harus benar-benar
    // hilang, bukan tembus di atas layanan lain.
    let popup_rect = make_rect(owner, 1.0, 380.0);
    let _ = embed_win::glue(popup_dummy, owner.0 as isize, popup_rect, false, 910, GlueIntent::Explicit);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!embed_win::is_visible(popup_dummy), "popup hidden after glue show=false");
    println!("HARNESS popup-variant hide ok visible=false");
    // Show lagi: fit persis, fokus tidak dicuri, z-order
    // popup di atas owner (raise NOACTIVATE) tanpa foreground.
    unsafe {
        let _ = SetForegroundWindow(owner);
    }
    pump();
    std::thread::sleep(std::time::Duration::from_millis(120));
    let fg_before = foreground();
    settle(owner, popup_dummy, popup_rect, "popup-show-again380");
    let fg_after = foreground();
    let (z_popup, z_owner) = (z_index(popup_dummy), z_index(owner.0 as isize));
    println!(
        "HARNESS popup-variant show focus fg {fg_before}->{fg_after} owner={} z popup={z_popup} owner={z_owner}",
        owner.0 as isize
    );
    assert!(embed_win::is_visible(popup_dummy), "popup visible sesudah show");
    assert_eq!(fg_after, owner.0 as isize, "return foreground Lokana");
    assert_eq!(z_popup, -1, "child popup tidak di rantai top-level/Alt-Tab");
    assert!(z_owner >= 0, "owner top-level");
    assert_eq!(embed_win::ex_style(popup_dummy) as u32 & WS_EX_TOPMOST.0, 0,
        "popup raise tidak meninggalkan topmost");
    let st = embed_win::style(popup_dummy) as u32;
    assert_eq!(st & WS_POPUP.0, 0, "WS_POPUP tetap dicabut sesudah hide/show");
    assert_ne!(st & WS_CHILD.0, 0, "WS_CHILD tetap sesudah hide/show 5x-equivalent");
    // Churn nol sesudah settle: tick monitor tidak mengubah
    // posisi/style/fokus dummy popup.
    assert_churn_zero(
        owner,
        popup_dummy,
        popup_rect,
        &popup_stats_file.to_string_lossy(),
        "popup-variant",
    );
    println!("HARNESS popup-variant PASS glue/hide/fit/z-order");
    let _ = popup_child.kill();
    let _ = popup_child.wait();

    unsafe {
        let _ = DestroyWindow(owner);
    }
    println!("HARNESS ALL PASS");
}
