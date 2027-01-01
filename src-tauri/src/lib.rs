use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use tauri::webview::{
    DownloadEvent, NewWindowResponse, PageLoadEvent, PermissionKind, PermissionResponse,
    WebviewBuilder,
};
use tauri::{Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl, WindowEvent};

mod adblock_engine;
mod agent;
mod ai_control;
pub mod embed_glue;
mod hidden_cmd;
mod efficiency;
mod excel;
mod mcp;
mod ocr;
mod updater;
mod vpn;
mod workspace;

/// Width of the sidebar rendered by Sodium's own UI (ui/index.html)
/// when it is shown. The user can hide it entirely (topbar toggle
/// / Ctrl+B in the UI): the effective width is then 0 everywhere
/// (see sidebar_w), so service panes, split, popup and the Excel
/// embed widen to the window's left edge.
const SIDEBAR_W: f64 = 208.0;

/// Whether the UI sidebar is hidden entirely, pushed by the UI
/// through set_sidebar_hidden at boot (persisted preference) and
/// on every toggle. Atomic like DRAWER_W_PX: layout passes read
/// it from several threads without taking AppState locks.
static SIDEBAR_HIDDEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Split WA+Excel (v0.3.19-10): layanan aktif (WA) separuh kiri,
/// Excel asli separuh kanan. Atomic seperti SIDEBAR_HIDDEN.
static WA_EXCEL_SPLIT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Effective sidebar width for a hidden flag. Pure, unit-tested.
fn sidebar_w_for(hidden: bool) -> f64 {
    if hidden { 0.0 } else { SIDEBAR_W }
}

/// Effective sidebar width right now: 0 hidden, 208 shown.
/// Mirrors sidebarW() in ui/main.js and --sidebar-w in CSS.
fn sidebar_w() -> f64 {
    sidebar_w_for(SIDEBAR_HIDDEN.load(std::sync::atomic::Ordering::SeqCst))
}

/// Height of the top bar rendered by Sodium's own UI (ui/index.html):
/// active service name, zoom controls and the "Hidup bareng" setting.
const TOPBAR_H: f64 = 80.0; // 44 topbar + 36 tab layanan (v0.3.19-10)

/// Height of the link bar the UI shows above the link popup.
const LINKBAR_H: f64 = 40.0;

/// Label of the link-popup webview. Deliberately not "service-"-prefixed:
/// it is not a service (no eviction, no profile-per-service rules).
const POPUP_LABEL: &str = "link-popup";

/// Label of the webview that renders Sodium's own UI inside the main window.
const UI_LABEL: &str = "ui";

/// Width of the divider strip between the two panes in split
/// view (v0.9.0). The strip is rendered by Sodium's own UI in the
/// gap the layout leaves between the main and companion webviews.
const DIVIDER_W: f64 = 6.0;

/// Minimum logical width of either pane in split view. The split
/// ratio is clamped against the current content width so neither
/// pane can be dragged (or restored) below this.
const MIN_PANE_W: f64 = 400.0;

/// Height of the companion header strip the UI renders at the
/// top of the right pane in split view (v0.9.1): the companion
/// webview starts this far below the pane top and is shorter
/// by the same amount, so the strip (companion name + Ganti /
/// Tutup buttons) is never covered by the native webview.
const COMPANION_STRIP_H: f64 = 32.0;

#[derive(Default)]
struct AppState {
    /// Labels of alive service webviews, most-recently-used first.
    alive_mru: Mutex<Vec<String>>,
    /// v0.1.3 efficiency: last time each service label was
    /// shown/used (unix seconds), for the idle webview reaper.
    last_used: Mutex<HashMap<String, u64>>,
    /// v0.1.3 efficiency: focus/visibility/battery hints
    /// pushed by the UI; adaptive pollers and the idle reaper
    /// read them so background work slows down honestly.
    power_hints: Mutex<efficiency::PowerHints>,
    /// Service ids the user pinned: exempt from eviction (e.g. WhatsApp,
    /// so its notifications keep working).
    pinned: Mutex<HashSet<String>>,
    /// User setting: how many non-pinned service webviews may be alive at
    /// the same time. 1 = lightest (default). 0 = unlimited (Ferdium-like,
    /// RAM grows with every service opened).
    max_alive: Mutex<usize>,
    /// Browser-style page zoom per service (service id -> scale,
    /// 1.0 = 100%). Each service remembers its own zoom; services without
    /// an entry use 100%.
    zoom: Mutex<HashMap<String, f64>>,
    /// Per-service notification permission policy (service id ->
    /// "allow" | "default" | "deny"), pushed by the UI at startup
    /// and whenever a service's setting changes. Services without
    /// an entry are treated as "allow". Read on every permission
    /// request by the handler on the service webview itself (see
    /// create_service_webview).
    notif_policy: Mutex<HashMap<String, String>>,
    /// Per-service microphone/camera permission policy (service id ->
    /// "allow" | "default" | "deny"), pushed by the UI exactly like
    /// notif_policy (startup, edit saves, config import, the
    /// first-open permission dialog). Services without an entry are
    /// treated as "allow". Read on every permission request by the
    /// handler on the service webview itself (see
    /// create_service_webview).
    media_policy: Mutex<HashMap<String, String>>,
    /// Global quiet switch (v0.13.0, Mode Senyap): while true,
    /// the service webviews' permission handler answers Deny to
    /// EVERY notification request, ahead of the per-service
    /// notif_policy (which is left untouched underneath, so
    /// unmuting restores each service's exact previous
    /// behaviour). The UI owns the schedule/duration model and
    /// pushes only this one effective bool — at startup, on
    /// every settings change, and on a periodic re-evaluation
    /// tick (see set_global_mute).
    global_mute: Mutex<bool>,
    /// App lock (v0.15.0, Kunci Aplikasi PIN): whether a PIN
    /// credential exists. The credential itself — two DPAPI
    /// blobs — lives in config.json under the top-level
    /// "sodium.lock" key and is managed ONLY by the lock
    /// commands below (never by the UI's CFG_KEYS mirror,
    /// never exported). This flag is the cheap in-memory copy
    /// the tray menu and the idle watcher consult; it is read
    /// from the store in setup and kept current by every lock
    /// command that creates or removes the credential.
    lock_configured: Mutex<bool>,
    /// Auto-lock delay in minutes (0 = off), pushed by the UI
    /// at startup and on every change of the setting — the
    /// same push pattern as the mute bool. The idle watcher
    /// thread reads it together with lock_configured.
    lock_idle_minutes: Mutex<u32>,
    /// Whether the app is locked right now, pushed by the UI
    /// whenever it enters or leaves the locked state, so the
    /// idle watcher does not re-fire the lock event at a UI
    /// that is already showing the lock screen.
    app_locked: Mutex<bool>,
    /// Page notifications recorded by the bridge script
    /// (v0.10.0), surfaced by the v0.11.0 notification panel.
    /// Mirrored to notifications.json in the app data dir
    /// (debounced, see schedule_persist_notifications) and
    /// loaded back at startup, so the panel survives restarts.
    /// Capped at 200 in handle_bridge_message.
    page_notifications: Mutex<Vec<PageNotification>>,
    /// Detail unread per chat WhatsApp (v0.3.19-26): state
    /// snapshot dari DOM daftar chat, hanya di memori. Preview
    /// isi chat tidak dipersist ke disk/config/export.
    wa_chats: Mutex<Vec<WaChat>>,
    /// Generation counter for debouncing notification-store
    /// writes: a burst of incoming notifications schedules
    /// several writes, only the newest one touches the disk.
    /// Same pattern as the split gate's gate_gen.
    notif_save_gen: std::sync::atomic::AtomicU64,
    /// Whether the single notification-persist debounce worker
    /// is currently running (see schedule_persist_notifications):
    /// a burst of notifications arms one worker thread, not one
    /// thread per entry. Same pattern as gate_check_worker.
    notif_save_worker: std::sync::atomic::AtomicBool,
    /// Bridge liveness per service id (v0.10.1): how many RAW
    /// WebMessageReceived callbacks the service's webview has
    /// produced, and when the last one arrived. The counter is
    /// bumped at the very top of the handler closure, before
    /// the message is extracted or parsed — it measures
    /// CONTACT, so a bridge whose script sends garbage still
    /// counts as alive, while a handler that never fires (or
    /// a script that never runs) stays at zero. No UI reads
    /// this yet — it is the liveness foundation the v0.11.0
    /// notification panel will surface.
    bridge_contacts: Mutex<HashMap<String, BridgeContact>>,
    /// Labels of service webviews whose bridge handler is
    /// registered — or claimed for registration (v0.14.1).
    /// attach_bridge claims a label synchronously, before
    /// its with_webview closure is queued, and releases the
    /// claim inside the closure when registration actually
    /// fails. (v0.10.1 marked the label inside the closure,
    /// after add_WebMessageReceived returned Ok; the show
    /// paths' ensure_bridge_attached ran before the queued
    /// closure and attached a second handler — the
    /// duplicate-notification bug v0.14.1 fixes. See
    /// attach_bridge.) switch_service and
    /// split_set_companion consult this set and re-attach
    /// when a live webview is missing from it, so a failed
    /// registration at creation time is retried instead of
    /// permanent. Cleared in clear_bridge_state, with the
    /// rest of the per-webview bridge state.
    bridge_attached: Mutex<HashSet<String>>,
    /// Label of the service webview currently shown. Alive service
    /// webviews are stacked native controls, so exactly one may
    /// occupy the service area at a time: this one. The rest are
    /// parked off-screen (see park_webview).
    active: Mutex<Option<String>>,
    /// Whether the link popup is currently open over the active service.
    link_open: Mutex<bool>,
    /// Split view (v0.9.0): whether split mode is on. The layout
    /// shows the two panes only while this is on AND the double
    /// gate passes (see gate_ok).
    split_mode: Mutex<bool>,
    /// Label of the companion (right-pane) service webview, if one
    /// is chosen. Kept across split exit/re-enter and gate
    /// collapses — leaving split parks the companion, it never
    /// closes it — and cleared only when the UI picks another
    /// companion (or none) or the webview is destroyed.
    companion: Mutex<Option<String>>,
    /// True while the UI's companion picker is open in "replace"
    /// mode over an existing companion (v0.9.1): the layout parks
    /// the companion webview (parking, not hiding, so its page
    /// keeps running) while the user picks another service for
    /// the right pane. Reset by every command that ends the
    /// pick — choosing or clearing the companion, swapping the
    /// panes, entering or leaving split — and by a gate
    /// collapse, so the flag can never strand the companion
    /// off-screen.
    companion_picking: Mutex<bool>,
    /// Split ratio: the main pane's share of the width available
    /// to the two panes (0.5 = even). Pushed by the UI (which
    /// persists it) and by the divider drag session; the layout
    /// clamps it against the current content width.
    split_ratio: Mutex<f64>,
    /// Layout mode v0.1.2: 1 single, 2 split, 4 grid 2x2.
    /// 0 (Default) means single. split_mode mirrors mode >= 2 for
    /// all pre-existing split machinery.
    layout_mode: Mutex<u8>,
    /// Grid slots 3 and 4 (bottom-left, bottom-right) labels.
    extra_panes: Mutex<[Option<String>; 2]>,
    /// Grid horizontal ratio (top share); 0.0 = unset -> 0.5.
    grid_ratio_y: Mutex<f64>,
    /// Whether the split double gate currently passes: the
    /// monitor the window sits on offers >= 1920 logical px of
    /// width AND the window's inner width is >= 1600 logical px.
    /// Recomputed (debounced) on resize/move/scale changes; the
    /// UI learns about changes through the "split-gate" event.
    gate_ok: Mutex<bool>,
    /// Generation counter for debouncing gate rechecks: a burst
    /// of move/resize events schedules several checks, only the
    /// newest one actually recomputes.
    gate_gen: std::sync::atomic::AtomicU64,
    /// Whether the single gate-recheck debounce worker is
    /// currently running (see schedule_gate_check): a burst of
    /// move/resize events arms one worker thread, not one thread
    /// per event. Same pattern as notif_save_worker.
    gate_check_worker: std::sync::atomic::AtomicBool,
    /// Sodium AI Agent: Telegram bot + panel chat state.
    agent: Mutex<agent::AgentState>,
    /// True while service webviews are hidden because the app
    /// is locked (see set_services_visible). The layout pass
    /// reads it so a resize or split change while locked
    /// cannot flash the services back over the lock screen.
    /// Modal panels do NOT hide anymore (v0.19.2): they park
    /// the panes, see services_parked. The link popup keeps
    /// its own link_open hide.
    services_hidden: Mutex<bool>,
    /// True while a modal panel owns the screen (v0.19.2,
    /// see set_services_parked). The panes park off-screen
    /// still shown at their final size, geometry frozen, so
    /// closing the modal is a pure move back: no black first
    /// frame from a hide/show cycle and no page reflow in
    /// front of the user. Parked background services are not
    /// touched at all, so their pages keep running exactly
    /// as park_webview intends. Hide (lock, popup) wins over
    /// park whenever both are set.
    services_parked: Mutex<bool>,
    /// Whether the right-side drawer strip is occupied
    /// (v0.11.1 as inbox_open; generalized in v0.14.0 when the
    /// downloads drawer joined the notification drawer; the
    /// pinned notification panel joined in v0.19.0). The layout
    /// shrinks the active service by the drawer's width, so the
    /// drawer PUSHES the service instead of covering it; in
    /// split mode both panes share the width that remains, so
    /// a pinned drawer never parks the companion. Set only
    /// through set_drawer_open; the UI's drawer state machine
    /// calls it whenever the strip is taken or freed, and once
    /// with `false` at startup, so the flag cannot outlive a
    /// drawer — a UI reload resets it. One flag for both
    /// drawers: the UI never shows two at once.
    drawer_open: Mutex<bool>,
    /// Labels whose page currently contains an HTML5
    /// fullscreen element (YouTube/streaming, v0.3.20), plus
    /// the active label while manual fullscreen (tombol/F11)
    /// is on. WebView2 only fills the webview bounds; the
    /// host must expand the pane + window. Set, not bool:
    /// split/grid panes exit independently.
    fullscreen_labels: Mutex<HashSet<String>>,
    /// True while a divider drag session is polling the cursor.
    split_dragging: std::sync::atomic::AtomicBool,
    /// Folder the Save As dialog starts in: the user's Downloads folder
    /// at first, then the last folder a download was saved to.
    download_dir: std::sync::Arc<Mutex<std::path::PathBuf>>,
    /// Live download operations the v0.14.0 observer is
    /// tracking, by observer-minted id ("dl-<n>"). The stored
    /// COM handle is what the Batal / Jeda / Lanjut commands
    /// call, and an entry's mere presence is the eviction
    /// protection: a service with an entry naming it as source
    /// cannot be evicted (the operation dies with its webview).
    /// Entries leave the map when the download reaches a
    /// terminal state the user cannot resume from, when the UI
    /// forgets the row, or when the source webview is destroyed
    /// (clear_download_state). Paused and resumable-interrupted
    /// downloads keep their entry — and their protection.
    dl_ops: Mutex<HashMap<String, DlOp>>,
    /// Mint for download-observer ids.
    dl_seq: std::sync::atomic::AtomicU64,
    /// Labels of webviews whose download observer registration
    /// actually succeeded (v0.14.0), the download twin of
    /// bridge_attached: attach_download_observer marks a label
    /// only when add_DownloadStarting returns Ok, and a
    /// destroyed webview's label is cleared with the rest of
    /// its per-webview state, so a re-created webview is
    /// observed again.
    dl_observed: Mutex<HashSet<String>>,
    /// True while the link popup was asked to close but is
    /// being kept alive (hidden) because one of its downloads
    /// is still in flight (v0.16.1): a DownloadOperation dies
    /// with its webview — the same reason a downloading
    /// service cannot be evicted — so destroying the popup
    /// would orphan the download mid-flight. The popup is
    /// closed for real when its last tracked download leaves
    /// dl_ops (see settle_popup_close).
    popup_close_deferred: std::sync::atomic::AtomicBool,
    /// The main window, created in the setup hook as a plain `tauri::Window`
    /// (not a WebviewWindow) because only `Window` can host child webviews
    /// via `add_child`.
    main_window: Mutex<Option<tauri::Window>>,
    /// True once the tray icon exists; only then may closing the
    /// window mean hiding it (otherwise the app would be stranded).
    tray_ok: std::sync::atomic::AtomicBool,
    /// True once a graceful shutdown has begun: further exit
    /// requests are no longer intercepted, so the exit scheduled by
    /// begin_graceful_shutdown can actually proceed.
    shutting_down: std::sync::atomic::AtomicBool,
    /// The active YouTube adblock script: the newest copy the UI
    /// downloaded from the repo, or the bundled fallback. Injected
    /// into YouTube service webviews when they are created.
    adblock_script: Mutex<String>,
    /// Whether the YouTube adblock is switched on (UI setting,
    /// pushed to Rust at startup and whenever the switch flips).
    adblock_enabled: Mutex<bool>,
    /// Service lifecycle serialization (v0.16.3): held for the
    /// whole body of the five lifecycle commands (switch_service,
    /// start_service_hidden, split_set_companion, close_service,
    /// close_webview) so their check-then-create / destroy
    /// sequences cannot interleave — two concurrent switches to
    /// the same service used to both pass the "not alive" check
    /// and both build a webview under one label, the second
    /// build failing up into the UI. The command bodies contain
    /// no .await, so the guard never crosses a suspension point.
    /// All five commands are async (v0.16.4) even though their
    /// bodies never await: a synchronous Tauri command runs on
    /// the main thread, and webview creation proxies to the main
    /// thread and blocks the caller until it completes — a sync
    /// close_service/close_webview waiting on this lock on the
    /// main thread would deadlock against a switch that holds
    /// the lock while its webview build waits for that same main
    /// thread. Internal helpers (evict_*, layout,
    /// create_service_webview, clear_*_state) must NEVER take
    /// this lock: they run under it.
    lifecycle: Mutex<()>,
    /// Config-write serialization (S27, v0.17.2): save_config
    /// (the UI mirror) and write_lock_store (the lock store)
    /// both write config.json through the same
    /// config.json.tmp — this lock makes the write-rename
    /// atomic across the two paths. Held only around file IO,
    /// never across an .await (both callers are sync).
    config_lock: Mutex<()>,
    /// Profile generation per service id (v0.16.3): bumped by
    /// create_service_webview BEFORE the profile folder is
    /// (re)created. close_service's background profile-delete
    /// retry captures the generation when the close runs and
    /// abandons its loop when the generation has moved — the
    /// service was created again under the same id (same
    /// catalog slug, same folder) and the folder now belongs
    /// to a live new incarnation whose session must not be
    /// deleted under it.
    profile_gen: Mutex<HashMap<String, u64>>,
    /// Labels of service webviews whose crash/nav watchers
    /// (ProcessFailed + HistoryChanged + SourceChanged,
    /// v0.18.3) are registered or claimed — the same
    /// exactly-once claim discipline as bridge_attached.
    /// Cleared with the rest of the per-webview state in
    /// clear_crash_state, so a re-created webview is watched
    /// again.
    watchers_attached: Mutex<HashSet<String>>,
    /// Labels of services currently marked crashed (v0.18.3):
    /// their one automatic recovery is spent (or the renderer
    /// is unresponsive), so layout_services parks the native
    /// webview and the UI shows its recovery panel / rail
    /// marker instead. The UI learns through "service-crashed"
    /// and "service-recovered".
    crashed: Mutex<HashSet<String>>,
    /// Per-service crash bookkeeping by id (v0.18.3): the
    /// one-automatic-recovery budget and the unresponsive
    /// event counter. See CrashState.
    crash_state: Mutex<HashMap<String, CrashState>>,
    /// Last URL each service webview was created with, by id
    /// (v0.18.3). Browser-process crash recovery and the
    /// manual reload recreate the webview from this without
    /// a UI round trip; the profile folder is the same, so
    /// the session survives. Removed only when the service
    /// itself is deleted (close_service).
    service_urls: Mutex<HashMap<String, String>>,
    /// Loading-bar state per service id (and "link-popup"),
    /// v0.19.1: the last WebView2 navigation stage Rust
    /// observed, keyed by service id. The UI paints its 3px
    /// bar only from "load-state" events derived from this
    /// map, never from clicks, so SPA route changes stay
    /// dark. Entries die with their webview (clear_load_state
    /// on every destroy path); the incarnation inside each
    /// entry keeps events from a destroyed webview from
    /// reviving the state of its same-id replacement.
    load_states: Mutex<HashMap<String, LoadState>>,
    /// Mint for load-state incarnations: one per created
    /// service/popup webview, captured by its watchers.
    load_seq: std::sync::atomic::AtomicU64,
    /// Whether the single load-state tick worker (download
    /// correlation + expiry, see schedule_load_tick) is
    /// already running. Same one-worker pattern as the gate
    /// and notification-persist workers.
    load_tick_worker: std::sync::atomic::AtomicBool,
    /// Per-handler watcher claims ("<label>#<handler>"),
    /// v0.19.1: watchers_attached alone released its claim
    /// when ANY registration failed, and the retry then
    /// re-registered the handlers that had already
    /// succeeded, doubling their events. Each handler now
    /// claims its own slot before queueing and keeps it
    /// until the webview is destroyed, so a retry only
    /// registers what is actually missing.
    watcher_claims: Mutex<HashSet<String>>,
    /// Labels layout_services last left visible in a pane
    /// (v0.19.1 geometry): the deterministic layout order
    /// needs to tell the outgoing service (park it after
    /// the target is final) from one that was already
    /// parked (resize it off-screen first). Updated by
    /// every layout pass; empty while services are blocked
    /// behind a panel, popup, or the lock.
    layout_visible: Mutex<HashSet<String>>,
    /// Last bounds layout_services applied per service
    /// label (v0.19.1): lets the split-swap order shrink
    /// the pane that is getting narrower before widening
    /// the other, instead of guessing from roles.
    layout_rects: Mutex<HashMap<String, PaneRect>>,
}

/// The YouTube adblock script bundled with the app: the fallback
/// until the UI downloads a newer one from the repo (the script
/// lives in adblock/ at the repo root so it can be updated without
/// an app release).
const BUNDLED_YT_ADBLOCK: &str = include_str!("../../adblock/youtube.js");

/// The shared bridge script (v0.10.0; trimmed in v0.10.3),
/// injected into every service webview: a liveness hello and
/// page-notification recording, reported back over WebView2
/// WebMessage. It lives in bridge/ at the repo root, next to
/// adblock/, so it stays a readable, separately checkable
/// file.
const BRIDGE_SCRIPT: &str = include_str!("../../bridge/bridge.js");

/// Raw bridge contact for one service (v0.10.1): how many
/// WebMessageReceived callbacks its webview has produced and
/// when the last one arrived (Sodium's own clock — the
/// page's is not trusted). Counts contact, not validity:
/// see bridge_contacts in AppState.
#[derive(Clone, Default)]
struct BridgeContact {
    count: u64,
}

/// Per-service crash bookkeeping (v0.18.3). The budget is one
/// automatic recovery: a second failure while it is spent
/// marks the service crashed and hands over to the recovery
/// panel instead of reload-looping a broken page. The budget
/// refills after the page proves itself alive again (bridge
/// hello) and a quiet minute has passed since the recovery,
/// or at once on a manual reload.
#[derive(Clone, Default)]
struct CrashState {
    auto_used: bool,
    last_recovery_ms: u64,
    unresponsive_count: u32,
    last_unresponsive_ms: u64,
    unresponsive_marked: bool,
}

/// One navigation stage for the loading bar (v0.19.1),
/// mapped one-to-one from WebView2 events: Starting is
/// NavigationStarting (or the pre-creation initial state),
/// Content is ContentLoading, Dom is DOMContentLoaded, and
/// Done/Failed are NavigationCompleted with IsSuccess
/// true/false. Idle only ever travels to the UI as the
/// "your state is gone" signal; it is never stored as a
/// live stage. Expired is the 90-second safety stop: the
/// bar fades without claiming the page finished.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LoadPhase {
    Idle,
    Starting,
    Content,
    Dom,
    Done,
    Failed,
    Expired,
}

impl LoadPhase {
    fn as_str(self) -> &'static str {
        match self {
            LoadPhase::Idle => "idle",
            LoadPhase::Starting => "starting",
            LoadPhase::Content => "content",
            LoadPhase::Dom => "dom",
            LoadPhase::Done => "done",
            LoadPhase::Failed => "failed",
            LoadPhase::Expired => "expired",
        }
    }
    fn is_active(self) -> bool {
        matches!(self, LoadPhase::Starting | LoadPhase::Content | LoadPhase::Dom)
    }
    fn rank(self) -> u8 {
        match self {
            LoadPhase::Idle => 0,
            LoadPhase::Starting => 1,
            LoadPhase::Content => 2,
            LoadPhase::Dom => 3,
            LoadPhase::Done | LoadPhase::Failed | LoadPhase::Expired => 4,
        }
    }
}

/// Loading-bar bookkeeping for one webview (v0.19.1).
/// navigation_id is None only for the initial state made
/// before add_child, whose NavigationStarting the watcher
/// may have missed; the first stage event then adopts its
/// id. uri is kept only to correlate a DownloadStarting
/// that replaced the navigation (it carries no
/// NavigationId). incarnation names the webview instance
/// this state belongs to.
#[derive(Clone, Debug)]
struct LoadState {
    phase: LoadPhase,
    navigation_id: Option<u64>,
    started_ms: u64,
    last_event_ms: u64,
    uri: String,
    incarnation: u64,
    download_candidate_since: Option<u64>,
}

impl LoadState {
    fn initial(incarnation: u64, uri: &str, now_ms: u64) -> Self {
        LoadState {
            phase: LoadPhase::Starting,
            navigation_id: None,
            started_ms: now_ms,
            last_event_ms: now_ms,
            uri: uri.to_string(),
            incarnation,
            download_candidate_since: None,
        }
    }
}

/// One observed navigation fact, fed to load_transition.
/// Kept as data (not COM args) so the transition rules are
/// unit-tested without a webview.
#[derive(Clone, Debug)]
enum LoadEvent {
    Starting { navigation_id: u64, uri: String, redirected: bool },
    Content { navigation_id: u64 },
    Dom { navigation_id: u64 },
    Completed { navigation_id: u64, success: bool },
    /// Tauri builder on_page_load Started (ContentLoading
    /// underneath): only lifts an initial state that has
    /// no NavigationId yet.
    PageStarted,
    /// Tauri builder on_page_load Finished: only closes an
    /// initial state that has no NavigationId yet.
    PageFinished,
    /// A download started in this webview. Correlated by
    /// URI + time because DownloadStarting has no
    /// NavigationId.
    Download { uri: String },
}

/// How long a download candidate waits for ContentLoading
/// before the navigation is treated as a download that
/// never became a document (v0.19.1 analysis value).
const LOAD_DOWNLOAD_WAIT_MS: u64 = 700;
/// Safety expiry for a navigation with no terminal event:
/// the bar fades as Expired, never as Done.
const LOAD_EXPIRE_MS: u64 = 90_000;

/// Apply one navigation fact to a load state. Returns true
/// when the state changed enough to report to the UI.
/// Rules (v0.19.1 analysis): a redirect keeps the same
/// NavigationId and never restarts the bar or its clock;
/// stage events only count for the active NavigationId
/// (or adopt into an initial state that has none); phases
/// never move backward inside one navigation; a download
/// only becomes a candidate while still Starting with a
/// matching URI.
fn load_transition(state: &mut LoadState, event: &LoadEvent, now_ms: u64) -> bool {
    match event {
        LoadEvent::Starting { navigation_id, uri, redirected } => {
            if state.phase.is_active() && state.navigation_id == Some(*navigation_id) {
                // Redirect (or a duplicate report) inside
                // the same navigation: keep the clock, just
                // follow the URI for download correlation.
                state.uri = uri.clone();
                state.last_event_ms = now_ms;
                return false;
            }
            if state.phase.is_active()
                && state.navigation_id.is_none()
                && (*redirected || state.uri == *uri)
            {
                // The initial navigation, finally observed:
                // adopt its id without restarting the clock
                // the user has already been waiting on.
                state.navigation_id = Some(*navigation_id);
                state.uri = uri.clone();
                state.last_event_ms = now_ms;
                return false;
            }
            *state = LoadState {
                phase: LoadPhase::Starting,
                navigation_id: Some(*navigation_id),
                started_ms: now_ms,
                last_event_ms: now_ms,
                uri: uri.clone(),
                incarnation: state.incarnation,
                download_candidate_since: None,
            };
            true
        }
        LoadEvent::Content { navigation_id } => {
            load_stage(state, *navigation_id, LoadPhase::Content, now_ms)
        }
        LoadEvent::Dom { navigation_id } => {
            load_stage(state, *navigation_id, LoadPhase::Dom, now_ms)
        }
        LoadEvent::Completed { navigation_id, success } => {
            if !state.phase.is_active() {
                return false;
            }
            if let Some(active) = state.navigation_id {
                if active != *navigation_id {
                    return false; // a stale navigation finished
                }
            } else {
                state.navigation_id = Some(*navigation_id);
            }
            state.phase = if *success { LoadPhase::Done } else { LoadPhase::Failed };
            state.last_event_ms = now_ms;
            state.download_candidate_since = None;
            true
        }
        LoadEvent::PageStarted => {
            if state.phase == LoadPhase::Starting && state.navigation_id.is_none() {
                state.phase = LoadPhase::Content;
                state.last_event_ms = now_ms;
                true
            } else {
                false
            }
        }
        LoadEvent::PageFinished => {
            if state.phase.is_active() && state.navigation_id.is_none() {
                state.phase = LoadPhase::Done;
                state.last_event_ms = now_ms;
                state.download_candidate_since = None;
                true
            } else {
                false
            }
        }
        LoadEvent::Download { uri } => {
            if state.phase == LoadPhase::Starting
                && !uri.is_empty()
                && state.uri == *uri
                && state.download_candidate_since.is_none()
            {
                state.download_candidate_since = Some(now_ms);
                true
            } else {
                false
            }
        }
    }
}

/// Shared Content/Dom stage rule: matching NavigationId
/// (or adoption into an id-less initial state), forward
/// only, and any real document stage cancels a download
/// candidate.
fn load_stage(state: &mut LoadState, navigation_id: u64, phase: LoadPhase, now_ms: u64) -> bool {
    if !state.phase.is_active() {
        return false;
    }
    if let Some(active) = state.navigation_id {
        if active != navigation_id {
            return false;
        }
    } else {
        state.navigation_id = Some(navigation_id);
    }
    state.download_candidate_since = None;
    state.last_event_ms = now_ms;
    if phase.rank() > state.phase.rank() {
        state.phase = phase;
        true
    } else {
        false
    }
}

/// Time-driven load-state rules, run by the tick worker:
/// a download candidate with no ContentLoading for
/// LOAD_DOWNLOAD_WAIT_MS closes as Done (the download has
/// its own drawer; no document is coming), and a
/// navigation with no terminal event for LOAD_EXPIRE_MS
/// expires instead of hanging forever. Returns true when
/// the state changed.
fn load_tick(state: &mut LoadState, now_ms: u64) -> bool {
    if !state.phase.is_active() {
        return false;
    }
    if let Some(since) = state.download_candidate_since {
        if state.phase == LoadPhase::Starting
            && now_ms.saturating_sub(since) >= LOAD_DOWNLOAD_WAIT_MS
        {
            state.phase = LoadPhase::Done;
            state.last_event_ms = now_ms;
            state.download_candidate_since = None;
            return true;
        }
    }
    if now_ms.saturating_sub(state.started_ms) >= LOAD_EXPIRE_MS {
        state.phase = LoadPhase::Expired;
        state.last_event_ms = now_ms;
        state.download_candidate_since = None;
        return true;
    }
    false
}

/// The "load-state" event payload. started_ms is Rust's
/// clock; the UI compares it with Date.now() on the same
/// machine for its anti-flicker and pulse timing.
#[derive(Clone, serde::Serialize)]
struct LoadStateEvent {
    id: String,
    phase: String,
    navigation_id: Option<u64>,
    started_ms: u64,
    incarnation: u64,
}

fn emit_load_state(app: &tauri::AppHandle, id: &str, state: &LoadState) {
    let _ = app.emit_to(
        UI_LABEL,
        "load-state",
        LoadStateEvent {
            id: id.to_string(),
            phase: state.phase.as_str().to_string(),
            navigation_id: state.navigation_id,
            started_ms: state.started_ms,
            incarnation: state.incarnation,
        },
    );
}

/// Feed one navigation fact into the stored state for `id`
/// and report it when it changed. Events carrying an
/// incarnation that no longer owns the state (a destroyed
/// webview reporting late) are dropped.
fn apply_load_event(
    app: &tauri::AppHandle,
    id: &str,
    incarnation: u64,
    event: LoadEvent,
) {
    let state = app.state::<AppState>();
    let changed = {
        let mut map = state.load_states.lock().unwrap();
        match map.get_mut(id) {
            Some(entry) if entry.incarnation == incarnation => {
                if load_transition(entry, &event, unix_ms()) {
                    Some(entry.clone())
                } else {
                    None
                }
            }
            _ => None,
        }
    };
    if let Some(entry) = changed {
        emit_load_state(app, id, &entry);
        if entry.phase.is_active() {
            schedule_load_tick(app);
        }
    }
}

/// Mint a fresh incarnation and store the initial
/// (pre-add_child) load state for a webview about to be
/// created, reporting it so the bar can appear as soon as
/// the pane does. Returns the incarnation its watchers
/// must capture. A failed creation must call
/// clear_load_state with this incarnation.
fn begin_load_state(app: &tauri::AppHandle, state: &AppState, id: &str, uri: &str) -> u64 {
    let incarnation = state
        .load_seq
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        + 1;
    let entry = LoadState::initial(incarnation, uri, unix_ms());
    state
        .load_states
        .lock()
        .unwrap()
        .insert(id.to_string(), entry.clone());
    emit_load_state(app, id, &entry);
    schedule_load_tick(app);
    incarnation
}

/// The incarnation currently owning `id`'s load state, if
/// any. Popup re-navigation reuses the live webview, so it
/// reuses the incarnation its watchers captured.
fn load_incarnation(state: &AppState, id: &str) -> Option<u64> {
    state
        .load_states
        .lock()
        .unwrap()
        .get(id)
        .map(|entry| entry.incarnation)
}

/// Restart the load state for a webview that already
/// exists (popup re-navigation): same incarnation, fresh
/// initial state, so the bar covers the wait even if the
/// watcher's NavigationStarting is the only event that
/// follows. Mints an incarnation when none exists yet.
fn restart_load_state(app: &tauri::AppHandle, state: &AppState, id: &str, uri: &str) -> u64 {
    match load_incarnation(state, id) {
        Some(incarnation) => {
            let entry = LoadState::initial(incarnation, uri, unix_ms());
            state
                .load_states
                .lock()
                .unwrap()
                .insert(id.to_string(), entry.clone());
            emit_load_state(app, id, &entry);
            schedule_load_tick(app);
            incarnation
        }
        None => begin_load_state(app, state, id, uri),
    }
}

/// Drop one webview's load state and tell the UI to forget
/// it. With `incarnation`, only the state that incarnation
/// owns is dropped, so cleaning up a failed creation can
/// never erase a replacement's state.
fn clear_load_state(
    app: &tauri::AppHandle,
    state: &AppState,
    id: &str,
    incarnation: Option<u64>,
) {
    let removed = {
        let mut map = state.load_states.lock().unwrap();
        match map.get(id) {
            Some(entry) if incarnation.is_none() || incarnation == Some(entry.incarnation) => {
                map.remove(id)
            }
            _ => None,
        }
    };
    if let Some(entry) = removed {
        let _ = app.emit_to(
            UI_LABEL,
            "load-state",
            LoadStateEvent {
                id: id.to_string(),
                phase: LoadPhase::Idle.as_str().to_string(),
                navigation_id: None,
                started_ms: entry.started_ms,
                incarnation: entry.incarnation,
            },
        );
    }
}

/// One tick worker for every load state (v0.19.1): wakes
/// four times a second while any navigation is active,
/// applies the download-candidate and expiry rules, and
/// stops when nothing is active. Armed by begin/restart/
/// apply whenever an active state appears; the worker
/// flag makes arming idempotent.
fn schedule_load_tick(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    if state
        .load_tick_worker
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let state = handle.state::<AppState>();
        let now = unix_ms();
        let (changed, any_active) = {
            let mut map = state.load_states.lock().unwrap();
            let mut changed = Vec::new();
            let mut any_active = false;
            for (id, entry) in map.iter_mut() {
                if load_tick(entry, now) {
                    changed.push((id.clone(), entry.clone()));
                }
                if entry.phase.is_active() {
                    any_active = true;
                }
            }
            (changed, any_active)
        };
        for (id, entry) in &changed {
            emit_load_state(&handle, id, entry);
        }
        if !any_active {
            state
                .load_tick_worker
                .store(false, std::sync::atomic::Ordering::SeqCst);
            // A navigation may have started between the
            // check and releasing the flag; re-arm if so.
            let still_active = state
                .load_states
                .lock()
                .unwrap()
                .values()
                .any(|entry| entry.phase.is_active());
            if still_active {
                schedule_load_tick(&handle);
            }
            return;
        }
    });
}

/// What a ProcessFailed kind asks Sodium to do (v0.18.3),
/// following Microsoft's per-kind guidance: a dead main-frame
/// renderer reloads, a dead browser process forces a webview
/// re-creation (Reload cannot help a closed webview), an
/// unresponsive renderer earns the user a wait/reload choice,
/// and supporting-process exits are WebView2's own business
/// (it recreates them) — recorded nowhere, no UI.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CrashAction {
    Reload,
    Recreate,
    Unresponsive,
    Ignore,
}

/// Map a COREWEBVIEW2_PROCESS_FAILED_KIND value to its action.
/// The integers are the locked binding's constants
/// (webview2-com-sys 0.39.1): 0 browser, 1 render, 2 render
/// unresponsive, 3 frame render, 4 utility, 5 sandbox helper,
/// 6 GPU, 7/8 PPAPI, 9 unknown.
fn crash_action(kind: i32) -> CrashAction {
    match kind {
        0 => CrashAction::Recreate,
        1 => CrashAction::Reload,
        2 => CrashAction::Unresponsive,
        _ => CrashAction::Ignore,
    }
}

/// Unresponsive events repeat every few seconds while the
/// renderer hangs; the choice panel appears from the second
/// event, so a single long script does not flash it.
fn unresponsive_should_mark(count: u32) -> bool {
    count >= 2
}

/// One live WebView2 download operation, wrapped so it can
/// live in AppState (v0.14.0). The handle is only ever
/// touched from the UI thread: WebView2 event callbacks fire
/// there, and the download_* commands are synchronous Tauri
/// commands, which run on the main (event-loop) thread — the
/// same STA thread that owns every WebView2 object in this
/// app. That is what makes the Send/Sync impls sound.
#[cfg(target_os = "windows")]
struct DlOperation(webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation);
#[cfg(target_os = "windows")]
unsafe impl Send for DlOperation {}
#[cfg(target_os = "windows")]
unsafe impl Sync for DlOperation {}
#[cfg(not(target_os = "windows"))]
struct DlOperation;
#[cfg(not(target_os = "windows"))]
unsafe impl Send for DlOperation {}
#[cfg(not(target_os = "windows"))]
unsafe impl Sync for DlOperation {}

/// One download the v0.14.0 observer is tracking: the live
/// operation (the Batal / Jeda / Lanjut target), where it
/// came from (a service id, "link-popup" or "lokana-update"),
/// and the progress-emit throttle bookkeeping.
struct DlOp {
    op: DlOperation,
    source: String,
    last_emit_ms: u64,
}

/// One progress report for the downloads drawer (v0.14.0),
/// emitted as "download-progress". `total` is -1 when the
/// server gave no Content-Length (the UI draws an
/// indeterminate bar); `status` is one of downloading /
/// paused / interrupted / completed / cancelled; `reason`
/// carries a short Indonesian label for interrupted rows.
#[derive(Clone, serde::Serialize)]
struct DownloadProgress {
    id: String,
    source: String,
    name: String,
    path: String,
    received: i64,
    total: i64,
    status: String,
    can_resume: bool,
    reason: String,
}

/// One page notification the bridge script recorded (v0.10.0),
/// listed by the v0.11.0 notification panel and persisted to
/// notifications.json. `at_ms` is Sodium's own receive time:
/// the page's clock is not trusted. `tag` is the page's own
/// notification tag (v0.14.1) when it set one — the
/// Notification API treats a repeated tag as the same
/// notification updated, and the store mirrors that (see
/// record_notification). Serde-defaulted so stores written
/// before v0.14.1 (no tag field) still load.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct PageNotification {
    service_id: String,
    title: String,
    body: String,
    at_ms: u64,
    #[serde(default)]
    tag: String,
}

#[derive(Clone, serde::Serialize)]
struct WaChat {
    service_id: String,
    chat_key: String,
    name: String,
    preview: String,
    time_label: String,
    unread: u64,
    muted: bool,
    pinned: bool,
    order: u64,
    complete: bool,
    at_ms: u64,
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// youtube.com and any of its subdomains (www., m., music., ...).
fn is_youtube_host(host: &str) -> bool {
    host == "youtube.com" || host.ends_with(".youtube.com")
}

pub(crate) fn label_for(id: &str) -> String {
    format!("service-{id}")
}

fn id_from_label(label: &str) -> &str {
    label.strip_prefix("service-").unwrap_or(label)
}

/// Service ids are minted by the UI (catalog slugs, "<slug>-<n>"
/// clones, "custom-<base36>"): lowercase letters, digits, dashes.
/// Anything else is rejected before it can reach a filesystem path.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Only web URLs may be loaded into a service or popup webview.
fn valid_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

fn logical_inner_size(window: &tauri::Window) -> LogicalSize<f64> {
    let size = window
        .inner_size()
        .unwrap_or(tauri::PhysicalSize { width: 1280, height: 800 });
    let scale = window.scale_factor().unwrap_or(1.0);
    LogicalSize::new(size.width as f64 / scale, size.height as f64 / scale)
}

/// Bounds for Sodium's own UI webview: the full window.
fn full_bounds(window: &tauri::Window) -> (LogicalPosition<f64>, LogicalSize<f64>) {
    (LogicalPosition::new(0.0, 0.0), logical_inner_size(window))
}

/// Pure service-pane bounds for a window size and an effective
/// sidebar width (0 hidden / 208 shown). Unit-tested.
fn service_bounds_for(
    size: LogicalSize<f64>,
    sidebar: f64,
) -> (LogicalPosition<f64>, LogicalSize<f64>) {
    let w = size.width.max(sidebar + 100.0);
    let h = size.height.max(TOPBAR_H + 100.0);
    (
        LogicalPosition::new(sidebar, TOPBAR_H),
        LogicalSize::new(w - sidebar, h - TOPBAR_H),
    )
}

/// Bounds for a service webview: right of the sidebar (or at the
/// left edge while it is hidden), below the top bar.
fn service_bounds(window: &tauri::Window) -> (LogicalPosition<f64>, LogicalSize<f64>) {
    service_bounds_for(logical_inner_size(window), sidebar_w())
}

/// Where inactive service webviews are parked: far outside every
/// monitor, at their normal service-area size.
const PARK_POS: f64 = -32000.0;

/// Park a service webview off-screen instead of hiding it.
///
/// A hidden WebView2 controller reports its page as not visible, and
/// Chromium then throttles the page's background work (timers, sync)
/// hard after a few minutes. WhatsApp Web loses its session that way
/// and demands a fresh QR scan — even for pinned services, which are
/// never destroyed but used to sit hidden from startup. A parked
/// webview stays shown, so the browser keeps treating the page as
/// visible and it runs exactly as if it were on screen; only its
/// position is off-screen. (Eviction still destroys webviews as
/// before — parking only replaces hiding.)
fn park_webview(wv: &tauri::Webview) {
    let _ = wv.set_position(LogicalPosition::new(PARK_POS, PARK_POS));
    let _ = wv.show();
    set_webview_memory_low(wv, true);
}


/// WebView2 memory target (v0.1.3): parked/inactive services
/// drop to Low so Chromium can trim/swap their heaps while
/// scripts and network keep running (notifications stay
/// alive — unlike TrySuspend, which would pause timers and
/// break WhatsApp-style sync). The active service returns to
/// Normal. Best-effort: older runtimes without
/// ICoreWebView2_19 simply keep the old behaviour.
#[cfg(target_os = "windows")]
fn set_webview_memory_low(wv: &tauri::Webview, low: bool) {
    use windows::core::Interface as _;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2_2, ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    let _ = wv.with_webview(move |platform| {
        if let Ok(core) = unsafe { platform.controller().CoreWebView2() } {
            let core: ICoreWebView2 = core;
            if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                let level = if low {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                };
                let _ = unsafe { core19.SetMemoryUsageTargetLevel(level) };
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn set_webview_memory_low(_wv: &tauri::Webview, _low: bool) {}

fn touch_last_used(state: &AppState, label: &str) {
    state
        .last_used
        .lock()
        .unwrap()
        .insert(label.to_string(), unix_ms() / 1000);
}

/// Forget a destroyed service webview's bookkeeping: MRU and
/// idle-reaper timestamps, plus every layout slot that may
/// point at it (active, split companion, both grid bottom
/// panes). One shared helper for destroy_webview,
/// close_service, eviction, and the idle reaper, so no path
/// can leave a dead label in a slot to resurrect as an empty
/// pane (or stay eviction-protected) when the service is
/// recreated. Returns whether the label held a visible slot,
/// which eviction uses to decide its service-evicted emit.
fn forget_destroyed_webview(state: &AppState, label: &str) -> bool {
    state.fullscreen_labels.lock().unwrap().remove(label);
    state.alive_mru.lock().unwrap().retain(|l| l != label);
    state.last_used.lock().unwrap().remove(label);
    let mut was_visible = false;
    {
        let mut active = state.active.lock().unwrap();
        if active.as_deref() == Some(label) {
            *active = None;
            was_visible = true;
        }
    }
    {
        let mut comp = state.companion.lock().unwrap();
        if comp.as_deref() == Some(label) {
            *comp = None;
            was_visible = true;
        }
    }
    for slot in state.extra_panes.lock().unwrap().iter_mut() {
        if slot.as_deref() == Some(label) {
            *slot = None;
            was_visible = true;
        }
    }
    was_visible
}

/// Idle webview reaper (v0.1.3): every minute, destroy
/// non-pinned services that have been idle past the policy
/// limit (heavy services sooner, battery saver sooner still).
/// Pinned/visible/downloading/crashed services are never
/// touched, so important notifications stay alive. Sessions
/// survive in the on-disk profile, exactly like eviction.
fn spawn_idle_webview_reaper(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        let hints = *app.state::<AppState>().power_hints.lock().unwrap();
        let wait = efficiency::adaptive_poll_secs(efficiency::PollKind::Health, hints, 0);
        std::thread::sleep(std::time::Duration::from_secs(wait.max(30)));
        let state = app.state::<AppState>();
        let _lifecycle = state.lifecycle.lock().unwrap();
        let now = unix_ms() / 1000;
        let hints = *state.power_hints.lock().unwrap();
        let protected = split_protected_labels(&state);
        let active = state.active.lock().unwrap().clone();
        let pinned = state.pinned.lock().unwrap().clone();
        let crashed = state.crashed.lock().unwrap().clone();
        let downloading: HashSet<String> = state
            .dl_ops
            .lock()
            .unwrap()
            .values()
            .map(|e| label_for(&e.source))
            .collect();
        let urls = state.service_urls.lock().unwrap().clone();
        let last_used = state.last_used.lock().unwrap().clone();
        let alive = state.alive_mru.lock().unwrap().clone();
        // Cached set bertahan: selama jumlah hidup <= batas
        // "Hidup bareng", reaper tidak membunuh webview idle —
        // kembali ke layanan itu tidak reload. Battery saver
        // tetap boleh menghemat seperti semula.
        let max_alive = *state.max_alive.lock().unwrap();
        if !efficiency::reaper_may_evict(alive.len(), max_alive, hints.battery_saver) {
            continue;
        }
        for label in alive {
            let id = id_from_label(&label).to_string();
            let visible = active.as_deref() == Some(label.as_str()) || protected.contains(&label);
            if visible {
                // On screen counts as used: without this a
                // companion/grid pane (never switched to, so
                // never touched by switch_service) would look
                // idle since creation and be reaped the minute
                // split closes, however long it was watched.
                touch_last_used(&state, &label);
                continue;
            }
            let idle = now.saturating_sub(last_used.get(&label).copied().unwrap_or(now));
            let heavy = urls
                .get(&id)
                .map(|u| efficiency::is_heavy_service_url(u))
                .unwrap_or(false);
            let action = efficiency::idle_webview_action(
                idle,
                pinned.contains(&id),
                visible,
                downloading.contains(&label),
                crashed.contains(&id),
                heavy,
                hints.battery_saver,
            );
            if action == efficiency::IdleAction::Evict {
                // Same cleanup as destroy_webview, not a
                // hand-copied subset: the visible check above
                // only protects slots while split is on, so a
                // parked companion/grid pane from an earlier
                // split can be reaped here — its active/
                // companion/extra_panes slot and last_used
                // entry must be emptied too, or the dead label
                // resurrects as an empty pane on re-entry.
                destroy_webview(&app, &state, &id);
                let _ = app.emit_to(UI_LABEL, "service-evicted", id);
            }
        }
    });
}

#[tauri::command]
fn set_power_hints(state: State<'_, AppState>, focused: bool, visible: bool, battery_saver: bool) {
    *state.power_hints.lock().unwrap() = efficiency::PowerHints { focused, visible, battery_saver };
}

#[tauri::command]
fn efficiency_status(app: tauri::AppHandle, state: State<'_, AppState>) -> serde_json::Value {
    let (hits, misses, entries) = workspace::excel_cache_stats();
    serde_json::json!({
        "alive": state.alive_mru.lock().unwrap().len(),
        "pinned": state.pinned.lock().unwrap().len(),
        "excelCacheHits": hits,
        "excelCacheMisses": misses,
        "excelCacheEntries": entries,
        "batterySaver": state.power_hints.lock().unwrap().battery_saver,
        "arch": std::env::consts::ARCH,
        "app": app.package_info().version.to_string(),
    })
}

/// Clamp a split ratio so both panes keep at least MIN_PANE_W of
/// the available width (or halve the space when there is not
/// room for two minimum panes — impossible while the gate
/// passes, but the clamp stays total). Returns the effective
/// ratio: the main pane's share of `content_w - DIVIDER_W`.
fn clamp_split_ratio(ratio: f64, content_w: f64) -> f64 {
    let avail = (content_w - DIVIDER_W).max(0.0);
    if avail <= 0.0 {
        return 0.5;
    }
    let min_main = MIN_PANE_W.min(avail / 2.0);
    let main = (avail * ratio).clamp(min_main, avail - min_main);
    main / avail
}

/// Pane widths for split view when a right-side drawer may be
/// occupying its strip (v0.19.0): the drawer width comes off
/// the content width BEFORE the ratio is applied and clamped,
/// so both panes shrink and the companion stays visible beside
/// a pinned notification panel instead of being parked under
/// it. Pure, so the geometry is unit-tested below; the UI
/// mirrors it in splitMainW().
fn split_pane_widths(content_w: f64, drawer_w: f64, ratio: f64) -> (f64, f64) {
    let split_w = (content_w - drawer_w).max(0.0);
    let avail = (split_w - DIVIDER_W).max(0.0);
    let main_w = avail * clamp_split_ratio(ratio, split_w);
    (main_w, (avail - main_w).max(0.0))
}

/// One service pane's final logical rect (v0.19.1 geometry).
/// Plain data so the layout order and the parked size are
/// unit-tested without a window.
#[derive(Clone, Copy, PartialEq, Debug)]
struct PaneRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl PaneRect {
    fn pos(&self) -> LogicalPosition<f64> {
        LogicalPosition::new(self.x, self.y)
    }
    fn size(&self) -> LogicalSize<f64> {
        LogicalSize::new(self.w, self.h)
    }
}

/// Whether the modal park is the layout's governing state
/// (v0.19.2): a modal is up, but neither the lock screen nor
/// the link popup is hiding the services. Hide always wins
/// over park, so locking from under a modal, or a popup
/// opening over one, still hides everything.
fn modal_park_active(services_hidden: bool, link_open: bool, services_parked: bool) -> bool {
    services_parked && !services_hidden && !link_open
}

/// A pane's rect while a modal owns the screen (v0.19.2):
/// parked off-screen at its OWN final size, never resized.
/// The companion keeps its narrower rect, so returning from
/// the modal is a pure move for both panes and neither page
/// reflows. Outside the modal the rect passes through.
fn pane_rect_for(rect: PaneRect, park_blocked: bool) -> PaneRect {
    if park_blocked {
        PaneRect { x: PARK_POS, y: PARK_POS, w: rect.w, h: rect.h }
    } else {
        rect
    }
}

/// The main pane's final size for the current mode: split
/// main width, single mode shrunk by an open drawer, or the
/// full content area. This is also the PARKED size
/// (v0.19.1): a parked webview keeps exactly the size it
/// will have when it becomes the main pane, so switching
/// to it is a pure move with no resize and no reflow in
/// front of the user. The price, accepted by Agung, is
/// that background pages see the narrower viewport while
/// a drawer or split is open; they stay shown off-screen,
/// so sessions, badges, and notifications keep running.
fn main_pane_size(
    content: LogicalSize<f64>,
    split: bool,
    drawer_w: f64,
    ratio: f64,
) -> LogicalSize<f64> {
    if split {
        let (main_w, _) = split_pane_widths(content.width, drawer_w, ratio);
        LogicalSize::new(main_w, content.height)
    } else if WA_EXCEL_SPLIT.load(std::sync::atomic::Ordering::SeqCst) {
        // WA separuh kiri; Excel asli separuh kanan (embed_glue
        // pane_left). Drawer AI tetap mengurangi total dulu.
        LogicalSize::new(((content.width - drawer_w).max(0.0)) / 2.0, content.height)
    } else {
        LogicalSize::new((content.width - drawer_w).max(0.0), content.height)
    }
}

/// The companion pane's final rect: right of the divider,
/// below the companion header strip, drawer-aware through
/// split_pane_widths like the main pane.
fn companion_rect(
    cpos: LogicalPosition<f64>,
    content: LogicalSize<f64>,
    drawer_w: f64,
    ratio: f64,
) -> PaneRect {
    let (main_w, companion_w) = split_pane_widths(content.width, drawer_w, ratio);
    PaneRect {
        x: cpos.x + main_w + DIVIDER_W,
        y: cpos.y + COMPANION_STRIP_H,
        w: companion_w,
        h: (content.height - COMPANION_STRIP_H).max(100.0),
    }
}

fn grid_ratio_y(state: &AppState) -> f64 {
    let r = *state.grid_ratio_y.lock().unwrap();
    // Inclusive bounds: the setters clamp INTO 0.05..=0.95, so a
    // splitter dragged to either end stores exactly 0.05 or 0.95.
    // A strict check here rejected those exact values and fell
    // back to 0.5, while the JS chrome (gridTopH) honoured them:
    // at 900px content the divider sat ~207px away from the
    // native panes. 0.0 (unset) and non-finite values still mean
    // "no ratio stored" and fall back to an even split.
    if r.is_finite() && (0.05..=0.95).contains(&r) { r } else { 0.5 }
}

/// Four quadrant rects for grid mode. Slot 0 main (no strip),
/// slots 1..3 sit below their 32px header strips. Pure + tested.
fn grid_rects(cpos: LogicalPosition<f64>, content: LogicalSize<f64>, drawer_w: f64, ratio_x: f64, ratio_y: f64) -> [PaneRect; 4] {
    let (left_w, right_w) = split_pane_widths(content.width, drawer_w, ratio_x);
    let avail_h = (content.height - DIVIDER_W).max(0.0);
    let min_top = 240.0f64.min(avail_h / 2.0);
    let top_h = (avail_h * ratio_y.clamp(0.05, 0.95)).clamp(min_top, (avail_h - min_top).max(min_top));
    let bottom_h = (avail_h - top_h).max(0.0);
    let right_x = cpos.x + left_w + DIVIDER_W;
    let bottom_y = cpos.y + top_h + DIVIDER_W;
    [
        PaneRect { x: cpos.x, y: cpos.y, w: left_w, h: top_h },
        PaneRect { x: right_x, y: cpos.y + COMPANION_STRIP_H, w: right_w, h: (top_h - COMPANION_STRIP_H).max(100.0) },
        PaneRect { x: cpos.x, y: bottom_y + COMPANION_STRIP_H, w: left_w, h: (bottom_h - COMPANION_STRIP_H).max(100.0) },
        PaneRect { x: right_x, y: bottom_y + COMPANION_STRIP_H, w: right_w, h: (bottom_h - COMPANION_STRIP_H).max(100.0) },
    ]
}

/// Which role a not-yet-created webview will take, so it
/// can be created parked at that role's final size and
/// zoom before it ever enters the screen (v0.19.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum InitialRole {
    Main,
    Companion,
    Parked,
}

/// Final size for a webview about to be created in `role`,
/// from the window's current geometry and the live split /
/// drawer state. Parked and Main share the main-pane size
/// by design (see main_pane_size).
fn initial_service_size(
    state: &AppState,
    window: &tauri::Window,
    role: InitialRole,
) -> LogicalSize<f64> {
    let (cpos, csize) = service_bounds(window);
    let split = *state.split_mode.lock().unwrap() && *state.gate_ok.lock().unwrap();
    let drawer_w = if *state.drawer_open.lock().unwrap() {
        drawer_width(window)
    } else {
        0.0
    };
    let ratio = *state.split_ratio.lock().unwrap();
    match role {
        InitialRole::Companion if split => {
            companion_rect(cpos, csize, drawer_w, ratio).size()
        }
        _ => main_pane_size(csize, split, drawer_w, ratio),
    }
}

/// Apply position and size as ONE bounds change (v0.19.1).
/// The old set_position-then-set_size pair gave the
/// compositor a frame with the new position at the old
/// size (or the reverse), which read as the page jumping
/// or ghosting during a switch.
fn set_bounds_logical(wv: &tauri::Webview, pos: LogicalPosition<f64>, size: LogicalSize<f64>) {
    let _ = wv.set_bounds(tauri::Rect {
        position: tauri::Position::Logical(pos),
        size: tauri::Size::Logical(size),
    });
}

/// Deterministic layout order (v0.19.1). `desired` is the
/// panes that should be visible (label, final rect);
/// `parked` is every other service label; `was_visible`
/// and `last_rects` are what the previous pass applied.
/// Returns (parked_first, panes, parked_last):
/// - parked_first: already off-screen, resized to the
///   parked size where nobody can see it;
/// - panes: newly appearing panes first (they cover the
///   outgoing service instead of leaving a blank), then
///   panes that stay visible, narrower-first so a split
///   swap shrinks before it widens;
/// - parked_last: the outgoing service, parked only after
///   its replacement is final, so there is never an empty
///   frame between the two.
/// Every list is sorted by label where the order does not
/// otherwise matter: HashMap iteration order must never
/// decide what the user sees.
fn layout_order(
    desired: &[(String, PaneRect)],
    parked: &[String],
    was_visible: &HashSet<String>,
    last_rects: &HashMap<String, PaneRect>,
) -> (Vec<String>, Vec<(String, PaneRect)>, Vec<String>) {
    let mut parked_first: Vec<String> = parked
        .iter()
        .filter(|label| !was_visible.contains(*label))
        .cloned()
        .collect();
    parked_first.sort();
    let mut parked_last: Vec<String> = parked
        .iter()
        .filter(|label| was_visible.contains(*label))
        .cloned()
        .collect();
    parked_last.sort();
    let mut panes: Vec<(String, PaneRect)> = desired.to_vec();
    panes.sort_by(|a, b| {
        let a_new = !was_visible.contains(&a.0);
        let b_new = !was_visible.contains(&b.0);
        // New panes first.
        match b_new.cmp(&a_new) {
            std::cmp::Ordering::Equal => {}
            other => return other,
        }
        // Then the pane whose width shrinks most (split
        // swap), so the widening pane never covers a
        // companion that has not moved yet.
        let a_delta = a.1.w - last_rects.get(&a.0).map(|r| r.w).unwrap_or(a.1.w);
        let b_delta = b.1.w - last_rects.get(&b.0).map(|r| r.w).unwrap_or(b.1.w);
        a_delta
            .partial_cmp(&b_delta)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    (parked_first, panes, parked_last)
}

/// Width of a right-side drawer (v0.11.1 for the
/// notification drawer; shared with the downloads drawer
/// since v0.14.0): mirrors the CSS `min(380px, 100vw -
/// 108px)` on .drawer, computed from the window's logical
/// inner width (the UI webview spans the whole window, so
/// its 100vw is the inner width). The layout pass shrinks
/// the active service by exactly this much while a drawer
/// is open, so the HTML drawer and the native service never
/// overlap.
static DRAWER_W_PX: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(380);
fn drawer_width(window: &tauri::Window) -> f64 {
    (DRAWER_W_PX.load(std::sync::atomic::Ordering::SeqCst) as f64)
        .min(logical_inner_size(window).width - 108.0)
        .max(0.0)
}

/// A logical inner size below this is not a real window: it is
/// the transient size Windows reports while a window is being
/// minimized, restored, or moved between monitors (v0.18.0 —
/// the shrunken-webview bug: a layout pass applied at such a
/// size froze the service at the 100x100 service_bounds floor
/// and the UI at a postage stamp, until the next healthy
/// Resized repaired it). A healthy Sodium window is never
/// below its 900x600 minimum, so 200 is far below any real
/// size and far above the transient ones.
const MIN_HEALTHY_SIZE: f64 = 200.0;

/// True while the window cannot be laid out: minimized, or
/// reporting a degenerate inner size. Callers skip the layout
/// pass whole and wait for the next healthy size instead of
/// applying a bogus one.
fn layout_is_degenerate(window: &tauri::Window) -> bool {
    if window.is_minimized().unwrap_or(false) {
        return true;
    }
    let size = logical_inner_size(window);
    size.width < MIN_HEALTHY_SIZE || size.height < MIN_HEALTHY_SIZE
}

/// The one layout pass for the whole window (v0.18.0): the UI
/// webview to the full window, and the service webviews — plus
/// the link popup, which shares their drawer-aware bounds —
/// through layout_services. Skipped whole while the size is
/// degenerate (see layout_is_degenerate). Runs on Resized and
/// on focus regain, so a restore that first reports a tiny size
/// and only later the real one can no longer strand the
/// webviews small.
fn apply_window_layout(app: &tauri::AppHandle, window: &tauri::Window) {
    if layout_is_degenerate(window) {
        return;
    }
    let (ui_pos, ui_size) = full_bounds(window);
    if let Some(wv) = app.get_webview(UI_LABEL) {
        set_bounds_logical(&wv, ui_pos, ui_size);
    }
    // Service webviews follow the one layout pass:
    // the active service (and a split companion) get
    // their new bounds, parked ones just track the
    // new full size so they are already correct when
    // activated.
    let state = app.state::<AppState>();
    layout_services(app, &state, window);
    schedule_gate_check(app);
}

/// The one layout pass for service webviews: who sits where.
/// Single mode: the active service fills the content area. Split
/// mode (on + gate passing): the active service is the main
/// (left) pane at the split ratio and the companion — when one
/// is chosen and alive — the right one, with the divider gap
/// between them; with no companion the right side stays empty
/// for the UI's companion picker. A shown companion sits below
/// the UI's companion header strip (v0.9.1, COMPANION_STRIP_H);
/// while the UI is re-picking a companion (companion_picking)
/// the current one is parked like any inactive service.
/// While the right-side drawer strip is occupied (v0.11.1,
/// drawer_open) the single-mode active service shrinks by the
/// drawer's width (the drawer pushes it); in split mode the
/// drawer width comes off the content width before the ratio
/// is applied (v0.19.0), so both panes shrink and the
/// companion stays visible beside a pinned drawer.
/// Everything else is parked off-screen at the main-pane size (v0.19.1). While the lock screen or the
/// link popup owns the screen (services_hidden / link_open)
/// nothing is shown, but positions are still updated so the
/// restore is exact. While a modal panel owns the screen
/// (services_parked, v0.19.2) the panes park off-screen still
/// shown at their final size and background services stay
/// parked shown untouched, so the modal closing is a pure
/// move back with no black frame and no reflow. The link popup itself is sized here too (v0.18.2):
/// it is a native webview above the UI webview, so while a
/// drawer is open it shrinks by the drawer's width like the
/// active service, or it would cover the drawer. Only its
/// bounds are set here — never hidden or shown; link_open
/// owns its visibility.

/// Fullscreen streaming (v0.3.20). Satu-satunya penulis
/// state fullscreen: watcher ContainsFullScreenElementChanged
/// dan perintah manual sama-sama lewat sini. Jendela
/// disinkronkan idempotent (handler bawaan runtime juga
/// men-toggle jendela; multi-pane bisa membuatnya keliru),
/// UI diberi tahu supaya Excel disembunyikan selama video
/// fullscreen, lalu layout dihitung ulang dari state —
/// geometry sidebar/drawer/split tidak diubah, jadi pulih
/// persis saat keluar.
fn set_label_fullscreen(app: &tauri::AppHandle, label: &str, on: bool) {
    let state = app.state::<AppState>();
    let changed = {
        let mut set = state.fullscreen_labels.lock().unwrap();
        if on { set.insert(label.to_string()) } else { set.remove(label) }
    };
    let any = !state.fullscreen_labels.lock().unwrap().is_empty();
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        if window.is_fullscreen().unwrap_or(false) != any {
            let _ = window.set_fullscreen(any);
        }
        layout_services(app, &state, &window);
    }
    if changed {
        let _ = app.emit_to(UI_LABEL, "service-fullscreen", any);
    }
}

/// Keluar fullscreen paksa sebelum transisi yang memarkir/
/// menyembunyikan pane (switch, lock, modal): modal di UI
/// webview tidak akan terlihat di atas video, dan webview
/// yang hancur tidak mengirim event exit.
fn exit_fullscreen_now(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let labels: Vec<String> = state.fullscreen_labels.lock().unwrap().iter().cloned().collect();
    if labels.is_empty() { return; }
    for label in &labels {
        if let Some(wv) = app.get_webview(label) {
            let _ = wv.eval("document.exitFullscreen&&document.exitFullscreen().catch(function(){})");
        }
        set_label_fullscreen(app, label, false);
    }
}

/// Tombol fullscreen / F11: perluas layanan aktif memenuhi
/// jendela+monitor (host-driven, tidak bergantung izin
/// requestFullscreen halaman). Tekan lagi / Esc untuk keluar.
#[tauri::command]
fn toggle_service_fullscreen(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    let label = state.active.lock().unwrap().clone()
        .ok_or("belum ada layanan aktif")?;
    let on = !state.fullscreen_labels.lock().unwrap().contains(&label);
    if !on {
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.eval("document.exitFullscreen&&document.exitFullscreen().catch(function(){})");
        }
    }
    set_label_fullscreen(&app, &label, on);
    Ok(on)
}

fn layout_services(app: &tauri::AppHandle, state: &AppState, window: &tauri::Window) {
    // v0.18.0: never lay out at a degenerate size — this
    // function is also reached from refresh_split_gate (the
    // gate flips when a window shrinks) and from switches,
    // so the guard lives here as well as in
    // apply_window_layout. A skipped pass keeps the last
    // good bounds until a healthy size arrives.
    if layout_is_degenerate(window) {
        return;
    }
    let (cpos, csize) = service_bounds(window);
    let active = state.active.lock().unwrap().clone();
    let companion = state.companion.lock().unwrap().clone();
    let split = *state.split_mode.lock().unwrap() && *state.gate_ok.lock().unwrap();
    let picking = *state.companion_picking.lock().unwrap();
    let drawer = *state.drawer_open.lock().unwrap();
    let services_hidden = *state.services_hidden.lock().unwrap();
    let link_open = *state.link_open.lock().unwrap();
    let blocked = services_hidden || link_open;
    let park_blocked = modal_park_active(
        services_hidden,
        link_open,
        *state.services_parked.lock().unwrap(),
    ) && state.fullscreen_labels.lock().unwrap().is_empty();
    // Crashed services (v0.18.3) park like inactive ones,
    // whatever slot they hold: the UI's recovery panel owns
    // their pane until a reload succeeds.
    let crashed = state.crashed.lock().unwrap().clone();
    let drawer_w = if drawer { drawer_width(window) } else { 0.0 };
    let ratio = *state.split_ratio.lock().unwrap();
    // The link popup is sized here, in the same pass the
    // drawer toggle reaches through set_drawer_open
    // (v0.18.2): bounds only, never hidden or shown, and
    // one set_bounds so it cannot flash at a half size.
    if let Some(wv) = app.get_webview(POPUP_LABEL) {
        let popup_fs = state.fullscreen_labels.lock().unwrap().contains(POPUP_LABEL);
        let (ppos, psize) = if popup_fs && !services_hidden {
            full_bounds(window)
        } else {
            popup_bounds(window, drawer)
        };
        set_bounds_logical(&wv, ppos, psize);
        if popup_fs && !services_hidden {
            let _ = wv.show();
        }
    }
    // Final rects for the visible panes. A drawer pushes
    // the single-mode service (v0.11.1); in split mode both
    // panes share what the drawer leaves (v0.19.0). The
    // companion sits below its header strip (v0.9.1) and
    // parks while the picker owns its pane.
    let layout_mode = *state.layout_mode.lock().unwrap();
    let grid = split && layout_mode == 4;
    let main_size = if grid {
        let r = grid_rects(cpos, csize, drawer_w, ratio, grid_ratio_y(state))[0];
        LogicalSize::new(r.w, r.h)
    } else {
        main_pane_size(csize, split, drawer_w, ratio)
    };
    let mut desired: Vec<(String, PaneRect)> = Vec::new();
    if grid {
        let rects = grid_rects(cpos, csize, drawer_w, ratio, grid_ratio_y(state));
        let extras = state.extra_panes.lock().unwrap().clone();
        let slots: [Option<String>; 4] = [
            active.clone(),
            if picking { None } else { companion.clone() },
            extras[0].clone(),
            extras[1].clone(),
        ];
        let mut seen: HashSet<String> = HashSet::new();
        for (i, slot) in slots.into_iter().enumerate() {
            if let Some(label) = slot {
                if !crashed.contains(&label) && seen.insert(label.clone()) {
                    desired.push((label, rects[i]));
                }
            }
        }
    } else {
        if let Some(label) = &active {
            if !crashed.contains(label) {
                desired.push((
                    label.clone(),
                    PaneRect { x: cpos.x, y: cpos.y, w: main_size.width, h: main_size.height },
                ));
            }
        }
        if split && !picking {
            if let Some(label) = &companion {
                if !crashed.contains(label) && Some(label) != active.as_ref() {
                    desired.push((label.clone(), companion_rect(cpos, csize, drawer_w, ratio)));
                }
            }
        }
    }
    // Every alive service webview, by label. The map is
    // only a lookup here; layout_order decides the
    // sequence, so HashMap order never reaches the screen.
    let webviews: HashMap<String, tauri::Webview> = app
        .webviews()
        .into_iter()
        .filter(|(label, _)| label.starts_with("service-"))
        .collect();
    desired.retain(|(label, _)| webviews.contains_key(label));
    // Fullscreen (v0.3.20): satu pane memenuhi seluruh
    // jendela, yang lain park. Label fullscreen yang
    // webview-nya sudah hancur dibersihkan di sini supaya
    // jendela tidak nyangkut fullscreen. Lock (blocked)
    // tetap menang.
    let fs_label = {
        let mut set = state.fullscreen_labels.lock().unwrap();
        set.retain(|l| webviews.contains_key(l) || l == POPUP_LABEL);
        let mut labels: Vec<String> = set.iter().cloned().collect();
        labels.sort();
        labels.into_iter().next()
    };
    if let Some(label) = &fs_label {
        if !blocked && webviews.contains_key(label) {
            let (fpos, fsize) = full_bounds(window);
            desired = vec![(label.clone(), PaneRect { x: fpos.x, y: fpos.y, w: fsize.width, h: fsize.height })];
        }
    }
    if window.is_fullscreen().unwrap_or(false) != fs_label.is_some() {
        let _ = window.set_fullscreen(fs_label.is_some());
    }
    let desired_labels: HashSet<String> =
        desired.iter().map(|(label, _)| label.clone()).collect();
    let parked: Vec<String> = webviews
        .keys()
        .filter(|label| !desired_labels.contains(*label))
        .cloned()
        .collect();
    let was_visible = state.layout_visible.lock().unwrap().clone();
    let last_rects = state.layout_rects.lock().unwrap().clone();
    let (parked_first, panes, parked_last) =
        layout_order(&desired, &parked, &was_visible, &last_rects);
    // Parked size = main-pane size (v0.19.1), so the next
    // switch is a pure move. Parked webviews stay shown
    // off-screen (see park_webview), including under a modal
    // (v0.19.2); only the lock screen and the link popup
    // hide them like everything else.
    let park_rect = PaneRect {
        x: PARK_POS,
        y: PARK_POS,
        w: main_size.width,
        h: main_size.height,
    };
    let mut applied: HashMap<String, PaneRect> = HashMap::new();
    let park = |label: &str, move_first: bool, applied: &mut HashMap<String, PaneRect>| {
        if let Some(wv) = webviews.get(label) {
            if move_first {
                // The outgoing service: leave the screen at
                // its current size first, resize only once
                // parked, so no frame shows it at the
                // parked size on screen.
                let _ = wv.set_position(LogicalPosition::new(PARK_POS, PARK_POS));
            }
            if last_rects.get(label) != Some(&park_rect) || move_first {
                set_bounds_logical(wv, park_rect.pos(), park_rect.size());
            }
            if blocked {
                let _ = wv.hide();
            } else if last_rects.get(label) != Some(&park_rect) {
                let _ = wv.show();
            }
            applied.insert(label.to_string(), park_rect);
        }
    };
    for label in &parked_first {
        park(label, false, &mut applied);
    }
    for (label, rect) in &panes {
        if let Some(wv) = webviews.get(label) {
            // Under a modal the pane parks shown at its own
            // final size (v0.19.2); the move back on close
            // changes position only.
            let rect = pane_rect_for(*rect, park_blocked);
            if last_rects.get(label) != Some(&rect) {
                set_bounds_logical(wv, rect.pos(), rect.size());
            }
            if blocked {
                let _ = wv.hide();
            } else if last_rects.get(label) != Some(&rect) || !was_visible.contains(label) {
                let _ = wv.show();
            }
            applied.insert(label.clone(), rect);
        }
    }
    for label in &parked_last {
        park(label, true, &mut applied);
    }
    *state.layout_rects.lock().unwrap() = applied;
    *state.layout_visible.lock().unwrap() = if blocked || park_blocked {
        HashSet::new()
    } else {
        desired_labels
    };
}

/// The split view double gate: the monitor the window sits on
/// must offer at least 1920 logical px of width (physical size /
/// scale factor), and the window's inner width must be at least
/// 1600 logical px. Below either, two panes side by side get too
/// cramped to be useful, so the feature hides entirely.
fn compute_split_gate(window: &tauri::Window) -> bool {
    if logical_inner_size(window).width < 1600.0 {
        return false;
    }
    match window.current_monitor() {
        Ok(Some(m)) => {
            let scale = m.scale_factor();
            scale > 0.0 && (m.size().width as f64 / scale) >= 1920.0
        }
        _ => false,
    }
}

/// Recompute the gate (called debounced after resize / move /
/// scale changes). On a pass-to-fail transition while split is
/// on, split collapses safely: split mode turns off and the
/// layout pass parks the companion — the choice itself is kept,
/// in Rust's companion slot and in the UI's stored preference,
/// for the next entry. The UI is told through "split-gate".
fn refresh_split_gate(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let window = match state.main_window.lock().unwrap().clone() {
        Some(w) => w,
        None => return,
    };
    let ok = compute_split_gate(&window);
    let changed = {
        let mut g = state.gate_ok.lock().unwrap();
        let changed = *g != ok;
        *g = ok;
        changed
    };
    if !changed {
        return;
    }
    if !ok && *state.split_mode.lock().unwrap() {
        *state.split_mode.lock().unwrap() = false;
        *state.layout_mode.lock().unwrap() = 1;
        *state.companion_picking.lock().unwrap() = false;
        layout_services(app, &state, &window);
    }
    let _ = app.emit_to(UI_LABEL, "split-gate", ok);
}

/// Debounced gate recheck (~150ms): dragging the window between
/// monitors fires move events continuously, so each event only
/// bumps the generation and arms a single worker thread; the
/// worker recomputes once the generation has stayed quiet for
/// a full debounce window. One worker per burst, never one
/// thread per event (one-worker pattern adopted from PR #2).
fn schedule_gate_check(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    state
        .gate_gen
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if state
        .gate_check_worker
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(150));
            let gen = state.gate_gen.load(std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(150));
            if state.gate_gen.load(std::sync::atomic::Ordering::SeqCst) == gen {
                // Release the worker slot BEFORE recomputing, so
                // the flag can never wedge shut if the refresh
                // panics; a later event simply arms a fresh
                // worker.
                state
                    .gate_check_worker
                    .store(false, std::sync::atomic::Ordering::SeqCst);
                refresh_split_gate(&handle);
                return;
            }
        }
    });
}

/// Labels exempt from eviction while split view is on: the two
/// visible panes. They are treated exactly like pinned services
/// for eviction purposes — excluded from the alive count and
/// from victimhood — because a pane the user is looking at must
/// never be destroyed under them. Outside split mode this is
/// empty, so single-mode eviction behaves exactly as before.
fn split_protected_labels(state: &AppState) -> HashSet<String> {
    let mut set = HashSet::new();
    if *state.split_mode.lock().unwrap() {
        if let Some(a) = state.active.lock().unwrap().clone() {
            set.insert(a);
        }
        if let Some(c) = state.companion.lock().unwrap().clone() {
            set.insert(c);
        }
        if *state.layout_mode.lock().unwrap() == 4 {
            for extra in state.extra_panes.lock().unwrap().iter().flatten() {
                set.insert(extra.clone());
            }
        }
    }
    set
}

/// Download handler for a service or popup webview: without it,
/// downloads silently go nowhere. Answers with the native Save As
/// dialog (Downloads first, then the last folder used) and reports
/// start/finish to the UI for its indicator and history.
fn make_download_handler(
    app: tauri::AppHandle,
    download_dir: std::sync::Arc<Mutex<std::path::PathBuf>>,
    source: String,
) -> impl Fn(tauri::Webview, DownloadEvent) -> bool + Send + Sync + 'static {
    move |_webview, event| {
        match event {
            DownloadEvent::Requested { destination, .. } => {
                let suggested = destination
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| "lokana-download".to_string());
                let start_dir = download_dir.lock().unwrap().clone();
                let mut dialog = rfd::FileDialog::new().set_file_name(&suggested);
                if !start_dir.as_os_str().is_empty() {
                    dialog = dialog.set_directory(&start_dir);
                }
                match dialog.save_file() {
                    Some(path) => {
                        if let Some(parent) = path.parent() {
                            *download_dir.lock().unwrap() = parent.to_path_buf();
                        }
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or(suggested);
                        *destination = path;
                        let _ = app.emit_to(UI_LABEL, "download-started", name);
                        true
                    }
                    None => false,
                }
            }
            DownloadEvent::Finished { path, success, .. } => {
                let saved = if success {
                    path.as_ref().map(|p| p.to_string_lossy().into_owned())
                } else {
                    None
                };
                let _ = app.emit_to(
                    UI_LABEL,
                    "download-finished",
                    (saved, source.clone(), success),
                );
                true
            }
            _ => true,
        }
    }
}

/// Global shortcuts owned by Sodium: Ctrl+1..9 (switch service),
/// Ctrl+Tab / Ctrl+Shift+Tab (step through services in sidebar
/// order, v0.18.0), Alt+Space (quick switcher), Ctrl+, (settings
/// panel, v0.12.0) and Alt+Shift+L (lock the app, v0.15.0 — the
/// Rambox pattern). They are registered only while the
/// Sodium window is focused (and released on blur, so other apps keep
/// their keys): keydown events inside a service webview never reach
/// Sodium's own UI, so without this the shortcuts would be dead
/// exactly while the user is chatting.
fn focus_shortcuts() -> Vec<tauri_plugin_global_shortcut::Shortcut> {
    use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};
    let mut list: Vec<Shortcut> = [
        Code::Digit1,
        Code::Digit2,
        Code::Digit3,
        Code::Digit4,
        Code::Digit5,
        Code::Digit6,
        Code::Digit7,
        Code::Digit8,
        Code::Digit9,
    ]
    .iter()
    .map(|c| Shortcut::new(Some(Modifiers::CONTROL), *c))
    .collect();
    list.push(Shortcut::new(Some(Modifiers::ALT), Code::Space));
    list.push(Shortcut::new(Some(Modifiers::CONTROL), Code::Comma));
    // Ctrl+Tab steps forward, Ctrl+Shift+Tab steps back through
    // the services in sidebar order (v0.18.0 — the order set in
    // Settings, not most-recently-used; Agung, 8 Des 2026).
    list.push(Shortcut::new(Some(Modifiers::CONTROL), Code::Tab));
    list.push(Shortcut::new(
        Some(Modifiers::CONTROL | Modifiers::SHIFT),
        Code::Tab,
    ));
    list.push(Shortcut::new(
        Some(Modifiers::ALT | Modifiers::SHIFT),
        Code::KeyL,
    ));
    list
}

fn shortcut_index(code: tauri_plugin_global_shortcut::Code) -> Option<usize> {
    use tauri_plugin_global_shortcut::Code;
    match code {
        Code::Digit1 => Some(0),
        Code::Digit2 => Some(1),
        Code::Digit3 => Some(2),
        Code::Digit4 => Some(3),
        Code::Digit5 => Some(4),
        Code::Digit6 => Some(5),
        Code::Digit7 => Some(6),
        Code::Digit8 => Some(7),
        Code::Digit9 => Some(8),
        _ => None,
    }
}

/// Unread count from a service page title: the first "(n)" in the
/// first 40 characters — "(3) WhatsApp", "Inbox (3)", "Kotak Masuk
/// (3)". Capped at 999 so title years like "(2024)" read as 0.
fn parse_unread(title: &str) -> usize {
    let head: String = title.chars().take(40).collect();
    let Some(open) = head.find('(') else { return 0 };
    let rest = &head[open + 1..];
    let Some(close) = rest.find(')') else { return 0 };
    let inner = &rest[..close];
    if inner.is_empty() || !inner.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    inner.parse().ok().filter(|&n| n <= 999).unwrap_or(0)
}

/// Saved main-window geometry (logical pixels), restored on startup so
/// Sodium reopens where and how big the user left it.
#[derive(serde::Serialize, serde::Deserialize)]
struct WindowStateFile {
    width: f64,
    height: f64,
    x: Option<f64>,
    y: Option<f64>,
    /// Geometri normal terakhir (restore-down target).
    /// Startup v0.3.17 selalu maximized (full work area,
    /// bukan fullscreen eksklusif); width/height/x/y adalah
    /// rect normal yang dipulihkan saat un-maximize, TIDAK
    /// ditimpa ukuran maximized/minimized.
    #[serde(default)]
    maximized: bool,
}

/// Rencana startup jendela (murni): selalu maximized,
/// rect normal tersimpan jadi restore-down, tanpa saved =
/// 1280x800. Minimize/close dihormati runtime (tray),
/// bukan dipaksa fullscreen.
pub(crate) fn startup_window_plan(
    saved: Option<(f64, f64, Option<f64>, Option<f64>)>,
) -> (f64, f64, Option<f64>, Option<f64>, bool) {
    match saved {
        Some((w, h, x, y)) => (w, h, x, y, true),
        None => (1280.0, 800.0, None, None, true),
    }
}

fn load_window_state(app: &tauri::AppHandle) -> Option<WindowStateFile> {
    let path = app.path().app_data_dir().ok()?.join("window-state.json");
    let text = std::fs::read_to_string(path).ok()?;
    let saved: WindowStateFile = serde_json::from_str(&text).ok()?;
    if saved.width < 900.0 || saved.height < 600.0 || saved.width > 10000.0 || saved.height > 10000.0
    {
        return None;
    }
    if let (Some(x), Some(y)) = (saved.x, saved.y) {
        if x < -10000.0 || x > 10000.0 || y < -10000.0 || y > 10000.0 {
            return None;
        }
    }
    Some(saved)
}

pub(crate) fn save_window_state(app: &tauri::AppHandle, window: &tauri::Window) {
    // Maximized/minimized: jangan timpa rect normal dengan
    // ukuran layar/minimized; hanya tandai maximized.
    if window.is_fullscreen().unwrap_or(false) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    let minimized = window.is_minimized().unwrap_or(false);
    if maximized || minimized {
        if let Some(mut prev) = load_window_state(app) {
            prev.maximized = maximized;
            if let Ok(dir) = app.path().app_data_dir() {
                let _ = std::fs::create_dir_all(&dir);
                if let Ok(text) = serde_json::to_string(&prev) {
                    let _ = std::fs::write(dir.join("window-state.json"), text);
                }
            }
        }
        return;
    }
    let (Ok(size), Ok(pos)) = (window.inner_size(), window.outer_position()) else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let saved = WindowStateFile {
        width: size.width as f64 / scale,
        height: size.height as f64 / scale,
        x: Some(pos.x as f64 / scale),
        y: Some(pos.y as f64 / scale),
        maximized: false,
    };
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(text) = serde_json::to_string(&saved) {
            let _ = std::fs::write(dir.join("window-state.json"), text);
        }
    }
}

/// Bounds for the link popup: floating over the content area with a
/// margin on every side, below the top bar and the UI's link bar.
/// While a right-side drawer is open (v0.18.2) the popup shrinks by
/// the drawer's width, like the active service (v0.11.1): the popup
/// is a native webview above the UI webview, so at full width it
/// would cover the drawer. Position, height, and margins unchanged.
fn popup_bounds(window: &tauri::Window, drawer_open: bool) -> (LogicalPosition<f64>, LogicalSize<f64>) {
    let size = logical_inner_size(window);
    let x = sidebar_w() + 24.0;
    let y = TOPBAR_H + LINKBAR_H + 16.0;
    let mut w = (size.width - x - 24.0).max(200.0);
    if drawer_open {
        w = (w - drawer_width(window)).max(200.0);
    }
    let h = (size.height - y - 24.0).max(200.0);
    (LogicalPosition::new(x, y), LogicalSize::new(w, h))
}

/// Create one service webview (not yet shown): its own profile
/// folder, link clicks diverted to the popup, downloads handled,
/// title changes forwarded as unread counts.
fn create_service_webview(
    app: &tauri::AppHandle,
    state: &AppState,
    window: &tauri::Window,
    id: &str,
    url: &str,
    role: InitialRole,
) -> Result<(), String> {
    let label = label_for(id);
    // Bump this id's profile generation BEFORE its folder is
    // (re)created (v0.16.3): a profile-delete retry still
    // running from an earlier close_service of the same id
    // sees the generation move and abandons its loop instead
    // of deleting this new incarnation's folder mid-flight.
    {
        let mut gen = state.profile_gen.lock().unwrap();
        *gen.entry(id.to_string()).or_insert(0) += 1;
    }
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("profiles")
        .join(id);
    std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
    let parsed = tauri::Url::parse(url).map_err(|e| e.to_string())?;
    // Links that ask for a new window (target=_blank, window.open)
    // would be silently dropped by WebView2. Deny the window and
    // tell the UI instead: it shows the link popup over the service.
    let app_for_links = app.clone();
    let app_for_title = app.clone();
    let app_for_perm = app.clone();
    let id_for_title = id.to_string();
    let id_for_perm = id.to_string();
    let id_for_links = id.to_string();
    let mut load_incarnation_slot =
        std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut builder = WebviewBuilder::new(&label, WebviewUrl::External(parsed.clone()))
        .background_color(tauri::webview::Color(11, 16, 32, 255))
        .data_directory(data_dir)
        // Tauri's own drop handler replaces WebView2's on Windows,
        // so dropped files would never reach the page (no attaching
        // files in WhatsApp). Disabling it lets the page handle drops.
        .disable_drag_drop_handler()
        // Loading-bar safety net (v0.19.1): the builder hook
        // is registered before navigation starts, so it
        // cannot miss the initial load the way the COM
        // watchers attached after add_child can. It only
        // ever lifts/closes the id-less initial state; once
        // the COM watcher adopts a NavigationId, its
        // NavigationCompleted is the authority. The
        // incarnation is filled in below, before add_child.
        .on_page_load({
            let app_for_load = app.clone();
            let id_for_load = id.to_string();
            let incarnation_slot = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
            load_incarnation_slot = incarnation_slot.clone();
            move |_wv, payload| {
                let incarnation =
                    incarnation_slot.load(std::sync::atomic::Ordering::SeqCst);
                if incarnation == 0 {
                    return;
                }
                let event = match payload.event() {
                    PageLoadEvent::Started => LoadEvent::PageStarted,
                    PageLoadEvent::Finished => LoadEvent::PageFinished,
                };
                apply_load_event(&app_for_load, &id_for_load, incarnation, event);
            }
        })
        .on_new_window(move |u, _features| {
            let _ = app_for_links.emit_to(UI_LABEL, "link-clicked", (id_for_links.clone(), u.to_string()));
            NewWindowResponse::Deny
        })
        .on_download(make_download_handler(
            app.clone(),
            state.download_dir.clone(),
            id.to_string(),
        ))
        .on_document_title_changed(move |_wv, title| {
            let count = parse_unread(&title);
            let _ = app_for_title.emit_to(
                UI_LABEL,
                "unread-changed",
                (id_for_title.clone(), count),
            );
        })
        // Notification permission is answered HERE, on the service
        // webview itself. The app-level handler on the Builder does
        // not reach webviews created at runtime, so service pages
        // were silently denied by WebView2's unanswered-request
        // default (Shopee Seller Chat showed a "browser is blocking
        // notifications" banner). The per-service policy comes from
        // AppState (UI setting, see set_service_notif); no entry
        // means "allow", the historical intent. Microphone and
        // camera requests (v0.8.8) are answered the same way from
        // the media policy (see set_service_media): before this,
        // they fell through to the Default arm and WebView2 denied
        // them silently, so calls could never get the mic/camera.
        .on_permission_request(move |_, kind| match kind {
            PermissionKind::Notifications => {
                let state = app_for_perm.state::<AppState>();
                // Mode Senyap (v0.13.0): the global override is
                // checked BEFORE the per-service policy and wins
                // over it; the policy map itself is never written
                // by the mute, so ending the mute restores the
                // exact previous answers.
                if *state.global_mute.lock().unwrap() {
                    return PermissionResponse::Deny;
                }
                let policy = state.notif_policy.lock().unwrap();
                match policy.get(&id_for_perm).map(String::as_str) {
                    Some("default") => PermissionResponse::Default,
                    Some("deny") => PermissionResponse::Deny,
                    _ => PermissionResponse::Allow,
                }
            }
            PermissionKind::Microphone | PermissionKind::Camera => {
                let state = app_for_perm.state::<AppState>();
                let policy = state.media_policy.lock().unwrap();
                match policy.get(&id_for_perm).map(String::as_str) {
                    Some("default") => PermissionResponse::Default,
                    Some("deny") => PermissionResponse::Deny,
                    _ => PermissionResponse::Allow,
                }
            }
            _ => PermissionResponse::Default,
        });
    // Bridge (v0.10.0): every service page gets the shared
    // bridge script as an initialization script (main frame).
    // It reports page notifications and a liveness hello back
    // over WebView2 WebMessage; the receiving end is attached
    // right after the webview is created (see attach_bridge).
    //
    // YouTube services with the adblock on get the adblock
    // script too — CONCATENATED behind the bridge script in
    // ONE initialization_script call (v0.10.1). v0.10.0 made
    // two separate calls; if repeated calls replace rather
    // than append in the locked Tauri/wry version, the second
    // call would silently wipe the first script. One call
    // removes the question whatever the semantics are. Bridge
    // first, adblock after, separated by a newline and a stray
    // semicolon so the two files can never fuse into one
    // statement. Webviews that are already alive are not
    // touched — the scripts apply from the next time the
    // service is created.
    let mut init_script = String::from(BRIDGE_SCRIPT);
    // Brave-engine cosmetic filtering (v0.3.19-8): hide
    // selectors for this service's host, injected at document
    // start. Allowlisted hosts (WA/Muse/auth) get nothing.
    if *state.adblock_enabled.lock().unwrap() {
        let css = crate::adblock_engine::cosmetic_css(url);
        if !css.is_empty() {
            init_script.push_str("\n;\n(function(){try{var st=document.createElement('style');st.id='lokana-network-adblock-style';st.textContent=");
            init_script.push_str(&serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".into()));
            init_script.push_str(";(document.head||document.documentElement).appendChild(st);}catch(e){}})();");
        }
    }
    if let Some(host) = parsed.host_str() {
        if is_youtube_host(host) {
            // Keep the controller installed even when filtering is
            // initially off, so Settings can toggle the live page.
            let enabled = *state.adblock_enabled.lock().unwrap();
            init_script.push_str("\n;window.__lokanaYtAdblockEnabled=");
            init_script.push_str(if enabled { "true;\n;" } else { "false;\n;" });
            let script = state.adblock_script.lock().unwrap().clone();
            if !script.is_empty() {
                init_script.push_str(&script);
            }
        }
    }
    builder = builder.initialization_script(init_script);
    // Geometry + loading bar (v0.19.1): the initial load
    // state exists BEFORE add_child (its NavigationStarting
    // may fire before any watcher attaches), and the
    // webview is created parked at its role's final size,
    // so the first frame the user sees already has final
    // bounds; the caller applies zoom while it is still
    // parked, then layout only moves it into place.
    let incarnation = begin_load_state(app, state, id, url);
    load_incarnation_slot.store(incarnation, std::sync::atomic::Ordering::SeqCst);
    let size = initial_service_size(state, window, role);
    let wv = match window.add_child(
        builder,
        LogicalPosition::new(PARK_POS, PARK_POS),
        size,
    ) {
        Ok(wv) => wv,
        Err(e) => {
            clear_load_state(app, state, id, Some(incarnation));
            return Err(e.to_string());
        }
    };
    // Zoom while still parked, before any layout can move
    // the webview on screen at the wrong scale. Callers
    // used to do this after creation; doing it here covers
    // every creation path (switch, companion, hidden
    // start, crash recreate) in one place.
    let z = state.zoom.lock().unwrap().get(id).copied().unwrap_or(1.0);
    let _ = wv.set_zoom(z);
    attach_bridge(app, &wv, id);
    // Brave-engine network blocking (v0.3.19-8): WebView2
    // WebResourceRequested handler; allowlist inside.
    attach_adblock(app, &wv, id, url);
    // Crash/nav watchers (v0.18.3): ProcessFailed recovery and
    // the history/source reports behind the topbar buttons.
    // The creation URL is remembered first, so a browser-
    // process crash can recreate this webview as-is.
    state
        .service_urls
        .lock()
        .unwrap()
        .insert(id.to_string(), url.to_string());
    attach_service_watchers(app, &wv, id, incarnation);
    // Download observer (v0.14.0): progress for this
    // webview's downloads, through the same with_webview
    // channel as the bridge — see attach_download_observer
    // for the observe-only discipline.
    attach_download_observer(app, &wv, id, Some(incarnation));
    // Creation counts as use for the idle reaper: companion,
    // grid-pane, and hidden starts never pass switch_service's
    // touch, and a destroyed webview's last_used is forgotten
    // (forget_destroyed_webview), so without this a recreated
    // pane would have no timestamp and never be reaped. The
    // reaper refreshes visible panes itself.
    touch_last_used(state, &label);
    Ok(())
}

/// Attach the receiving end of the bridge (v0.10.0) to
/// one service webview.
///
/// The bridge channel is WebView2's own host messaging: the
/// page calls `window.chrome.webview.postMessage(json)` and the
/// host hears it as the CoreWebView2 `WebMessageReceived`
/// event. The controller comes from Tauri's `with_webview`
/// (`PlatformWebview::controller()`); the handler registration
/// mirrors the one wry itself uses for Tauri's IPC, and the two
/// coexist — WebView2 events are multi-subscriber, and our
/// parser ignores everything that is not a bridge report
/// (Tauri's IPC strings included). The alternatives were
/// weighed and rejected (BLUEPRINT seksi 16): a Tauri remote
/// capability would hand arbitrary user-chosen origins an
/// invoke surface, and a localhost bridge adds a listening
/// server plus token distribution for no gain.
///
/// Security: a page message is untrusted input. It can only
/// ever be DATA for handle_bridge_message — no message shape
/// reaches a command, a shell, or an eval.
///
/// v0.10.1 hardening: v0.10.0 swallowed every failure on this
/// path (the with_webview result, a CoreWebView2 error, the
/// registration result), so a dead registration was silent
/// and permanent — one of the two suspects for Agung's
/// "no media detected at all" test. Now the handler counts
/// RAW contact before anything else.
///
/// v0.14.1 — the mark is CLAIMED synchronously, before the
/// closure is queued, and released inside the closure when
/// registration actually fails, so ensure_bridge_attached
/// can still retry a failed registration. The v0.10.1
/// version marked the label inside the closure, after
/// registration returned Ok — but with_webview only QUEUES
/// the closure on the event loop (tauri-runtime-wry's
/// with_webview is a send_user_message), and the show paths
/// call ensure_bridge_attached synchronously right after
/// create_service_webview. They always saw an empty set and
/// attached a second handler; WebMessageReceived is
/// multi-subscriber, so every bridge report was delivered
/// twice and every notification recorded twice (Agung's
/// duplicate-panel report, 29 Nov 2026). The up-front claim
/// makes registration exactly-once however the calls
/// interleave.
#[cfg(target_os = "windows")]
fn attach_bridge(app: &tauri::AppHandle, wv: &tauri::Webview, id: &str) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
    use webview2_com::{take_pwstr, WebMessageReceivedEventHandler};
    use windows::core::PWSTR;

    let app = app.clone();
    let id = id.to_string();
    // Claim the label before queueing anything (v0.14.1,
    // see the doc comment): a label already claimed is
    // never attached twice, however the callers interleave.
    {
        let state = app.state::<AppState>();
        if !state
            .bridge_attached
            .lock()
            .unwrap()
            .insert(label_for(&id))
        {
            return;
        }
    }
    let _ = wv.with_webview(move |platform| {
        let controller = platform.controller();
        let core: ICoreWebView2 = match unsafe { controller.CoreWebView2() } {
            Ok(c) => c,
            Err(_) => {
                // Release the claim so the show paths can
                // retry instead of leaving the bridge dead.
                let state = app.state::<AppState>();
                state
                    .bridge_attached
                    .lock()
                    .unwrap()
                    .remove(&label_for(&id));
                return;
            }
        };
        let label = label_for(&id);
        let handler_app = app.clone();
        let handler_id = id.clone();
        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_sender, args| {
            // Liveness before everything (v0.10.1): count the
            // RAW callback — before the message is extracted,
            // let alone parsed. The count measures whether the
            // channel itself is alive.
            {
                let state = handler_app.state::<AppState>();
                let mut contacts = state.bridge_contacts.lock().unwrap();
                let contact = contacts.entry(handler_id.clone()).or_default();
                contact.count += 1;
            }
            let Some(args) = args else {
                return Ok(());
            };
            let mut raw = PWSTR::null();
            if unsafe { args.TryGetWebMessageAsString(&mut raw) }.is_err() {
                // Not a string message (an object post): not a
                // bridge report — our script always posts a
                // JSON string.
                return Ok(());
            }
            let text = take_pwstr(raw);
            handle_bridge_message(&handler_app, &handler_id, &text);
            Ok(())
        }));
        let mut token = Default::default();
        if unsafe { core.add_WebMessageReceived(&handler, &mut token) }.is_err() {
            // Registration failed: release the v0.14.1 claim
            // so ensure_bridge_attached can retry on the
            // next show (the retry insurance itself is
            // v0.10.1).
            let state = app.state::<AppState>();
            state.bridge_attached.lock().unwrap().remove(&label);
        }
    });
}

/// Sodium ships for Windows only; anywhere else the bridge is
/// simply absent and pages cannot report notifications.
#[cfg(not(target_os = "windows"))]
fn attach_bridge(_app: &tauri::AppHandle, _wv: &tauri::Webview, _id: &str) {}

/// Attach the Brave-engine network blocker (v0.3.19-8) to one
/// service webview: every subresource request is checked
/// against EasyList/EasyPrivacy in adblock_engine, with the
/// hard allowlist (WhatsApp/Muse/auth/payment) inside
/// should_block. Blocked requests get an empty 403. The
/// handler is registered through with_webview exactly like
/// the bridge; the filter covers all resource contexts.
/// Source URL is the service's creation URL — SPA navigations
/// keep the same host, which is what $domain rules key on.
#[cfg(target_os = "windows")]
fn attach_adblock(app: &tauri::AppHandle, wv: &tauri::Webview, _id: &str, source_url: &str) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2_2, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MANIFEST,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_TEXT_TRACK,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
    };
    use webview2_com::{take_pwstr, WebResourceRequestedEventHandler};
    use windows::core::{HSTRING, PWSTR};

    // Allowlisted services (WhatsApp, Muse) get no handler at
    // all — zero overhead, zero risk to the work surfaces.
    if let Ok(parsed) = tauri::Url::parse(source_url) {
        if let Some(host) = parsed.host_str() {
            if crate::adblock_engine::is_allowlisted_host(host) {
                return;
            }
        }
    }
    crate::adblock_engine::warm_up();
    let app = app.clone();
    let source_url = source_url.to_string();
    let _ = wv.with_webview(move |platform| {
        let controller = platform.controller();
        let core: ICoreWebView2 = match unsafe { controller.CoreWebView2() } {
            Ok(c) => c,
            Err(_) => return,
        };
        let env = {
            use windows::core::Interface;
            match core.cast::<ICoreWebView2_2>() {
                Ok(core2) => match unsafe { core2.Environment() } {
                    Ok(e) => e,
                    Err(_) => return,
                },
                Err(_) => return,
            }
        };
        let filter = HSTRING::from("*");
        if unsafe {
            core.AddWebResourceRequestedFilter(&filter, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)
        }
        .is_err()
        {
            return;
        }
        let handler_app = app.clone();
        let handler_source = source_url.clone();
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            // Toggle read per request: flipping the settings
            // switch applies to live webviews immediately.
            {
                let state = handler_app.state::<AppState>();
                if !*state.adblock_enabled.lock().unwrap() {
                    return Ok(());
                }
            }
            let request = unsafe { args.Request() }?;
            let mut raw = PWSTR::null();
            if unsafe { request.Uri(&mut raw) }.is_err() {
                return Ok(());
            }
            let uri = take_pwstr(raw);
            let mut raw = PWSTR::null();
            let method = if unsafe { request.Method(&mut raw) }.is_ok() {
                take_pwstr(raw).to_ascii_lowercase()
            } else {
                "get".to_string()
            };
            let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER;
            let _ = unsafe { args.ResourceContext(&mut ctx) };
            let request_type = match ctx {
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "document",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => "xmlhttprequest",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "fetch",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_TEXT_TRACK => "other",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => "other",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MANIFEST => "other",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => "other",
                _ => "other",
            };
            if crate::adblock_engine::should_block(&uri, &handler_source, request_type, &method) {
                let reason = HSTRING::from("Blocked by Lokana adblock");
                let headers = HSTRING::from("");
                if let Ok(resp) =
                    unsafe { env.CreateWebResourceResponse(None, 403, &reason, &headers) }
                {
                    let _ = unsafe { args.SetResponse(&resp) };
                }
            }
            Ok(())
        }));
        let mut token = Default::default();
        let _ = unsafe { core.add_WebResourceRequested(&handler, &mut token) };
    });
}

#[cfg(not(target_os = "windows"))]
fn attach_adblock(_app: &tauri::AppHandle, _wv: &tauri::Webview, _id: &str, _source_url: &str) {}

/// Re-attach insurance (v0.10.1): paths that SHOW a service
/// call this so a live webview whose handler registration
/// failed silently at creation time gets a second chance,
/// instead of a bridge that stays dead for the webview's
/// whole life. bridge_attached is the guard against double
/// registration: a label already in the set is never
/// attached twice.
fn ensure_bridge_attached(app: &tauri::AppHandle, state: &AppState, id: &str) {
    let label = label_for(id);
    if state.bridge_attached.lock().unwrap().contains(&label) {
        return;
    }
    if let Some(wv) = app.get_webview(&label) {
        attach_bridge(app, &wv, id);
    }
}

/// Drop one webview's download-observer state (v0.14.0):
/// its registration mark (so a re-created webview is
/// observed again) and every tracked operation that came
/// from it (their handles aim at a webview that no longer
/// exists). Called everywhere a webview is destroyed —
/// eviction, close_service, close_webview, popup close —
/// next to clear_bridge_state.
///
/// The UI hears about every dropped entry first
/// (v0.16.1, "download-orphaned"): a dropped operation can
/// never report again, so without the event the drawer's
/// row would sit on "downloading" forever, its Jeda /
/// Batal aimed at an id Rust no longer holds — exactly
/// the frozen-popup-download bug this event exists to
/// prevent.
fn clear_download_state(app: &tauri::AppHandle, state: &AppState, label: &str, source: &str) {
    state.dl_observed.lock().unwrap().remove(label);
    let dropped: Vec<String> = {
        let map = state.dl_ops.lock().unwrap();
        map.iter()
            .filter(|(_, e)| e.source == source)
            .map(|(id, _)| id.clone())
            .collect()
    };
    for id in &dropped {
        let _ = app.emit_to(UI_LABEL, "download-orphaned", id.clone());
    }
    if !dropped.is_empty() {
        state
            .dl_ops
            .lock()
            .unwrap()
            .retain(|_, e| e.source != source);
    }
}

/// Attach the download observer (v0.14.0) to one webview
/// that carries the Tauri download handler (services, the
/// link popup, the UI webview itself).
///
/// Tauri's DownloadEvent knows only start and finish — no
/// progress exists anywhere in the Tauri/wry layer — so,
/// exactly like the bridge, this goes one level down: the
/// CoreWebView2 behind `with_webview` is cast to
/// ICoreWebView2_4, which owns add_DownloadStarting, and
/// every DownloadOperation gets BytesReceivedChanged +
/// StateChanged subscriptions feeding the downloads drawer.
///
/// THE OBSERVER ONLY OBSERVES. wry registers its own
/// DownloadStarting handler for the Save As flow and alone
/// decides the final path through SetResultFilePath /
/// SetHandled / SetCancel on the event args. COM events are
/// multi-subscriber but the call order between subscribers
/// is not guaranteed, so this handler must NEVER call those
/// three methods — the moment it writes, whose write lands
/// last becomes a race. The authoritative final path keeps
/// arriving through the existing Tauri download-finished
/// event; the observer reads ResultFilePath off the
/// operation only to label its own progress rows.
#[cfg(target_os = "windows")]
fn attach_download_observer(
    app: &tauri::AppHandle,
    wv: &tauri::Webview,
    source: &str,
    incarnation: Option<u64>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2_4};
    use webview2_com::DownloadStartingEventHandler;
    use windows::core::Interface;

    let label = wv.label().to_string();
    {
        let state = app.state::<AppState>();
        if !state.dl_observed.lock().unwrap().insert(label.clone()) {
            return; // already observed
        }
    }
    let app = app.clone();
    let source = source.to_string();
    let _ = wv.with_webview(move |platform| {
        let controller = platform.controller();
        let core: ICoreWebView2 = match unsafe { controller.CoreWebView2() } {
            Ok(c) => c,
            Err(_) => {
                let state = app.state::<AppState>();
                state.dl_observed.lock().unwrap().remove(&label);
                return;
            }
        };
        let core4: ICoreWebView2_4 = match core.cast() {
            Ok(c) => c,
            Err(_) => {
                let state = app.state::<AppState>();
                state.dl_observed.lock().unwrap().remove(&label);
                return;
            }
        };
        let handler_app = app.clone();
        let handler_source = source.clone();
        let handler = DownloadStartingEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let op = unsafe { args.DownloadOperation() }?;
            // Loading-bar correlation (v0.19.1): a download
            // that replaced a navigation must not leave the
            // bar hanging. DownloadStarting carries no
            // NavigationId, so the operation URI is matched
            // against the navigation URI in load_transition.
            // Observe-only still: nothing is written back.
            if let Some(incarnation) = incarnation {
                use webview2_com::take_pwstr;
                use windows::core::PWSTR;
                let mut raw = PWSTR::null();
                if unsafe { op.Uri(&mut raw) }.is_ok() {
                    let uri = take_pwstr(raw);
                    apply_load_event(
                        &handler_app,
                        &handler_source,
                        incarnation,
                        LoadEvent::Download { uri },
                    );
                }
            }
            register_download(&handler_app, &handler_source, op);
            Ok(())
        }));
        let mut token = Default::default();
        if unsafe { core4.add_DownloadStarting(&handler, &mut token) }.is_err() {
            // Registration failed: unmark, so a later attach
            // (or the webview's re-creation) can retry instead
            // of leaving the observer silently dead.
            let state = app.state::<AppState>();
            state.dl_observed.lock().unwrap().remove(&label);
        }
    });
}

/// Sodium ships for Windows only; anywhere else there is
/// simply no download observer and the drawer keeps the
/// start/finish behaviour it had before v0.14.0.
#[cfg(not(target_os = "windows"))]
fn attach_download_observer(
    _app: &tauri::AppHandle,
    _wv: &tauri::Webview,
    _source: &str,
    _incarnation: Option<u64>,
) {}

/// Drop one webview's crash/nav watcher state (v0.18.3): the
/// registration claim, the crashed mark, and the budget record
/// go with the webview, so a re-created webview is watched
/// again and starts with a full recovery budget. The UI hears
/// "service-recovered" when a marked service disappears this
/// way (eviction, Bebaskan RAM, disable), so its rail marker
/// and recovery panel never outlive the webview.
fn clear_crash_state(app: &tauri::AppHandle, state: &AppState, id: &str) {
    let label = label_for(id);
    state.watchers_attached.lock().unwrap().remove(&label);
    state
        .watcher_claims
        .lock()
        .unwrap()
        .retain(|claim| !claim.starts_with(&format!("{label}#")));
    // The loading bar dies with the webview too (v0.19.1),
    // on every path that already funnels through here:
    // eviction, disable, delete, Bebaskan RAM, recreate.
    clear_load_state(app, state, id, None);
    let was_crashed = state.crashed.lock().unwrap().remove(&label);
    state.crash_state.lock().unwrap().remove(id);
    if was_crashed {
        let _ = app.emit_to(UI_LABEL, "service-recovered", id.to_string());
    }
}

/// Run one layout pass if the main window exists yet.
fn layout_now(app: &tauri::AppHandle, state: &AppState) {
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(app, state, &window);
    }
}

/// Mark a service crashed: layout parks its native webview and
/// the UI shows the recovery panel (active/companion) or the
/// rail marker (background). No toast either way — a
/// background crash waits quietly, per Agung's decision.
fn mark_crashed(app: &tauri::AppHandle, state: &AppState, id: &str, kind: &str) {
    state.crashed.lock().unwrap().insert(label_for(id));
    let _ = app.emit_to(UI_LABEL, "service-crashed", (id.to_string(), kind.to_string()));
    layout_now(app, state);
}

/// Read the honest navigation state off a CoreWebView2 and
/// report it to the UI (v0.18.3): CanGoBack / CanGoForward /
/// Source are WebView2's own truth, including single-page-app
/// navigations Source follows. A failed read reports nothing —
/// the buttons keep their last honest state instead of
/// flickering to a guessed one.
#[cfg(target_os = "windows")]
fn emit_nav_state(
    app: &tauri::AppHandle,
    id: &str,
    core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
) {
    use webview2_com::take_pwstr;
    use windows::core::{BOOL, PWSTR};
    let mut back = BOOL::default();
    let mut fwd = BOOL::default();
    let mut raw = PWSTR::null();
    let ok = unsafe { core.CanGoBack(&mut back) }.is_ok()
        && unsafe { core.CanGoForward(&mut fwd) }.is_ok()
        && unsafe { core.Source(&mut raw) }.is_ok();
    if !ok {
        return;
    }
    let url = take_pwstr(raw);
    let _ = app.emit_to(
        UI_LABEL,
        "nav-state",
        (id.to_string(), back.as_bool(), fwd.as_bool(), url),
    );
}

/// Claim one watcher handler slot (v0.19.1): true when
/// this call owns the registration. Claims are taken
/// synchronously, before the with_webview closure is
/// queued, exactly like the label claims before them.
fn claim_watcher(state: &AppState, label: &str, handler: &str) -> bool {
    state
        .watcher_claims
        .lock()
        .unwrap()
        .insert(format!("{label}#{handler}"))
}

/// Release one handler slot after a failed registration,
/// so a later attach retries only what is missing.
fn release_watcher(state: &AppState, label: &str, handler: &str) {
    state
        .watcher_claims
        .lock()
        .unwrap()
        .remove(&format!("{label}#{handler}"));
}

/// Attach the navigation-stage watchers behind the loading
/// bar (v0.19.1) to one CoreWebView2: NavigationStarting,
/// ContentLoading, DOMContentLoaded (on ICoreWebView2_2;
/// a failed cast only loses the DOM stage, never the
/// bar), and NavigationCompleted. Each handler claims its
/// own slot, reads its args, and feeds load_transition;
/// none of them writes back (no SetCancel, ever), so
/// navigation behaviour is untouched. SourceChanged and
/// HistoryChanged deliberately do NOT feed the bar: SPA
/// route changes are not document loads.
#[cfg(target_os = "windows")]
fn attach_load_watchers(
    app: &tauri::AppHandle,
    core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    label: &str,
    id: &str,
    incarnation: u64,
) -> bool {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use webview2_com::{
        take_pwstr, ContentLoadingEventHandler, DOMContentLoadedEventHandler,
        NavigationCompletedEventHandler, NavigationStartingEventHandler,
    };
    use windows::core::{Interface, BOOL, PWSTR};

    let state = app.state::<AppState>();
    let mut ok = true;
    if claim_watcher(&state, label, "nav-starting") {
        let handler_app = app.clone();
        let handler_id = id.to_string();
        let handler = NavigationStartingEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut navigation_id = 0u64;
            let mut redirected = BOOL::default();
            let mut raw = PWSTR::null();
            if unsafe { args.NavigationId(&mut navigation_id) }.is_ok()
                && unsafe { args.IsRedirected(&mut redirected) }.is_ok()
                && unsafe { args.Uri(&mut raw) }.is_ok()
            {
                let uri = take_pwstr(raw);
                apply_load_event(
                    &handler_app,
                    &handler_id,
                    incarnation,
                    LoadEvent::Starting {
                        navigation_id,
                        uri,
                        redirected: redirected.as_bool(),
                    },
                );
            }
            Ok(())
        }));
        let mut token = Default::default();
        if unsafe { core.add_NavigationStarting(&handler, &mut token) }.is_err() {
            release_watcher(&state, label, "nav-starting");
            ok = false;
        }
    }
    if claim_watcher(&state, label, "content-loading") {
        let handler_app = app.clone();
        let handler_id = id.to_string();
        let handler = ContentLoadingEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut navigation_id = 0u64;
            if unsafe { args.NavigationId(&mut navigation_id) }.is_ok() {
                apply_load_event(
                    &handler_app,
                    &handler_id,
                    incarnation,
                    LoadEvent::Content { navigation_id },
                );
            }
            Ok(())
        }));
        let mut token = Default::default();
        if unsafe { core.add_ContentLoading(&handler, &mut token) }.is_err() {
            release_watcher(&state, label, "content-loading");
            ok = false;
        }
    }
    if claim_watcher(&state, label, "dom-loaded") {
        let registered = match core.cast::<ICoreWebView2_2>() {
            Ok(core2) => {
                let handler_app = app.clone();
                let handler_id = id.to_string();
                let handler =
                    DOMContentLoadedEventHandler::create(Box::new(move |_sender, args| {
                        let Some(args) = args else {
                            return Ok(());
                        };
                        let mut navigation_id = 0u64;
                        if unsafe { args.NavigationId(&mut navigation_id) }.is_ok() {
                            apply_load_event(
                                &handler_app,
                                &handler_id,
                                incarnation,
                                LoadEvent::Dom { navigation_id },
                            );
                        }
                        Ok(())
                    }));
                let mut token = Default::default();
                unsafe { core2.add_DOMContentLoaded(&handler, &mut token) }.is_ok()
            }
            Err(_) => false,
        };
        if !registered {
            // An old runtime without ICoreWebView2_2 simply
            // never reports the DOM stage; the bar runs
            // content -> done. The claim is released so a
            // recreated webview retries the cast.
            release_watcher(&state, label, "dom-loaded");
        }
    }
    if claim_watcher(&state, label, "nav-completed") {
        let handler_app = app.clone();
        let handler_id = id.to_string();
        let handler = NavigationCompletedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut navigation_id = 0u64;
            let mut success = BOOL::default();
            if unsafe { args.NavigationId(&mut navigation_id) }.is_ok()
                && unsafe { args.IsSuccess(&mut success) }.is_ok()
            {
                apply_load_event(
                    &handler_app,
                    &handler_id,
                    incarnation,
                    LoadEvent::Completed {
                        navigation_id,
                        success: success.as_bool(),
                    },
                );
            }
            Ok(())
        }));
        let mut token = Default::default();
        if unsafe { core.add_NavigationCompleted(&handler, &mut token) }.is_err() {
            release_watcher(&state, label, "nav-completed");
            ok = false;
        }
    }
    ok
}

/// Attach the crash/nav watchers (v0.18.3) plus the
/// loading-bar navigation watchers (v0.19.1) to one
/// service webview: ProcessFailed for recovery,
/// HistoryChanged and SourceChanged for the topbar
/// buttons, and the four navigation stages for the bar.
/// Exactly-once discipline: the label is claimed before
/// the with_webview closure is queued, each handler
/// claims its own slot inside it, and the label claim is
/// released when any registration fails so a later
/// creation retries only the missing handlers.

/// Watcher fullscreen HTML5 (v0.3.20): WebView2 hanya
/// memenuhi bounds webview-nya; host yang memperluas pane
/// dan jendela lewat set_label_fullscreen.
#[cfg(target_os = "windows")]
fn attach_fullscreen_watcher(
    app: &tauri::AppHandle,
    core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    label: &str,
) -> bool {
    use webview2_com::ContainsFullScreenElementChangedEventHandler;
    use windows::core::BOOL;
    let state = app.state::<AppState>();
    if !claim_watcher(&state, label, "contains-fullscreen") {
        return true;
    }
    let handler_app = app.clone();
    let handler_label = label.to_string();
    let handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _args| {
        if let Some(core) = sender {
            let mut contains = BOOL(0);
            if unsafe { core.ContainsFullScreenElement(&mut contains) }.is_ok() {
                set_label_fullscreen(&handler_app, &handler_label, contains.as_bool());
            }
        }
        Ok(())
    }));
    let mut token = Default::default();
    if unsafe { core.add_ContainsFullScreenElementChanged(&handler, &mut token) }.is_err() {
        release_watcher(&state, label, "contains-fullscreen");
        return false;
    }
    true
}
#[cfg(not(target_os = "windows"))]
fn attach_fullscreen_watcher(
    _app: &tauri::AppHandle,
    _core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    _label: &str,
) -> bool {
    true
}

#[cfg(target_os = "windows")]
fn attach_service_watchers(
    app: &tauri::AppHandle,
    wv: &tauri::Webview,
    id: &str,
    incarnation: u64,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, COREWEBVIEW2_PROCESS_FAILED_KIND,
    };
    use webview2_com::{
        HistoryChangedEventHandler, ProcessFailedEventHandler, SourceChangedEventHandler,
    };

    let label = label_for(id);
    {
        let state = app.state::<AppState>();
        if !state.watchers_attached.lock().unwrap().insert(label.clone()) {
            return;
        }
    }
    let app = app.clone();
    let id = id.to_string();
    let _ = wv.with_webview(move |platform| {
        let release = |app: &tauri::AppHandle| {
            let state = app.state::<AppState>();
            state.watchers_attached.lock().unwrap().remove(&label);
        };
        // A closure queued by a webview that has since been
        // destroyed and recreated must not register its
        // (stale-incarnation) handlers or steal the new
        // webview's claims.
        {
            let state = app.state::<AppState>();
            if load_incarnation(&state, &id) != Some(incarnation) {
                return;
            }
        }
        let controller = platform.controller();
        let core: ICoreWebView2 = match unsafe { controller.CoreWebView2() } {
            Ok(c) => c,
            Err(_) => {
                release(&app);
                return;
            }
        };
        let state = app.state::<AppState>();
        let mut ok = true;
        if claim_watcher(&state, &label, "process-failed") {
            let handler_app = app.clone();
            let handler_id = id.clone();
            let handler = ProcessFailedEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if unsafe { args.ProcessFailedKind(&mut kind) }.is_ok() {
                    handle_process_failed(&handler_app, &handler_id, kind.0);
                }
                Ok(())
            }));
            let mut token = Default::default();
            if unsafe { core.add_ProcessFailed(&handler, &mut token) }.is_err() {
                release_watcher(&state, &label, "process-failed");
                ok = false;
            }
        }
        if claim_watcher(&state, &label, "history-changed") {
            let handler_app = app.clone();
            let handler_id = id.clone();
            let handler = HistoryChangedEventHandler::create(Box::new(move |sender, _args| {
                if let Some(core) = sender {
                    emit_nav_state(&handler_app, &handler_id, &core);
                }
                Ok(())
            }));
            let mut token = Default::default();
            if unsafe { core.add_HistoryChanged(&handler, &mut token) }.is_err() {
                release_watcher(&state, &label, "history-changed");
                ok = false;
            }
        }
        if claim_watcher(&state, &label, "source-changed") {
            let handler_app = app.clone();
            let handler_id = id.clone();
            let handler = SourceChangedEventHandler::create(Box::new(move |sender, _args| {
                if let Some(core) = sender {
                    emit_nav_state(&handler_app, &handler_id, &core);
                }
                Ok(())
            }));
            let mut token = Default::default();
            if unsafe { core.add_SourceChanged(&handler, &mut token) }.is_err() {
                release_watcher(&state, &label, "source-changed");
                ok = false;
            }
        }
        if !attach_load_watchers(&app, &core, &label, &id, incarnation) {
            ok = false;
        }
        if !attach_fullscreen_watcher(&app, &core, &label) {
            ok = false;
        }
        if !ok {
            release(&app);
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn attach_service_watchers(
    _app: &tauri::AppHandle,
    _wv: &tauri::Webview,
    _id: &str,
    _incarnation: u64,
) {
}

/// Attach only the loading-bar navigation watchers to the
/// link popup (v0.19.1; the popup joined the bar by
/// Agung's decision). No crash/nav watching: the popup
/// can still be closed and reopened from the same link.
/// Claims live under the popup label and are cleared when
/// the popup webview is really destroyed, including the
/// deferred-download close.
#[cfg(target_os = "windows")]
fn attach_popup_watchers(app: &tauri::AppHandle, wv: &tauri::Webview, incarnation: u64) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;

    {
        let state = app.state::<AppState>();
        if !state
            .watchers_attached
            .lock()
            .unwrap()
            .insert(POPUP_LABEL.to_string())
        {
            return;
        }
    }
    let app = app.clone();
    let _ = wv.with_webview(move |platform| {
        {
            let state = app.state::<AppState>();
            if load_incarnation(&state, POPUP_LABEL) != Some(incarnation) {
                return;
            }
        }
        let controller = platform.controller();
        let core: ICoreWebView2 = match unsafe { controller.CoreWebView2() } {
            Ok(c) => c,
            Err(_) => {
                let state = app.state::<AppState>();
                state.watchers_attached.lock().unwrap().remove(POPUP_LABEL);
                return;
            }
        };
        let _ = attach_fullscreen_watcher(&app, &core, POPUP_LABEL);
        if !attach_load_watchers(&app, &core, POPUP_LABEL, POPUP_LABEL, incarnation) {
            let state = app.state::<AppState>();
            state.watchers_attached.lock().unwrap().remove(POPUP_LABEL);
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn attach_popup_watchers(_app: &tauri::AppHandle, _wv: &tauri::Webview, _incarnation: u64) {}

/// Drop the popup's load state and watcher claims when its
/// webview is really destroyed (v0.19.1). A deferred close
/// (download in flight) keeps both until settle_popup_close
/// destroys the webview for real.
fn clear_popup_load_state(app: &tauri::AppHandle, state: &AppState) {
    state.watchers_attached.lock().unwrap().remove(POPUP_LABEL);
    state
        .watcher_claims
        .lock()
        .unwrap()
        .retain(|claim| !claim.starts_with(&format!("{POPUP_LABEL}#")));
    clear_load_state(app, state, POPUP_LABEL, None);
}

/// Recreate one service's webview in place (v0.18.3): same id,
/// same creation URL, same profile folder, so the login
/// session survives a browser-process crash. The active /
/// companion slots and the MRU position destroy_webview
/// clears are restored around the recreation, so layout and
/// the next eviction see the service exactly where it was.
/// Caller holds the lifecycle lock.
fn recreate_service_webview(
    app: &tauri::AppHandle,
    state: &AppState,
    id: &str,
) -> Result<(), String> {
    let label = label_for(id);
    let url = state
        .service_urls
        .lock()
        .unwrap()
        .get(id)
        .cloned()
        .ok_or("service url unknown")?;
    let was_active = state.active.lock().unwrap().as_deref() == Some(label.as_str());
    let was_companion = state.companion.lock().unwrap().as_deref() == Some(label.as_str());
    let mru_index = state
        .alive_mru
        .lock()
        .unwrap()
        .iter()
        .position(|l| l == &label);
    destroy_webview(app, state, id);
    let window = state
        .main_window
        .lock()
        .unwrap()
        .clone()
        .ok_or("main window missing")?;
    let role = if was_active {
        InitialRole::Main
    } else if was_companion {
        InitialRole::Companion
    } else {
        InitialRole::Parked
    };
    let result = create_service_webview(app, state, &window, id, &url, role);
    if was_active {
        *state.active.lock().unwrap() = Some(label.clone());
    }
    if was_companion {
        *state.companion.lock().unwrap() = Some(label.clone());
    }
    if result.is_ok() {
        if let Some(wv) = app.get_webview(&label) {
            let z = state.zoom.lock().unwrap().get(id).copied().unwrap_or(1.0);
            let _ = wv.set_zoom(z);
        }
        ensure_bridge_attached(app, state, id);
        let mut mru = state.alive_mru.lock().unwrap();
        mru.retain(|l| l != &label);
        let at = mru_index.unwrap_or(0).min(mru.len());
        mru.insert(at, label.clone());
    }
    layout_services(app, state, &window);
    result
}

/// One ProcessFailed report, routed by kind (v0.18.3). Runs
/// inside the COM callback, so it only does bookkeeping and
/// spawns the recovery thread — the reload / recreation
/// happens after the callback returns, never inside it. A
/// report for a webview the user already destroyed (disable,
/// delete, Bebaskan RAM racing the event) is dropped: the
/// label is no longer alive.
fn handle_process_failed(app: &tauri::AppHandle, id: &str, kind: i32) {
    let action = crash_action(kind);
    if action == CrashAction::Ignore {
        return;
    }
    let state = app.state::<AppState>();
    let label = label_for(id);
    if !state.alive_mru.lock().unwrap().contains(&label) {
        return;
    }
    if action == CrashAction::Unresponsive {
        let (mark_now, last_ms) = {
            let mut map = state.crash_state.lock().unwrap();
            let entry = map.entry(id.to_string()).or_default();
            entry.unresponsive_count += 1;
            entry.last_unresponsive_ms = unix_ms();
            let mark = unresponsive_should_mark(entry.unresponsive_count)
                && !entry.unresponsive_marked;
            if mark {
                entry.unresponsive_marked = true;
            }
            (mark, entry.last_unresponsive_ms)
        };
        if mark_now {
            mark_crashed(app, &state, id, "unresponsive");
            // If the renderer recovers on its own, the repeat
            // events stop; after a quiet spell the panel takes
            // itself away instead of waiting for a click.
            let app2 = app.clone();
            let id2 = id.to_string();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(12));
                let state = app2.state::<AppState>();
                let clear = {
                    let mut map = state.crash_state.lock().unwrap();
                    match map.get_mut(&id2) {
                        Some(entry)
                            if entry.unresponsive_marked
                                && entry.last_unresponsive_ms == last_ms =>
                        {
                            entry.unresponsive_marked = false;
                            entry.unresponsive_count = 0;
                            true
                        }
                        _ => false,
                    }
                };
                if clear {
                    state.crashed.lock().unwrap().remove(&label_for(&id2));
                    let _ = app2.emit_to(UI_LABEL, "service-recovered", id2.clone());
                    layout_now(&app2, &state);
                }
            });
        }
        return;
    }
    // Reload / Recreate spend the one automatic recovery.
    let allowed = {
        let mut map = state.crash_state.lock().unwrap();
        let entry = map.entry(id.to_string()).or_default();
        if entry.auto_used {
            false
        } else {
            entry.auto_used = true;
            entry.last_recovery_ms = unix_ms();
            true
        }
    };
    if !allowed {
        // The crash panel takes over; the bar must not keep
        // claiming a load is running (v0.19.1).
        if let Some(incarnation) = load_incarnation(&state, id) {
            apply_load_event(
                app,
                id,
                incarnation,
                LoadEvent::Completed {
                    navigation_id: state
                        .load_states
                        .lock()
                        .unwrap()
                        .get(id)
                        .and_then(|entry| entry.navigation_id)
                        .unwrap_or(0),
                    success: false,
                },
            );
        }
        mark_crashed(app, &state, id, "crashed");
        return;
    }
    let app2 = app.clone();
    let id2 = id.to_string();
    std::thread::spawn(move || {
        // Let the failed process finish dying before touching
        // the webview again.
        std::thread::sleep(std::time::Duration::from_millis(300));
        let state = app2.state::<AppState>();
        let label = label_for(&id2);
        if !state.alive_mru.lock().unwrap().contains(&label) {
            return;
        }
        match action {
            CrashAction::Reload => {
                let ok = app2
                    .get_webview(&label)
                    .map(|wv| wv.reload().is_ok())
                    .unwrap_or(false);
                if !ok {
                    mark_crashed(&app2, &state, &id2, "crashed");
                }
            }
            CrashAction::Recreate => {
                // Same serialization as the lifecycle
                // commands: this thread blocks on webview
                // creation exactly like an async command does,
                // never on the main thread the callback ran on.
                let _lifecycle = state.lifecycle.lock().unwrap();
                if !state.alive_mru.lock().unwrap().contains(&label) {
                    return;
                }
                let result = recreate_service_webview(&app2, &state, &id2);
                // destroy_webview inside the recreation cleared
                // the budget record; the spent budget stands.
                {
                    let mut map = state.crash_state.lock().unwrap();
                    let entry = map.entry(id2.clone()).or_default();
                    entry.auto_used = true;
                    entry.last_recovery_ms = unix_ms();
                }
                if result.is_err() {
                    mark_crashed(&app2, &state, &id2, "crashed");
                }
            }
            _ => {}
        }
    });
}

/// Register one freshly started download with the observer
/// (v0.14.0): mint its id, store the live operation for the
/// Batal / Jeda / Lanjut commands (and as the eviction
/// protection marker), and subscribe to its progress and
/// state events. Terminal bookkeeping lives in the state
/// handler: completed and user-cancelled entries are
/// removed at once; paused entries stay (Lanjut needs the
/// handle); interrupted entries stay only while the server
/// says the download can resume.
#[cfg(target_os = "windows")]
fn register_download(
    app: &tauri::AppHandle,
    source: &str,
    op: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_DOWNLOAD_STATE, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
        COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED,
    };
    use webview2_com::{BytesReceivedChangedEventHandler, StateChangedEventHandler};
    use windows::core::BOOL;

    let id = {
        let state = app.state::<AppState>();
        let seq = state
            .dl_seq
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let id = format!("dl-{seq}");
        state.dl_ops.lock().unwrap().insert(
            id.clone(),
            DlOp {
                op: DlOperation(op.clone()),
                source: source.to_string(),
                last_emit_ms: 0,
            },
        );
        id
    };

    let progress_app = app.clone();
    let progress_id = id.clone();
    let progress = BytesReceivedChangedEventHandler::create(Box::new(move |sender, _args| {
        if sender.is_some() {
            emit_download_progress(&progress_app, &progress_id, false);
        }
        Ok(())
    }));
    let mut token = Default::default();
    let _ = unsafe { op.add_BytesReceivedChanged(&progress, &mut token) };

    let state_app = app.clone();
    let on_state = StateChangedEventHandler::create(Box::new(move |sender, _args| {
        let Some(op) = sender else {
            return Ok(());
        };
        let mut st = COREWEBVIEW2_DOWNLOAD_STATE::default();
        if unsafe { op.State(&mut st) }.is_err() {
            return Ok(());
        }
        if st == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
            emit_download_progress(&state_app, &id, false);
            return Ok(());
        }
        // Every other state is reported at once (forced past
        // the throttle): the drawer must never sit on a stale
        // "downloading" row.
        emit_download_progress(&state_app, &id, true);
        if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
            remove_dl_op(&state_app, &id);
            settle_popup_close(&state_app);
            return Ok(());
        }
        // INTERRUPTED: why decides what happens to the entry.
        let mut reason = Default::default();
        let _ = unsafe { op.InterruptReason(&mut reason) };
        if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
            // Includes a Save As the user backed out of (wry
            // cancels the operation from its own handler):
            // the UI drops those without a history row, as
            // before v0.14.0.
            remove_dl_op(&state_app, &id);
        } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
            // Paused: the entry (and its eviction protection)
            // stays — Lanjut calls Resume on this very handle.
        } else {
            let mut can = BOOL::default();
            let _ = unsafe { op.CanResume(&mut can) };
            if !can.as_bool() {
                // Dead for good: nothing left to call.
                remove_dl_op(&state_app, &id);
            }
        }
        settle_popup_close(&state_app);
        Ok(())
    }));
    let mut token = Default::default();
    let _ = unsafe { op.add_StateChanged(&on_state, &mut token) };
}

/// Forget one tracked download (v0.14.0): its operation
/// handle, its emit bookkeeping and its eviction protection
/// all end here.
fn remove_dl_op(app: &tauri::AppHandle, id: &str) {
    let state = app.state::<AppState>();
    state.dl_ops.lock().unwrap().remove(id);
}

/// Finish a deferred link-popup close (v0.16.1): the popup
/// was asked to close while one of its downloads was in
/// flight, so it was only hidden (see close_link_popup).
/// Once its last tracked download has left dl_ops, destroy
/// it for real. Called from the observer's state handler —
/// the one place entries leave on state changes — and a
/// no-op unless a close is actually deferred.
fn settle_popup_close(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    if !state
        .popup_close_deferred
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    if state
        .dl_ops
        .lock()
        .unwrap()
        .values()
        .any(|e| e.source == "link-popup")
    {
        return;
    }
    state
        .popup_close_deferred
        .store(false, std::sync::atomic::Ordering::SeqCst);
    if let Some(wv) = app.get_webview(POPUP_LABEL) {
        let _ = wv.close();
    }
    clear_download_state(app, &state, POPUP_LABEL, "link-popup");
    clear_popup_load_state(app, &state);
}

/// Short Indonesian label for an interrupt reason (v0.14.0),
/// shown on failed rows in the downloads drawer. Grouped
/// coarsely on purpose: the user needs "the network died"
/// vs "the server refused", not a hex code.
#[cfg(target_os = "windows")]
fn dl_reason_label(
    reason: webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON,
) -> String {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    let text = if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_INVALID_REQUEST
    {
        "Jaringan bermasalah"
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN
    {
        "Server menolak akses"
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_NO_RANGE
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CERTIFICATE_PROBLEM
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNEXPECTED_RESPONSE
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CONTENT_LENGTH_MISMATCH
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CROSS_ORIGIN_REDIRECT
    {
        "Server bermasalah"
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE {
        "Ruang disk habis"
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
    {
        "Akses berkas ditolak"
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED
    {
        "Diblokir pemeriksaan keamanan"
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_SHUTDOWN {
        "Aplikasi ditutup"
    } else {
        "Terputus"
    };
    text.to_string()
}

/// Read one tracked download's operation and report it to
/// the UI as "download-progress" (v0.14.0). Progress emits
/// are throttled to ±4/second per download (a byte event can
/// fire far more often than any bar can move); state changes
/// pass `force` and always land. The status string is
/// derived here, from the operation itself — INTERRUPTED +
/// USER_PAUSED is "paused", INTERRUPTED + USER_CANCELED is
/// "cancelled", any other interruption is "interrupted".
#[cfg(target_os = "windows")]
fn emit_download_progress(app: &tauri::AppHandle, id: &str, force: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED,
    };
    use webview2_com::take_pwstr;
    use windows::core::{BOOL, PWSTR};

    let state = app.state::<AppState>();
    let (op, source) = {
        let map = state.dl_ops.lock().unwrap();
        match map.get(id) {
            Some(e) => (e.op.0.clone(), e.source.clone()),
            None => return,
        }
    };
    let mut received: i64 = 0;
    let mut total: i64 = -1;
    let mut st = Default::default();
    let mut reason = Default::default();
    let mut can = BOOL::default();
    let mut raw_path = PWSTR::null();
    unsafe {
        let _ = op.BytesReceived(&mut received);
        let _ = op.TotalBytesToReceive(&mut total);
        let _ = op.State(&mut st);
        let _ = op.InterruptReason(&mut reason);
        let _ = op.CanResume(&mut can);
        let _ = op.ResultFilePath(&mut raw_path);
    }
    let path = take_pwstr(raw_path);
    let status = if st == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
        "downloading"
    } else if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
        "completed"
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
        "paused"
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
        "cancelled"
    } else {
        "interrupted"
    };
    let now = unix_ms();
    {
        let mut map = state.dl_ops.lock().unwrap();
        let Some(entry) = map.get_mut(id) else {
            return;
        };
        if !force && now.saturating_sub(entry.last_emit_ms) < 240 && received != total {
            return; // throttled: nothing the bar would show has changed enough
        }
        entry.last_emit_ms = now;
    }
    let name = std::path::Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let _ = app.emit_to(
        UI_LABEL,
        "download-progress",
        DownloadProgress {
            id: id.to_string(),
            source,
            name,
            path,
            received,
            total,
            status: status.to_string(),
            can_resume: can.as_bool(),
            reason: if status == "interrupted" {
                dl_reason_label(reason)
            } else {
                String::new()
            },
        },
    );
}

/// Call one method on a tracked download's live operation
/// (v0.14.0) — the shared body of the Batal / Jeda / Lanjut
/// commands. The state handler hears about the result and
/// does the bookkeeping; the commands themselves only call.
///
/// Since v0.16.1 the call REPORTS its outcome: an unknown
/// id (the entry is gone — its source webview was destroyed
/// and the handle dropped) or a failed COM call (the
/// operation is dead) comes back as Err, so the UI can tell
/// the user and retire its row instead of the click landing
/// nowhere, silently, forever.
#[cfg(target_os = "windows")]
fn with_dl_op(
    state: &AppState,
    id: &str,
    f: impl Fn(&webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation) -> Result<(), String>,
) -> Result<(), String> {
    let op = {
        state
            .dl_ops
            .lock()
            .unwrap()
            .get(id)
            .map(|e| e.op.0.clone())
    };
    match op {
        Some(op) => f(&op),
        None => Err("Unduhan sudah tidak berjalan.".to_string()),
    }
}

/// Cancel one in-flight download (v0.14.0). The operation
/// turns INTERRUPTED / USER_CANCELED, the observer reports
/// "cancelled" and drops the entry. When the call itself
/// fails (v0.16.1) the stored entry is dropped here too —
/// a dead handle must not keep vouching for the download
/// (eviction protection, the live-id set) — and the error
/// still reaches the UI so it can retire its row: Batal
/// always makes the row go away.
#[tauri::command]
fn download_cancel(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let r = with_dl_op(&state, &id, |op| {
            unsafe { op.Cancel() }.map_err(|e| e.to_string())
        });
        if r.is_err() {
            state.dl_ops.lock().unwrap().remove(&id);
            // No state change will follow from a dead
            // operation, so a deferred popup close that was
            // waiting on this entry must settle here.
            settle_popup_close(&app);
        }
        return r;
    }
    #[cfg(not(target_os = "windows"))]
    return Err("Unduhan tidak didukung di platform ini.".to_string());
}

/// Pause one in-flight download (v0.14.0). The operation
/// turns INTERRUPTED / USER_PAUSED and KEEPS its observer
/// entry, so Lanjut can resume this very download.
#[tauri::command]
fn download_pause(state: State<'_, AppState>, id: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    return with_dl_op(&state, &id, |op| {
        unsafe { op.Pause() }.map_err(|e| e.to_string())
    });
    #[cfg(not(target_os = "windows"))]
    return Err("Unduhan tidak didukung di platform ini.".to_string());
}

/// Resume one paused or interrupted download (v0.14.0).
/// Only meaningful while WebView2 reports CanResume for it;
/// the UI only offers the button then.
#[tauri::command]
fn download_resume(state: State<'_, AppState>, id: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    return with_dl_op(&state, &id, |op| {
        unsafe { op.Resume() }.map_err(|e| e.to_string())
    });
    #[cfg(not(target_os = "windows"))]
    return Err("Unduhan tidak didukung di platform ini.".to_string());
}

/// Ids of the downloads Rust still holds a live operation
/// for (v0.16.1). The downloads drawer reconciles its
/// running rows against this set when it opens: a row
/// whose id is absent has no operation behind it anymore
/// (its source webview is gone) and is retired as
/// interrupted instead of hanging in "Sedang berjalan"
/// forever.
#[tauri::command]
fn download_live_ids(state: State<'_, AppState>) -> Vec<String> {
    state.dl_ops.lock().unwrap().keys().cloned().collect()
}

/// Which of these paths still name an existing file
/// (v0.14.0): the downloads drawer's lazy stale-row check,
/// batched so one render costs one call.
#[tauri::command]
fn files_exist(paths: Vec<String>) -> Vec<bool> {
    paths
        .iter()
        .map(|p| std::path::Path::new(p).is_file())
        .collect()
}

/// SHA-256 of a local file, hex-encoded (S7, v0.17.2): the UI
/// verifies a downloaded update installer against the digest
/// GitHub publishes for that asset before the Install button
/// becomes available. Sync command, no State, no new API
/// surface beyond std::fs and the sha2 crate (already in
/// Cargo.lock as a transitive dependency at 0.11.2).
/// CPU architecture of this build ("x86_64", "x86", "aarch64", ...),
/// so the update checker downloads the matching setup.exe asset.
#[tauri::command]
fn app_arch() -> &'static str {
    std::env::consts::ARCH
}

#[tauri::command]
fn file_sha256(path: String) -> Result<String, String> {
    // R40: stream in 64 KiB chunks instead of reading the whole
    // file into RAM, and refuse files above 1 GiB before reading.
    const MAX_HASH_BYTES: u64 = 1024 * 1024 * 1024;
    let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    if len > MAX_HASH_BYTES {
        return Err("file terlalu besar untuk di-hash (maks 1 GiB)".to_string());
    }
    use sha2::Digest;
    use std::io::Read;
    let mut hasher = sha2::Sha256::new();
    let mut reader = std::io::BufReader::new(file);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    // sha2 0.11's digest Output does not implement LowerHex,
    // so encode the hex by hand, byte by byte.
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>())
}

/// One bounded string field out of a bridge message: anything
/// that is not a string is empty, anything longer is cut.
fn bridge_str(v: &serde_json::Value, key: &str, max: usize) -> String {
    match v.get(key).and_then(|x| x.as_str()) {
        Some(s) => s.chars().take(max).collect(),
        None => String::new(),
    }
}

/// What record_notification did with one report (v0.14.1).
enum NotifRecord {
    /// A genuinely new entry was appended.
    Added,
    /// A tagged entry was replaced by its update.
    Replaced,
    /// A duplicate report was refused; the store is unchanged.
    Dropped,
}

/// Insert one recorded notification into the store,
/// applying the v0.14.1 dedupe rules, and report what
/// happened. Live reports and the startup load both go
/// through here, so a store already holding doubled
/// entries cleans itself on the first start after the
/// update.
///
/// Why this exists: v0.14.0 and earlier could record one
/// visible notification twice — the root cause was double
/// handler registration (see attach_bridge), fixed there,
/// but the store takes no chances: a duplicate is refused
/// here however it arrived twice (double delivery, two
/// frames reporting the same event, a page calling both
/// hooked doors for one event).
///
/// Rules, in order:
/// - Tag (Notification API semantics): a report with a
///   non-empty tag whose tag matches the most recent entry
///   from the same service REPLACES that entry — contents
///   and time refreshed, the entry moves to the newest
///   position, the count is unchanged.
/// - Identical repeat: a report identical to one already
///   stored (same service, title and body) whose stored
///   time is within the last 5 s is dropped. A genuinely
///   repeated message after the window is a new entry, as
///   it should be.
fn record_notification(list: &mut Vec<PageNotification>, note: PageNotification) -> NotifRecord {
    if !note.tag.is_empty() {
        if let Some(pos) = list
            .iter()
            .rposition(|n| n.service_id == note.service_id && n.tag == note.tag)
        {
            list.remove(pos);
            list.push(note);
            return NotifRecord::Replaced;
        }
    }
    let duplicate = list.iter().any(|n| {
        n.service_id == note.service_id
            && n.title == note.title
            && n.body == note.body
            && note.at_ms >= n.at_ms
            && note.at_ms - n.at_ms <= 5_000
    });
    if duplicate {
        return NotifRecord::Dropped;
    }
    list.push(note);
    NotifRecord::Added
}

/// Handle one raw bridge message from one service's page. The
/// page is untrusted: the payload is size-capped before
/// parsing, the version and type must match the known
/// report shapes ("notif", the v0.10.1 liveness "hello",
/// and the v0.12.2 drawer outside-click "pagepointer"), and
/// every field is type-checked and clamped. Anything else
/// is dropped silently.

#[cfg(target_os = "windows")]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
/// Toast Windows asli untuk notifikasi layanan yang ter-record.
/// WebView2 tidak menjamin toast sistem untuk notifikasi SW;
/// host yang menampilkan. Hormati Mode Senyap + policy layanan.
#[cfg(target_os = "windows")]
fn show_windows_toast(app: &tauri::AppHandle, note: &PageNotification) {
    let state = app.state::<AppState>();
    if *state.global_mute.lock().unwrap() { return; }
    {
        let policy = state.notif_policy.lock().unwrap();
        if matches!(policy.get(&note.service_id).map(String::as_str), Some("deny") | Some("default")) { return; }
    }
    let title = if note.title.trim().is_empty() { "Pesan baru".to_string() } else { note.title.clone() };
    let body = note.body.clone();
    let aumid = app.config().identifier.clone();
    std::thread::spawn(move || {
        use windows::core::HSTRING;
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
        let xml = format!(
            "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
            xml_escape(&title), xml_escape(&body)
        );
        let Ok(doc) = XmlDocument::new() else { return };
        if doc.LoadXml(&HSTRING::from(xml)).is_err() { return; }
        let Ok(toast) = ToastNotification::CreateToastNotification(&doc) else { return };
        if let Ok(notifier) = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(aumid)) {
            let _ = notifier.Show(&toast);
        }
    });
}
#[cfg(not(target_os = "windows"))]
fn show_windows_toast(_app: &tauri::AppHandle, _note: &PageNotification) {}

fn handle_bridge_message(app: &tauri::AppHandle, id: &str, text: &str) {
    if text.len() > 65536 {
        return;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    if v.get("v").and_then(|x| x.as_u64()) != Some(1) {
        return;
    }
    let msg_type = v.get("t").and_then(|x| x.as_str());
    if msg_type != Some("agent_res") && msg_type != Some("wa-chats") && text.len() > 8192 {
        return;
    }
    let state = app.state::<AppState>();
    match msg_type {
        Some("agent_res") => {
            agent::handle_eval_result(&state, id, &v);
        }
        Some("notif") => {
            // Recorded for the notification panel (v0.11.0),
            // capped so a notification-happy page cannot grow
            // this without bound. The panel learns about a
            // new entry at once (badge + an open list); the
            // store file follows on a debounce. v0.14.1: the
            // insert goes through record_notification's
            // dedupe — a dropped duplicate changes nothing,
            // so it neither emits nor persists; a tag
            // replacement persists silently (it is an update,
            // not a new notification, and the panel re-reads
            // the list when it opens).
            let note = PageNotification {
                service_id: id.to_string(),
                title: bridge_str(&v, "title", 300),
                body: bridge_str(&v, "body", 1000),
                at_ms: unix_ms(),
                tag: bridge_str(&v, "tag", 200),
            };
            let outcome = {
                let mut list = state.page_notifications.lock().unwrap();
                let outcome = record_notification(&mut list, note.clone());
                if list.len() > 200 {
                    let excess = list.len() - 200;
                    list.drain(..excess);
                }
                outcome
            };
            match outcome {
                NotifRecord::Added => {
                    show_windows_toast(app, &note);
                    let _ = app.emit_to(UI_LABEL, "notif-added", note);
                    schedule_persist_notifications(app);
                }
                NotifRecord::Replaced => schedule_persist_notifications(app),
                NotifRecord::Dropped => {}
            }
        }
        Some("wa-chats") => {
            // Policy deny per layanan berarti detail chat akun
            // itu tidak dikumpulkan sama sekali.
            let denied = {
                let policy = state.notif_policy.lock().unwrap();
                matches!(policy.get(id).map(String::as_str), Some("deny"))
            };
            if denied || *state.app_locked.lock().unwrap() {
                state.wa_chats.lock().unwrap().retain(|c| c.service_id != id);
                let list = state.wa_chats.lock().unwrap().clone();
                let _ = app.emit_to(UI_LABEL, "wa-chats-updated", list);
                return;
            }
            let complete = v.get("complete").and_then(|x| x.as_bool()).unwrap_or(false);
            let now = unix_ms();
            let mut chats = Vec::new();
            if let Some(rows) = v.get("chats").and_then(|x| x.as_array()) {
                for row in rows.iter().take(40) {
                    let name = bridge_str(row, "name", 120);
                    let unread = row.get("unread").and_then(|x| x.as_u64()).unwrap_or(0).min(9999);
                    if name.trim().is_empty() || unread == 0 { continue; }
                    chats.push(WaChat {
                        service_id: id.to_string(),
                        chat_key: bridge_str(row, "chat_key", 400),
                        name,
                        preview: bridge_str(row, "preview", 240),
                        time_label: bridge_str(row, "time_label", 40),
                        unread,
                        muted: row.get("muted").and_then(|x| x.as_bool()).unwrap_or(false),
                        pinned: row.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false),
                        order: row.get("order").and_then(|x| x.as_u64()).unwrap_or(0).min(10000),
                        complete,
                        at_ms: now,
                    });
                }
            }
            let list = {
                let mut all = state.wa_chats.lock().unwrap();
                all.retain(|c| c.service_id != id);
                all.extend(chats);
                all.clone()
            };
            let _ = app.emit_to(UI_LABEL, "wa-chats-updated", list);
        }
        Some("wa-open-result") => {
            let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
            let reason = bridge_str(&v, "reason", 80);
            let _ = app.emit_to(UI_LABEL, "wa-open-result", (id.to_string(), ok, reason));
        }
        Some("wa-reply-result") => {
            let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
            let reason = bridge_str(&v, "reason", 80);
            let nonce = bridge_str(&v, "nonce", 80);
            let _ = app.emit_to(UI_LABEL, "wa-reply-result", (id.to_string(), nonce, ok, reason));
        }
        Some("hello") => {
            // Liveness hello (v0.10.1): the bridge script is
            // alive in this page — it posts one at script
            // start and one on DOMContentLoaded. The raw
            // contact was already counted in the handler
            // closure. Since v0.18.3 it also settles crash
            // bookkeeping: a hello shortly after an automatic
            // recovery proves the reload worked, so a crash
            // mark from a second failure clears; the recovery
            // budget itself refills only after a quiet minute,
            // so a crash-reload-crash loop cannot refill it.
            let now = unix_ms();
            let (clear_mark, refill) = {
                let mut map = state.crash_state.lock().unwrap();
                match map.get_mut(id) {
                    Some(entry) => {
                        let clear = entry.last_recovery_ms > 0
                            && now.saturating_sub(entry.last_recovery_ms) > 5_000;
                        let refill = entry.last_recovery_ms > 0
                            && now.saturating_sub(entry.last_recovery_ms) > 60_000;
                        if refill {
                            entry.auto_used = false;
                            entry.unresponsive_count = 0;
                        }
                        (clear, refill)
                    }
                    None => (false, false),
                }
            };
            let _ = refill;
            if clear_mark && state.crashed.lock().unwrap().remove(&label_for(id)) {
                let _ = app.emit_to(UI_LABEL, "service-recovered", id.to_string());
                layout_now(app, &state);
            }
        }
        Some("fs-key") => {
            // Esc/F11 dari dalam halaman layanan: Esc keluar
            // fullscreen manual, F11 toggle layanan aktif.
            // Fullscreen HTML5 ditangani Chromium sendiri.
            match v.get("key").and_then(|x| x.as_str()) {
                Some("Escape") => exit_fullscreen_now(app),
                Some("F11") => {
                    let _ = toggle_service_fullscreen(app.clone(), app.state::<AppState>());
                }
                _ => {}
            }
        }
        Some("pagepointer") => {
            // Outside-click signal for the right-side
            // drawers (v0.12.2 for notifications; generalized
            // to any drawer in v0.14.0): the page reports its
            // pointerdowns (throttled page-side to one per
            // 500 ms), but a press only means "close the
            // drawer" while a drawer is actually open. The
            // gate lives here because the page is never told
            // the drawers' state. Drawer open: the UI hears
            // about it and closes the drawer through
            // closePanels — the same path as the X button
            // and Escape — so the pushed service rect is
            // restored by set_drawer_open(false) exactly as
            // usual. No drawer: dropped right here, no emit,
            // no side effects.
            if *state.drawer_open.lock().unwrap() {
                let _ = app.emit_to(UI_LABEL, "page-pointer", ());
            }
        }
        _ => {}
    }
}

/// Path of the durable notification store (v0.11.0): its own
/// file next to config.json, so the panel's history survives
/// restarts (and a config reset does not take it along).
fn notifications_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("notifications.json"))
}

/// Load the persisted notification store at startup. A missing
/// or damaged file is not an error: the panel simply starts
/// empty. The in-memory cap is re-applied, keeping the newest.
fn load_notifications(app: &tauri::AppHandle) -> Vec<PageNotification> {
    let Some(path) = notifications_path(app) else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(raw) = serde_json::from_str::<Vec<PageNotification>>(&text) else {
        return Vec::new();
    };
    // v0.14.1: stores written by older versions can hold
    // the doubled entries the duplicate bug produced. Run
    // them through the same dedupe as live reports (the
    // file is chronological, as written) so the panel
    // cleans itself on the first start after the update.
    let mut list = Vec::with_capacity(raw.len());
    for note in raw {
        record_notification(&mut list, note);
    }
    if list.len() > 200 {
        let excess = list.len() - 200;
        list.drain(..excess);
    }
    list
}

/// Write the notification store atomically (temp file +
/// rename), the same pattern as save_config.
fn persist_notifications(app: &tauri::AppHandle) {
    let Some(path) = notifications_path(app) else {
        return;
    };
    let Some(dir) = path.parent() else {
        return;
    };
    let state = app.state::<AppState>();
    let text = {
        let list = state.page_notifications.lock().unwrap();
        serde_json::to_string(&*list).unwrap_or_else(|_| "[]".to_string())
    };
    let _ = std::fs::create_dir_all(dir);
    let tmp = dir.join("notifications.json.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// Debounced persist (v0.11.0): notifications can arrive in
/// bursts (a chatty group chat), so each new entry only bumps
/// the generation and arms a single worker thread; the worker
/// snapshots whatever the store holds once the generation has
/// stayed quiet for a full debounce window (~400 ms). One
/// worker per burst, never one thread per entry (one-worker
/// pattern adopted from PR #2; same shape as
/// schedule_gate_check).
fn schedule_persist_notifications(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    state
        .notif_save_gen
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if state
        .notif_save_worker
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(400));
            let gen = state
                .notif_save_gen
                .load(std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(400));
            if state
                .notif_save_gen
                .load(std::sync::atomic::Ordering::SeqCst)
                == gen
            {
                // Release the worker slot BEFORE writing, so
                // the flag can never wedge shut if the write
                // panics; a later entry simply arms a fresh
                // worker.
                state
                    .notif_save_worker
                    .store(false, std::sync::atomic::Ordering::SeqCst);
                persist_notifications(&handle);
                return;
            }
        }
    });
}

/// The notification panel's snapshot (v0.11.0): newest first,
/// the order the panel renders.
#[tauri::command]
fn notifications_list(state: State<'_, AppState>) -> Vec<PageNotification> {
    let list = state.page_notifications.lock().unwrap();
    list.iter().rev().cloned().collect()
}

/// Empty the notification store (v0.11.0) and its file. The
/// write goes out immediately, not on the debounce, so a
/// restart right after clearing cannot resurrect the list;
/// bumping the generation first retires any debounced writer
/// still in flight.
#[tauri::command]
fn notifications_clear(app: tauri::AppHandle, state: State<'_, AppState>) {
    state.page_notifications.lock().unwrap().clear();
    state.wa_chats.lock().unwrap().clear();
    state
        .notif_save_gen
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    persist_notifications(&app);
}

#[tauri::command]
fn wa_chats_list(state: State<'_, AppState>) -> Vec<WaChat> {
    state.wa_chats.lock().unwrap().clone()
}

/// Klik chat WhatsApp tepat dari panel. Argumen di-encode JSON
/// oleh serde, bukan interpolasi string mentah ke kode JS.
#[tauri::command]
fn open_wa_chat(app: tauri::AppHandle, id: String, name: String, preview: String) -> Result<(), String> {
    if !valid_id(&id) { return Err("id layanan tidak valid".into()); }
    let wv = app.get_webview(&label_for(&id)).ok_or("layanan WhatsApp belum hidup")?;
    let name_json = serde_json::to_string(&name.chars().take(120).collect::<String>()).unwrap_or_else(|_| "\"\"".into());
    let preview_json = serde_json::to_string(&preview.chars().take(240).collect::<String>()).unwrap_or_else(|_| "\"\"".into());
    let script = format!("window.__lokanaOpenWaChat && window.__lokanaOpenWaChat({name_json}, {preview_json});");
    wv.eval(&script).map_err(|e| e.to_string())
}

/// Balas chat WhatsApp dari panel notifikasi (v0.3.20).
/// Hanya dipanggil UI sesudah pengguna menulis draft dan
/// mengonfirmasi dialog kirim; tidak ada auto-send. Rust
/// menolak saat aplikasi terkunci atau policy notifikasi
/// layanan = deny. Isi pesan tidak di-log dan tidak
/// dipersist; argumen di-encode JSON oleh serde.
#[tauri::command]
fn reply_wa_chat(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: String,
    preview: String,
    text: String,
    nonce: String,
) -> Result<(), String> {
    if !valid_id(&id) { return Err("id layanan tidak valid".into()); }
    if *state.app_locked.lock().unwrap() { return Err("aplikasi terkunci".into()); }
    {
        let policy = state.notif_policy.lock().unwrap();
        if matches!(policy.get(&id).map(String::as_str), Some("deny")) {
            return Err("notifikasi layanan ini dimatikan".into());
        }
    }
    if text.chars().count() > 2000 { return Err("balasan lebih dari 2000 karakter".into()); }
    if text.trim().is_empty() { return Err("pesan kosong".into()); }
    let wv = app.get_webview(&label_for(&id)).ok_or("layanan WhatsApp belum hidup")?;
    if let Ok(url) = wv.url() {
        if url.host_str() != Some("web.whatsapp.com") {
            return Err("layanan ini bukan WhatsApp Web".into());
        }
    }
    let enc = |v: &str, n: usize| {
        serde_json::to_string(&v.chars().take(n).collect::<String>())
            .unwrap_or_else(|_| "\"\"".into())
    };
    let script = format!(
        "window.__lokanaReplyWaChat && window.__lokanaReplyWaChat({}, {}, {}, {});",
        enc(&name, 120), enc(&preview, 240), enc(&text, 2000), enc(&nonce, 80)
    );
    wv.eval(&script).map_err(|e| e.to_string())
}

/// Forget a service's per-webview bridge state (its webview
/// is gone): the registration mark and the contact record go
/// with it, so liveness never describes a dead webview as
/// connected, and a re-created webview starts from a clean
/// slate (its fresh attach marks the label again).
fn clear_bridge_state(state: &AppState, id: &str) {
    state.bridge_attached.lock().unwrap().remove(&label_for(id));
    state.bridge_contacts.lock().unwrap().remove(id);
}

/// Create a pinned service's webview at startup, parked off-screen
/// (not hidden — see park_webview), so its notifications work from
/// boot. Async for the same WebView2 reason as switch_service.
#[tauri::command]
async fn start_service_hidden(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    url: String,
) -> Result<(), String> {
    // Lifecycle serialization (v0.16.3): see AppState.lifecycle.
    let _lifecycle = state.lifecycle.lock().unwrap();
    if !valid_id(&id) {
        return Err("invalid service id".into());
    }
    if !valid_url(&url) {
        return Err("invalid service url".into());
    }
    let label = label_for(&id);
    if app.get_webview(&label).is_some() {
        return Ok(());
    }
    let window = state
        .main_window
        .lock()
        .unwrap()
        .clone()
        .ok_or("main window missing")?;
    create_service_webview(&app, &state, &window, &id, &url, InitialRole::Parked)?;
    if let Some(wv) = app.get_webview(&label) {
        park_webview(&wv);
    }
    // Same MRU discipline as switch_service (v0.16.3): newest
    // at the front. The old push() put a just-started service
    // at the LRU tail, making the newest service the first
    // eviction victim.
    {
        let mut mru = state.alive_mru.lock().unwrap();
        mru.retain(|l| l != &label);
        mru.insert(0, label.clone());
    }
    // Hidden starts count toward the "Hidup bareng" limit too
    // (v0.16.3): starting a whole group (or the pinned set at
    // boot) used to leave every member alive until the next
    // switch trimmed the set — a limit of 1 with a 6-service
    // group meant 6 live webviews and their RAM in between.
    // Pinned services, split panes and downloading services
    // stay exempt inside evict_down_to, as with a switch.
    evict_over_limit(&app, &state);
    // Keep the layout authoritative: if split view is on and this
    // service is one of the panes, it belongs in its pane, not in
    // the park.
    layout_services(&app, &state, &window);
    Ok(())
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Graceful shutdown: close every service webview (and the link
/// popup) first so WebView2 gets a chance to flush its on-disk
/// profiles, wait a moment, then exit. Without this the process
/// dies wherever it happens to be — worst case Windows kills it at
/// shutdown while the window is only hidden in the tray — and a
/// half-written profile is left behind. WhatsApp's session lives
/// across several stores, so the mixed old/new state a hard kill
/// leaves behind makes it reject the session on the next run and
/// demand a fresh QR scan.
fn begin_graceful_shutdown(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    if state
        .shutting_down
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    // Exit normal: window tab Excel dipulihkan normal dulu
    // (tab hidden tidak yatim memegang lock sesudah Lokana
    // mati; veto PR #27 blocker 7).
    workspace::restore_workbook_windows_on_exit(app);
    for wv in app.webviews().values() {
        if wv.label().starts_with("service-") || wv.label() == POPUP_LABEL || wv.label() == MUSE_LOGIN_LABEL {
            let _ = wv.close();
        }
    }
    // Give WebView2 a window to flush the profiles it just closed
    // before the process goes away; ~1.2 s still fits inside the
    // grace Windows grants apps while the machine shuts down.
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1200));
        handle.exit(0);
    });
}

/// System tray icon: left-click brings the window back, the menu
/// offers Buka/Keluar. Quitting only happens from that menu —
/// closing the window hides it instead (see on_window_event).
/// The tray menu, rebuilt whenever the Mode Senyap state
/// flips so the check mark always shows the effective state
/// the UI last pushed (see set_global_mute). The menu events
/// are handled by the tray icon's on_menu_event regardless of
/// which menu instance is attached, so replacing the menu
/// does not disturb the handler.
fn make_tray_menu(
    app: &tauri::AppHandle,
    muted: bool,
    lock_configured: bool,
) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{CheckMenuItem, MenuBuilder, MenuItem};
    let open_item = MenuItem::with_id(app, "tray-open", "Buka Sodium", true, None::<&str>)?;
    let mute_item = CheckMenuItem::with_id(
        app,
        "tray-mute",
        "Mode Senyap",
        true,
        muted,
        None::<&str>,
    )?;
    // App lock (v0.15.0): enabled only while a PIN exists —
    // a lock item that does nothing would be a dead control.
    // The click is forwarded to the UI as an event, exactly
    // like tray-mute: the UI owns the locking itself.
    let lock_item = MenuItem::with_id(
        app,
        "tray-lock",
        "Kunci Sodium",
        lock_configured,
        None::<&str>,
    )?;
    // "Bebaskan RAM" (v0.18.0): forwarded to the UI as an event,
    // exactly like tray-mute — the UI owns the action and its
    // toast (see the "free-ram" event).
    let free_ram_item = MenuItem::with_id(app, "tray-free-ram", "Bebaskan RAM", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "tray-quit", "Keluar", true, None::<&str>)?;
    MenuBuilder::new(app)
        .item(&open_item)
        .item(&mute_item)
        .item(&lock_item)
        .item(&free_ram_item)
        .separator()
        .item(&quit_item)
        .build()
}

fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let menu = make_tray_menu(app, false, false)?;
    let mut builder = TrayIconBuilder::with_id("main-tray")
        .tooltip("Lokana")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "tray-open" => show_main_window(app),
            // Mode Senyap from the tray is a plain until-off
            // toggle. The mute model (durations, schedule,
            // persistence) lives in the UI, so the click is
            // forwarded there as an event; the UI flips its
            // manual state and pushes the new effective bool
            // back through set_global_mute, which rebuilds
            // this menu with the authoritative check mark.
            "tray-mute" => {
                let _ = app.emit_to(UI_LABEL, "mute-toggle", ());
            }
            // App lock (v0.15.0): forwarded to the UI, which
            // owns the lock screen; see the "lock-app" event.
            "tray-lock" => {
                let _ = app.emit_to(UI_LABEL, "lock-app", ());
            }
            // "Bebaskan RAM" (v0.18.0): forwarded to the UI,
            // which runs free_ram and shows the toast.
            "tray-free-ram" => {
                let _ = app.emit_to(UI_LABEL, "free-ram", ());
            }
            "tray-quit" => begin_graceful_shutdown(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Switch to a service. Over the "Hidup bareng" limit, the
/// least-recently-used non-pinned webview is destroyed (sessions
/// survive in its on-disk profile). Async on purpose: creating a
/// webview from a sync command can deadlock on Windows.
#[tauri::command]
async fn switch_service(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    url: String,
) -> Result<(), String> {
    // Lifecycle serialization (v0.16.3): see AppState.lifecycle.
    let _lifecycle = state.lifecycle.lock().unwrap();
    if !valid_id(&id) {
        return Err("invalid service id".into());
    }
    if !valid_url(&url) {
        return Err("invalid service url".into());
    }
    let label = label_for(&id);
    // Pindah layanan saat fullscreen: keluar dulu supaya
    // pane tujuan tidak tampil di bawah video / jendela
    // tidak nyangkut fullscreen.
    if state.fullscreen_labels.lock().unwrap().iter().any(|l| l != &label) {
        exit_fullscreen_now(&app);
    }
    let window = state
        .main_window
        .lock()
        .unwrap()
        .clone()
        .ok_or("main window missing")?;

    if app.get_webview(&label).is_none() {
        // Make room first: creating first and evicting after would
        // peak at limit+1 webviews (and their RAM) for a moment.
        if !state.pinned.lock().unwrap().contains(&id) {
            let max = *state.max_alive.lock().unwrap();
            if max > 0 {
                evict_down_to(&app, &state, max - 1);
            }
        }
        create_service_webview(&app, &state, &window, &id, &url, InitialRole::Main)?;
    }

    // Apply this service's own zoom level to the (possibly just created)
    // webview.
    if let Some(wv) = app.get_webview(&label) {
        let z = state.zoom.lock().unwrap().get(&id).copied().unwrap_or(1.0);
        let _ = wv.set_zoom(z);
    }

    // Bridge attach insurance (v0.10.1): if this webview's
    // handler registration failed silently at creation time,
    // retry it now instead of leaving the bridge dead.
    ensure_bridge_attached(&app, &state, &id);

    // Native webviews stack with the newest on top, so only the
    // target may sit in the service area; the layout pass puts it
    // there (full area, or the main pane in split view), keeps a
    // split companion in its pane, and parks the rest off-screen
    // (not hidden — see park_webview) so their pages keep running
    // unthrottled.
    // v0.3.19-2: pindah ke layanan = pane harus tampil. Parkir
    // modal/Excel (services_parked) yang tertinggal membuat WA
    // aktif tapi blank off-screen; bersihkan di sini sebagai
    // sumber kebenaran terakhir, apa pun jalur UI-nya.
    *state.services_parked.lock().unwrap() = false;
    *state.active.lock().unwrap() = Some(label.clone());
    touch_last_used(&state, &label);
    if let Some(wv) = app.get_webview(&label) {
        set_webview_memory_low(&wv, false);
    }
    layout_services(&app, &state, &window);
    if let Some(wv) = app.get_webview(&label) {
        let _ = wv.set_focus();
    }

    {
        let mut mru = state.alive_mru.lock().unwrap();
        mru.retain(|l| l != &label);
        mru.insert(0, label.clone());
    }

    evict_over_limit(&app, &state);
    Ok(())
}

/// Hand OS keyboard focus back to the active service webview
/// (v0.16.7). The UI calls this when the quick switcher is
/// dismissed without a choice (Escape / outside click): while
/// the palette is up the UI webview holds the focus, and DOM
/// focus alone cannot hand it across native webview controls.
/// No active service (welcome screen) is a successful no-op.
#[tauri::command]
fn focus_active_service(app: tauri::AppHandle, state: State<'_, AppState>) {
    let label = state.active.lock().unwrap().clone();
    if let Some(label) = label {
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.set_focus();
        }
    }
}

/// Destroy least-recently-used non-pinned webviews while more of
/// them are alive than the user's "Hidup bareng" limit. Called after
/// every switch and immediately when the limit itself changes, so
/// lowering the limit takes effect at once instead of on the next
/// switch.
fn evict_over_limit(app: &tauri::AppHandle, state: &AppState) {
    let max_alive = *state.max_alive.lock().unwrap();
    if max_alive == 0 {
        return;
    }
    evict_down_to(app, state, max_alive);
}

/// Destroy LRU non-pinned webviews until at most `target` remain.
fn evict_down_to(app: &tauri::AppHandle, state: &AppState, target: usize) {
    loop {
        let victim: Option<String> = {
            let mru = state.alive_mru.lock().unwrap();
            let pinned = state.pinned.lock().unwrap();
            // While split view is on, its two panes are exempt
            // exactly like pinned services: they neither count
            // towards the limit nor can be chosen as victims.
            let protected = split_protected_labels(state);
            // Services with a download in flight (v0.14.0) are
            // exempt the same way: a DownloadOperation dies
            // with its webview, so evicting its source would
            // silently kill the download mid-flight. (Sources
            // that are not services — "link-popup",
            // "lokana-update" — map to labels that never match
            // a service webview, so they exempt nothing.)
            let downloading: HashSet<String> = state
                .dl_ops
                .lock()
                .unwrap()
                .values()
                .map(|e| label_for(&e.source))
                .collect();
            let non_pinned: Vec<&String> = mru
                .iter()
                .filter(|l| {
                    !pinned.contains(id_from_label(l))
                        && !protected.contains(*l)
                        && !downloading.contains(*l)
                })
                .collect();
            if non_pinned.len() <= target {
                None
            } else {
                // Last non-pinned in MRU order = least recently used.
                non_pinned.last().map(|s| (*s).clone())
            }
        };
        match victim {
            Some(v) => {
                if let Some(wv) = app.get_webview(&v) {
                    let _ = wv.close();
                }
                // A destroyed webview has no live count: clear its
                // badge instead of leaving a stale number behind.
                let _ = app.emit_to(
                    UI_LABEL,
                    "unread-changed",
                    (id_from_label(&v).to_string(), 0usize),
                );
                // Same for its per-webview bridge state: a dead
                // webview must not stay marked as attached.
                clear_bridge_state(state, id_from_label(&v));
                // And its download-observer state (v0.14.0).
                // Eviction can no longer pick a downloading
                // service, so this is belt-and-braces today —
                // but a stale op must never outlive its webview.
                clear_download_state(app, state, &v, id_from_label(&v));
                // And its crash/nav watcher state (v0.18.3):
                // eviction duplicates destroy_webview's cleanup
                // instead of calling it, so the clear lives here
                // too — a crashed victim must not keep its rail
                // marker or recovery panel after eviction.
                clear_crash_state(app, state, id_from_label(&v));
                // (T7) The victim can be the active service or
                // the split companion: MRU order does not always
                // put the active service first
                // (split_set_companion inserts the companion at
                // the front; split_swap swaps the panes without
                // touching MRU), and split_exit leaves both
                // panes alive above the limit. A destroyed
                // webview must not stay in any layout slot —
                // forget_destroyed_webview clears MRU,
                // last_used, and active/companion/extra_panes,
                // and the UI is told when a visible slot died.
                let victim_id = id_from_label(&v).to_string();
                if forget_destroyed_webview(state, &v) {
                    let _ = app.emit_to(UI_LABEL, "service-evicted", victim_id);
                }
            }
            None => break,
        }
    }
}

/// Hide or show all alive service webviews for the lock
/// screen: native webviews layer above the UI, so they would
/// cover it. Hiding is not destroying; sessions stay alive.
/// Modal panels park the panes instead (set_services_parked,
/// v0.19.2); locking from under a modal clears that park, so
/// unlock restores the panes directly. While the link popup
/// is open, the services stay hidden behind it.
#[tauri::command]
fn set_services_visible(app: tauri::AppHandle, state: State<'_, AppState>, visible: bool) {
    if !visible {
        exit_fullscreen_now(&app);
        // Lock membatalkan balasan panel yang sedang jalan.
        for wv in app.webviews().values() {
            if wv.label().starts_with("service-") {
                let _ = wv.eval("window.__lokanaCancelWaReply && window.__lokanaCancelWaReply();");
            }
        }
    }
    *state.services_hidden.lock().unwrap() = !visible;
    if !visible {
        *state.services_parked.lock().unwrap() = false;
    }
    let link_open = *state.link_open.lock().unwrap();
    if !visible || link_open {
        for wv in app.webviews().values() {
            if wv.label().starts_with("service-") {
                let _ = wv.hide();
            } else if wv.label() == POPUP_LABEL {
                if visible && link_open {
                    let _ = wv.show();
                } else {
                    let _ = wv.hide();
                }
            }
        }
        return;
    }
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
    if let Some(wv) = app.get_webview(POPUP_LABEL) {
        let _ = wv.hide();
    }
}

/// Park or restore the service panes while a modal panel
/// owns the screen (v0.19.2). Parking moves the panes
/// off-screen still shown at their final size and leaves
/// background services parked shown untouched, replacing
/// the old hide-everything cycle whose show painted a black
/// first frame and reflowed the page in front of the user.
/// The drawer flag is frozen by the UI for the whole modal,
/// so geometry cannot change under it; a strip change the
/// modal itself caused is synced while still parked, before
/// this restore moves the panes back. The link popup keeps
/// hiding like before: it is hidden while a modal is up and
/// restored only if it is still open when the modal closes.
/// The lock screen never parks; it hides (set_services_visible).
#[tauri::command]
fn set_services_parked(app: tauri::AppHandle, state: State<'_, AppState>, parked: bool) {
    if parked { exit_fullscreen_now(&app); }
    *state.services_parked.lock().unwrap() = parked;
    if parked {
        if let Some(wv) = app.get_webview(MUSE_LOGIN_LABEL) { let _ = wv.hide(); }
        if let Some(wv) = app.get_webview(POPUP_LABEL) {
            let _ = wv.hide();
        }
    }
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
    if !parked {
        if let Some(wv) = app.get_webview(POPUP_LABEL) {
            if *state.link_open.lock().unwrap() {
                let _ = wv.show();
            } else {
                let _ = wv.hide();
            }
        }
    }
}

/// Take or free the right-side drawer strip (v0.11.1 as
/// set_inbox_open for the notification drawer; generalized
/// to set_drawer_open in v0.14.0 for the downloads drawer;
/// the pinned notification panel shares the strip since
/// v0.19.0). Unlike the modal panels, a drawer does NOT hide
/// the services: the flag is all the layout pass needs — it
/// shrinks the active service by the drawer width (push),
/// and in split mode both panes share what remains. The UI's
/// drawer state machine calls this whenever the strip is
/// taken or freed, and once with `false` at startup, so the
/// flag can never outlive a drawer.
/// Hide or show the UI sidebar entirely (topbar toggle / Ctrl+B,
/// persisted by the UI in lokana.sidebarHidden and pushed here at
/// boot and on every toggle). One layout pass refits every pane:
/// single service, split/grid panes (their rects derive from
/// service_bounds), parked sizes and the link popup all widen or
/// narrow by exactly the sidebar width. The Excel embed follows
/// through the UI's xlEmbedSync hide_sidebar flag, same geometry.
#[tauri::command]
fn set_sidebar_hidden(app: tauri::AppHandle, state: State<'_, AppState>, hidden: bool) {
    SIDEBAR_HIDDEN.store(hidden, std::sync::atomic::Ordering::SeqCst);
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
}

#[tauri::command]
fn set_wa_excel_split(app: tauri::AppHandle, state: State<'_, AppState>, on: bool) {
    WA_EXCEL_SPLIT.store(on, std::sync::atomic::Ordering::SeqCst);
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
}

#[tauri::command]
fn set_drawer_open(app: tauri::AppHandle, state: State<'_, AppState>, open: bool, width: Option<f64>) {
    if let Some(w) = width {
        if w.is_finite() && w > 0.0 {
            DRAWER_W_PX.store(w.clamp(300.0, 560.0) as u32, std::sync::atomic::Ordering::SeqCst);
        }
    }
    *state.drawer_open.lock().unwrap() = open;
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
}

/// Open the link popup over the active service, or navigate it if it is
/// already open. The active service webview is hidden while the popup is
/// open: the UI's link bar sits in the strip above the popup and would
/// otherwise be covered by the (native) service webview.
/// Async for the same WebView2 reason as switch_service.
#[tauri::command]
async fn open_link_popup(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    url: String,
    source: Option<String>,
) -> Result<(), String> {
    if !valid_url(&url) {
        return Err("invalid url".into());
    }
    let window = state
        .main_window
        .lock()
        .unwrap()
        .clone()
        .ok_or("main window missing")?;
    let parsed = tauri::Url::parse(&url).map_err(|e| e.to_string())?;
    *state.link_open.lock().unwrap() = true;
    // The popup is wanted again (v0.16.1): any deferred
    // close standing from a download still running in it
    // is cancelled — the webview stays in use.
    state
        .popup_close_deferred
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let active = state.active.lock().unwrap().clone();
    if let Some(active_label) = &active {
        if let Some(wv) = app.get_webview(active_label) {
            let _ = wv.hide();
        }
    }
    // In split view the companion pane would cover the popup's
    // right half the same way, so it hides too.
    let companion = state.companion.lock().unwrap().clone();
    if let Some(comp_label) = &companion {
        if let Some(wv) = app.get_webview(comp_label) {
            let _ = wv.hide();
        }
    }
    if let Some(wv) = app.get_webview(POPUP_LABEL) {
        // Re-navigation of the live popup (v0.19.1): fresh
        // initial load state under the same incarnation, so
        // its bar covers this wait too.
        let incarnation = restart_load_state(&app, &state, POPUP_LABEL, &url);
        attach_popup_watchers(&app, &wv, incarnation);
        let _ = wv.navigate(parsed);
        let (pos, size) = popup_bounds(&window, *state.drawer_open.lock().unwrap());
        set_bounds_logical(&wv, pos, size);
        let _ = wv.show();
    } else {
        // The popup shares the profile of the service the link
        // came from (v0.18.2): its own empty profile asked for a
        // fresh login on every site. A source that is not a live
        // service (a link clicked inside the popup itself) falls
        // back to the active service; with no active service the
        // popup keeps its own folder.
        let profile_id = source
            .filter(|s| app.get_webview(&label_for(s)).is_some())
            .or_else(|| {
                state
                    .active
                    .lock()
                    .unwrap()
                    .clone()
                    .map(|label| id_from_label(&label).to_string())
            });
        let data_dir = app
            .path()
            .app_data_dir()
            .map_err(|e| e.to_string())?
            .join("profiles")
            .join(profile_id.as_deref().unwrap_or("link-popup"));
        std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
        let app_for_links = app.clone();
        let mut popup_incarnation_slot =
            std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let builder = WebviewBuilder::new(POPUP_LABEL, WebviewUrl::External(parsed))
            .data_directory(data_dir)
            .disable_drag_drop_handler()
            // Same loading-bar safety net as services
            // (v0.19.1): only lifts/closes the id-less
            // initial state.
            .on_page_load({
                let app_for_load = app.clone();
                let incarnation_slot = std::sync::Arc::new(
                    std::sync::atomic::AtomicU64::new(0),
                );
                popup_incarnation_slot = incarnation_slot.clone();
                move |_wv, payload| {
                    let incarnation =
                        incarnation_slot.load(std::sync::atomic::Ordering::SeqCst);
                    if incarnation == 0 {
                        return;
                    }
                    let event = match payload.event() {
                        PageLoadEvent::Started => LoadEvent::PageStarted,
                        PageLoadEvent::Finished => LoadEvent::PageFinished,
                    };
                    apply_load_event(&app_for_load, POPUP_LABEL, incarnation, event);
                }
            })
            .on_new_window(move |u, _features| {
                let _ = app_for_links.emit_to(UI_LABEL, "link-clicked", ("link-popup", u.to_string()));
                NewWindowResponse::Deny
            })
            .on_download(make_download_handler(
                app.clone(),
                state.download_dir.clone(),
                "link-popup".to_string(),
            ));
        let (pos, size) = popup_bounds(&window, *state.drawer_open.lock().unwrap());
        // Initial load state before add_child (v0.19.1),
        // like services: the first NavigationStarting may
        // fire before the watchers attach.
        let incarnation = begin_load_state(&app, &state, POPUP_LABEL, &url);
        popup_incarnation_slot
            .store(incarnation, std::sync::atomic::Ordering::SeqCst);
        let wv = match window.add_child(builder, pos, size) {
            Ok(wv) => wv,
            Err(e) => {
                clear_load_state(&app, &state, POPUP_LABEL, Some(incarnation));
                return Err(e.to_string());
            }
        };
        attach_popup_watchers(&app, &wv, incarnation);
        // Download observer (v0.14.0), same as the services.
        attach_download_observer(&app, &wv, "link-popup", Some(incarnation));
    }
    Ok(())
}


/// v0.3.8: Login Muse gaya ekstensi di SIDE-PANEL kanan.
/// Modal tengah + tombol Selesai/Tutup v0.3.3 dihapus: webview
/// muse.ai resmi ditempatkan persis di badan panel Muse
/// (rect dari UI), profil persisten profiles/muse-login sehingga
/// sesi tetap login antar-restart. Auto-tutup: on_navigation
/// mencatat kunjungan halaman auth/login, lalu navigasi kembali
/// ke muse.ai non-auth = login selesai -> event muse-login-done
/// ke UI; v0.3.10 webview TIDAK ditutup — panel jadi chat
/// Muse persisten (profil profiles/muse-login).
/// Tanpa capability IPC untuk label ini (capabilities hanya
/// "main"); password tidak dibaca/disimpan, login resmi langsung
/// ke Meta, tanpa bypass.
const MUSE_LOGIN_LABEL: &str = "muse-login";
static MUSE_LOGIN_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[derive(serde::Deserialize)]
struct MuseLoginRect { x: f64, y: f64, w: f64, h: f64 }
fn muse_login_bounds(r: &MuseLoginRect) -> (LogicalPosition<f64>, LogicalSize<f64>) {
    // Panel drag minimum 260px: badan login ~232px, jadi floor
    // lama 320px meluber keluar panel. Floor 200x320 saja.
    (LogicalPosition::new(r.x.max(0.0), r.y.max(0.0)),
     LogicalSize::new(r.w.max(50.0), r.h.max(50.0)))
}
/// True bila URL adalah halaman auth/login (alur masuk Meta).
fn muse_login_is_auth_url(url: &tauri::Url) -> bool {
    let host = url.host_str().unwrap_or("");
    let path = url.path().to_ascii_lowercase();
    host.contains("facebook.com")
        || host.contains("meta.com") && path.contains("auth")
        || path.contains("login")
        || path.contains("signin")
        || path.contains("sign-in")
        || path.contains("oauth")
        || path.contains("/auth")
}
/// Login selesai: pernah ke halaman auth, kini kembali ke
/// muse.ai halaman non-auth (chat/home). Navigasi awal ke
/// muse.ai sebelum auth BUKAN selesai (sesi lama tetap bisa
/// ditutup manual dari panel).
fn muse_login_is_done(visited_auth: bool, url: &tauri::Url) -> bool {
    visited_auth
        && url.host_str() == Some("muse.ai")
        && !muse_login_is_auth_url(url)
}
#[tauri::command]
async fn open_muse_login(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    rect: MuseLoginRect,
) -> Result<String, String> {
    let window = state.main_window.lock().unwrap().clone()
        .ok_or("Jendela utama Lokana tidak ditemukan.")?;
    let url = tauri::Url::parse("https://muse.ai/").map_err(|e| e.to_string())?;
    let (pos, size) = muse_login_bounds(&rect);
    MUSE_LOGIN_OPEN.store(true, std::sync::atomic::Ordering::SeqCst);
    if let Some(wv) = app.get_webview(MUSE_LOGIN_LABEL) {
        // Sudah ada: tampilkan apa adanya TANPA navigate ulang,
        // supaya chat/scroll/sesi tidak reload (login persisten).
        set_bounds_logical(&wv, pos, size);
        let _ = wv.show();
        wv.set_focus().map_err(|e| format!("Login Muse gagal difokuskan: {e}"))?;
        return Ok("Login langsung ke Meta di panel ini; setelah berhasil panel ini jadi chat Muse.".into());
    }
    // Profil persisten: sesi login tersimpan antar-restart.
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?
        .join("profiles").join("muse-login");
    std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
    let app_for_links = app.clone();
    let app_for_nav = app.clone();
    let visited_auth = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let builder = WebviewBuilder::new(MUSE_LOGIN_LABEL, WebviewUrl::External(url))
        .data_directory(data_dir)
        .disable_drag_drop_handler()
        // window.open/target=_blank dari alur login tetap di dalam
        // panel yang sama, bukan jendela terpisah.
        .on_new_window(move |u, _features| {
            if let Some(wv) = app_for_links.get_webview(MUSE_LOGIN_LABEL) {
                let _ = wv.navigate(u);
            }
            NewWindowResponse::Deny
        })
        .on_navigation(move |u| {
            use std::sync::atomic::Ordering;
            if muse_login_is_auth_url(u) {
                visited_auth.store(true, Ordering::SeqCst);
            } else if muse_login_is_done(visited_auth.load(Ordering::SeqCst), u) {
                visited_auth.store(false, Ordering::SeqCst);
                let _ = app_for_nav.emit_to(UI_LABEL, "muse-login-done", ());
            }
            true
        })
        .on_page_load({
            let app_for_load = app.clone();
            move |_wv, payload| {
                if payload.event() == PageLoadEvent::Finished {
                    let u = payload.url();
                    if muse_login_is_auth_url(u) {
                        let _ = app_for_load.emit_to(UI_LABEL, "muse-login-needed", ());
                    } else if u.host_str() == Some("muse.ai") {
                        // Halaman muse.ai selesai dimuat tanpa
                        // redirect auth = sesi tersimpan masih hidup,
                        // walau flag UI hilang. Ini yang dulu hilang:
                        // done hanya sesudah kunjungan auth.
                        let _ = app_for_load.emit_to(UI_LABEL, "muse-login-done", ());
                    }
                }
            }
        });
    let wv = window.add_child(builder, pos, size)
        .map_err(|e| format!("Login Muse gagal dibuat: {e}"))?;
    let _ = wv.show();
    wv.set_focus().map_err(|e| format!("Login Muse gagal difokuskan: {e}"))?;
    Ok("Login langsung ke Meta di panel ini; setelah berhasil panel ini jadi chat Muse.".into())
}
#[tauri::command]
fn muse_login_resize(app: tauri::AppHandle, rect: MuseLoginRect) {
    // Resize basi tidak boleh menghidupkan webview yang sudah ditutup.
    if !MUSE_LOGIN_OPEN.load(std::sync::atomic::Ordering::SeqCst) { return; }
    if let Some(wv) = app.get_webview(MUSE_LOGIN_LABEL) {
        let (pos, size) = muse_login_bounds(&rect);
        set_bounds_logical(&wv, pos, size);
        let _ = wv.show();
    }
}
#[tauri::command]
fn close_muse_login(app: tauri::AppHandle) {
    // Sembunyikan, JANGAN hancurkan: webview + sesi + chat tetap
    // hidup, buka lagi langsung tampil tanpa login/reload ulang.
    // Profil persisten profiles/muse-login tetap sumber sesi
    // antar-restart; password tidak pernah dibaca/disimpan.
    MUSE_LOGIN_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
    if let Some(wv) = app.get_webview(MUSE_LOGIN_LABEL) {
        let _ = wv.hide();
    }
}

/// Close the link popup and bring the service layout back
/// (single mode or both split panes, via the layout pass).
///
/// A popup with a download in flight is NOT destroyed
/// (v0.16.1): the DownloadOperation dies with its webview —
/// the same fact that exempts a downloading service from
/// eviction — so destroying it here orphaned the download:
/// its handle was dropped by clear_download_state, no
/// terminal event could ever reach the UI, and the
/// drawer's row froze mid-download with Jeda / Batal
/// calling into nothing. Instead the popup is only hidden
/// and the close is deferred; settle_popup_close destroys
/// it once its last download leaves dl_ops.
#[tauri::command]
fn close_link_popup(app: tauri::AppHandle, state: State<'_, AppState>) {
    *state.link_open.lock().unwrap() = false;
    let popup_busy = state
        .dl_ops
        .lock()
        .unwrap()
        .values()
        .any(|e| e.source == "link-popup");
    if popup_busy {
        state
            .popup_close_deferred
            .store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(wv) = app.get_webview(POPUP_LABEL) {
            let _ = wv.hide();
        }
        if let Some(window) = state.main_window.lock().unwrap().clone() {
            layout_services(&app, &state, &window);
        }
        return;
    }
    if let Some(wv) = app.get_webview(POPUP_LABEL) {
        let _ = wv.close();
    }
    // The popup webview is destroyed: its download-observer
    // registration must not outlive it, or a re-opened popup
    // would never be observed again (v0.14.0).
    clear_download_state(&app, &state, POPUP_LABEL, "link-popup");
    clear_popup_load_state(&app, &state);
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
}

/// Open a link in the user's default browser (the link bar's escape
/// hatch). http/https only, passed as a single argument (no shell).
#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    let parsed = tauri::Url::parse(&url).map_err(|e| e.to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("only http/https links can be opened externally".into());
    }
    // Porting Fase 0: the opener differs per OS — Explorer on
    // Windows, `open` on macOS, `xdg-open` on Linux/other Unix.
    // The URL still goes as a single argument (no shell).
    #[cfg(target_os = "windows")]
    let opener = "explorer";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let opener = "xdg-open";
    crate::hidden_cmd::hidden_command(opener)
        .arg(parsed.as_str())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Launch a downloaded Sodium installer, then exit so the installer
/// can replace the running app. Only existing .exe files are
/// accepted; the path comes from the app's own download history,
/// never from free-form input.
#[tauri::command]
fn run_installer(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let p = std::path::PathBuf::from(&path);
    let is_exe = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("exe"))
        .unwrap_or(false);
    if !is_exe || !p.is_file() {
        return Err("installer file not found".into());
    }
    if let Some(window) = app.get_window("main") {
        save_window_state(&app, &window);
    }
    // Passive + restart: no wizard clicks, app reopens after.
    crate::hidden_cmd::hidden_command(&p)
        .args(["/P", "/R"])
        .spawn()
        .map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}

/// Destroy one service's webview and forget it (used when the user
/// deletes the service from the sidebar).
#[tauri::command]
async fn close_service(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    // Lifecycle serialization (v0.16.3): see AppState.lifecycle.
    let _lifecycle = state.lifecycle.lock().unwrap();
    let label = label_for(&id);
    if let Some(wv) = app.get_webview(&label) {
        let _ = wv.close();
    }
    let _ = app.emit_to(UI_LABEL, "unread-changed", (id.clone(), 0usize));
    clear_bridge_state(&state, &id);
    // The webview is gone, so its downloads die with it
    // (v0.14.0): drop their observer entries rather than
    // leaving Batal / Jeda / Lanjut aimed at a dead object.
    // The UI is told about each dropped entry (v0.16.1).
    clear_download_state(&app, &state, &label, &id);
    clear_crash_state(&app, &state, &id);
    // The remembered creation URL dies with the service
    // itself (v0.18.3) — destroy_webview keeps it, because
    // crash recovery recreates from it.
    state.service_urls.lock().unwrap().remove(&id);
    // A destroyed webview cannot stay in any layout slot
    // (active/companion/grid bottom panes), or recreating the
    // service later (re-add under the same id) would resurrect
    // it even though the UI already dropped the choice; MRU
    // and last_used go with it.
    forget_destroyed_webview(&state, &label);
    // The per-service settings die with the service (v0.16.3):
    // a service re-added later under the same id starts from
    // the same defaults as a brand-new one — no inherited
    // notification/media policy, no inherited pin — instead of
    // silently keeping this incarnation's entries, and the
    // maps stop growing for the app's whole lifetime. (Zoom is
    // re-pushed by the UI on every switchTo, so dropping it
    // here cannot strand a re-added service at a wrong zoom.)
    state.zoom.lock().unwrap().remove(&id);
    state.notif_policy.lock().unwrap().remove(&id);
    state.media_policy.lock().unwrap().remove(&id);
    state.pinned.lock().unwrap().remove(&id);
    // Delete the profile folder too: it holds cookies and session
    // tokens that must not outlive the service. WebView2 can keep
    // the files locked briefly after the webview closes, so a
    // failed first attempt retries in the background.
    if valid_id(&id) {
        if let Ok(dir) = app.path().app_data_dir() {
            let profile = dir.join("profiles").join(&id);
            if profile.exists() && std::fs::remove_dir_all(&profile).is_err() {
                // Capture this id's profile generation before
                // spawning the retry (v0.16.3): if the service
                // is created again while the retries are still
                // running — same catalog slug, same id, same
                // folder — create_service_webview bumps the
                // generation, and the retry must abandon its
                // loop rather than delete the NEW incarnation's
                // live session folder. The webview-existence
                // check is a second layer on top of the epoch.
                let gen_at_close = state
                    .profile_gen
                    .lock()
                    .unwrap()
                    .get(&id)
                    .copied()
                    .unwrap_or(0);
                let app_retry = app.clone();
                let id_retry = id.clone();
                std::thread::spawn(move || {
                    for _ in 0..5 {
                        std::thread::sleep(std::time::Duration::from_secs(2));
                        let retry_state = app_retry.state::<AppState>();
                        let gen_now = retry_state
                            .profile_gen
                            .lock()
                            .unwrap()
                            .get(&id_retry)
                            .copied()
                            .unwrap_or(0);
                        if gen_now != gen_at_close
                            || app_retry.get_webview(&label).is_some()
                        {
                            break;
                        }
                        if !profile.exists() || std::fs::remove_dir_all(&profile).is_ok() {
                            break;
                        }
                    }
                });
            }
        }
    }
    Ok(())
}

/// Destroy one service's webview and forget it, but KEEP its
/// profile folder (session survives). Used by config import, where
/// a removed or re-URLed service must stop running without losing
/// the login it may need again if the config is re-imported.
/// Shared with free_ram below; the caller holds the lifecycle
/// lock (v0.16.3), so this helper takes none.
fn destroy_webview(app: &tauri::AppHandle, state: &AppState, id: &str) {
    let label = label_for(id);
    if let Some(wv) = app.get_webview(&label) {
        // Tutup = berhenti total: pause semua media dulu agar
        // tidak ada audio latar (YouTube), baru hancurkan.
        let _ = wv.eval("document.querySelectorAll('video,audio').forEach(m=>{try{m.pause();m.removeAttribute('src');m.load()}catch(e){}})");
        let _ = wv.close();
    }
    let _ = app.emit_to(UI_LABEL, "unread-changed", (id.to_string(), 0usize));
    clear_bridge_state(state, id);
    // Same download-observer cleanup as close_service
    // (v0.14.0): the webview is gone, its downloads with it.
    clear_download_state(app, state, &label, id);
    // Crash/nav watcher state dies with the webview too
    // (v0.18.3); a marked service reports recovered so the
    // UI marker and panel clear with it.
    clear_crash_state(app, state, id);
    // Same slot cleanup as close_service: a destroyed webview
    // cannot stay the active service, the split companion, or
    // a grid bottom pane (disable / delete / import / idle
    // reaper all land here), and its MRU + last_used entries
    // die with it. A still-chosen pane (URL edit, import) is
    // re-pushed by the UI.
    forget_destroyed_webview(state, &label);
}

#[tauri::command]
async fn close_webview(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    // Lifecycle serialization (v0.16.3): see AppState.lifecycle.
    let _lifecycle = state.lifecycle.lock().unwrap();
    destroy_webview(&app, &state, &id);
    Ok(())
}

/// "Bebaskan RAM" (v0.18.0): destroy every alive service webview
/// except the active one, pinned ones, the split companion, and
/// services with a download in flight. The exemptions reuse the
/// eviction machine's own sets (split_protected_labels +
/// dl_ops), so the two paths cannot drift apart; the active
/// service is the one extra exemption, because eviction may
/// take it (see T7 in evict_down_to) while freeing RAM must
/// never blank the screen. Sessions survive: destroy_webview
/// keeps the profile folder, so a closed service re-opens in
/// 1-3 s when picked again. Returns how many were closed, so
/// the UI toast can say the honest number.
#[tauri::command]
async fn free_ram(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    // S28: async + lifecycle, like the five lifecycle commands —
    // a sync command runs on the main thread, and evicting from
    // there while a switch holds the lock would deadlock.
    let _lifecycle = state.lifecycle.lock().unwrap();
    let victims: Vec<String> = {
        let alive = state.alive_mru.lock().unwrap().clone();
        let pinned = state.pinned.lock().unwrap();
        // While split view is on, its two panes are exempt
        // exactly like pinned services (see evict_down_to).
        let protected = split_protected_labels(&state);
        // Services with a download in flight (v0.14.0) are
        // exempt the same way: a DownloadOperation dies
        // with its webview, so closing its source would
        // silently kill the download mid-flight.
        let downloading: HashSet<String> = state
            .dl_ops
            .lock()
            .unwrap()
            .values()
            .map(|e| label_for(&e.source))
            .collect();
        let active = state.active.lock().unwrap().clone();
        alive
            .into_iter()
            .filter(|l| {
                Some(l.as_str()) != active.as_deref()
                    && !pinned.contains(id_from_label(l))
                    && !protected.contains(l)
                    && !downloading.contains(l)
            })
            .collect()
    };
    let count = victims.len();
    for label in &victims {
        destroy_webview(&app, &state, id_from_label(label));
    }
    Ok(count)
}

#[tauri::command]
async fn set_pinned(app: tauri::AppHandle, state: State<'_, AppState>, id: String, pinned: bool) -> Result<(), String> {
    // S28: async + lifecycle, like the five lifecycle commands —
    // a sync command runs on the main thread, and evicting from
    // there while a switch holds the lock would deadlock.
    let _lifecycle = state.lifecycle.lock().unwrap();
    {
        let mut set = state.pinned.lock().unwrap();
        if pinned {
            set.insert(id);
        } else {
            set.remove(&id);
        }
    }
    // Unpinning can put the alive count over the limit; evict now
    // instead of waiting for the next switch.
    if !pinned {
        evict_over_limit(&app, &state);
    }
    Ok(())
}

/// Set how many non-pinned services may be alive at once. 0 = unlimited.
#[tauri::command]
async fn set_max_alive(app: tauri::AppHandle, state: State<'_, AppState>, max: usize) -> Result<(), String> {
    // S28: async + lifecycle, like the five lifecycle commands —
    // a sync command runs on the main thread, and evicting from
    // there while a switch holds the lock would deadlock.
    let _lifecycle = state.lifecycle.lock().unwrap();
    *state.max_alive.lock().unwrap() = max;
    evict_over_limit(&app, &state);
    Ok(())
}

/// Set the page zoom for one service (1.0 = 100%). Stored per service so
/// a newly created webview gets its own service's zoom, and applied at
/// once when that service's webview is already alive.
#[tauri::command]
fn set_service_zoom(app: tauri::AppHandle, state: State<'_, AppState>, id: String, scale: f64) {
    // S29: defence in depth — a wild scale from an import is
    // clamped here too, like split_set_ratio clamps its ratio.
    let scale = scale.clamp(0.5, 2.0);
    state.zoom.lock().unwrap().insert(id.clone(), scale);
    if let Some(wv) = app.get_webview(&label_for(&id)) {
        let _ = wv.set_zoom(scale);
    }
}

/// Set one service's notification permission policy: "allow"
/// (answer Allow), "default" (leave the request to WebView2) or
/// "deny". Unknown values fall back to "allow", the historical
/// behaviour. The service webview's permission handler reads this
/// map on every request, so the change also reaches webviews that
/// are already alive.
#[tauri::command]
fn set_service_notif(state: State<'_, AppState>, id: String, mode: String) {
    let mode = match mode.as_str() {
        "default" | "deny" => mode,
        _ => "allow".to_string(),
    };
    state.notif_policy.lock().unwrap().insert(id, mode);
}

/// Set one service's microphone/camera permission policy:
/// "allow" (answer Allow), "default" (leave the request to
/// WebView2) or "deny". Unknown values fall back to "allow",
/// mirroring set_service_notif. The service webview's permission
/// handler reads this map on every request, so the change also
/// reaches webviews that are already alive.
#[tauri::command]
fn set_service_media(state: State<'_, AppState>, id: String, mode: String) {
    let mode = match mode.as_str() {
        "default" | "deny" => mode,
        _ => "allow".to_string(),
    };
    state.media_policy.lock().unwrap().insert(id, mode);
}

/// Set the global Mode Senyap override (v0.13.0): while on,
/// the service webviews' permission handler answers Deny to
/// every notification request, ahead of the per-service
/// policies (which stay untouched underneath). The UI owns
/// the whole model — manual duration, the Jadwal Tenang
/// schedule, persistence — and pushes only the effective
/// bool: at startup, on every settings change, and on a
/// periodic re-evaluation tick so a schedule boundary or an
/// expiring duration lands on time. The permission handler
/// reads the flag on every request, so the change also
/// reaches webviews that are already alive (for their NEXT
/// request; a permission a page already holds is stored in
/// its WebView2 profile and cannot be revoked from here).
/// When the value actually flips, the tray menu is rebuilt
/// so its Mode Senyap check mark shows the new state.
#[tauri::command]
fn set_global_mute(app: tauri::AppHandle, state: State<'_, AppState>, muted: bool) {
    let flipped = {
        let mut flag = state.global_mute.lock().unwrap();
        let flipped = *flag != muted;
        *flag = muted;
        flipped
    };
    if flipped {
        refresh_tray_menu(&app, &state);
    }
}

/// Rebuild the tray menu from the current mute + lock state
/// (its two stateful items). Called whenever either flips.
fn refresh_tray_menu(app: &tauri::AppHandle, state: &AppState) {
    if let Some(tray) = app.tray_by_id("main-tray") {
        let muted = *state.global_mute.lock().unwrap();
        let lock_on = *state.lock_configured.lock().unwrap();
        if let Ok(menu) = make_tray_menu(app, muted, lock_on) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

/// Enter split view (v0.9.0): the active service becomes the
/// main (left) pane at the given ratio; a chosen companion takes
/// the right pane, otherwise the right side stays empty for the
/// UI's companion picker. The layout pass enforces the gate, so
/// entering while the gate fails simply changes nothing visible.
#[tauri::command]
fn split_enter(app: tauri::AppHandle, state: State<'_, AppState>, ratio: f64) {
    // R45: clamp like split_set_ratio — the stored value must
    // stay in range even for direct invokes.
    *state.split_ratio.lock().unwrap() = ratio.clamp(0.05, 0.95);
    *state.split_mode.lock().unwrap() = true;
    if *state.layout_mode.lock().unwrap() != 4 {
        *state.layout_mode.lock().unwrap() = 2;
    }
    *state.companion_picking.lock().unwrap() = false;
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
}

/// Leave split view: the companion is parked by the layout pass
/// (never closed — leaving split must not kill anything), and
/// the main pane takes the full content area again.
#[tauri::command]
async fn split_exit(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    // S28: async + lifecycle, like the five lifecycle commands —
    // a sync command runs on the main thread, and evicting from
    // there while a switch holds the lock would deadlock.
    let _lifecycle = state.lifecycle.lock().unwrap();
    *state.split_mode.lock().unwrap() = false;
    *state.layout_mode.lock().unwrap() = 1;
    *state.companion_picking.lock().unwrap() = false;
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
    // S2 (v0.17.2): leaving split can leave two webviews alive
    // above the "Hidup bareng" limit — evict back down to it,
    // like set_max_alive and unpin do.
    evict_over_limit(&app, &state);
    Ok(())
}

/// Choose (or clear, with None) the split companion. Creating the
/// companion's webview follows the same rules as a switch —
/// own profile folder, own zoom, permission handlers — except
/// eviction: while split is on the two panes are protected (see
/// split_protected_labels), so creating the companion may exceed
/// the "Hidup bareng" limit as a special case. Async for the
/// same WebView2 reason as switch_service.
#[tauri::command]
async fn split_set_companion(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: Option<String>,
    url: Option<String>,
) -> Result<(), String> {
    // Lifecycle serialization (v0.16.3): see AppState.lifecycle.
    let _lifecycle = state.lifecycle.lock().unwrap();
    let window = state
        .main_window
        .lock()
        .unwrap()
        .clone()
        .ok_or("main window missing")?;
    if let (Some(id), Some(url)) = (id, url) {
        if !valid_id(&id) {
            return Err("invalid service id".into());
        }
        if !valid_url(&url) {
            return Err("invalid service url".into());
        }
        let label = label_for(&id);
        if app.get_webview(&label).is_none() {
            create_service_webview(
                &app,
                &state,
                &window,
                &id,
                &url,
                InitialRole::Companion,
            )?;
        }
        // Same bridge attach insurance as switch_service
        // (v0.10.1): a companion webview that already existed
        // gets a registration retry if its first one failed.
        ensure_bridge_attached(&app, &state, &id);
        *state.companion.lock().unwrap() = Some(label.clone());
        let mut mru = state.alive_mru.lock().unwrap();
        mru.retain(|l| l != &label);
        mru.insert(0, label);
    } else {
        *state.companion.lock().unwrap() = None;
    }
    // Choosing (or clearing) the companion ends any replace
    // pick in progress: the new companion shows under its
    // header strip, not parked behind the picker.
    *state.companion_picking.lock().unwrap() = false;
    layout_services(&app, &state, &window);
    Ok(())
}

/// Enter or leave "replace companion" picking (v0.9.1): while
/// picking, the layout parks the current companion so the UI's
/// picker owns the right pane; leaving picking (the UI's Batal
/// / Esc, or a choice — which goes through split_set_companion
/// and resets the flag itself) restores it under its header
/// strip. Pure flag + relayout: nothing is created, closed or
/// destroyed here.
#[tauri::command]
fn split_set_picking(app: tauri::AppHandle, state: State<'_, AppState>, picking: bool) {
    *state.companion_picking.lock().unwrap() = picking;
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
}

/// Swap the two split panes: the companion becomes the main
/// service (Rust's active) and the main becomes the companion.
/// Both webviews already exist, so this is a pure relayout.
#[tauri::command]
fn split_swap(app: tauri::AppHandle, state: State<'_, AppState>) {
    *state.services_parked.lock().unwrap() = false;
    let active = state.active.lock().unwrap().clone();
    let companion = state.companion.lock().unwrap().clone();
    if let (Some(a), Some(c)) = (active, companion) {
        *state.active.lock().unwrap() = Some(c);
        *state.companion.lock().unwrap() = Some(a);
    }
    *state.companion_picking.lock().unwrap() = false;
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
}

/// Set the split ratio (divider keyboard control, double-click
/// reset). The stored value is the requested ratio; the layout
/// pass clamps it against the current content width.
#[tauri::command]
fn split_set_ratio(app: tauri::AppHandle, state: State<'_, AppState>, ratio: f64) {
    *state.split_ratio.lock().unwrap() = ratio.clamp(0.05, 0.95);
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
}

/// Whether the split double gate currently passes, recomputed
/// fresh (the UI also receives "split-gate" events on changes).
#[tauri::command]
fn split_gate(state: State<'_, AppState>) -> bool {
    match state.main_window.lock().unwrap().clone() {
        Some(w) => compute_split_gate(&w),
        None => false,
    }
}

/// Layout mode v0.1.2: 1 single, 2 split, 4 grid 2x2.
#[tauri::command]
fn layout_set_mode(app: tauri::AppHandle, state: State<'_, AppState>, mode: u8, ratio_x: f64, ratio_y: f64) {
    let mode = match mode { 2 => 2, 4 => 4, _ => 1 };
    *state.layout_mode.lock().unwrap() = mode;
    *state.split_mode.lock().unwrap() = mode >= 2;
    *state.split_ratio.lock().unwrap() = ratio_x.clamp(0.05, 0.95);
    *state.grid_ratio_y.lock().unwrap() = ratio_y.clamp(0.05, 0.95);
    *state.companion_picking.lock().unwrap() = false;
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
}

/// Choose/clear grid slot 2 or 3 (bottom panes). Slot 1 is the
/// existing companion command; slot 0 is the active service.
#[tauri::command]
async fn layout_set_pane(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    slot: usize,
    id: Option<String>,
    url: Option<String>,
) -> Result<(), String> {
    if !(2..=3).contains(&slot) {
        return Err("slot pane harus 2 atau 3".into());
    }
    let _lifecycle = state.lifecycle.lock().unwrap();
    let window = state.main_window.lock().unwrap().clone().ok_or("main window missing")?;
    if let (Some(id), Some(url)) = (id, url) {
        if !valid_id(&id) { return Err("invalid service id".into()); }
        if !valid_url(&url) { return Err("invalid service url".into()); }
        let label = label_for(&id);
        if app.get_webview(&label).is_none() {
            create_service_webview(&app, &state, &window, &id, &url, InitialRole::Companion)?;
        }
        ensure_bridge_attached(&app, &state, &id);
        state.extra_panes.lock().unwrap()[slot - 2] = Some(label.clone());
        let mut mru = state.alive_mru.lock().unwrap();
        mru.retain(|l| l != &label);
        mru.insert(0, label);
    } else {
        state.extra_panes.lock().unwrap()[slot - 2] = None;
    }
    layout_services(&app, &state, &window);
    Ok(())
}

#[tauri::command]
fn layout_set_ratios(app: tauri::AppHandle, state: State<'_, AppState>, ratio_x: f64, ratio_y: f64) {
    *state.split_ratio.lock().unwrap() = ratio_x.clamp(0.05, 0.95);
    *state.grid_ratio_y.lock().unwrap() = ratio_y.clamp(0.05, 0.95);
    if let Some(window) = state.main_window.lock().unwrap().clone() {
        layout_services(&app, &state, &window);
    }
}

#[derive(serde::Serialize)]
struct McpInfo {
    enabled: bool,
    token: String,
    command: String,
    config_json: String,
}

fn mcp_info_value(app: &tauri::AppHandle) -> Result<McpInfo, String> {
    let dir = workspace::data_dir_of(app).ok_or("app data dir tidak tersedia")?;
    let cfg = mcp::ensure_token(&dir)?;
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "lokana".into());
    let config = serde_json::json!({
        "mcpServers": {"lokana": {
            "command": exe,
            "args": ["--mcp-stdio"],
            "env": {"LOKANA_MCP_TOKEN": cfg.token}
        }}
    });
    Ok(McpInfo {
        enabled: cfg.enabled,
        token: cfg.token,
        command: format!("\"{exe}\" --mcp-stdio"),
        config_json: serde_json::to_string_pretty(&config).unwrap_or_default(),
    })
}

#[tauri::command]
fn mcp_info(app: tauri::AppHandle) -> Result<McpInfo, String> { mcp_info_value(&app) }

#[tauri::command]
fn mcp_set_enabled(app: tauri::AppHandle, enabled: bool) -> Result<McpInfo, String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    let mut cfg = mcp::ensure_token(&dir)?;
    cfg.enabled = enabled;
    mcp::save_config(&dir, &cfg)?;
    workspace::audit_at(&dir, "MCP", if enabled { "enable" } else { "disable" }, "", "ok");
    mcp_info_value(&app)
}

#[tauri::command]
fn mcp_consent_list(app: tauri::AppHandle) -> Result<Vec<mcp::ConsentRequest>, String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    let _ = mcp::cleanup_expired_consents(&dir);
    Ok(mcp::list_pending_consents(&dir))
}

#[tauri::command]
fn mcp_consent_decide(app: tauri::AppHandle, id: String, approve: bool) -> Result<(), String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    mcp::decide_consent(&dir, &id, approve)?;
    workspace::audit_at(&dir, "MCP", if approve { "consent_approve_gui" } else { "consent_deny_gui" }, &id, "ok");
    Ok(())
}

#[tauri::command]
fn ocr_status() -> serde_json::Value { ocr::ocr_status() }

#[tauri::command]
fn ocr_pick_and_read(language: Option<String>) -> Result<Option<serde_json::Value>, String> {
    let Some(path) = rfd::FileDialog::new()
        .set_title("Pilih gambar invoice/struk/screenshot untuk OCR lokal")
        .add_filter("Gambar", &["png", "jpg", "jpeg", "bmp"])
        .pick_file()
    else { return Ok(None) };
    let bytes = std::fs::read(&path).map_err(|e| format!("Gagal membaca gambar: {e}"))?;
    let result = ocr::ocr_image_bytes(&bytes, language.as_deref())?;
    let fields = ocr::extract_receipt_fields(&result.text);
    let mut value = serde_json::to_value(&result).map_err(|e| e.to_string())?;
    value["fields"] = fields;
    value["file_name"] = serde_json::json!(path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    Ok(Some(value))
}

// ---- AI parity (v0.3.17): consent+perintah executor GUI.
// Poll 1 detik (60 IPC/menit + baca disk tiap detik saat MCP
// aktif) DIHAPUS: watcher backend membandingkan signature
// metadata file (tanpa membaca isi) dan meng-emit event
// ai-poll-wake hanya bila berubah; frontend poll saat wake/
// ai-cmd/fokus + safety 30 detik. ai_poll sendiri meng-cache
// hasil per signature, jadi poll berulang tanpa perubahan
// tidak membaca isi file consent/antrean/config lagi.
fn ai_poll_cache() -> &'static std::sync::Mutex<
    Option<(String, std::time::Instant, serde_json::Value)>,
> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<Option<(String, std::time::Instant, serde_json::Value)>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}
fn ai_watcher_started() -> &'static std::sync::atomic::AtomicBool {
    static STARTED: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    &STARTED
}
/// Watcher signature: thread ringan, stat metadata 1x/detik
/// HANYA saat MCP aktif, emit wake hanya saat berubah.
/// Berhenti sendiri saat MCP dimatikan (dicek dari mtime
/// config lewat signature + baca config hanya saat berubah).
fn ai_ensure_watcher(app: &tauri::AppHandle, dir: &std::path::Path) {
    use std::sync::atomic::Ordering;
    if ai_watcher_started().swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let dir = dir.to_path_buf();
    std::thread::spawn(move || {
        let mut last = ai_control::poll_signature(&dir);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(1000));
            let sig = ai_control::poll_signature(&dir);
            if sig == last {
                continue;
            }
            last = sig;
            let _ = app.emit_to(UI_LABEL, "ai-poll-wake", ());
            if !mcp::load_config(&dir).enabled {
                ai_watcher_started().store(false, Ordering::SeqCst);
                break;
            }
        }
    });
}
#[tauri::command]
fn ai_poll(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    let stopped = ai_control::stop_active(&dir);
    if stopped {
        // Antrean lama tidak jalan: batalkan semua kecuali
        // context dengan hasil error STOP untuk waiter-nya.
        ai_control::purge_queue(&dir, true);
    }
    let sig = ai_control::poll_signature(&dir);
    if let Ok(cache) = ai_poll_cache().lock() {
        if let Some((cached_sig, at, value)) = cache.as_ref() {
            // TTL 30 detik: consent kedaluwarsa tetap
            // dibersihkan walau signature tidak berubah.
            if *cached_sig == sig && at.elapsed().as_secs() < 30 {
                // STOP tidak pernah dari cache: nilai segar
                // yang baru dibaca di atas menimpa field
                // stopped hasil cache.
                let mut value = value.clone();
                value["stopped"] = serde_json::json!(stopped);
                return Ok(value);
            }
        }
    }
    let _ = mcp::cleanup_expired_consents(&dir);
    let consent = serde_json::to_value(mcp::list_pending_consents(&dir))
        .unwrap_or(serde_json::json!([]));
    let commands = serde_json::to_value(ai_control::pending(&dir))
        .unwrap_or(serde_json::json!([]));
    let mcp_enabled = mcp::load_config(&dir).enabled;
    if mcp_enabled {
        ai_ensure_watcher(&app, &dir);
    }
    let value = serde_json::json!({
        "consent": consent,
        "commands": commands,
        "stopped": stopped,
        "mcp_enabled": mcp_enabled,
    });
    if let Ok(mut cache) = ai_poll_cache().lock() {
        *cache = Some((
            ai_control::poll_signature(&dir),
            std::time::Instant::now(),
            value.clone(),
        ));
    }
    Ok(value)
}

#[tauri::command]
fn ai_cmd_result(app: tauri::AppHandle, id: String, ok: bool, result: String) -> Result<(), String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    ai_control::write_result(&dir, &id, ok, &result)
}

/// Cek STOP segar langsung dari file backend, TANPA cache
/// ai_poll dan tanpa variabel GUI: executor memanggil ini
/// sebelum SETIAP perintah batch, jadi STOP yang dinyalakan
/// di tengah batch (UI/MCP/agent) membatalkan perintah
/// berikutnya, bukan menunggu poll/wake berikutnya. Antrean
/// lama sekalian di-purge (context disisakan).
#[tauri::command]
fn ai_stop_get(app: tauri::AppHandle) -> Result<bool, String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    let stopped = ai_control::stop_active(&dir);
    if stopped {
        ai_control::purge_queue(&dir, true);
    }
    Ok(stopped)
}

/// STOP/resume hanya dari UI manual (tool AI hanya bisa
/// menyalakan STOP lewat lokana_stop, tidak bisa resume).
#[tauri::command]
fn ai_stop_set(app: tauri::AppHandle, stopped: bool) -> Result<bool, String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    ai_control::set_stop(&dir, stopped, "ui-manual")?;
    if stopped {
        // Perintah yang sudah antre sebelum STOP dibatalkan
        // seketika (hasil error ke waiter), tidak dieksekusi
        // executor sesudahnya.
        ai_control::purge_queue(&dir, true);
    }
    ai_control::audit(&dir, "ui", if stopped { "lokana_stop" } else { "ai_resume_manual" },
        &serde_json::json!({}), "ok");
    Ok(stopped)
}

#[tauri::command]
fn ai_page(app: tauri::AppHandle, action: String, service_id: String,
           selector: Option<String>, text: Option<String>, url: Option<String>,
           replace: Option<bool>)
    -> Result<String, String> {
    // Executor GUI meneruskan baca/klik/ketik/navigasi/kirim
    // draft ke eval agent yang sama (izin layanan sama).
    // Konfirmasi sudah terjadi sebelum antrean (consent MCP
    // / ask_confirmation agent), jadi di sini tidak dobel.
    // Draft selalu replace=false dari executor: composer
    // berisi tidak pernah ditimpa diam-diam.
    agent::ai_page_action(&app, &action, &service_id,
        selector.as_deref(), text.as_deref(), url.as_deref(),
        replace.unwrap_or(false))
}

/// Draft terikat backend: executor mendaftarkan draft
/// sesudah teks masuk composer; consent MCP/agent membaca
/// tujuan+isi dari store ini; kirim memverifikasi ulang.
#[tauri::command]
fn ai_draft_register(app: tauri::AppHandle, id: String, service_id: String,
                     selector: String, send_selector: Option<String>,
                     text: String, target_label: String, target_url: String)
    -> Result<serde_json::Value, String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    let draft = ai_control::save_draft(&dir, &id, &service_id, &selector,
        send_selector.as_deref(), &text, &target_label, &target_url)?;
    Ok(serde_json::to_value(draft).unwrap_or(serde_json::json!({})))
}
#[tauri::command]
fn ai_draft_get(app: tauri::AppHandle, id: String)
    -> Result<Option<serde_json::Value>, String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    Ok(ai_control::get_draft(&dir, &id)
        .and_then(|d| serde_json::to_value(d).ok()))
}
#[tauri::command]
fn ai_draft_delete(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    ai_control::delete_draft(&dir, &id);
    Ok(())
}

#[tauri::command]
fn mcp_rotate_token(app: tauri::AppHandle) -> Result<McpInfo, String> {
    let dir = workspace::data_dir_of(&app).ok_or("app data dir tidak tersedia")?;
    let mut cfg = mcp::ensure_token(&dir)?;
    cfg.token = mcp::new_token();
    mcp::save_config(&dir, &cfg)?;
    workspace::audit_at(&dir, "MCP", "rotate_token", "", "ok");
    mcp_info_value(&app)
}

/// Whether the left mouse button is currently down, asked of
/// Windows directly. The divider drag session polls this because
/// Sodium's own UI cannot be trusted to see the release: during
/// the drag the cursor spends most of its time over the native
/// service webviews, which swallow the pointer events.
#[cfg(target_os = "windows")]
fn left_button_down() -> bool {
    extern "system" {
        fn GetAsyncKeyState(v_key: i32) -> i16;
    }
    const VK_LBUTTON: i32 = 0x01;
    (unsafe { GetAsyncKeyState(VK_LBUTTON) } as u16 & 0x8000) != 0
}

#[cfg(not(target_os = "windows"))]
fn left_button_down() -> bool {
    true
}

/// Begin a split-divider drag session. A background thread polls
/// the global cursor position (Window::cursor_position) roughly
/// every frame, turns it into a split ratio, stores it, relays
/// out (throttled by the poll rate itself) and reports it to the
/// UI as "split-ratio" so the divider strip and its
/// aria-valuenow follow. The session ends when the left button
/// comes up — wherever the cursor is by then — and the final
/// ratio goes out as "split-drag-end" for the UI to persist. A
/// naive pointer-capture drag in the UI would break the moment
/// the cursor crossed a native webview, which is most of the
/// drag. The 120 s cap is a safety net for a session whose
/// window vanished mid-drag.
#[tauri::command]
fn split_drag_start(app: tauri::AppHandle, state: State<'_, AppState>) {
    if state
        .split_dragging
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(16));
            let state = app.state::<AppState>();
            let stop = !state.split_dragging.load(std::sync::atomic::Ordering::SeqCst)
                || !left_button_down()
                || !*state.split_mode.lock().unwrap()
                || std::time::Instant::now() > deadline;
            if stop {
                state
                    .split_dragging
                    .store(false, std::sync::atomic::Ordering::SeqCst);
                let ratio = *state.split_ratio.lock().unwrap();
                let _ = app.emit_to(UI_LABEL, "split-drag-end", ratio);
                return;
            }
            let window = match state.main_window.lock().unwrap().clone() {
                Some(w) => w,
                None => continue,
            };
            let Ok(pos) = window.cursor_position() else {
                continue;
            };
            let scale = window.scale_factor().unwrap_or(1.0);
            if scale <= 0.0 {
                continue;
            }
            let size = logical_inner_size(&window);
            // A drawer occupying the right strip (v0.19.0)
            // comes off the split content width here exactly
            // as in layout_services, or dragging beside a
            // pinned panel would store a ratio measured
            // against the full width and the panes would jump
            // when the drawer closed.
            let drawer_w = if *state.drawer_open.lock().unwrap() {
                drawer_width(&window)
            } else {
                0.0
            };
            let content_w = size.width - sidebar_w() - drawer_w;
            if content_w <= DIVIDER_W + 2.0 {
                continue;
            }
            // cursor_position is relative to the window's client
            // area, in physical pixels: to logical content
            // coordinates, then to a (clamped) ratio.
            let x = pos.x / scale - sidebar_w();
            let ratio = clamp_split_ratio(x / (content_w - DIVIDER_W), content_w);
            let changed = {
                let mut r = state.split_ratio.lock().unwrap();
                let changed = (*r - ratio).abs() > 0.0005;
                if changed {
                    *r = ratio;
                }
                changed
            };
            if changed {
                layout_services(&app, &state, &window);
                let _ = app.emit_to(UI_LABEL, "split-ratio", ratio);
            }
        }
    });
}

#[tauri::command]
fn alive_services(state: State<'_, AppState>) -> Vec<String> {
    state.alive_mru.lock().unwrap().clone()
}

/// Reload the active service's page (a hung WhatsApp Web tab
/// otherwise needs a service round-trip to recover).
#[tauri::command]
fn reload_service(app: tauri::AppHandle, state: State<'_, AppState>) {
    let active = state.active.lock().unwrap().clone();
    if let Some(label) = active {
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.reload();
        }
    }
}

/// History back on the active service (v0.18.3), one level
/// below Tauri: CanGoBack/GoBack exist only on the
/// CoreWebView2. The button's disabled state comes from the
/// watchers' nav-state reports, so this never fires blind.
#[tauri::command]
fn service_go_back(app: tauri::AppHandle, state: State<'_, AppState>) {
    #[cfg(target_os = "windows")]
    {
        let active = state.active.lock().unwrap().clone();
        if let Some(label) = active {
            if let Some(wv) = app.get_webview(&label) {
                let _ = wv.with_webview(|platform| {
                    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
                    if let Ok(core) = unsafe { platform.controller().CoreWebView2() } {
                        let core: ICoreWebView2 = core;
                        let _ = unsafe { core.GoBack() };
                    }
                });
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, state);
    }
}

/// History forward on the active service (v0.18.3), the twin
/// of service_go_back.
#[tauri::command]
fn service_go_forward(app: tauri::AppHandle, state: State<'_, AppState>) {
    #[cfg(target_os = "windows")]
    {
        let active = state.active.lock().unwrap().clone();
        if let Some(label) = active {
            if let Some(wv) = app.get_webview(&label) {
                let _ = wv.with_webview(|platform| {
                    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
                    if let Ok(core) = unsafe { platform.controller().CoreWebView2() } {
                        let core: ICoreWebView2 = core;
                        let _ = unsafe { core.GoForward() };
                    }
                });
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, state);
    }
}

/// Ask for one service's fresh navigation state (v0.18.3):
/// the UI calls this after switching, because the page may
/// have moved while the service was parked. The answer rides
/// the same "nav-state" event the watchers emit; a missing
/// webview answers honestly disabled.
#[tauri::command]
fn service_nav_state(app: tauri::AppHandle, id: String) {
    #[cfg(target_os = "windows")]
    {
        let label = label_for(&id);
        match app.get_webview(&label) {
            Some(wv) => {
                let app2 = app.clone();
                let id2 = id.clone();
                let _ = wv.with_webview(move |platform| {
                    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
                    match unsafe { platform.controller().CoreWebView2() } {
                        Ok(core) => {
                            let core: ICoreWebView2 = core;
                            emit_nav_state(&app2, &id2, &core);
                        }
                        Err(_) => {
                            let _ = app2.emit_to(
                                UI_LABEL,
                                "nav-state",
                                (id2.clone(), false, false, String::new()),
                            );
                        }
                    }
                });
            }
            None => {
                let _ = app.emit_to(
                    UI_LABEL,
                    "nav-state",
                    (id.clone(), false, false, String::new()),
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app.emit_to(UI_LABEL, "nav-state", (id, false, false, String::new()));
    }
}

/// The webview's current URL (v0.18.3), the copy-address
/// fallback before any watcher report has landed.
#[tauri::command]
fn service_current_url(app: tauri::AppHandle, id: String) -> Option<String> {
    app.get_webview(&label_for(&id))
        .and_then(|wv| wv.url().ok())
        .map(|u| u.to_string())
}

/// Manual recovery from the crash panel (v0.18.3): reload
/// the service, recreating its webview from the remembered
/// URL when the browser process took it down entirely. The
/// automatic-recovery budget refills in full — the user
/// asked, so the next crash earns its one automatic try
/// again. `role` is the UI's current truth ("active" /
/// "companion") for restoring the slot a recreation clears.
#[tauri::command]
async fn reload_service_id(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    role: String,
) -> Result<(), String> {
    let _lifecycle = state.lifecycle.lock().unwrap();
    if !valid_id(&id) {
        return Err("invalid service id".into());
    }
    let label = label_for(&id);
    {
        let mut map = state.crash_state.lock().unwrap();
        let entry = map.entry(id.clone()).or_default();
        entry.auto_used = false;
        entry.unresponsive_count = 0;
        entry.unresponsive_marked = false;
        entry.last_recovery_ms = unix_ms();
    }
    let was_crashed = state.crashed.lock().unwrap().remove(&label);
    if let Some(wv) = app.get_webview(&label) {
        let _ = wv.reload();
    } else {
        recreate_service_webview(&app, &state, &id)?;
        // The recreation restored the slots it captured; the
        // UI's role wins when they disagree (the user may
        // have switched panes while the panel was up).
        if role == "active" {
            *state.active.lock().unwrap() = Some(label.clone());
        } else if role == "companion" {
            *state.companion.lock().unwrap() = Some(label.clone());
        }
        let mut mru = state.alive_mru.lock().unwrap();
        if !mru.contains(&label) {
            mru.insert(0, label.clone());
        }
    }
    if was_crashed {
        let _ = app.emit_to(UI_LABEL, "service-recovered", id.clone());
    }
    layout_now(&app, &state);
    Ok(())
}

/// "Tunggu" on the unresponsive panel (v0.18.3): the user
/// chooses to wait, so the mark clears and the page comes
/// back exactly as it was. If it is still hung, the repeat
/// ProcessFailed events re-mark it on their own.
#[tauri::command]
fn service_wait_recovery(app: tauri::AppHandle, state: State<'_, AppState>, id: String) {
    {
        let mut map = state.crash_state.lock().unwrap();
        if let Some(entry) = map.get_mut(&id) {
            entry.unresponsive_marked = false;
            entry.unresponsive_count = 0;
        }
    }
    if state.crashed.lock().unwrap().remove(&label_for(&id)) {
        let _ = app.emit_to(UI_LABEL, "service-recovered", id.clone());
    }
    layout_now(&app, &state);
}

/// Show a downloaded file selected in the file manager
/// (Explorer on Windows, Finder on macOS). On Linux there is
/// no portable "select this file" verb, so the containing
/// folder is opened with `xdg-open` instead (Fase 0).
#[tauri::command]
fn reveal_file(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        // S31: path as a separate argument — never interpolated
        // into one string, so a quote inside the path cannot
        // split the /select argument (opener-crate pattern).
        crate::hidden_cmd::hidden_command("explorer")
            .arg("/select,")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        crate::hidden_cmd::hidden_command("open")
            .arg("-R")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let target = std::path::Path::new(&path)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from(&path));
        crate::hidden_cmd::hidden_command("xdg-open")
            .arg(target)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Open a downloaded file with its default application
/// (v0.14.0), the Buka file button in the downloads drawer.
/// ShellExecuteW with the "open" verb is the canonical
/// Windows route — unlike `cmd /C start` it does not mangle
/// paths with spaces or quotes. Guarded like run_installer:
/// the file must exist, and the path only ever comes from
/// the drawer's own rows (live downloads and Sodium's own
/// history), never from free-form input.
#[tauri::command]
fn open_file(path: String) -> Result<(), String> {
    let p = std::path::PathBuf::from(&path);
    if !p.is_file() {
        return Err("file not found".into());
    }
    #[cfg(target_os = "windows")]
    {
        use windows::core::{w, PCWSTR};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let r = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW reports success as a value above 32.
        if (r.0 as isize) <= 32 {
            return Err("could not open file".into());
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        // `open` hands the file to its default application,
        // the macOS counterpart of the ShellExecuteW "open"
        // verb above (Fase 0).
        crate::hidden_cmd::hidden_command("open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        crate::hidden_cmd::hidden_command("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Replace the active YouTube adblock script (the UI downloaded a
/// newer one from the repo). Applies to service webviews created
/// after this call; alive ones keep the script they started with.
#[tauri::command]
fn set_adblock_script(state: State<'_, AppState>, script: String) -> Result<(), String> {
    // S6 (v0.17.2): the script is code injected into YouTube
    // webviews — refuse anything above 128 KB, so a compromised
    // or corrupted download cannot smuggle a large payload in.
    // The JS side already checks the SHA-256 of the download
    // against the hash pinned in main.js; this is the second gate.
    if script.len() > 128 * 1024 {
        return Err("adblock script too large".into());
    }
    *state.adblock_script.lock().unwrap() = script;
    Ok(())
}

/// Switch adblocking on/off. Network requests are checked live;
/// cosmetic filters and YouTube's page controller are updated in
/// existing service webviews when possible.
#[tauri::command]
fn set_adblock_enabled(app: tauri::AppHandle, state: State<'_, AppState>, enabled: bool) {
    *state.adblock_enabled.lock().unwrap() = enabled;
    let urls = state.service_urls.lock().unwrap().clone();
    for (id, url) in urls {
        let Ok(parsed) = tauri::Url::parse(&url) else { continue };
        let css = crate::adblock_engine::cosmetic_css(&url);
        let css_json = serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".into());
        let is_youtube = parsed.host_str().map(is_youtube_host).unwrap_or(false);
        let js = format!(
            "(function(){{var s=document.getElementById('lokana-network-adblock-style');if({enabled}){{if(!s){{s=document.createElement('style');s.id='lokana-network-adblock-style';(document.head||document.documentElement).appendChild(s);}}s.textContent={css_json};}}else if(s){{s.remove();}}if({is_youtube}){{if(typeof window.__lokanaSetYtAdblockEnabled==='function')window.__lokanaSetYtAdblockEnabled({enabled});}}}})();"
        );
        if let Some(webview) = app.get_webview(&label_for(&id)) {
            let _ = webview.eval(&js);
        }
    }
}

/// How many requests the Brave-engine adblock has blocked
/// this session (settings panel counter).
#[tauri::command]
fn adblock_blocked_count() -> u64 {
    crate::adblock_engine::blocked_count()
}

/// Read the durable settings file (config.json), if it exists.
/// The UI keeps its working copy in localStorage, which dies with
/// the webview profile data; this file survives that.
#[tauri::command]
fn load_config(app: tauri::AppHandle) -> Option<String> {
    let path = app.path().app_data_dir().ok()?.join("config.json");
    let text = std::fs::read_to_string(&path).ok()?;
    if serde_json::from_str::<serde_json::Value>(&text).is_err() {
        // Config mirror rusak: karantina supaya save berikut
        // tidak menimpa satu-satunya salinan (lock/secrets di
        // dalamnya) senyap; UI memakai salinan lokal sehat.
        crate::workspace::quarantine_corrupt(&path);
        return None;
    }
    Some(text)
}

/// Write the settings file atomically (temp file + rename), so a
/// crash mid-write cannot corrupt the only copy.
///
/// The app-lock credential (v0.15.0) lives in this same file
/// under the top-level "sodium.lock" key but is managed ONLY by
/// the lock commands — the UI's snapshot never contains it, so
/// without preservation every UI save would wipe the PIN. The
/// existing key is carried over verbatim; when the lock has
/// been disabled the key is absent from disk and nothing is
/// resurrected.
#[tauri::command]
fn save_config(app: tauri::AppHandle, data: String) -> Result<(), String> {
    // S27: serialize with write_lock_store — both write
    // config.json through the same .tmp file.
    // (E0716 fix: bind the state first so the guard's borrow
    // outlives the temporary `app.state::<AppState>()`.)
    let state = app.state::<AppState>();
    let _config_guard = state.config_lock.lock().unwrap();
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if let Ok(existing) = std::fs::read_to_string(dir.join("config.json")) {
        if serde_json::from_str::<serde_json::Value>(&existing).is_err() {
            crate::workspace::quarantine_corrupt(&dir.join("config.json"));
        }
    }
    let data = preserve_lock_key(&dir.join("config.json"), data);
    let tmp = dir.join("config.json.tmp");
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    { let dest = dir.join("config.json"); if dest.exists() { let _ = std::fs::remove_file(&dest); } std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?; }
    Ok(())
}

/// Carry the top-level "sodium.lock" entry of the on-disk
/// config over into an incoming UI snapshot that lacks it.
/// Any parse failure along the way leaves the incoming data
/// untouched (the pre-v0.15.0 behaviour).
fn preserve_lock_key(path: &std::path::Path, data: String) -> String {
    let Ok(mut incoming) = serde_json::from_str::<serde_json::Value>(&data) else {
        return data;
    };
    let Some(obj) = incoming.as_object_mut() else {
        return data;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return data;
    };
    let Ok(existing) = serde_json::from_str::<serde_json::Value>(&text) else {
        return data;
    };
    let mut changed = false;
    for key in ["lokana.lock", "lokana.agentSecrets", "sodium.lock", "sodium.agentSecrets"] {
        if !obj.contains_key(key) {
            if let Some(val) = existing.get(key) {
                obj.insert(key.to_string(), val.clone());
                changed = true;
            }
        }
    }
    if changed {
        if let Ok(out) = serde_json::to_string(&incoming) {
            return out;
        }
    }
    data
}

// ------------------------------------------------------------------
// App lock (v0.15.0) — Kunci Aplikasi PIN, Opsi B.
//
// The PIN is never stored and never hashed. Setting a PIN
// mints a random 32-byte token and DPAPI-encrypts it with the
// PIN as optional entropy; only the blob is kept, in this
// file's top-level "sodium.lock" key, managed ONLY by the
// commands below: the key never enters the UI's CFG_KEYS
// mirror (so it is never exported), imports ignore it, and
// save_config carries it over verbatim (see preserve_lock_key
// above). Unlocking = a trial decryption: DPAPI integrity
// makes a wrong PIN fail, a right one succeed. Windows Hello
// is the alternative opener: a second blob of the SAME token,
// DPAPI-encrypted with NO entropy, created only after the PIN
// has been presented once; opening via Hello means the OS
// verification succeeded AND that blob decrypts. Deleting the
// "sodium.lock" key from config.json by hand is the documented
// last-resort reset — login sessions live in the per-service
// profile folders and are untouched by it.
//
// Honest scope (also stated in the Settings UI): this is a
// screen gate, not encryption. Service profiles on disk stay
// readable, and DPAPI blobs are bound to this Windows user on
// this machine — useless copied elsewhere, openable by any
// process running as the same user.

/// The stored credential: two DPAPI blobs of one random token.
#[derive(serde::Serialize, serde::Deserialize)]
struct LockStore {
    v: u32,
    /// Base64 DPAPI blob of the token, PIN as entropy.
    pin: String,
    /// Base64 DPAPI blob of the same token, no entropy — the
    /// Windows Hello path, gated by the OS verification.
    #[serde(default)]
    hello: Option<String>,
    #[serde(default)]
    hello_on: bool,
}

fn config_file_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("config.json"))
}

pub(crate) fn read_config_value(app: &tauri::AppHandle) -> serde_json::Value {
    let Some(path) = config_file_path(app) else {
        return serde_json::Value::Null;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return serde_json::Value::Null;
    };
    match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(_) => {
            crate::workspace::quarantine_corrupt(&path);
            serde_json::Value::Null
        }
    }
}

pub(crate) fn write_config_value(app: &tauri::AppHandle, value: &serde_json::Value) -> Result<(), String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("config.json.tmp");
    let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    { let dest = dir.join("config.json"); if dest.exists() { let _ = std::fs::remove_file(&dest); } std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?; }
    Ok(())
}

fn read_lock_store(app: &tauri::AppHandle) -> Option<LockStore> {
    let cfg = read_config_value(app);
    serde_json::from_value(cfg.get("lokana.lock").or_else(|| cfg.get("sodium.lock"))?.clone()).ok()
}

fn write_lock_store(app: &tauri::AppHandle, store: Option<&LockStore>) -> Result<(), String> {
    // S27: serialize with save_config — both write config.json
    // through the same .tmp file. Callers must not hold
    // config_lock already (write_config_value does not take it).
    // (E0716 fix: bind the state first so the guard's borrow
    // outlives the temporary `app.state::<AppState>()`.)
    let state = app.state::<AppState>();
    let _config_guard = state.config_lock.lock().unwrap();
    let mut cfg = read_config_value(app);
    if !cfg.is_object() {
        cfg = serde_json::json!({});
    }
    let obj = cfg.as_object_mut().expect("config object");
    match store {
        Some(s) => {
            obj.insert(
                "lokana.lock".to_string(),
                serde_json::to_value(s).map_err(|e| e.to_string())?,
            );
        }
        None => {
            obj.remove("lokana.lock"); obj.remove("sodium.lock");
        }
    }
    write_config_value(app, &cfg)
}

/// Minimal standard-base64 codec for the DPAPI blobs — small
/// enough to write by hand rather than take a dependency for.
pub(crate) fn b64_encode(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0] as u32,
            *chunk.get(1).unwrap_or(&0) as u32,
            *chunk.get(2).unwrap_or(&0) as u32,
        ];
        let n = (b[0] << 16) | (b[1] << 8) | b[2];
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

pub(crate) fn b64_decode(text: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a') as u32 + 26),
            b'0'..=b'9' => Some((c - b'0') as u32 + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = text.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        if pad > 2 {
            return None;
        }
        let mut n: u32 = 0;
        for (i, &c) in chunk.iter().enumerate() {
            n |= if c == b'=' {
                0
            } else {
                val(c)? << (18 - 6 * i)
            };
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// DPAPI-protect `data`, optionally with `entropy` mixed in
/// (the PIN). CRYPTPROTECT_UI_FORBIDDEN guarantees no system
/// prompt can ever appear from this call.
#[cfg(windows)]
pub(crate) fn dpapi_protect(data: &[u8], entropy: Option<&[u8]>) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    unsafe {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let entropy_blob = entropy.map(|e| CRYPT_INTEGER_BLOB {
            cbData: e.len() as u32,
            pbData: e.as_ptr() as *mut u8,
        });
        let entropy_ref = entropy_blob
            .as_ref()
            .map(|b| b as *const CRYPT_INTEGER_BLOB);
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        CryptProtectData(
            &in_blob,
            windows::core::PCWSTR::null(),
            entropy_ref,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| e.to_string())?;
        let out = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out_blob.pbData as *mut core::ffi::c_void)));
        Ok(out)
    }
}

#[cfg(not(windows))]
pub(crate) fn dpapi_protect(_data: &[u8], _entropy: Option<&[u8]>) -> Result<Vec<u8>, String> {
    Err("DPAPI hanya tersedia di Windows.".to_string())
}

/// Trial decryption is the PIN check: DPAPI integrity makes a
/// wrong entropy fail instead of returning garbage.
#[cfg(windows)]
pub(crate) fn dpapi_unprotect(blob: &[u8], entropy: Option<&[u8]>) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    unsafe {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: blob.len() as u32,
            pbData: blob.as_ptr() as *mut u8,
        };
        let entropy_blob = entropy.map(|e| CRYPT_INTEGER_BLOB {
            cbData: e.len() as u32,
            pbData: e.as_ptr() as *mut u8,
        });
        let entropy_ref = entropy_blob
            .as_ref()
            .map(|b| b as *const CRYPT_INTEGER_BLOB);
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(
            &in_blob,
            None,
            entropy_ref,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| e.to_string())?;
        let out = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out_blob.pbData as *mut core::ffi::c_void)));
        Ok(out)
    }
}

#[cfg(not(windows))]
pub(crate) fn dpapi_unprotect(_blob: &[u8], _entropy: Option<&[u8]>) -> Result<Vec<u8>, String> {
    Err("DPAPI hanya tersedia di Windows.".to_string())
}

/// The lock token: 32 bytes from the Windows cryptographic
/// RNG (BCryptGenRandom with the system-preferred RNG).
#[cfg(windows)]
pub(crate) fn random_token() -> Result<Vec<u8>, String> {
    use windows::Win32::Security::Cryptography::{
        BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    };
    let mut buf = vec![0u8; 32];
    let status = unsafe { BCryptGenRandom(None, &mut buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status.0 < 0 {
        return Err(format!("BCryptGenRandom gagal (0x{:08x})", status.0 as u32));
    }
    Ok(buf)
}

#[cfg(not(windows))]
pub(crate) fn random_token() -> Result<Vec<u8>, String> {
    Err("RNG sistem hanya tersedia di Windows.".to_string())
}

fn valid_pin(pin: &str) -> bool {
    (4..=6).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// Recover the token with a PIN, or None when the PIN is wrong
/// (or the store is damaged). The length check keeps a fluke
/// decryption from ever counting as success.
fn unlock_token(store: &LockStore, pin: &str) -> Option<Vec<u8>> {
    let blob = b64_decode(&store.pin)?;
    let token = dpapi_unprotect(&blob, Some(pin.as_bytes())).ok()?;
    if token.len() == 32 {
        Some(token)
    } else {
        None
    }
}

#[derive(serde::Serialize)]
struct LockStatus {
    configured: bool,
    hello_on: bool,
}

/// Whether a PIN credential exists, and whether the Windows
/// Hello opener is armed. The UI asks at boot (the startup
/// gate) and whenever Settings → Umum is painted.
#[tauri::command]
fn lock_status(app: tauri::AppHandle) -> LockStatus {
    match read_lock_store(&app) {
        Some(s) => LockStatus {
            configured: true,
            hello_on: s.hello_on && s.hello.is_some(),
        },
        None => LockStatus {
            configured: false,
            hello_on: false,
        },
    }
}

/// Create the credential: mint the token, encrypt it with the
/// PIN, store only the blob. Any previous Hello blob is
/// dropped — it wrapped a token that no longer exists.
#[tauri::command]
fn lock_setup(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    pin: String,
) -> Result<(), String> {
    if !valid_pin(&pin) {
        return Err("PIN harus 4–6 digit angka.".to_string());
    }
    // R42: setup must not silently replace an existing PIN —
    // changing the PIN goes through lock_change (old PIN first).
    if read_lock_store(&app).is_some() {
        return Err("PIN sudah diatur — pakai Ganti PIN.".to_string());
    }
    let token = random_token()?;
    let blob = dpapi_protect(&token, Some(pin.as_bytes()))?;
    let store = LockStore {
        v: 1,
        pin: b64_encode(&blob),
        hello: None,
        hello_on: false,
    };
    write_lock_store(&app, Some(&store))?;
    *state.lock_configured.lock().unwrap() = true;
    refresh_tray_menu(&app, &state);
    Ok(())
}

/// The lock screen's PIN check: true only when the trial
/// decryption recovers the token.
#[tauri::command]
fn lock_verify(app: tauri::AppHandle, pin: String) -> bool {
    let Some(store) = read_lock_store(&app) else {
        return false;
    };
    unlock_token(&store, &pin).is_some()
}

/// Change the PIN (the old one is always required first):
/// decrypt the token with the old PIN, re-encrypt the SAME
/// token with the new one. A Hello blob, if any, stays valid —
/// it wraps the same token.
#[tauri::command]
fn lock_change(app: tauri::AppHandle, old_pin: String, new_pin: String) -> Result<bool, String> {
    if !valid_pin(&new_pin) {
        return Err("PIN baru harus 4–6 digit angka.".to_string());
    }
    let Some(mut store) = read_lock_store(&app) else {
        return Ok(false);
    };
    let Some(token) = unlock_token(&store, &old_pin) else {
        return Ok(false);
    };
    store.pin = b64_encode(&dpapi_protect(&token, Some(new_pin.as_bytes()))?);
    write_lock_store(&app, Some(&store))?;
    Ok(true)
}

/// Turn the lock off (the current PIN is always required
/// first): the whole credential is removed from config.json.
#[tauri::command]
fn lock_disable(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    pin: String,
) -> Result<bool, String> {
    let Some(store) = read_lock_store(&app) else {
        return Ok(false);
    };
    if unlock_token(&store, &pin).is_none() {
        return Ok(false);
    }
    write_lock_store(&app, None)?;
    *state.lock_configured.lock().unwrap() = false;
    *state.app_locked.lock().unwrap() = false;
    refresh_tray_menu(&app, &state);
    Ok(true)
}

/// Run a WinRT consent-verifier call on a dedicated thread
/// with its own COM apartment: Tauri's command threads are
/// not guaranteed one, and the verifier's prompt is hosted by
/// a system process, so blocking this thread on the result is
/// the documented desktop pattern (the caller thread waits on
/// an event inside `join`, it does not spin).
#[cfg(windows)]
fn run_on_com_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::spawn(move || {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        let inited = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let out = f();
        if inited {
            unsafe { CoUninitialize() };
        }
        out
    })
    .join()
    .ok()
}

#[cfg(not(windows))]
fn run_on_com_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let _ = f;
    None
}

#[cfg(windows)]
fn hello_available_blocking() -> bool {
    use windows::Security::Credentials::UI::{
        UserConsentVerifier, UserConsentVerifierAvailability,
    };
    // No windows_future::Async import: in windows-future 0.3
    // `.join()` on IAsyncOperation is an inherent method, and
    // the Async trait itself is not nameable from outside the
    // crate (its module is private — CI E0603).
    (|| -> windows::core::Result<bool> {
        let avail = UserConsentVerifier::CheckAvailabilityAsync()?.join()?;
        Ok(avail == UserConsentVerifierAvailability::Available)
    })()
    .unwrap_or(false)
}

#[cfg(not(windows))]
fn hello_available_blocking() -> bool {
    false
}

/// The Hello prompt itself, bound to the main window through
/// the consent-verifier interop (the plain statics call has
/// no window to attach to from a desktop app). True only when
/// the system reports the user Verified.
#[cfg(windows)]
fn hello_verify_blocking(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier};
    use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
    use windows_future::IAsyncOperation;
    (|| -> windows::core::Result<bool> {
        let interop: IUserConsentVerifierInterop =
            windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        let message = windows::core::HSTRING::from("Buka kunci Sodium");
        let op: IAsyncOperation<UserConsentVerificationResult> =
            unsafe { interop.RequestVerificationForWindowAsync(hwnd, &message) }?;
        Ok(op.join()? == UserConsentVerificationResult::Verified)
    })()
    .unwrap_or(false)
}

#[cfg(not(windows))]
fn hello_verify_blocking(_hwnd: ()) -> bool {
    false
}

/// Whether Windows Hello is set up on this device at all.
/// Settings shows the Hello row disabled with an explanation
/// when this is false, rather than hiding it.
#[tauri::command]
fn lock_hello_available() -> bool {
    run_on_com_thread(hello_available_blocking).unwrap_or(false)
}

/// Arm the Hello opener: the PIN is required once, to recover
/// the token, which is then re-encrypted with NO entropy into
/// the second blob. From then on the OS verification is the
/// only gate on that blob.
#[tauri::command]
fn lock_hello_setup(app: tauri::AppHandle, pin: String) -> Result<bool, String> {
    let Some(mut store) = read_lock_store(&app) else {
        return Ok(false);
    };
    let Some(token) = unlock_token(&store, &pin) else {
        return Ok(false);
    };
    store.hello = Some(b64_encode(&dpapi_protect(&token, None)?));
    store.hello_on = true;
    write_lock_store(&app, Some(&store))?;
    Ok(true)
}

/// Disarm Hello: the second blob is destroyed, not merely
/// flagged off, so nothing recoverable without the PIN stays
/// behind.
#[tauri::command]
fn lock_hello_disable(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(mut store) = read_lock_store(&app) {
        store.hello = None;
        store.hello_on = false;
        write_lock_store(&app, Some(&store))?;
    }
    Ok(())
}

/// Open via Windows Hello: the system verification must
/// succeed AND the no-entropy blob must decrypt to the token —
/// either one alone is not enough.
#[tauri::command]
fn lock_hello_verify(app: tauri::AppHandle, state: State<'_, AppState>) -> bool {
    let Some(store) = read_lock_store(&app) else {
        return false;
    };
    if !store.hello_on {
        return false;
    }
    let Some(blob_b64) = store.hello.clone() else {
        return false;
    };
    #[cfg(windows)]
    {
        let Some(window) = state.main_window.lock().unwrap().clone() else {
            return false;
        };
        let Ok(hwnd) = window.hwnd() else {
            return false;
        };
        // HWND wraps a raw pointer, so it is not Send and
        // cannot cross into the COM thread as-is. Window
        // handles are valid process-wide, so send the handle
        // value as a usize and rebuild the HWND inside the
        // closure (the standard pattern for HWND + threads).
        let hwnd_raw = hwnd.0 as usize;
        let verified = run_on_com_thread(move || {
            hello_verify_blocking(windows::Win32::Foundation::HWND(
                hwnd_raw as *mut std::ffi::c_void,
            ))
        })
        .unwrap_or(false);
        if !verified {
            return false;
        }
    }
    #[cfg(not(windows))]
    {
        return false;
    }
    let Some(blob) = b64_decode(&blob_b64) else {
        return false;
    };
    dpapi_unprotect(&blob, None)
        .map(|t| t.len() == 32)
        .unwrap_or(false)
}

/// The UI pushes the auto-lock delay (minutes, 0 = off) at
/// startup and on every change — the idle watcher thread
/// reads it from here.
#[tauri::command]
fn set_lock_idle(state: State<'_, AppState>, minutes: u32) {
    *state.lock_idle_minutes.lock().unwrap() = minutes;
}

/// The UI pushes its locked state so the idle watcher does
/// not re-fire the lock event at a locked UI.
#[tauri::command]
fn set_app_locked(state: State<'_, AppState>, locked: bool) {
    *state.app_locked.lock().unwrap() = locked;
    if locked { state.wa_chats.lock().unwrap().clear(); }
}

/// Seconds since the last keyboard/mouse input anywhere in
/// the system (GetLastInputInfo), the Rambox-style idle
/// measure. Tick-count subtraction wraps correctly.
#[cfg(windows)]
fn system_idle_seconds() -> u64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    unsafe {
        let mut lii = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if !GetLastInputInfo(&mut lii).as_bool() {
            return 0;
        }
        (GetTickCount().wrapping_sub(lii.dwTime) / 1000) as u64
    }
}

#[cfg(not(windows))]
fn system_idle_seconds() -> u64 {
    0
}

/// Auto-lock watcher: every ±30 s, when a PIN is configured,
/// the app is not already locked, and the system has been
/// idle past the configured delay, ask the UI to lock (the
/// "lock-app" event — the UI owns the actual locking, like
/// the tray's mute toggle).
fn spawn_idle_watcher(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(30));
        let state = app.state::<AppState>();
        let minutes = *state.lock_idle_minutes.lock().unwrap();
        if minutes == 0 {
            continue;
        }
        if !*state.lock_configured.lock().unwrap() {
            continue;
        }
        if *state.app_locked.lock().unwrap() {
            continue;
        }
        if system_idle_seconds() >= (minutes as u64) * 60 {
            let _ = app.emit_to(UI_LABEL, "lock-app", ());
        }
    });
}

/// Export the settings snapshot to a JSON file the user picks.
/// Returns false when the dialog was cancelled.
#[tauri::command]
fn export_config(data: String) -> Result<bool, String> {
    let Some(path) = rfd::FileDialog::new()
        .set_file_name("lokana-config.json")
        .add_filter("JSON", &["json"])
        .save_file()
    else {
        return Ok(false);
    };
    std::fs::write(&path, data).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Import a settings snapshot from a JSON file the user picks.
/// Returns None when the dialog was cancelled. Files over
/// 16 MB are refused up front (v0.12.0): a real snapshot is
/// orders of magnitude smaller, and the UI validates the
/// contents before anything is applied.
#[tauri::command]
fn import_config() -> Result<Option<String>, String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("JSON", &["json"])
        .pick_file()
    else {
        return Ok(None);
    };
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if size > 16 * 1024 * 1024 {
        return Err("Berkas terlalu besar (maks 16 MB).".to_string());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    Ok(Some(text))
}

#[tauri::command]
fn print_active_service(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let active = state.active.lock().unwrap().clone();
    let Some(label) = active else {
        return Err("Belum ada layanan yang aktif.".to_string());
    };
    let Some(wv) = app.get_webview(&label) else {
        return Err("Webview layanan belum terbuka.".to_string());
    };
    wv.eval("window.print();").map_err(|e| e.to_string())
}

#[tauri::command]
fn print_link_popup(app: tauri::AppHandle) -> Result<(), String> {
    let Some(wv) = app.get_webview(POPUP_LABEL) else {
        return Err("Popup tautan belum terbuka.".to_string());
    };
    wv.eval("window.print();").map_err(|e| e.to_string())
}

#[cfg(windows)]
#[tauri::command]
fn copy_file_to_clipboard(path: String) -> Result<(), String> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
    };

    if !std::path::Path::new(&path).is_file() {
        return Err("Berkas tidak ditemukan.".to_string());
    }

    #[repr(C)]
    struct DropFiles {
        p_files: u32,
        pt_x: i32,
        pt_y: i32,
        f_nc: i32,
        f_wide: i32,
    }

    let mut wide: Vec<u16> = path.encode_utf16().collect();
    wide.push(0); // null-terminate path
    wide.push(0); // double-null-terminate file list

    let header_size = std::mem::size_of::<DropFiles>();
    let total_bytes = header_size + wide.len() * 2;

    unsafe {
        let hglobal = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total_bytes)
            .map_err(|e| format!("GlobalAlloc gagal: {e}"))?;
        let ptr = GlobalLock(hglobal) as *mut u8;
        if ptr.is_null() {
            let _ = GlobalFree(Some(hglobal));
            return Err("GlobalLock gagal".to_string());
        }

        let df = DropFiles {
            p_files: header_size as u32,
            pt_x: 0,
            pt_y: 0,
            f_nc: 0,
            f_wide: 1,
        };
        std::ptr::copy_nonoverlapping(&df as *const DropFiles as *const u8, ptr, header_size);
        std::ptr::copy_nonoverlapping(
            wide.as_ptr() as *const u8,
            ptr.add(header_size),
            wide.len() * 2,
        );
        let _ = GlobalUnlock(hglobal);

        if let Err(e) = OpenClipboard(None) {
            let _ = GlobalFree(Some(hglobal));
            return Err(format!("OpenClipboard gagal: {e}"));
        }
        let _ = EmptyClipboard();
        // CF_HDROP = 15; if SetClipboardData succeeds, the OS owns hglobal.
        let set_res = SetClipboardData(15, Some(HANDLE(hglobal.0)));
        let _ = CloseClipboard();
        if let Err(e) = set_res {
            let _ = GlobalFree(Some(hglobal));
            return Err(format!("SetClipboardData gagal: {e}"));
        }
        let _ = HGLOBAL::default(); // keep import clean
    }
    Ok(())
}

#[cfg(not(windows))]
#[tauri::command]
fn copy_file_to_clipboard(_path: String) -> Result<(), String> {
    Err("Salin file ke clipboard hanya tersedia di Windows.".to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // MCP stdio: proses headless terpisah, sebelum Tauri/GUI/single-instance.
    if std::env::args().any(|a| a == "--mcp-stdio") {
        std::process::exit(mcp::run_stdio());
    }
    tauri::Builder::default()
        // Single instance: a second launch must not fight the first one
        // over the same WebView2 profile folders (they are locked per
        // process). Focus the existing window instead. This plugin has
        // to be registered first.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    use tauri_plugin_global_shortcut::{Code, Modifiers, ShortcutState};
                    if event.state() == ShortcutState::Pressed {
                        if shortcut.key == Code::Space && shortcut.mods == Modifiers::ALT {
                            // Focus the UI webview first (v0.16.7): the
                            // event alone only reaches the page — while
                            // the user sits inside a service webview,
                            // that control holds the OS keyboard focus,
                            // so keystrokes would keep landing in the
                            // service page instead of the palette.
                            if let Some(wv) = app.get_webview(UI_LABEL) {
                                let _ = wv.set_focus();
                            }
                            let _ = app.emit_to(UI_LABEL, "quick-switch", ());
                        } else if shortcut.key == Code::Comma && shortcut.mods == Modifiers::CONTROL {
                            if let Some(wv) = app.get_webview(UI_LABEL) {
                                let _ = wv.set_focus();
                            }
                            let _ = app.emit_to(UI_LABEL, "shortcut-settings", ());
                        } else if shortcut.key == Code::KeyL
                            && shortcut.mods == (Modifiers::ALT | Modifiers::SHIFT)
                        {
                            if let Some(wv) = app.get_webview(UI_LABEL) {
                                let _ = wv.set_focus();
                            }
                            let _ = app.emit_to(UI_LABEL, "lock-app", ());
                        } else if shortcut.key == Code::Tab
                            && shortcut.mods == Modifiers::CONTROL
                        {
                            // Ctrl+Tab: next service in sidebar order.
                            let _ = app.emit_to(UI_LABEL, "shortcut-cycle", 1i32);
                        } else if shortcut.key == Code::Tab
                            && shortcut.mods == (Modifiers::CONTROL | Modifiers::SHIFT)
                        {
                            // Ctrl+Shift+Tab: previous service in sidebar order.
                            let _ = app.emit_to(UI_LABEL, "shortcut-cycle", -1i32);
                        } else if let Some(idx) = shortcut_index(shortcut.key) {
                            let _ = app.emit_to(UI_LABEL, "shortcut-switch", idx);
                        }
                    }
                })
                .build(),
        )
        .manage(AppState {
            max_alive: Mutex::new(5), // lazy-cached: switch tidak reload (beta fix)
            split_ratio: Mutex::new(0.5),
            zoom: Mutex::new(HashMap::new()),
            adblock_script: Mutex::new(BUNDLED_YT_ADBLOCK.to_string()),
            adblock_enabled: Mutex::new(true),
            lifecycle: Mutex::new(()),
            config_lock: Mutex::new(()),
            profile_gen: Mutex::new(HashMap::new()),
            gate_check_worker: std::sync::atomic::AtomicBool::new(false),
            notif_save_worker: std::sync::atomic::AtomicBool::new(false),
            ..Default::default()
        })
        .setup(|app| {
            // v0.1.6 in-app updater (official plugin, Rust-driven).
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            // The main window is built here as a plain `tauri::Window`
            // (tauri.conf.json declares no windows) because only `Window`
            // supports `add_child`; a config-created window is a
            // WebviewWindow, which cannot host service webviews.
            // Startup langsung maximized/full work area tanpa
            // pencet (bukan fullscreen eksklusif). Rect normal
            // tersimpan tetap jadi target restore-down.
            let saved = load_window_state(app.handle())
                .map(|s| (s.width, s.height, s.x, s.y));
            let (sw, sh, sx, sy, maximized) = startup_window_plan(saved);
            let mut win_builder = tauri::window::WindowBuilder::new(app, "main")
                .title("Lokana")
                .inner_size(sw, sh)
                .min_inner_size(900.0, 600.0)
                .maximized(maximized);
            if let (Some(x), Some(y)) = (sx, sy) {
                win_builder = win_builder.position(x, y);
            }
            let window = win_builder.build()?;
            {
                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                let _ = app
                    .handle()
                    .global_shortcut()
                    .register_multiple(focus_shortcuts());
            }
            let size = window.inner_size()?;
            let state = app.state::<AppState>();
            // The split gate's initial value, so the very first
            // layout decisions and the UI's first query agree.
            *state.gate_ok.lock().unwrap() = compute_split_gate(&window);
            // The notification panel's history (v0.11.0):
            // reload the persisted store so it survives the
            // restart. A missing or damaged file starts empty.
            let saved_notifs = load_notifications(app.handle());
            if !saved_notifs.is_empty() {
                *state.page_notifications.lock().unwrap() = saved_notifs;
            }
            // The UI webview gets the download handler too (source
            // "lokana-update") so update installers download inside
            // Sodium instead of opening the system browser.
            let ui_builder = WebviewBuilder::new(UI_LABEL, WebviewUrl::App("index.html".into()))
                .on_download(make_download_handler(
                    app.handle().clone(),
                    state.download_dir.clone(),
                    "lokana-update".to_string(),
                ));
            let ui_wv = window.add_child(ui_builder, LogicalPosition::new(0.0, 0.0), size)?;
            // Download observer (v0.14.0) for the UI webview
            // too — but its downloads are the app's own
            // update installers (source "lokana-update"),
            // which keep their separate updater flow: the UI
            // never shows them in the downloads drawer.
            attach_download_observer(app.handle(), &ui_wv, "lokana-update", None);
            *state.main_window.lock().unwrap() = Some(window);
            if let Ok(dir) = app.path().download_dir() {
                *state.download_dir.lock().unwrap() = dir;
            }
            if build_tray(app.handle()).is_ok() {
                state
                    .tray_ok
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            // App lock (v0.15.0): seed the in-memory configured
            // flag from the credential store (the tray menu's
            // Kunci Sodium item and the idle watcher read it),
            // then start the auto-lock watcher. The tray menu
            // was built before this seeding, so rebuild it once
            // with the real lock state.
            if read_lock_store(app.handle()).is_some() {
                *state.lock_configured.lock().unwrap() = true;
                refresh_tray_menu(app.handle(), &state);
            }
            spawn_idle_watcher(app.handle().clone());
            spawn_idle_webview_reaper(app.handle().clone());
            Ok(())
        })
        // Allow notification requests (unanswered, WebView2 denies
        // them — WhatsApp's "turn on notifications" could never be
        // enabled before this); everything else keeps the default.
        .on_permission_request(|_, kind| match kind {
            PermissionKind::Notifications => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        })
        .invoke_handler(tauri::generate_handler![
            switch_service,
            set_power_hints,
            efficiency_status,
            focus_active_service,
            start_service_hidden,
            set_services_visible,
            set_services_parked,
            set_drawer_open,
            set_sidebar_hidden,
            set_wa_excel_split,
            close_service,
            close_webview,
            free_ram,
            set_pinned,
            set_max_alive,
            set_service_zoom,
            set_service_notif,
            set_service_media,
            set_global_mute,
            split_enter,
            split_exit,
            split_set_companion,
            split_set_picking,
            split_swap,
            split_set_ratio,
            split_drag_start,
            split_gate,
            layout_set_mode,
            layout_set_pane,
            layout_set_ratios,
            mcp_info,
            mcp_set_enabled,
            mcp_rotate_token,
            mcp_consent_list,
            mcp_consent_decide,
            ai_poll,
            ai_cmd_result,
            ai_stop_get,
            ai_stop_set,
            ai_page,
            ai_draft_register,
            ai_draft_get,
            ai_draft_delete,
            ocr_status,
            ocr_pick_and_read,
            open_link_popup,
            open_muse_login,
            muse_login_resize,
            close_muse_login,
            close_link_popup,
            open_external,
            run_installer,
            updater::update_check,
            updater::update_download,
            updater::update_cancel,
            updater::update_install,
            updater::update_status,
            alive_services,
            reload_service,
            service_go_back,
            service_go_forward,
            service_nav_state,
            service_current_url,
            reload_service_id,
            service_wait_recovery,
            reveal_file,
            open_file,
            copy_file_to_clipboard,
            print_active_service,
            print_link_popup,
            download_cancel,
            download_pause,
            download_resume,
            download_live_ids,
            files_exist,
            file_sha256,
            app_arch,
            load_config,
            save_config,
            export_config,
            import_config,
            vpn::vpn_status,
            vpn::vpn_import_config,
            vpn::vpn_find_downloads,
            vpn::vpn_import_download,
            vpn::vpn_connect,
            vpn::vpn_disconnect,
            vpn::vpn_delete_config,
            vpn::vpn_check_ip,
            set_adblock_script,
            set_adblock_enabled,
            adblock_blocked_count,
            notifications_list,
            notifications_clear,
            wa_chats_list,
            open_wa_chat,
            reply_wa_chat,
            toggle_service_fullscreen,
            lock_status,
            lock_setup,
            lock_verify,
            lock_change,
            lock_disable,
            lock_hello_available,
            lock_hello_setup,
            lock_hello_disable,
            lock_hello_verify,
            set_lock_idle,
            set_app_locked,
            agent::agent_set_config,
            agent::agent_test_telegram,
            agent::agent_test_telegram_send,
            agent::agent_detect_chat_id,
            agent::agent_send,
            agent::ai_reply_draft,
            agent::agent_abort,
            agent::agent_history,
            agent::agent_clear_history,
            agent::agent_fetch_models,
            agent::agent_confirm,
            agent::agent_list_skills,
            agent::agent_add_skill_file,
            agent::agent_save_skill,
            agent::agent_delete_skill,
            agent::agent_load_secrets,
            agent::agent_save_secrets,
            workspace::ws_list,
            workspace::ws_pick_folder,
            workspace::ws_set_permissions,
            workspace::ws_remove,
            workspace::ws_stop,
            workspace::ws_resume,
            workspace::ws_list_files,
            workspace::ws_scan_files,
            workspace::ws_add_path,
            workspace::ws_pick_file,
            workspace::ws_pick_files,
            workspace::ws_open_example,
            workspace::ws_create_file,
            workspace::ws_read_text,
            workspace::ws_delete_file,
            workspace::ws_list_trash,
            workspace::ws_restore_trash,
            workspace::xl_open,
            workspace::xl_open_external,
            workspace::xl_excel_com_edit,
            workspace::xl_excel_status,
            workspace::xl_excel_com_action,
            workspace::xl_excel_com_read_active,
            workspace::xl_excel_embed_open,
            workspace::xl_excel_embed_resize,
            workspace::xl_excel_embed_hide,
            workspace::xl_excel_embed_detach,
            workspace::xl_excel_embed_close,
            workspace::xl_excel_embed_status,
            workspace::xl_excel_embed_diag,
            workspace::xl_workbook_tabs,
            workspace::xl_workbook_activate,
            workspace::xl_workbook_close,
            workspace::xl_preview_edit,
            workspace::xl_apply_edit,
            workspace::xl_list_backups,
            workspace::xl_restore_backup,
            workspace::xl_summary,
            workspace::xl_cleaning_preview,
            workspace::xl_cleaning_apply
        ])
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            {
                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                match event {
                    // Ctrl+1..9, Alt+Space and Ctrl+, belong to Sodium only
                    // while its window is focused; release them when
                    // it blurs.
                    WindowEvent::Focused(true) => {
                        let _ = window
                            .app_handle()
                            .global_shortcut()
                            .register_multiple(focus_shortcuts());
                        // v0.18.0: re-run the layout pass on focus
                        // regain (alt-tab back, tray restore,
                        // restore from minimize). A restore first
                        // reports a tiny size and only later the
                        // real one; the degenerate pass is skipped
                        // inside apply_window_layout, and this
                        // pass restores the full bounds once the
                        // size is healthy again. Layout is
                        // idempotent, so the extra call is cheap.
                        apply_window_layout(&window.app_handle(), window);
                    }
                    WindowEvent::Focused(false) => {
                        let _ = window
                            .app_handle()
                            .global_shortcut()
                            .unregister_multiple(focus_shortcuts());
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        save_window_state(&window.app_handle(), window);
                        // With a tray icon, closing hides the window:
                        // services keep running (and notifying) in
                        // the background. Real exit is the tray
                        // menu's "Keluar".
                        let handle = window.app_handle();
                        let state = handle.state::<AppState>();
                        if state.tray_ok.load(std::sync::atomic::Ordering::Relaxed) {
                            api.prevent_close();
                            let _ = window.hide();
                        }
                    }
                    _ => {}
                }
            }
            if let WindowEvent::Resized(_) = event {
                apply_window_layout(&window.app_handle(), window);
            }
            // Moving between monitors can flip the split gate
            // either way; recheck it (debounced inside
            // schedule_gate_check). A display scale change needs
            // no arm of its own: Tauri 2 has no ScaleChanged
            // window event — the change surfaces as Resized,
            // whose branch above already rechecks the gate.
            if let WindowEvent::Moved(_) = event {
                schedule_gate_check(&window.app_handle());
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Sodium")
        .run(|app, event| {
            // Intercept exit requests (Windows shutdown/logoff and
            // any app.exit land here): hold the exit until the
            // service webviews have been closed gracefully, so
            // their profiles are flushed — see
            // begin_graceful_shutdown. Once a graceful shutdown is
            // under way, let its scheduled exit proceed untouched.
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                let state = app.state::<AppState>();
                if !state
                    .shutting_down
                    .load(std::sync::atomic::Ordering::SeqCst)
                {
                    api.prevent_exit();
                    begin_graceful_shutdown(app);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::{
        clamp_split_ratio, companion_rect, forget_destroyed_webview, grid_ratio_y, grid_rects, crash_action, layout_order, load_tick,
        load_transition, main_pane_size, modal_park_active, pane_rect_for, parse_unread,
        muse_login_is_auth_url, muse_login_is_done, service_bounds_for, sidebar_w_for,
        split_pane_widths, startup_window_plan,
        unresponsive_should_mark, valid_id, valid_url, CrashAction,
        AppState, LoadEvent, LoadPhase, LoadState, LogicalPosition, LogicalSize, PaneRect, PARK_POS,
        COMPANION_STRIP_H, DIVIDER_W, SIDEBAR_W,
    };
    use std::collections::{HashMap, HashSet};

    #[test]
    fn startup_always_maximized_restore_normal_rect() {
        assert_eq!(startup_window_plan(None), (1280.0, 800.0, None, None, true));
        assert_eq!(
            startup_window_plan(Some((1100.0, 700.0, Some(40.0), Some(30.0)))),
            (1100.0, 700.0, Some(40.0), Some(30.0), true),
            "rect normal tersimpan = restore-down, startup tetap maximized"
        );
    }

    #[test]
    fn sidebar_hidden_widens_service_pane_to_left_edge() {
        assert_eq!(sidebar_w_for(false), SIDEBAR_W);
        assert_eq!(sidebar_w_for(true), 0.0);
        let size = LogicalSize::new(1600.0, 900.0);
        let (pos, pane) = service_bounds_for(size, sidebar_w_for(false));
        assert_eq!((pos.x, pos.y), (208.0, 80.0));
        assert_eq!((pane.width, pane.height), (1392.0, 820.0));
        // Hidden: pane starts at x=0 and gains exactly 208px;
        // topbar height and one-taskbar geometry unchanged.
        let (pos, pane) = service_bounds_for(size, sidebar_w_for(true));
        assert_eq!((pos.x, pos.y), (0.0, 80.0));
        assert_eq!((pane.width, pane.height), (1600.0, 820.0));
        // Split/grid rects derive from this origin: hidden origin
        // tiles to the drawer edge with no sidebar gap.
        let rects = grid_rects(pos, pane, 380.0, 0.5, 0.5);
        assert_eq!(rects[0].x, 0.0);
        assert!((rects[1].x + rects[1].w - (1600.0 - 380.0)).abs() < 0.01);
        assert!((rects[3].x + rects[3].w - (1600.0 - 380.0)).abs() < 0.01);
    }

    #[test]
    fn muse_login_done_only_after_auth() {
        // v0.3.8 auto-tutup login side-panel: selesai hanya bila
        // pernah ke auth lalu kembali ke muse.ai non-auth.
        let home = tauri::Url::parse("https://muse.ai/").unwrap();
        let login = tauri::Url::parse("https://muse.ai/login").unwrap();
        let fb = tauri::Url::parse("https://www.facebook.com/login/").unwrap();
        assert!(muse_login_is_auth_url(&login));
        assert!(muse_login_is_auth_url(&fb));
        assert!(!muse_login_is_auth_url(&home));
        assert!(!muse_login_is_done(false, &home), "navigasi awal bukan selesai");
        assert!(muse_login_is_done(true, &home), "auth -> muse.ai = selesai");
        assert!(!muse_login_is_done(true, &login), "masih di login");
        assert!(!muse_login_is_done(true, &fb), "masih di auth Meta");
    }

    #[test]
    fn unread_from_titles() {
        assert_eq!(parse_unread("(3) WhatsApp"), 3);
        assert_eq!(parse_unread("Inbox (12) - Gmail"), 12);
        assert_eq!(parse_unread("Kotak Masuk (3) - a@b.com"), 3);
        assert_eq!(parse_unread("(2024) Rekap"), 0);
        assert_eq!(parse_unread("WhatsApp"), 0);
    }

    #[test]
    fn id_guard_rejects_paths_and_junk() {
        assert!(valid_id("wa"));
        assert!(valid_id("wa-1"));
        assert!(valid_id("custom-1a2b"));
        assert!(valid_id(&"x".repeat(64)));
        assert!(!valid_id(""));
        assert!(!valid_id("../etc"));
        assert!(!valid_id("wa/1"));
        assert!(!valid_id("wa\\1"));
        assert!(!valid_id("WA"));
        assert!(!valid_id(&"x".repeat(65)));
    }

    #[test]
    fn crash_kinds_map_to_recovery_actions() {
        // COREWEBVIEW2_PROCESS_FAILED_KIND values, locked
        // binding webview2-com-sys 0.39.1.
        assert_eq!(crash_action(0), CrashAction::Recreate); // browser
        assert_eq!(crash_action(1), CrashAction::Reload); // render
        assert_eq!(crash_action(2), CrashAction::Unresponsive);
        assert_eq!(crash_action(3), CrashAction::Ignore); // frame render
        assert_eq!(crash_action(4), CrashAction::Ignore); // utility
        assert_eq!(crash_action(5), CrashAction::Ignore); // sandbox helper
        assert_eq!(crash_action(6), CrashAction::Ignore); // GPU
        assert_eq!(crash_action(7), CrashAction::Ignore); // PPAPI plugin
        assert_eq!(crash_action(8), CrashAction::Ignore); // PPAPI broker
        assert_eq!(crash_action(9), CrashAction::Ignore); // unknown
        assert_eq!(crash_action(-1), CrashAction::Ignore);
        assert_eq!(crash_action(99), CrashAction::Ignore);
    }

    #[test]
    fn unresponsive_marks_from_second_event() {
        assert!(!unresponsive_should_mark(0));
        assert!(!unresponsive_should_mark(1));
        assert!(unresponsive_should_mark(2));
        assert!(unresponsive_should_mark(5));
    }

    #[test]
    fn grid_rects_tile_without_overlap() {
        let rects = grid_rects(
            LogicalPosition::new(SIDEBAR_W, 80.0),
            LogicalSize::new(1600.0, 900.0),
            380.0,
            0.5,
            0.5,
        );
        assert!(rects[0].x + rects[0].w < rects[1].x);
        assert!(rects[0].y + rects[0].h < rects[2].y);
        assert_eq!(rects[1].x, rects[3].x);
        assert_eq!(rects[2].w, rects[0].w);
        assert!(rects[3].x + rects[3].w <= SIDEBAR_W + 1600.0 - 380.0 + 0.01);
        assert!(rects.iter().all(|r| r.w > 300.0 && r.h > 300.0));
    }

    #[test]
    fn forget_destroyed_webview_clears_every_slot() {
        // The idle reaper / eviction / destroy cleanup: a dead
        // label must leave MRU, last_used, and every layout
        // slot (active, companion, both grid bottom panes),
        // while other services' slots stay untouched.
        let state = AppState::default();
        let dead = "service-yt".to_string();
        let other = "service-wa".to_string();
        *state.alive_mru.lock().unwrap() = vec![dead.clone(), other.clone()];
        state.last_used.lock().unwrap().insert(dead.clone(), 10);
        state.last_used.lock().unwrap().insert(other.clone(), 20);
        *state.active.lock().unwrap() = Some(dead.clone());
        *state.companion.lock().unwrap() = Some(dead.clone());
        *state.extra_panes.lock().unwrap() = [Some(dead.clone()), Some(other.clone())];
        assert!(forget_destroyed_webview(&state, &dead), "visible slot held");
        assert_eq!(*state.alive_mru.lock().unwrap(), vec![other.clone()]);
        assert!(!state.last_used.lock().unwrap().contains_key(&dead));
        assert_eq!(state.last_used.lock().unwrap().get(&other), Some(&20));
        assert_eq!(*state.active.lock().unwrap(), None);
        assert_eq!(*state.companion.lock().unwrap(), None);
        assert_eq!(
            *state.extra_panes.lock().unwrap(),
            [None, Some(other.clone())]
        );
        // A parked label holding no slot: bookkeeping still
        // goes, slots of others survive, no visible emit owed.
        *state.active.lock().unwrap() = Some(other.clone());
        assert!(!forget_destroyed_webview(&state, "service-tg"));
        assert_eq!(*state.active.lock().unwrap(), Some(other));
    }

    #[test]
    fn grid_ratio_y_keeps_exact_bounds() {
        // Through the state getter the layout actually reads, not
        // grid_rects alone: the setters clamp into 0.05..=0.95, so
        // a splitter at either end stores the exact bound and the
        // getter must hand it back. The old strict check turned
        // both bounds into 0.5 while JS gridTopH honoured them.
        let state = AppState::default();
        for (stored, want) in [
            (0.05, 0.05),
            (0.95, 0.95),
            (0.5, 0.5),
            (0.0, 0.5),   // unset (Default)
            (0.049, 0.5), // below the clamp range: not a stored ratio
            (0.951, 0.5),
            (f64::NAN, 0.5),
            (f64::INFINITY, 0.5),
            (f64::NEG_INFINITY, 0.5),
        ] {
            *state.grid_ratio_y.lock().unwrap() = stored;
            assert_eq!(grid_ratio_y(&state), want, "stored {stored}");
        }
        // JS/Rust expectation, same numbers the feature test
        // asserts for gridTopH(900, ratio): top row 240 at 0.05,
        // 654 at 0.95, 447 at 0.5. Rect 0's height IS that top
        // row, fed through grid_ratio_y(state) exactly as
        // layout_services feeds it.
        for (stored, want_top_h) in [(0.05, 240.0), (0.95, 654.0), (0.5, 447.0)] {
            *state.grid_ratio_y.lock().unwrap() = stored;
            let rects = grid_rects(
                LogicalPosition::new(SIDEBAR_W, 80.0),
                LogicalSize::new(1600.0, 900.0),
                0.0,
                0.5,
                grid_ratio_y(&state),
            );
            assert_eq!(rects[0].h, want_top_h, "ratio_y {stored} top row");
        }
    }

    #[test]
    fn grid_rects_tile_exactly_at_extreme_ratios() {
        // Splitter dragged to either end (ratio_y 0.05/0.95,
        // ratio_x likewise), with and without the drawer
        // strip: the four quadrants must still tile the
        // content area exactly — divider + 32px header strips
        // accounted, no overlap, no gap at the right/bottom
        // edges. The JS chrome mirrors this via gridTopH;
        // its old clamp disagreed here and overlapped panes.
        for (drawer_w, ratio_x, ratio_y) in [
            (0.0, 0.05, 0.05),
            (0.0, 0.95, 0.95),
            (380.0, 0.05, 0.95),
            (380.0, 0.95, 0.05),
            (380.0, 0.5, 0.5),
        ] {
            let content = LogicalSize::new(1600.0, 900.0);
            let rects = grid_rects(
                LogicalPosition::new(SIDEBAR_W, 80.0),
                content,
                drawer_w,
                ratio_x,
                ratio_y,
            );
            // No pairwise overlap.
            for i in 0..4 {
                for j in (i + 1)..4 {
                    let (a, b) = (rects[i], rects[j]);
                    let overlap = a.x < b.x + b.w
                        && b.x < a.x + a.w
                        && a.y < b.y + b.h
                        && b.y < a.y + a.h;
                    assert!(!overlap, "pane {i} overlaps {j}: {a:?} vs {b:?}");
                }
            }
            // Columns share x/width; rows share the divider line.
            assert_eq!(rects[0].x, SIDEBAR_W);
            assert_eq!(rects[2].x, rects[0].x);
            assert_eq!(rects[1].x, rects[3].x);
            assert_eq!(rects[0].w, rects[2].w);
            assert_eq!(rects[1].w, rects[3].w);
            // Right edge ends exactly where the drawer begins.
            assert!((rects[1].x + rects[1].w - (SIDEBAR_W + content.width - drawer_w)).abs() < 0.01);
            assert!((rects[3].x + rects[3].w - (SIDEBAR_W + content.width - drawer_w)).abs() < 0.01);
            // Top row bottoms align (main has no strip, the
            // companion's strip makes up the difference), the
            // horizontal divider sits right below them, bottom
            // panes start under their strips, and the bottom
            // edge is the content bottom exactly.
            assert!((rects[0].y + rects[0].h - (rects[1].y + rects[1].h)).abs() < 0.01);
            assert!((rects[2].y - (rects[0].y + rects[0].h + DIVIDER_W + COMPANION_STRIP_H)).abs() < 0.01);
            assert_eq!(rects[2].y, rects[3].y);
            assert!((rects[2].y + rects[2].h - (80.0 + content.height)).abs() < 0.01);
            assert!((rects[3].y + rects[3].h - (80.0 + content.height)).abs() < 0.01);
            assert!(rects.iter().all(|r| r.w > 0.0 && r.h > 0.0));
        }
    }

    #[test]
    fn split_panes_share_width_left_by_drawer() {
        // Split gate minimum: 1600px window, 1392px content (208 sidebar),
        // 380px drawer. Both panes keep the 400px minimum
        // against the reduced width, and the parts sum back
        // to the content width.
        assert_eq!(split_pane_widths(1392.0, 380.0, 0.5), (503.0, 503.0));
        assert_eq!(split_pane_widths(1392.0, 380.0, 0.95), (606.0, 400.0));
        assert_eq!(split_pane_widths(1392.0, 380.0, 0.05), (400.0, 606.0));
        // No drawer: geometry is exactly what it was before.
        assert_eq!(split_pane_widths(1392.0, 0.0, 0.5), (693.0, 693.0));
        // Too narrow for two minimum panes: halve, never
        // negative; a drawer wider than the content: zeros.
        assert_eq!(split_pane_widths(606.0, 0.0, 0.9), (300.0, 300.0));
        assert_eq!(split_pane_widths(300.0, 380.0, 0.5), (0.0, 0.0));
        assert_eq!(clamp_split_ratio(0.5, 6.0), 0.5);
    }

    #[test]
    fn parked_size_matches_main_pane() {
        // Single mode, no drawer: full content.
        let content = LogicalSize::new(1392.0, 800.0);
        assert_eq!(
            main_pane_size(content, false, 0.0, 0.5),
            LogicalSize::new(1392.0, 800.0)
        );
        // Single mode with the pinned drawer: content minus
        // the drawer, exactly where the active service sits.
        assert_eq!(
            main_pane_size(content, false, 380.0, 0.5),
            LogicalSize::new(1012.0, 800.0)
        );
        // Split with drawer: the main pane of
        // split_pane_widths, so a parked service switched
        // into the main pane never resizes.
        assert_eq!(
            main_pane_size(content, true, 380.0, 0.5),
            LogicalSize::new(503.0, 800.0)
        );
        // Companion rect: right of main + divider, below
        // the 32px header strip.
        let rect = companion_rect(LogicalPosition::new(SIDEBAR_W, 80.0), content, 380.0, 0.5);
        assert_eq!(
            rect,
            PaneRect { x: 717.0, y: 112.0, w: 503.0, h: 768.0 }
        );
    }

    #[test]
    fn layout_order_covers_before_parking_outgoing() {
        let rect = |x: f64, w: f64| PaneRect { x, y: 80.0, w, h: 800.0 };
        // Switch A -> B with C already parked: C resizes
        // off-screen first, B lands final, only then A parks.
        let desired = vec![("service-b".to_string(), rect(SIDEBAR_W, 1012.0))];
        let parked = vec!["service-a".to_string(), "service-c".to_string()];
        let was: HashSet<String> = ["service-a".to_string()].into_iter().collect();
        let last: HashMap<String, PaneRect> = [
            ("service-a".to_string(), rect(SIDEBAR_W, 1012.0)),
            ("service-c".to_string(), rect(-32000.0, 1392.0)),
        ]
        .into_iter()
        .collect();
        let (first, panes, last_parked) = layout_order(&desired, &parked, &was, &last);
        assert_eq!(first, vec!["service-c".to_string()]);
        assert_eq!(panes.len(), 1);
        assert_eq!(panes[0].0, "service-b");
        assert_eq!(last_parked, vec!["service-a".to_string()]);
        // Split swap: both panes stay visible; the pane
        // shrinking into the companion slot moves before
        // the pane widening into the main slot.
        let desired = vec![
            ("service-a".to_string(), rect(717.0, 503.0)),
            ("service-b".to_string(), rect(SIDEBAR_W, 503.0)),
        ];
        let was: HashSet<String> = ["service-a".to_string(), "service-b".to_string()]
            .into_iter()
            .collect();
        let last: HashMap<String, PaneRect> = [
            ("service-a".to_string(), rect(SIDEBAR_W, 606.0)),
            ("service-b".to_string(), rect(820.0, 400.0)),
        ]
        .into_iter()
        .collect();
        let (_, panes, _) = layout_order(&desired, &[], &was, &last);
        assert_eq!(panes[0].0, "service-a");
        assert_eq!(panes[1].0, "service-b");
    }

    #[test]
    fn modal_park_yields_to_lock_and_popup() {
        // Modal up, nothing hiding: park governs.
        assert!(modal_park_active(false, false, true));
        // No modal: never park-blocked.
        assert!(!modal_park_active(false, false, false));
        // Lock screen and link popup hide, park or not.
        assert!(!modal_park_active(true, false, true));
        assert!(!modal_park_active(false, true, true));
        assert!(!modal_park_active(true, true, true));
    }

    #[test]
    fn modal_park_keeps_pane_size() {
        // Companion pane under a modal: off-screen, own
        // final size untouched, so the return is a pure
        // move and the page never reflows.
        let companion = PaneRect { x: 717.0, y: 112.0, w: 503.0, h: 768.0 };
        assert_eq!(
            pane_rect_for(companion, true),
            PaneRect { x: PARK_POS, y: PARK_POS, w: 503.0, h: 768.0 }
        );
        // Outside the modal the rect passes through.
        assert_eq!(pane_rect_for(companion, false), companion);
    }

    #[test]
    fn load_state_follows_navigation_id() {
        let mut st = LoadState::initial(7, "https://example.com/", 1000);
        // Initial events adopt the NavigationId without
        // restarting the clock.
        assert!(load_transition(
            &mut st,
            &LoadEvent::Content { navigation_id: 42 },
            1200
        ));
        assert_eq!(st.phase, LoadPhase::Content);
        assert_eq!(st.navigation_id, Some(42));
        assert_eq!(st.started_ms, 1000);
        // A stale navigation cannot move or close the bar.
        assert!(!load_transition(
            &mut st,
            &LoadEvent::Dom { navigation_id: 41 },
            1300
        ));
        assert!(!load_transition(
            &mut st,
            &LoadEvent::Completed { navigation_id: 41, success: true },
            1400
        ));
        assert_eq!(st.phase, LoadPhase::Content);
        // Redirect: same id, clock kept, phase kept.
        assert!(!load_transition(
            &mut st,
            &LoadEvent::Starting {
                navigation_id: 42,
                uri: "https://example.com/home".to_string(),
                redirected: true,
            },
            1500
        ));
        assert_eq!(st.started_ms, 1000);
        assert_eq!(st.phase, LoadPhase::Content);
        // Forward stages, then terminal.
        assert!(load_transition(
            &mut st,
            &LoadEvent::Dom { navigation_id: 42 },
            1600
        ));
        assert!(load_transition(
            &mut st,
            &LoadEvent::Completed { navigation_id: 42, success: false },
            1700
        ));
        assert_eq!(st.phase, LoadPhase::Failed);
        // A new navigation restarts cleanly.
        assert!(load_transition(
            &mut st,
            &LoadEvent::Starting {
                navigation_id: 43,
                uri: "https://example.com/next".to_string(),
                redirected: false,
            },
            2000
        ));
        assert_eq!(st.phase, LoadPhase::Starting);
        assert_eq!(st.started_ms, 2000);
    }

    #[test]
    fn load_state_download_and_expiry() {
        // Download replacing the navigation: candidate at
        // 700ms with no ContentLoading closes as Done.
        let mut st = LoadState::initial(1, "https://example.com/file.zip", 0);
        // The initial navigation finally observed: its id is
        // adopted into the pre-add_child state without
        // restarting the clock, and nothing visible changed,
        // so there is nothing new to report to the UI.
        assert!(!load_transition(
            &mut st,
            &LoadEvent::Starting {
                navigation_id: 9,
                uri: "https://example.com/file.zip".to_string(),
                redirected: false,
            },
            0
        ));
        assert_eq!(st.phase, LoadPhase::Starting);
        assert_eq!(st.navigation_id, Some(9));
        assert_eq!(st.started_ms, 0);
        assert!(load_transition(
            &mut st,
            &LoadEvent::Download {
                uri: "https://example.com/file.zip".to_string()
            },
            100
        ));
        assert!(!load_tick(&mut st, 799));
        assert!(load_tick(&mut st, 800));
        assert_eq!(st.phase, LoadPhase::Done);
        // ContentLoading cancels the candidate: the document
        // is real and the bar keeps following it.
        let mut st = LoadState::initial(1, "https://example.com/file.zip", 0);
        load_transition(
            &mut st,
            &LoadEvent::Download {
                uri: "https://example.com/file.zip".to_string()
            },
            100,
        );
        load_transition(&mut st, &LoadEvent::Content { navigation_id: 9 }, 200);
        assert!(!load_tick(&mut st, 5000));
        assert_eq!(st.phase, LoadPhase::Content);
        // A download during Content never kills the bar.
        assert!(!load_transition(
            &mut st,
            &LoadEvent::Download {
                uri: "https://example.com/file.zip".to_string()
            },
            300
        ));
        // No terminal event for 90s: expire, never Done.
        assert!(load_tick(&mut st, 90_000));
        assert_eq!(st.phase, LoadPhase::Expired);
        // Builder safety net only touches id-less initials.
        let mut st = LoadState::initial(1, "https://example.com/", 0);
        assert!(load_transition(&mut st, &LoadEvent::PageStarted, 100));
        assert_eq!(st.phase, LoadPhase::Content);
        assert!(load_transition(&mut st, &LoadEvent::PageFinished, 200));
        assert_eq!(st.phase, LoadPhase::Done);
        let mut st = LoadState::initial(1, "https://example.com/", 0);
        load_transition(&mut st, &LoadEvent::Content { navigation_id: 5 }, 100);
        assert!(!load_transition(&mut st, &LoadEvent::PageFinished, 200));
        assert_eq!(st.phase, LoadPhase::Content);
    }

    #[test]
    fn url_guard_only_allows_web_schemes() {
        assert!(valid_url("https://web.whatsapp.com/"));
        assert!(valid_url("http://localhost:8080/"));
        assert!(valid_url("HTTPS://example.com"));
        assert!(!valid_url("file:///C:/Windows/calc.exe"));
        assert!(!valid_url("javascript:alert(1)"));
        assert!(!valid_url("ftp://example.com"));
        assert!(!valid_url(""));
    }
}
