// Lokana — YouTube adblock (script version 1.3.1, see manifest.json)
//
// Maintained in the Lokana repo (adblock/youtube.js) so it can be
// updated independently of app releases: Lokana periodically
// downloads the newest version of this file and injects it into
// YouTube service webviews at creation time (initialization
// script, i.e. before YouTube's own page scripts run). The copy
// bundled with the app is the fallback until a download succeeds.
// Changing this file requires bumping manifest.json AND the
// SHA-256 pin + bundled version in ui/main.js, or the download
// check will (correctly) refuse the new script.
//
// Layers, strongest first:
//  1. Prune: adPlacements / adSlots / playerAds are removed from
//     ytInitialPlayerResponse and from /youtubei/v1/player and
//     /youtubei/v1/next JSON (fetch + XHR), so most in-stream ads
//     are never scheduled at all. Fail-open throughout: any parse
//     or hook failure returns the original response untouched,
//     live streams and non-OK playability (login-required etc.)
//     are never pruned, and a response is only rewritten when
//     something was actually removed — video, login, comments
//     and live chat payloads pass through byte-identical.
//  2. Cosmetic: ad slots/banners/overlays hidden with CSS.
  //  3. Auto-skip fallback for ads that still get through: click
  //     every skip-button variant and conservatively accelerate
  //     short, visibly identified ads, checked every 250 ms while
  //     an ad shows. The content's speed/mute are restored after.
//     The content's own speed/mute are restored when the break
//     ends.
// It only ever runs on youtube.com hosts (Lokana checks before
// injecting; the script checks again here). Not 100% by design:
// some YouTube ads are served from the same domains as the video
// itself, and YouTube actively detects blockers. Network-level
// blocking (pagead/ptracking/doubleclick/...) lives in the
// Brave engine rules in src-tauri/src/adblock_engine.rs.
(function () {
  "use strict";
  var host = location.hostname || "";
  if (host !== "youtube.com" && !/\.youtube\.com$/.test(host)) return;
  if (window.__sodiumYtAdblock) return;
  window.__sodiumYtAdblock = true;
  var enabled = window.__lokanaYtAdblockEnabled !== false;

  // ---------------------------------------------------------------
  // Layer 1: prune ad fields from player responses
  // ---------------------------------------------------------------
  var AD_KEYS = { adPlacements: 1, adSlots: 1, playerAds: 1 };
  // Set when the current video is a live stream: pruning a live
  // player response can break the stream, so while live we do
  // not prune anything (the auto-skip layer still applies).
  var liveKnown = false;

  function isLiveResponse(obj) {
    try {
      var vd = obj.videoDetails;
      if (vd && (vd.isLive || vd.isLiveContent)) return true;
      var ps = obj.playabilityStatus;
      if (ps && ps.liveStreamability) return true;
      var mf = obj.microformat && obj.microformat.playerMicroformatRenderer;
      if (mf && mf.liveBroadcastDetails && mf.liveBroadcastDetails.isLiveNow) return true;
    } catch (e) { /* fall through: not provably live */ }
    return false;
  }

  // Remove ad keys at any depth, in place. Returns how many keys
  // were removed. Never throws; 0 means "leave it alone".
  function pruneAds(root) {
    try {
      if (!root || typeof root !== "object") return 0;
      if (isLiveResponse(root)) { liveKnown = true; return 0; }
      // A player response for a normal video clears the live flag
      // (SPA navigation live -> VOD and back).
      if (root.videoDetails) liveKnown = false;
      if (liveKnown) return 0;
      // Login-required / unplayable / age-gate responses are not
      // ours to rewrite.
      var ps = root.playabilityStatus;
      if (ps && ps.status && ps.status !== "OK") return 0;

      var removed = 0;
      var seen = typeof WeakSet === "function" ? new WeakSet() : null;
      var stack = [[root, 0]];
      var nodes = 0;
      while (stack.length) {
        var item = stack.pop();
        var obj = item[0], depth = item[1];
        if (!obj || typeof obj !== "object" || depth > 64) continue;
        if (seen) {
          if (seen.has(obj)) continue;
          seen.add(obj);
        }
        if (++nodes > 300000) break; // pathological payload: stop, keep what we have
        var keys = Object.keys(obj);
        for (var i = 0; i < keys.length; i++) {
          var k = keys[i];
          if (AD_KEYS[k]) {
            try { delete obj[k]; removed++; } catch (e) { /* frozen: skip */ }
          } else if (k !== "streamingData") {
            var v = obj[k];
            if (v && typeof v === "object") stack.push([v, depth + 1]);
          }
        }
      }
      return removed;
    } catch (e) {
      return 0; // fail-open
    }
  }

  // Prune a JSON text; returns the rewritten text, or null when
  // the original must be used as-is (no ad keys, parse failure,
  // live, login-required, ...). The indexOf fast path means
  // comment/next payloads without ad keys are never even parsed.
  function pruneJsonText(text) {
    try {
      if (typeof text !== "string" || !text) return null;
      if (text.indexOf("adPlacements") === -1 &&
          text.indexOf("adSlots") === -1 &&
          text.indexOf("playerAds") === -1) return null;
      var obj = JSON.parse(text);
      if (!pruneAds(obj)) return null;
      return JSON.stringify(obj);
    } catch (e) {
      return null; // fail-open: original response untouched
    }
  }

  function isPlayerOrNextUrl(url) {
    try {
      if (!url) return false;
      var u = new URL(String(url), location.href);
      if (u.hostname !== "youtube.com" && !/\.youtube\.com$/.test(u.hostname)) return false;
      return u.pathname === "/youtubei/v1/player" ||
             u.pathname === "/youtubei/v1/next";
    } catch (e) {
      return false;
    }
  }

  // ytInitialPlayerResponse: the initialization script runs
  // before YouTube's inline scripts, so an accessor installed
  // here sees (and prunes) the value the moment the page assigns
  // it, before the player reads it. configurable:true so the
  // page can still delete/redefine it exactly as before.
  var initialPlayerResponse;
  var initialHookOk = false;
  try {
    if (window.ytInitialPlayerResponse) {
      initialPlayerResponse = window.ytInitialPlayerResponse;
      if (enabled) pruneAds(initialPlayerResponse);
    }
    Object.defineProperty(window, "ytInitialPlayerResponse", {
      configurable: true,
      enumerable: true,
      get: function () { return initialPlayerResponse; },
      set: function (v) {
        try { if (enabled) pruneAds(v); } catch (e) { /* fail-open */ }
        initialPlayerResponse = v;
      }
    });
    initialHookOk = true;
  } catch (e) { /* fallback poll in tick() prunes in place */ }
  var lastInitialSeen = null;

  // fetch: only /youtubei/v1/player|next are inspected, via a
  // clone so the original body is never consumed; the original
  // response is returned unless pruning actually removed keys.
  try {
    if (typeof window.fetch === "function") {
      var origFetch = window.fetch;
      window.fetch = function (input) {
        var url = "";
        try { url = (input && input.url) || String(input || ""); } catch (e) { url = ""; }
        var promise = origFetch.apply(this, arguments);
        if (!isPlayerOrNextUrl(url) || !promise || typeof promise.then !== "function") {
          return promise;
        }
        return promise.then(function (res) {
          try {
            if (!enabled) return res;
            if (!res || typeof res.clone !== "function") return res;
            var ct = "";
            try { ct = (res.headers && res.headers.get("content-type")) || ""; } catch (e) { ct = ""; }
            if (ct && ct.indexOf("json") === -1 && ct.indexOf("text") === -1) return res;
            return res.clone().text().then(function (text) {
              var pruned = pruneJsonText(text);
              if (pruned == null) return res;
              var headers = null;
              try {
                headers = new Headers(res.headers);
                headers.delete("content-length");
                headers.delete("content-encoding");
              } catch (e) { headers = null; }
              return new Response(pruned, {
                status: res.status,
                statusText: res.statusText,
                headers: headers || undefined
              });
            }).catch(function () { return res; });
          } catch (e) {
            return res; // fail-open
          }
        });
      };
    }
  } catch (e) { /* fetch hook is best-effort */ }

  // XHR: same endpoints. responseText/response getters are
  // patched per-instance (only for matching requests) and prune
  // lazily once the request completes; every other request, and
  // every failure, reads the untouched original. State lives in
  // a WeakMap so a reused XHR object resets cleanly on open().
  try {
    var xhrProto = window.XMLHttpRequest && window.XMLHttpRequest.prototype;
    var descText = xhrProto && Object.getOwnPropertyDescriptor(xhrProto, "responseText");
    var descResponse = xhrProto && Object.getOwnPropertyDescriptor(xhrProto, "response");
    if (xhrProto && descText && descText.get && descResponse && descResponse.get &&
        typeof WeakMap === "function") {
      var xhrState = new WeakMap();
      var origOpen = xhrProto.open;
      xhrProto.open = function (method, url) {
        try {
          var st = xhrState.get(this);
          if (!st) { st = {}; xhrState.set(this, st); }
          st.url = url ? String(url) : "";
          st.textDone = false; st.text = null;
          st.respDone = false; st.resp = null;
          if (isPlayerOrNextUrl(st.url) && !st.patched) {
            st.patched = true;
            var self = this;
            Object.defineProperty(this, "responseText", {
              configurable: true,
              enumerable: true,
              get: function () {
                  var original = descText.get.call(self);
                  try {
                    if (!enabled || self.readyState !== 4 || !isPlayerOrNextUrl(st.url)) return original;
                  if (!st.textDone) {
                    st.textDone = true;
                    var pruned = pruneJsonText(original);
                    st.text = pruned == null ? original : pruned;
                  }
                  return st.text;
                } catch (e) { return original; }
              }
            });
            Object.defineProperty(this, "response", {
              configurable: true,
              enumerable: true,
              get: function () {
                  try {
                    if (!enabled) return descResponse.get.call(self);
                    if (!isPlayerOrNextUrl(st.url)) return descResponse.get.call(self);
                  var rt = self.responseType;
                  if (rt === "json") {
                    if (!st.respDone) {
                      st.respDone = true;
                      st.resp = descResponse.get.call(self);
                      try { pruneAds(st.resp); } catch (e) { /* fail-open */ }
                    }
                    return st.resp;
                  }
                  if (rt === "" || rt === "text") return self.responseText;
                  return descResponse.get.call(self); // blob/arraybuffer/document: untouched
                } catch (e) {
                  return descResponse.get.call(self);
                }
              }
            });
          }
        } catch (e) { /* fail-open: plain XHR */ }
        return origOpen.apply(this, arguments);
      };
    }
  } catch (e) { /* XHR hook is best-effort */ }

  // ---------------------------------------------------------------
  // Layer 2: cosmetic hiding
  // ---------------------------------------------------------------
  // One rule per selector so a single unknown/invalid selector
  // can never take the whole sheet down with it.
  var CSS_HIDE = [
    "ytd-display-ad-renderer",
    "ytd-promoted-sparkles-web-renderer",
    "ytd-promoted-sparkles-text-search-renderer",
    "ytd-promoted-video-renderer",
    "ytd-compact-promoted-video-renderer",
    "ytd-search-pyv-renderer",
    "ytd-ad-slot-renderer",
    "ytd-in-feed-ad-layout-renderer",
    "ytd-banner-promo-renderer",
    "ytd-primetime-promo-renderer",
    "ytd-background-promo-renderer",
    "ytd-brand-video-shelf-renderer",
    "ytd-brand-video-singleton-renderer",
    "ytd-video-masthead-ad-v3-renderer",
    "ytd-video-masthead-ad-advertiser-info-renderer",
    "ytd-action-companion-ad-renderer",
    "ytd-rich-item-renderer:has(ytd-ad-slot-renderer)",
    "ytd-rich-section-renderer:has(ytd-statement-banner-renderer)",
    'ytd-engagement-panel-section-list-renderer[target-id="engagement-panel-ads"]',
    "#player-ads",
    "#masthead-ad",
    ".ytp-ad-overlay-container",
    ".ytp-ad-text-overlay",
    ".ytp-ad-image-overlay",
    ".ytp-ad-survey",
    "ytd-statement-banner-renderer",
    ".ytd-mealbar-promo-renderer",
    "ytmusic-mealbar-promo-renderer",
    "ytd-enforcement-message-view-model"
  ].map(function (s) { return s + "{display:none!important}"; }).join("");

  function injectStyle() {
    try {
      var existing = document.getElementById("lokana-yt-adblock-style");
      if (!enabled) { if (existing) existing.remove(); return; }
      if (existing) return;
      var st = document.createElement("style");
      st.id = "lokana-yt-adblock-style";
      st.textContent = CSS_HIDE;
      (document.head || document.documentElement).appendChild(st);
    } catch (e) { /* page not ready yet; the observer retries */ }
  }

  // ---------------------------------------------------------------
  // Layer 3: aggressive auto-skip fallback
  // ---------------------------------------------------------------
  // State of the video before the current ad break started, saved
  // once per break so the content's own speed/mute can be restored
  // when the break ends. null while no ad is showing.
  var adState = null;

  // The Settings switch can turn the existing page controller off
  // immediately, rather than only affecting future webviews.
  function setEnabled(next) {
    enabled = !!next;
    window.__lokanaYtAdblockEnabled = enabled;
    if (!enabled) {
      if (adState) {
        try {
          if (adState.video) {
            adState.video.playbackRate = adState.rate;
            adState.video.muted = adState.muted;
          }
        } catch (e) { /* page may have replaced the video */ }
        adState = null;
      }
      try { var old = document.getElementById("lokana-yt-adblock-style"); if (old) old.remove(); } catch (e) {}
    } else {
      injectStyle();
    }
  }
  window.__lokanaSetYtAdblockEnabled = setEnabled;

  var SKIP_SELECTORS = [
    ".ytp-skip-ad-button",
    ".ytp-ad-skip-button",
    ".ytp-skip-ad-button-modern",
    ".ytp-ad-skip-button-modern",
    ".ytp-skip-ad-button-container button",
    ".ytp-ad-skip-button-container button",
    ".ytp-ad-skip-button-slot button",
    "button.ytp-skip-ad-button"
  ].join(",");

  function isVisible(el) {
    try {
      return !!(el && (el.offsetParent !== null ||
        (el.getClientRects && el.getClientRects().length)));
    } catch (e) { return false; }
  }

  function clickEl(el) {
    try {
      if (!el || el.disabled || !isVisible(el)) return false;
      el.click();
      return true;
    } catch (e) { return false; }
  }

  // Click every skip variant present (YouTube A/B-tests several
  // markups, sometimes two at once), plus overlay-ad close
  // buttons. Fallback: any player button whose class mentions
  // "skip" (covers renamed variants and localized labels, since
  // it keys on class, not text). Scoped to the player so page
  // chrome like "skip navigation" is never touched.
  function clickSkipButtons(player) {
    var clicked = false;
    try {
      var els = player.querySelectorAll(SKIP_SELECTORS);
      for (var i = 0; i < els.length; i++) {
        if (clickEl(els[i])) clicked = true;
      }
      if (!clicked) {
        var btns = player.querySelectorAll("button");
        for (var j = 0; j < btns.length; j++) {
          var cls = "";
          try { cls = String(btns[j].className || ""); } catch (e) { cls = ""; }
          if (cls.indexOf("skip") !== -1 && clickEl(btns[j])) clicked = true;
        }
      }
      var closes = document.querySelectorAll(
        ".ytp-ad-overlay-close-button, .ytp-ad-overlay-close-container button"
      );
      for (var k = 0; k < closes.length; k++) clickEl(closes[k]);
    } catch (e) { /* never break the page */ }
    return clicked;
  }

  // Returns true while an in-stream ad is showing (drives the
  // 250 ms check interval; idle checks run at 500 ms).
  function skipAds() {
    try {
      if (!enabled) return false;
      var player = document.querySelector(".html5-video-player");
      var video = player ? player.querySelector("video") : null;
      var adShowing = !!(player && player.classList &&
        (player.classList.contains("ad-showing") ||
         player.classList.contains("ad-interrupting")));

      if (!adShowing) {
        // Ad break over (or never started): hand the video back
        // exactly as it was before the break.
        if (adState) {
          var targets = [];
          if (video) targets.push(video);
          if (adState.video && adState.video !== video) targets.push(adState.video);
          for (var i = 0; i < targets.length; i++) {
            try { targets[i].playbackRate = adState.rate; } catch (e) {}
            try { targets[i].muted = adState.muted; } catch (e) {}
          }
          adState = null;
          // Sesudah iklan, konten kadang tertinggal paused.
          if (video && video.paused && !video.ended && player.classList.contains("playing-mode")) {
            try { var rp = video.play(); if (rp && rp.catch) rp.catch(function () {}); } catch (e) {}
          }
        }
        return false;
      }

      if (!video) return true;

      // First tick of a new break: remember the content's state.
      // (If the element was swapped mid-break, keep the original
      // saved state; it is restored onto both elements above.)
      if (!adState) {
        adState = {
          muted: !!video.muted,
          rate: video.playbackRate || 1,
          video: video
        };
      }

      clickSkipButtons(player);

      // Konservatif (video normal kadang berhenti di tengah):
      // hanya percepat bila UI iklan benar-benar terlihat dan
      // durasi pendek khas iklan. Tanpa seek-to-end (seek bisa
      // mengenai konten saat class ad-showing telat lepas) dan
      // tanpa 16x yang memicu stall/deteksi.
      var adUi = player.querySelector(".ytp-ad-player-overlay, .ytp-ad-text, .ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-preview-container");
      var adLike = !!adUi && isFinite(video.duration) && video.duration > 0 && video.duration <= 180;
      if (adLike) {
        try { video.muted = true; } catch (e) {}
        try { video.playbackRate = 8; } catch (e) {}
      }
      if (video.paused && !video.ended) {
        try {
          var p = video.play();
          if (p && typeof p.catch === "function") p.catch(function () {});
        } catch (e) {}
      }
      return true;
    } catch (e) {
      return false; /* never break the page */
    }
  }

  var tickQueued = false;
  function tick() {
    if (tickQueued) return;
    tickQueued = true;
    setTimeout(function () {
      tickQueued = false;
      injectStyle();
      // Fallback when the accessor could not be installed (late
      // injection): prune a newly assigned initial response in
      // place, once per distinct object.
      if (!initialHookOk) {
        try {
          var cur = window.ytInitialPlayerResponse;
          if (enabled && cur && cur !== lastInitialSeen) {
            lastInitialSeen = cur;
            pruneAds(cur);
          }
        } catch (e) { /* fail-open */ }
      }
      skipAds();
    }, 150);
  }

  function loop() {
    var adShowing = skipAds();
    setTimeout(loop, adShowing ? 250 : 1000);
  }

  function boot() {
    injectStyle();
    try {
      var obs = new MutationObserver(tick);
      obs.observe(document.documentElement, { childList: true, subtree: true });
    } catch (e) { /* interval below still covers skipping */ }
    loop();
  }

  if (document.documentElement) boot();
  else document.addEventListener("DOMContentLoaded", boot);
})();
