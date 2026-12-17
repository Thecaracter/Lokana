// Lokana v0.3.7: rect glue for the real Microsoft Excel window.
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

/// Pure rect math: logical WA service pane (sidebar 76, topbar 44,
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
    let lx = if rect.hide_sidebar { 0.0 } else { 76.0 };
    let ly = if rect.hide_header { 0.0 } else { 44.0 };
    let drawer = rect.drawer_w.max(0.0);
    let lw = if rect.vw > 0.0 {
        (rect.vw - lx - drawer).max(1.0)
    } else {
        rect.w.max(1.0)
    };
    let lh = if rect.vh > 0.0 {
        (rect.vh - ly).max(1.0)
    } else {
        rect.h.max(1.0)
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

/// Window rect to pass to SetWindowPos so the VISIBLE bounds land
/// exactly on the target, given the frame insets.
pub fn compensated_window_rect(
    target: &PaneTarget,
    insets: (i32, i32, i32, i32),
) -> (i32, i32, i32, i32) {
    (
        target.x - insets.0,
        target.y - insets.1,
        target.w + insets.0 + insets.2,
        target.h + insets.1 + insets.3,
    )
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

    /// Visible bounds (DWM extended frame) plus its source, for
    /// diagnostics (B9): "DWM" or "GetWindowRect-fallback". A
    /// borderless Excel can still carry an invisible resize
    /// border: GetWindowRect then overstates the visible window
    /// and the pane shows gaps even when the rect "matches".
    pub fn visible_bounds(ex: HWND) -> Option<(RECT, &'static str)> {
        unsafe {
            let mut r = RECT::default();
            let dwm = windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(
                ex,
                windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut r as *mut _ as *mut std::ffi::c_void,
                std::mem::size_of::<RECT>() as u32,
            );
            if dwm.is_ok() && r.right > r.left && r.bottom > r.top {
                return Some((r, "DWM"));
            }
            if GetWindowRect(ex, &mut r).is_ok() {
                return Some((r, "GetWindowRect-fallback"));
            }
            None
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

    /// Anti-churn memory (B3/B6): last target + window rect this
    /// glue applied per Excel HWND. When Excel clamps to its
    /// minimum tracking size the visible bounds never equal the
    /// target; without this, every 120ms monitor tick re-issued
    /// SetWindowPos+SWP_FRAMECHANGED forever. If the target is
    /// unchanged and the window still sits where glue left it,
    /// the settled (possibly clamped) position is left alone.
    #[derive(Clone, Copy)]
    struct GlueMemory {
        target: (i32, i32, i32, i32),
        win: (i32, i32, i32, i32),
        show: bool,
    }
    fn glue_memory() -> &'static Mutex<HashMap<isize, GlueMemory>> {
        static MEM: OnceLock<Mutex<HashMap<isize, GlueMemory>>> = OnceLock::new();
        MEM.get_or_init(|| Mutex::new(HashMap::new()))
    }
    pub fn forget(raw: isize) {
        glue_memory().lock().unwrap().remove(&raw);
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

    /// Strip caption/border/ex-style, own the Excel window by
    /// Lokana (only when the owner actually changes), and glue it
    /// to the WA service pane rect. Returns screenshot-able
    /// diagnostics (Detail teknis) proving every step: target
    /// fisik vs Excel sesudah (terlihat), fit verdict, insets,
    /// attempts, bounds source, DPI/monitor, sequence, timestamp.
    pub fn glue(excel: isize, owner: isize, rect: EmbedRect, show: bool, seq: u64) -> String {
        unsafe {
            let ex = hwnd(excel);
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            // B4: never guess the mapping. A failed client rect /
            // origin or a missing JS viewport is a visible error
            // in Detail teknis, not a devicePixelRatio fallback
            // (which already lied once at 125%).
            let mut origin = POINT { x: 0, y: 0 };
            let origin_ok = ClientToScreen(hwnd(owner), &mut origin).as_bool();
            let mut client = RECT::default();
            let have_client = GetClientRect(hwnd(owner), &mut client).is_ok()
                && client.right > client.left
                && client.bottom > client.top;
            if !origin_ok || !have_client || rect.vw <= 0.0 || rect.vh <= 0.0 {
                return format!(
                    "Lokana v{} Excel diag seq={} t={}\nERROR mapping: origin_ok={} client_ok={} vw={:.0} vh={:.0} — Excel tidak dipindah, kirim screenshot ini.",
                    env!("CARGO_PKG_VERSION"), seq, now_ms, origin_ok, have_client, rect.vw, rect.vh,
                );
            }
            if IsZoomed(ex).as_bool() {
                let _ = ShowWindow(ex, SW_RESTORE);
            }
            let strip = (WS_CAPTION.0
                | WS_THICKFRAME.0
                | WS_SYSMENU.0
                | WS_MINIMIZEBOX.0
                | WS_MAXIMIZEBOX.0
                | WS_MAXIMIZE.0
                | WS_MINIMIZE.0) as isize;
            let cur = get_long(excel, GWL_STYLE);
            let want = (cur & !strip) | WS_POPUP.0 as isize;
            let style_changed = want != cur;
            if style_changed {
                set_long(excel, GWL_STYLE, want);
            }
            // B6: ex-style too — APPWINDOW would give glued Excel
            // its own taskbar button; WINDOWEDGE/CLIENTEDGE add a
            // visible frame edge inside the pane. Restored on
            // detach from the saved originals.
            let ex_strip = (WS_EX_APPWINDOW.0 | WS_EX_WINDOWEDGE.0 | WS_EX_CLIENTEDGE.0) as isize;
            let cur_ex = get_long(excel, GWL_EXSTYLE);
            let want_ex = cur_ex & !ex_strip;
            let ex_changed = want_ex != cur_ex;
            if ex_changed {
                set_long(excel, GWL_EXSTYLE, want_ex);
            }
            // B6: set owner only when it changes; re-setting
            // GWLP_HWNDPARENT every 120ms churns z-order.
            if get_long(excel, GWLP_HWNDPARENT) != owner {
                set_long(excel, GWLP_HWNDPARENT, owner);
            }
            let client_w = client.right - client.left;
            let client_h = client.bottom - client.top;
            // Authoritative pane: exactly the WA service pane
            // (lib.rs service_bounds: x=SIDEBAR_W 76, y=TOPBAR_H
            // 44, to window right/bottom) minus the occupied
            // drawer strip. JS panel.left/top/w/h never decide.
            let target = pane_target(&rect, origin.x, origin.y, client_w, client_h);
            let (x, y, w, h) = (target.x, target.y, target.w, target.h);
            let vis0 = visible_bounds(ex);
            let same_rect = vis0
                .map(|(b, _)| {
                    b.left == x && b.top == y && b.right - b.left == w && b.bottom - b.top == h
                })
                .unwrap_or(false);
            let win0 = window_rect(ex);
            let settled_clamp = match (glue_memory().lock().unwrap().get(&excel), win0) {
                (Some(m), Some(win)) => {
                    m.target == (x, y, w, h) && m.win == rect_tuple(&win) && m.show == show
                }
                _ => false,
            };
            let vis_changed = IsWindowVisible(ex).as_bool() != show;
            let mut attempts = 0u32;
            let mut insets_used = (0, 0, 0, 0);
            if (!same_rect && !settled_clamp) || style_changed || ex_changed || vis_changed {
                // Routine re-glue keeps z-order (SWP_NOZORDER);
                // only a visibility/style transition raises Excel
                // above the owner webviews (B6).
                let mut flags = SWP_NOACTIVATE
                    | if show {
                        SWP_SHOWWINDOW
                    } else {
                        SWP_HIDEWINDOW
                    }
                    | if vis_changed || style_changed || ex_changed {
                        SET_WINDOW_POS_FLAGS(0)
                    } else {
                        SWP_NOZORDER
                    };
                if style_changed || ex_changed {
                    flags |= SWP_FRAMECHANGED;
                    // Square corners flush with the pane (no DWM
                    // rounded-corner gap). Best effort.
                    let corner: i32 = 1; // DWMWCP_DONOTROUND
                    let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                        ex,
                        windows::Win32::Graphics::Dwm::DWMWA_WINDOW_CORNER_PREFERENCE,
                        &corner as *const i32 as *const std::ffi::c_void,
                        4,
                    );
                }
                // Insets from the SETTLED pre-move bounds. After a
                // style strip the frame recalculates on the first
                // SetWindowPos, so a retry with fresh insets
                // follows if visible bounds still miss and the
                // re-measured insets are plausible (not stale DWM).
                let mut insets = match (win0, vis0) {
                    (Some(win), Some((vis, _))) => {
                        frame_insets(rect_tuple(&win), rect_tuple(&vis)).unwrap_or((0, 0, 0, 0))
                    }
                    _ => (0, 0, 0, 0),
                };
                for attempt in 0..3 {
                    attempts = attempt + 1;
                    insets_used = insets;
                    let (wx, wy, ww, wh) = compensated_window_rect(&target, insets);
                    let insert_after = if flags.contains(SWP_NOZORDER) {
                        None
                    } else {
                        Some(HWND_TOP)
                    };
                    let _ = SetWindowPos(ex, insert_after, wx, wy, ww, wh, flags);
                    flags |= SWP_FRAMECHANGED;
                    let Some((after, _)) = visible_bounds(ex) else {
                        break;
                    };
                    if after.left == x
                        && after.top == y
                        && after.right - after.left == w
                        && after.bottom - after.top == h
                    {
                        break;
                    }
                    let Some(win) = window_rect(ex) else { break };
                    match frame_insets(rect_tuple(&win), rect_tuple(&after)) {
                        Some(fresh) if fresh != insets => insets = fresh,
                        _ => break,
                    }
                }
                if let Some(win) = window_rect(ex) {
                    glue_memory().lock().unwrap().insert(
                        excel,
                        GlueMemory {
                            target: (x, y, w, h),
                            win: rect_tuple(&win),
                            show,
                        },
                    );
                }
            }
            let after = visible_bounds(ex);
            let win_rect = window_rect(ex).unwrap_or_default();
            let fit = match after {
                Some((b, _))
                    if b.left == x
                        && b.top == y
                        && b.right - b.left == w
                        && b.bottom - b.top == h =>
                {
                    "fit: OK persis pane".to_string()
                }
                Some((b, _)) => format!(
                    "fit: TIDAK BISA FIT target {}x{} sesudah {}x{} (minimum jendela Excel > pane, atau Excel menolak ukuran)",
                    w,
                    h,
                    b.right - b.left,
                    b.bottom - b.top
                ),
                None => "fit: tidak terbaca".to_string(),
            };
            format!(
                "Lokana v{} Excel diag seq={} t={}\npane JS: x={:.0} y={:.0} w={:.0} h={:.0} vw={:.0} vh={:.0} drawer={:.0} scaleJS={:.2}\npane backend logis: x={:.0} y={:.0} w={:.0} h={:.0}\nclient owner: {}x{} origin=({}, {})\nskala fisik: sx={:.3} sy={:.3}\ntarget fisik: x={} y={} w={} h={}\nExcel sesudah (terlihat): {} sumber={}\nExcel GetWindowRect: ({}, {})-({}, {})\ninset frame: l={} t={} r={} b={} percobaan={}\n{}\nstyle Excel: {:#x} exstyle: {:#x} zoomed={} visible={}\n{}",
                env!("CARGO_PKG_VERSION"), seq, now_ms,
                rect.x, rect.y, rect.w, rect.h, rect.vw, rect.vh, rect.drawer_w, rect.scale,
                target.lx, target.ly, target.lw, target.lh,
                client_w, client_h, origin.x, origin.y,
                target.sx, target.sy, x, y, w, h,
                after.map(|(b, _)| format!("x={} y={} w={} h={}", b.left, b.top, b.right - b.left, b.bottom - b.top))
                    .unwrap_or_else(|| "-".into()),
                after.map(|(_, src)| src).unwrap_or("-"),
                win_rect.left, win_rect.top, win_rect.right, win_rect.bottom,
                insets_used.0, insets_used.1, insets_used.2, insets_used.3, attempts,
                fit,
                get_long(excel, GWL_STYLE), get_long(excel, GWL_EXSTYLE),
                IsZoomed(ex).as_bool(), IsWindowVisible(ex).as_bool(),
                dpi_diag(owner, excel, target.sx),
            )
        }
    }
    pub fn is_visible(raw: isize) -> bool {
        alive(raw) && unsafe { IsWindowVisible(hwnd(raw)).as_bool() }
    }
    pub fn show(raw: isize, visible: bool) {
        unsafe {
            let _ = ShowWindow(hwnd(raw), if visible { SW_SHOW } else { SW_HIDE });
        }
    }
    pub fn focus(raw: isize) {
        unsafe {
            let _ = SetForegroundWindow(hwnd(raw));
        }
    }
    pub fn restore(raw: isize, orig_style: isize, orig_ex: isize) {
        forget(raw);
        unsafe {
            let ex = hwnd(raw);
            set_long(raw, GWLP_HWNDPARENT, 0);
            set_long(raw, GWL_STYLE, orig_style);
            set_long(raw, GWL_EXSTYLE, orig_ex);
            let _ = SetWindowPos(
                ex,
                None,
                80,
                80,
                1280,
                820,
                SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOZORDER,
            );
            let _ = SetForegroundWindow(ex);
        }
    }
    pub fn close(raw: isize) {
        forget(raw);
        unsafe {
            let _ = PostMessageW(Some(hwnd(raw)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Glued-Excel state shared by commands and the monitor thread.
/// `gen` increments on every resize/hide/open mutation so the
/// diagnostics prove which request won (B1: last writer wins,
/// monitor can never resurrect a hidden Excel or an old rect).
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
}

pub enum TickOutcome {
    Running,
    Closed(String),
    Gone,
}

fn append_com(st: &mut EmbedState) {
    if !st.com_diag.is_empty() {
        st.diag = format!("{}\nCOM: {}", st.diag, st.com_diag);
    }
}

/// Resize/show request: serialized with hide and monitor ticks
/// through the state lock, generation-stamped (B1/B2 backend).
pub fn apply_resize(
    state: &std::sync::Mutex<Option<EmbedState>>,
    rect: EmbedRect,
    visible: bool,
) {
    let mut guard = state.lock().unwrap();
    if let Some(st) = guard.as_mut() {
        st.gen += 1;
        st.rect = rect;
        st.visible = visible;
        #[cfg(target_os = "windows")]
        {
            if visible && embed_win::owner_usable(st.owner_hwnd) {
                st.diag = embed_win::glue(st.excel_hwnd, st.owner_hwnd, st.rect, true, st.gen);
                append_com(st);
            } else {
                embed_win::show(st.excel_hwnd, false);
            }
        }
    }
}

/// Hide request: same lock, generation-stamped. A monitor tick
/// either runs wholly before this (then this hides) or wholly
/// after (then it sees visible=false and keeps Excel hidden).
pub fn apply_hide(state: &std::sync::Mutex<Option<EmbedState>>) {
    let mut guard = state.lock().unwrap();
    if let Some(st) = guard.as_mut() {
        st.gen += 1;
        st.visible = false;
        #[cfg(target_os = "windows")]
        embed_win::show(st.excel_hwnd, false);
    }
}

/// One monitor tick, holding the lock across glue (B1).
pub fn monitor_tick(
    state: &std::sync::Mutex<Option<EmbedState>>,
    excel_hwnd: isize,
) -> TickOutcome {
    let mut guard = state.lock().unwrap();
    let Some(st) = guard.as_mut() else {
        return TickOutcome::Gone;
    };
    if st.excel_hwnd != excel_hwnd {
        return TickOutcome::Gone;
    }
    #[cfg(target_os = "windows")]
    {
        if !embed_win::alive(st.excel_hwnd) {
            let path = st.path.clone();
            *guard = None;
            return TickOutcome::Closed(path);
        }
        if st.visible && embed_win::owner_usable(st.owner_hwnd) {
            st.diag = embed_win::glue(st.excel_hwnd, st.owner_hwnd, st.rect, true, st.gen);
            append_com(st);
        } else {
            embed_win::show(st.excel_hwnd, false);
        }
    }
    TickOutcome::Running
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
            x: 76.0,
            y: 44.0,
            w: vw - 76.0 - drawer_w,
            h: vh - 44.0,
            scale: 1.0,
            vw,
            vh,
            drawer_w,
            hide_sidebar: false,
            hide_header: false,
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
            assert_eq!(t.x, 100 + (76.0 * scale).round() as i32);
            assert_eq!(t.y, 50 + (44.0 * scale).round() as i32);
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
        // vw 700, drawer 380: remaining pane 244 logical, not the
        // old 200px floor forcing overlap at even narrower sizes.
        let t = pane_target(&rect(700.0, 600.0, 380.0), 0, 0, 700, 600);
        assert_eq!(t.w, 244);
        let t = pane_target(&rect(560.0, 600.0, 380.0), 0, 0, 560, 600);
        assert_eq!(t.x + t.w, 180, "flush with panel edge, no overlap");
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
        };
        let j = serde_json::to_string(&r).unwrap();
        let back: EmbedRect = serde_json::from_str(&j).unwrap();
        assert_eq!(back.w, 800.0);
        assert_eq!(back.drawer_w, 380.0);
    }
}
