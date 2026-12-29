//! Brave-grade adblocking for Lokana service webviews.
//!
//! Engine: `adblock-rust` (the engine powering Brave's native
//! adblocker, MPL-2.0). Filter lists: EasyList + EasyPrivacy
//! (c) The EasyList authors, https://easylist.to, dual-licensed
//! GPLv3+ / CC BY-SA 3.0+; snapshots bundled in `adblock/` with
//! their original headers. See adblock/NOTICES.md.
//!
//! One global engine, built lazily on first use (parsing ~140k
//! rules must never block app startup; the first non-allowlisted
//! webview triggers the build on its own thread). Network
//! blocking happens in the WebView2 WebResourceRequested handler
//! (see attach_adblock in lib.rs); cosmetic hide-selectors for
//! the service's host are injected at webview creation.
//!
//! Hard allowlist: WhatsApp, Muse, Google auth, payment and
//! other work-critical origins are NEVER touched — neither as
//! the page being viewed nor as a request target. Excel is a
//! native window, not a webview, so it cannot be affected.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::Engine;

const EASYLIST: &str = include_str!("../../adblock/easylist.txt");
const EASYPRIVACY: &str = include_str!("../../adblock/easyprivacy.txt");

/// Extra Lokana rules on top of EasyList/EasyPrivacy: the big
/// ad/tracker networks Brave blocks out of the box, spelled out
/// so a stale list snapshot can never re-open them.
const LOKANA_RULES: &str = "\
||doubleclick.net^\n\
||googlesyndication.com^\n\
||googleadservices.com^\n\
||googletagmanager.com^\n\
||google-analytics.com^\n\
||amazon-adsystem.com^\n\
||adsystem.amazon.com^\n\
||scorecardresearch.com^\n\
||taboola.com^\n\
||outbrain.com^\n\
||criteo.com^\n\
||criteo.net^\n\
||adnxs.com^\n\
||rubiconproject.com^\n\
||pubmatic.com^\n\
||openx.net^\n\
||casalemedia.com^\n\
||smartadserver.com^\n\
||teads.tv^\n\
||mgid.com^\n\
||revcontent.com^\n\
! --- YouTube ad endpoints (v0.3.19-8 hardening) ---\n\
! Spelled out so a stale EasyList/EasyPrivacy snapshot can\n\
! never re-open them. Deliberately NOT here: /youtubei/v1/\n\
! player itself, /youtubei/v1/next, live_chat, browse,\n\
! get_video_info, api/stats/playback|qoe|watchtime and\n\
! googlevideo videoplayback — blocking any of those breaks\n\
! the video, comments, or live chat. In-stream ad scheduling\n\
! fields inside the player response are pruned by\n\
! adblock/youtube.js instead of blocking the response.\n\
||youtube.com/pagead/\n\
||youtube-nocookie.com/pagead/\n\
||youtube.com/youtubei/v1/player/ad_break\n\
||doubleclick.com^\n\
||googleads.g.doubleclick.net^\n\
||pubads.g.doubleclick.net^\n\
||securepubads.g.doubleclick.net^\n\
||pagead2.googlesyndication.com^\n\
||tpc.googlesyndication.com^\n\
||adservice.google.com^\n\
||adservice.google.co.id^\n\
! Playback reports jangan diblokir: player yang berhenti
! melapor memicu stall/berhenti di tengah (anti-adblock).
@@||youtube.com/ptracking^$important\n\
@@||youtube.com/api/stats/^$important\n\
@@||googlevideo.com/videoplayback^$important\n\
";

static ENGINE: OnceLock<Engine> = OnceLock::new();
static BLOCKED_COUNT: AtomicU64 = AtomicU64::new(0);

fn engine() -> &'static Engine {
    ENGINE.get_or_init(|| {
        let mut set = FilterSet::new(false);
        set.add_filter_list(EASYLIST.to_string(), ParseOptions::default());
        set.add_filter_list(EASYPRIVACY.to_string(), ParseOptions::default());
        set.add_filter_list(LOKANA_RULES.to_string(), ParseOptions::default());
        Engine::new_with_filter_set(set)
    })
}

/// Warm the engine on a background thread so the first page
/// load does not pay the parse cost inside a request handler.
pub fn warm_up() {
    std::thread::spawn(|| {
        let _ = engine();
    });
}

pub fn blocked_count() -> u64 {
    BLOCKED_COUNT.load(Ordering::Relaxed)
}

/// Hosts Lokana must never adblock: chat/AI work surfaces,
/// identity, and payment. Matched on the host itself and any
/// subdomain. Checked for BOTH the page (source) and the
/// request target, so a tracker rule can never break a login
/// redirect chain that passes through these origins.
pub fn is_allowlisted_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    const ALLOW: &[&str] = &[
        // WhatsApp (work chat — untouchable)
        "whatsapp.com",
        "whatsapp.net",
        // Muse / Anthropic (AI panel + services)
        "claude.ai",
        "anthropic.com",
        // Google identity & account (login flows everywhere,
        // including YouTube sign-in and comments identity)
        "accounts.google.com",
        "accounts.youtube.com",
        "myaccount.google.com",
        "oauth2.googleapis.com",
        "www.googleapis.com",
        "ssl.gstatic.com",
        "www.gstatic.com",
        // Microsoft identity (Office/Excel web companions)
        "login.microsoftonline.com",
        "login.live.com",
        "account.microsoft.com",
        // Payment gateways common in ID commerce
        "midtrans.com",
        "xendit.co",
        "doku.com",
        "paypal.com",
        "stripe.com",
        // Local / internal
        "localhost",
    ];
    ALLOW
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

fn host_of(url: &str) -> Option<String> {
    // Minimal host extraction; full URL parsing is the
    // engine's job. Handles scheme://[user@]host[:port]/...
    let rest = url.split("://").nth(1)?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;
    let host = hostport.split(':').next()?;
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

/// Decide one network request. `source_url` is the top-level
/// page URL of the webview. Returns true when the request must
/// be blocked (and counts it).
pub fn should_block(url: &str, source_url: &str, request_type: &str, method: &str) -> bool {
    // Only web traffic; never touch data:/blob:/about:/file:.
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return false;
    }
    // Main-frame navigation is never blocked: breaking a
    // redirect chain breaks logins. Subresources and iframes
    // carry the ads.
    if request_type == "document" {
        return false;
    }
    if url.contains("youtube.com/ptracking")
        || url.contains("youtube.com/api/stats/")
        || url.contains("youtube.com/get_midroll")
        || (url.contains("googlevideo.com/") && url.contains("/videoplayback"))
    {
        return false;
    }
    if let Some(h) = host_of(url) {
        if is_allowlisted_host(&h) {
            return false;
        }
    }
    if let Some(h) = host_of(source_url) {
        if is_allowlisted_host(&h) {
            return false;
        }
    }
    let req = match Request::new(url, source_url, request_type, method) {
        Ok(r) => r,
        Err(_) => return false,
    };
    let result = engine().check_network_request(&req);
    if result.should_block() {
        BLOCKED_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

/// Cosmetic hide CSS for a page URL (empty when nothing hides
/// or the host is allowlisted). Injected once at webview
/// creation for the service's host; network blocking is the
/// layer that follows SPA navigation.
pub fn cosmetic_css(url: &str) -> String {
    if let Some(h) = host_of(url) {
        if is_allowlisted_host(&h) {
            return String::new();
        }
    }
    let res = engine().url_cosmetic_resources(url);
    if res.hide_selectors.is_empty() {
        return String::new();
    }
    let mut selectors: Vec<&String> = res.hide_selectors.iter().collect();
    selectors.sort();
    format!(
        "{} {{ display: none !important; }}",
        selectors
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_covers_work_surfaces() {
        for h in [
            "web.whatsapp.com",
            "whatsapp.com",
            "claude.ai",
            "accounts.google.com",
            "login.microsoftonline.com",
            "app.midtrans.com",
            "localhost",
        ] {
            assert!(is_allowlisted_host(h), "{h} must be allowlisted");
        }
        for h in ["www.youtube.com", "doubleclick.net", "example.com"] {
            assert!(!is_allowlisted_host(h), "{h} must not be allowlisted");
        }
    }

    #[test]
    fn blocks_known_ad_networks() {
        assert!(should_block(
            "https://googleads.g.doubleclick.net/pagead/id",
            "https://www.youtube.com/watch?v=x",
            "script",
            "get"
        ));
        assert!(should_block(
            "https://www.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://example.com/",
            "script",
            "get"
        ));
        assert!(should_block(
            "https://www.google-analytics.com/analytics.js",
            "https://example.com/",
            "script",
            "get"
        ));
    }

    #[test]
    fn blocks_youtube_ad_endpoints_but_not_playback() {
        let watch = "https://www.youtube.com/watch?v=x";
        // Ad/tracking endpoints must be blocked from a watch page.
        for url in [
            "https://www.youtube.com/pagead/id?x=1",
            "https://www.youtube.com/youtubei/v1/player/ad_break?prettyPrint=false",
            "https://googleads.g.doubleclick.net/pagead/id",
            "https://pubads.g.doubleclick.net/gampad/ads?x=1",
            "https://securepubads.g.doubleclick.net/gampad/ads?x=1",
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://tpc.googlesyndication.com/simgad/123",
            "https://adservice.google.com/adsid/integrator.js",
        ] {
            assert!(
                should_block(url, watch, "xmlhttprequest", "get"),
                "{url} must be blocked"
            );
        }
        // Playback, comments, live chat and identity must survive:
        // blocking any of these breaks the video itself.
        for url in [
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            "https://www.youtube.com/youtubei/v1/next?prettyPrint=false",
            "https://www.youtube.com/youtubei/v1/browse?prettyPrint=false",
            "https://www.youtube.com/youtubei/v1/live_chat/get_live_chat?prettyPrint=false",
            "https://www.youtube.com/api/stats/playback?ns=yt&el=detailpage",
            "https://www.youtube.com/ptracking?html5=1&video_id=x",
            "https://www.youtube.com/api/stats/ads?ver=2&ns=yt",
            "https://www.youtube.com/get_midroll_info?video_id=x",
            "https://www.youtube.com/get_video_info?video_id=x",
            "https://rr1---sn-x.googlevideo.com/videoplayback?expire=1&id=x",
            "https://i.ytimg.com/vi/x/hqdefault.jpg",
            "https://accounts.youtube.com/accounts/SetSID?x=1",
        ] {
            assert!(
                !should_block(url, watch, "xmlhttprequest", "post"),
                "{url} must not be blocked"
            );
        }
    }

    #[test]
    fn never_blocks_allowlisted_or_document() {
        // WA page: nothing blocked, even tracker-shaped URLs.
        assert!(!should_block(
            "https://www.google-analytics.com/analytics.js",
            "https://web.whatsapp.com/",
            "script",
            "get"
        ));
        // Muse page.
        assert!(!should_block(
            "https://doubleclick.net/x.js",
            "https://claude.ai/chat",
            "script",
            "get"
        ));
        // Google auth target from any page.
        assert!(!should_block(
            "https://accounts.google.com/o/oauth2/auth",
            "https://www.youtube.com/",
            "subdocument",
            "get"
        ));
        // Main document navigation.
        assert!(!should_block(
            "https://doubleclick.net/landing",
            "https://example.com/",
            "document",
            "get"
        ));
        // Non-web schemes.
        assert!(!should_block("data:text/plain,hi", "https://example.com/", "other", "get"));
    }

    #[test]
    fn cosmetic_css_empty_for_allowlisted() {
        assert_eq!(cosmetic_css("https://web.whatsapp.com/"), "");
        assert_eq!(cosmetic_css("https://claude.ai/"), "");
    }
}
