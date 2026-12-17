// Lokana v0.3.7 Windows CI harness for the Excel glue rect.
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
// Honest limits: DPI scale 1.25/1.5 scenarios simulate the
// CSS->physical mapping arithmetic (vw = client/scale) on a
// 100% CI display; they do not prove real per-monitor DPI
// behaviour on Papah's PC. If DWM composition is off in CI the
// invisible-border delta measures 0 and the log says
// INCONCLUSIVE for that sub-check instead of passing silently.
#![cfg(target_os = "windows")]

use sodium_lib::embed_glue::embed_win;
use sodium_lib::embed_glue::{
    apply_hide, apply_resize, monitor_tick, pane_target, EmbedRect, EmbedState, TickOutcome,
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
static STATS_FILE: OnceLock<String> = OnceLock::new();

const WM_HARNESS_MIN: u32 = WM_APP + 2;
const WM_HARNESS_FRAME: u32 = WM_APP + 3;
const WM_HARNESS_MAXIMIZE: u32 = WM_APP + 4;
const WM_HARNESS_STATS: u32 = WM_APP + 5;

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
        let _ = std::fs::write(
            path,
            format!(
                "poschanged={} stylechanged={}",
                POS_CHANGED.load(Ordering::SeqCst),
                STYLE_CHANGED.load(Ordering::SeqCst)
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
        }
        WM_STYLECHANGED => {
            STYLE_CHANGED.fetch_add(1, Ordering::SeqCst);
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
            // Excel restoring its frame between glue ticks (B6).
            let cur = embed_win::style(hwnd.0 as isize);
            set_long_harness(
                hwnd,
                GWL_STYLE,
                cur | (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0) as isize,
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
        WM_HARNESS_STATS => {
            write_stats();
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

fn child_main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let _ = STATS_FILE.set(std::env::var("LOKANA_HARNESS_STATS_FILE").unwrap());
    // Excel's starting frame: caption + thickframe + sysmenu +
    // min/max boxes, APPWINDOW + WINDOWEDGE ex-style.
    let dummy = create_window(
        "LokanaHarnessDummy",
        WS_EX_APPWINDOW | WS_EX_WINDOWEDGE,
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        200,
        200,
        900,
        600,
        "DummyExcel",
    );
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
        x: 76.0,
        y: 44.0,
        w: cw as f64 / scale - 76.0 - drawer_w,
        h: ch as f64 / scale - 44.0,
        scale,
        vw: cw as f64 / scale,
        vh: ch as f64 / scale,
        drawer_w,
        hide_sidebar: false,
        hide_header: false,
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
        diag = embed_win::glue(dummy, owner.0 as isize, rect, true, tick);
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
        "HARNESS {label} target=({},{},{}x{}) visible=({},{},{}x{}) win=({},{})-({},{}) inset=({},{},{},{}) src={src} ticks={ticks} edges_d=({},{},{},{})",
        target.x, target.y, target.w, target.h,
        vis.left, vis.top, vis.right - vis.left, vis.bottom - vis.top,
        win.left, win.top, win.right, win.bottom,
        vis.left - win.left, vis.top - win.top, win.right - vis.right, win.bottom - vis.bottom,
        vis.left - target.x, vis.top - target.y,
        vis.right - (target.x + target.w), vis.bottom - (target.y + target.h),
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
    move_owner(owner, 60, 40, 1400, 900);
    let diag = settle(owner, dummy, make_rect(owner, 1.0, 0.0), "panel-closed s1.0");
    println!("HARNESS-DIAG\n{diag}");
    // B6: frame + ex-style stripped after glue.
    let st = embed_win::style(dummy) as u32;
    let ex = embed_win::ex_style(dummy) as u32;
    println!("HARNESS post-glue style={st:#x} exstyle={ex:#x}");
    assert_eq!(st & WS_CAPTION.0, 0, "caption stripped");
    assert_eq!(st & WS_THICKFRAME.0, 0, "thickframe stripped");
    assert_eq!(ex & WS_EX_APPWINDOW.0, 0, "APPWINDOW stripped (no taskbar button)");
    assert_eq!(ex & WS_EX_WINDOWEDGE.0, 0, "WINDOWEDGE stripped");
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "panel-open380 s1.0");
    for drawer in [260.0, 320.0, 480.0, 640.0] {
        settle(owner, dummy, make_rect(owner, 1.0, drawer), &format!("drag{drawer} s1.0"));
    }
    // Drag simulation: 20 steps 260 -> 640, final must win (B2).
    for step in 0..20 {
        let drawer = 260.0 + (640.0 - 260.0) * step as f64 / 19.0;
        let _ = embed_win::glue(dummy, owner.0 as isize, make_rect(owner, 1.0, drawer), true, step);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    settle(owner, dummy, make_rect(owner, 1.0, 640.0), "drag20-final640 s1.0");

    // B8 matrix: window 900/1280/1920 x drawer 0/260/380/640.
    for (ow, oh) in [(900, 800), (1280, 900), (1920, 1000)] {
        move_owner(owner, 0, 0, ow, oh);
        for drawer in [0.0, 260.0, 380.0, 640.0] {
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

    // Hide/show (popup/modal path).
    let rect = make_rect(owner, 1.0, 380.0);
    let _ = embed_win::glue(dummy, owner.0 as isize, rect, false, 90);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!embed_win::is_visible(dummy), "hidden after glue show=false");
    println!("HARNESS hide ok visible=false");
    settle(owner, dummy, rect, "show-again");

    // Maximized dummy -> glue restores + fits.
    unsafe {
        let _ = PostMessageW(Some(embed_win::hwnd(dummy)), WM_HARNESS_MAXIMIZE, WPARAM(0), LPARAM(0));
    }
    std::thread::sleep(std::time::Duration::from_millis(200));
    pump();
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "after-maximized");
    unsafe {
        assert!(!IsZoomed(embed_win::hwnd(dummy)).as_bool(), "un-maximized by glue");
    }

    // Frame restored by dummy -> glue strips + fits again (B6).
    unsafe {
        let _ = PostMessageW(Some(embed_win::hwnd(dummy)), WM_HARNESS_FRAME, WPARAM(0), LPARAM(0));
    }
    std::thread::sleep(std::time::Duration::from_millis(150));
    settle(owner, dummy, make_rect(owner, 1.0, 380.0), "after-frame-restore");
    assert_eq!(embed_win::ex_style(dummy) as u32 & WS_EX_APPWINDOW.0, 0);

    // B3 min-track clamp 480x320, target smaller: defined
    // behaviour = clamped size, diag TIDAK BISA FIT, no churn.
    move_owner(owner, 60, 40, 900, 700);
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
        clamp_diag = embed_win::glue(dummy, owner.0 as isize, clamp_rect, true, tick);
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    let (cvis, _) = embed_win::visible_bounds(embed_win::hwnd(dummy)).unwrap();
    println!(
        "HARNESS clamp480x320 visible={}x{} diag_fit_line={}",
        cvis.right - cvis.left,
        cvis.bottom - cvis.top,
        clamp_diag.lines().find(|l| l.starts_with("fit:")).unwrap_or("-")
    );
    assert!(cvis.right - cvis.left >= 479, "clamped to min track width");
    assert!(clamp_diag.contains("TIDAK BISA FIT"), "diag reports clamp: {clamp_diag}");
    let stats_path = stats_file.to_string_lossy().to_string();
    let (pos1, style1) = child_stats(dummy, &stats_path);
    let fg1 = unsafe { GetForegroundWindow().0 as isize };
    for tick in 5..=9 {
        let _ = embed_win::glue(dummy, owner.0 as isize, clamp_rect, true, tick);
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
    })));
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let mon = {
        let state = state.clone();
        let stop = stop.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match monitor_tick(&state, dummy) {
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
    println!("HARNESS minimize/restore ok");
    stop.store(true, Ordering::SeqCst);
    let _ = mon.join();

    unsafe {
        let _ = DestroyWindow(owner);
    }
    let _ = child.kill();
    let _ = child.wait();
    println!("HARNESS ALL PASS");
}
