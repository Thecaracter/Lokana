//! Efficiency policies for Lokana v0.1.3.
//!
//! Pure, unit-tested decisions shared by the webview reaper,
//! adaptive pollers, scrape diffing, and render signatures.
//! Keeping the policy here makes the safety rules explicit:
//! visible/pinned/downloading services are never sacrificed for
//! RAM, and polling only slows down when the user is not
//! actively looking at the app (or battery saver is on).

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerHints {
    pub focused: bool,
    pub visible: bool,
    pub battery_saver: bool,
}

impl Default for PowerHints {
    fn default() -> Self {
        Self { focused: true, visible: true, battery_saver: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollKind {
    Telegram,
    Orders,
    Health,
    Update,
}

/// Adaptive polling interval in seconds.
///
/// Telegram uses long-polling, so the value is the long-poll
/// timeout rather than a busy loop. Orders/health are periodic
/// checks and stretch aggressively while hidden or on battery
/// saver. Failures add capped exponential backoff for the
/// periodic kinds; Telegram keeps its long-poll shape and the
/// caller adds a short error sleep.
pub fn adaptive_poll_secs(kind: PollKind, hints: PowerHints, failures: u32) -> u64 {
    let base = match (kind, hints.visible, hints.focused, hints.battery_saver) {
        (PollKind::Telegram, true, true, false) => 20,
        (PollKind::Telegram, true, _, false) => 25,
        (PollKind::Telegram, _, _, _) => 30,
        (PollKind::Orders, true, true, false) => 600,
        (PollKind::Orders, true, _, false) => 900,
        (PollKind::Orders, true, _, true) => 1800,
        (PollKind::Orders, false, _, _) => 3600,
        (PollKind::Health, true, true, false) => 30,
        (PollKind::Health, true, _, false) => 60,
        (PollKind::Health, true, _, true) => 120,
        (PollKind::Health, false, _, _) => 300,
        (PollKind::Update, true, _, false) => 6 * 3600,
        (PollKind::Update, _, _, _) => 12 * 3600,
    };
    if matches!(kind, PollKind::Telegram) || failures == 0 {
        return base;
    }
    let shift = failures.min(4);
    base.saturating_mul(1u64 << shift).min(6 * 3600)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleAction {
    Keep,
    Evict,
}

/// Whether an idle service webview may be destroyed to reclaim
/// RAM. Pinned services keep notifications alive and are never
/// evicted here; visible panes, downloads, and crashed services
/// (whose recovery panel owns the state) are also protected.
/// Heavy services get a shorter leash than light ones, and
/// battery saver shortens both.
pub fn idle_webview_action(
    idle_secs: u64,
    pinned: bool,
    visible: bool,
    downloading: bool,
    crashed: bool,
    heavy: bool,
    battery_saver: bool,
) -> IdleAction {
    if pinned || visible || downloading || crashed {
        return IdleAction::Keep;
    }
    let limit = match (heavy, battery_saver) {
        (true, true) => 10 * 60,
        (true, false) => 20 * 60,
        (false, true) => 25 * 60,
        (false, false) => 45 * 60,
    };
    if idle_secs >= limit {
        IdleAction::Evict
    } else {
        IdleAction::Keep
    }
}

/// Apakah idle reaper boleh membunuh webview sama sekali.
/// Di dalam batas cache (alive <= max, max 0 = tanpa batas)
/// jawabannya tidak: layanan yang sudah dibuka tetap hidup
/// terparkir, jadi pindah layanan tidak reload/recreate dan
/// state/login/scroll bertahan. Battery saver mengalahkan
/// cache demi hemat baterai.
pub fn reaper_may_evict(alive: usize, max_alive: usize, battery_saver: bool) -> bool {
    if battery_saver {
        return true;
    }
    max_alive > 0 && alive > max_alive
}

/// Heuristic heavy-service classifier from the service URL.
/// Social/video/marketplace pages keep large JS heaps alive;
/// everything else gets the normal idle leash.
pub fn is_heavy_service_url(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    [
        "whatsapp", "instagram", "facebook", "messenger", "youtube",
        "tiktok", "shopee", "tokopedia", "telegram", "discord", "x.com",
        "twitter", "linkedin",
    ]
    .iter()
    .any(|h| u.contains(h))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScrapeDiff {
    pub unchanged: bool,
    pub added: Vec<String>,
    pub removed_count: usize,
    pub previous_count: usize,
    pub current_count: usize,
}

/// Multiset line diff for scrape results. Duplicate lines are
/// counted, not collapsed, so a chat with two identical
/// messages still diffs honestly. `added` preserves current
/// order and is capped by the caller before it reaches a model.
pub fn scrape_diff(previous: &[String], current: &[String]) -> ScrapeDiff {
    let mut remaining: HashMap<&str, usize> = HashMap::new();
    for line in previous {
        *remaining.entry(line.as_str()).or_default() += 1;
    }
    let mut added = Vec::new();
    for line in current {
        match remaining.get_mut(line.as_str()) {
            Some(n) if *n > 0 => *n -= 1,
            _ => added.push(line.clone()),
        }
    }
    let removed_count = remaining.values().sum();
    ScrapeDiff {
        unchanged: added.is_empty() && removed_count == 0,
        added,
        removed_count,
        previous_count: previous.len(),
        current_count: current.len(),
    }
}

/// Split scraped text into comparable lines. JSON payloads are
/// compared line-wise too; the caller keeps the raw payload for
/// the first (full) read.
pub fn scrape_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .take(2000)
        .collect()
}

/// Stable FNV-1a signature for render-on-change checks. Not a
/// security hash; it only decides whether a panel repaint is
/// needed.
pub fn render_signature(parts: &[&str]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for part in parts {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Estimated tokens saved by sending a diff instead of the full
/// scrape, using the same chars/4 heuristic as the UI budget.
/// Never negative: a diff larger than the full text saves 0 and
/// the caller should send the full text instead.
pub fn diff_token_saving(full_chars: usize, diff_chars: usize) -> usize {
    full_chars.saturating_sub(diff_chars) / 4
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hints(focused: bool, visible: bool, battery_saver: bool) -> PowerHints {
        PowerHints { focused, visible, battery_saver }
    }

    #[test]
    fn polling_stretches_when_hidden_or_battery_saver() {
        assert_eq!(adaptive_poll_secs(PollKind::Orders, hints(true, true, false), 0), 600);
        assert_eq!(adaptive_poll_secs(PollKind::Orders, hints(false, true, true), 0), 1800);
        assert_eq!(adaptive_poll_secs(PollKind::Orders, hints(false, false, false), 0), 3600);
        assert_eq!(adaptive_poll_secs(PollKind::Health, hints(true, true, false), 0), 30);
        assert_eq!(adaptive_poll_secs(PollKind::Health, hints(false, false, true), 0), 300);
        // Failure backoff is capped and never shrinks the interval.
        assert!(adaptive_poll_secs(PollKind::Health, hints(true, true, false), 2) > 30);
        assert!(adaptive_poll_secs(PollKind::Orders, hints(false, false, false), 99) <= 6 * 3600);
        // Telegram long-poll stays in a sane band.
        for h in [hints(true, true, false), hints(false, false, true)] {
            let s = adaptive_poll_secs(PollKind::Telegram, h, 3);
            assert!((20..=30).contains(&s));
        }
    }

    #[test]
    fn idle_policy_never_evicts_protected_services() {
        // Pinned (notifications), visible, downloading, crashed: keep.
        for (pinned, visible, downloading, crashed) in [
            (true, false, false, false),
            (false, true, false, false),
            (false, false, true, false),
            (false, false, false, true),
        ] {
            assert_eq!(
                idle_webview_action(86_400, pinned, visible, downloading, crashed, true, true),
                IdleAction::Keep
            );
        }
        assert_eq!(idle_webview_action(19 * 60, false, false, false, false, true, false), IdleAction::Keep);
        assert_eq!(idle_webview_action(20 * 60, false, false, false, false, true, false), IdleAction::Evict);
        assert_eq!(idle_webview_action(44 * 60, false, false, false, false, false, false), IdleAction::Keep);
        assert_eq!(idle_webview_action(45 * 60, false, false, false, false, false, false), IdleAction::Evict);
        assert_eq!(idle_webview_action(10 * 60, false, false, false, false, true, true), IdleAction::Evict);
    }

    #[test]
    fn heavy_service_classifier() {
        assert!(is_heavy_service_url("https://web.whatsapp.com/"));
        assert!(is_heavy_service_url("https://www.instagram.com/"));
        assert!(!is_heavy_service_url("https://mail.example.com/"));
    }

    #[test]
    fn scrape_diff_counts_duplicates_and_removals() {
        let prev = scrape_lines("halo\npesan sama\npesan sama\nlama");
        let cur = scrape_lines("halo\npesan sama\nbaru");
        let d = scrape_diff(&prev, &cur);
        assert!(!d.unchanged);
        assert_eq!(d.added, vec!["baru".to_string()]);
        assert_eq!(d.removed_count, 2);
        let same = scrape_diff(&cur, &cur);
        assert!(same.unchanged);
        assert!(same.added.is_empty());
    }

    #[test]
    fn render_signature_is_stable_and_sensitive() {
        assert_eq!(render_signature(&["a", "b"]), render_signature(&["a", "b"]));
        assert_ne!(render_signature(&["a", "b"]), render_signature(&["a", "c"]));
        assert_ne!(render_signature(&["ab"]), render_signature(&["a", "b"]));
    }

    #[test]
    fn diff_token_saving_never_negative() {
        assert_eq!(diff_token_saving(4000, 400), 900);
        assert_eq!(diff_token_saving(400, 4000), 0);
    }

    #[test]
    fn reaper_keeps_cached_set() {
        // Switch berulang di dalam cache: tidak ada yang dibunuh.
        assert!(!reaper_may_evict(1, 5, false));
        assert!(!reaper_may_evict(5, 5, false));
        assert!(reaper_may_evict(6, 5, false));
        assert!(!reaper_may_evict(99, 0, false));
        assert!(reaper_may_evict(1, 5, true));
    }
}
