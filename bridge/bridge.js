// Sodium bridge (v0.10.0; trimmed in v0.10.3) — injected into
// every service page as an initialization script (main
// frame), alongside but separate from the YouTube adblock
// script. This is the page side of the page<->Sodium bridge
// (Jalur B): the foundation the v0.11.0 notification panel
// will stand on.
//
// The page reports to Sodium through WebView2's native host
// messaging: window.chrome.webview.postMessage(JSON string).
// Sodium's Rust side listens with ICoreWebView2's
// WebMessageReceived event (see attach_bridge in
// src-tauri/src/lib.rs). The channel is one-way data: the
// page can only SEND small, strictly-shaped reports; it
// cannot call any Sodium command, and Sodium never evaluates
// anything in response to a page message.
//
// History: v0.10.0–v0.10.2 also carried media detection,
// playback controls and a floating PiP button here. Agung
// tested them and decided to drop the whole media feature
// (28 Nov 2026), so v0.10.3 removed all of it. What remains
// is the bridge itself, the liveness hello, and the
// notification recorder — the parts the notification panel
// needs.
//
// Reports (JSON, versioned):
//   { v: 1, t: "hello" }   (v0.10.1 liveness: posted the
//     moment this script starts and again on
//     DOMContentLoaded; Rust counts ANY raw message as
//     bridge contact, and the hello is the script's own
//     proof of life — it lets the host distinguish "script
//     never ran" from "handler never registered")
//   { v: 1, t: "notif", title: "...", body: "...", tag: "..." }
//     (tag added in v0.14.1: the notification's own tag
//     from options.tag, "" when the page set none. Rust
//     mirrors Notification API semantics — a repeated tag
//     is the same notification updated, not a new one.)
//   { v: 1, t: "wa-chats", complete: false, chats: [...] }
//     (detail unread per chat dari DOM daftar chat WhatsApp;
//     state, bukan event notifikasi)
//   { v: 1, t: "wa-open-result", ok: true, reason: "" }
//   { v: 1, t: "pagepointer" }   (v0.12.2: a pointerdown
//     somewhere on the page, throttled here to at most one
//     per 500 ms. It is the outside-click signal for the
//     notification drawer: Rust acts on it only while the
//     drawer is open and drops it otherwise. The page is
//     never told the drawer's state — the gate is Rust-side.)
// Strings are length-capped here and re-clamped in Rust; the
// page is untrusted input either way.
//
// Notification recording (groundwork for the v0.11.0 panel):
// hooks the page-context Notification constructor and
// ServiceWorkerRegistration.showNotification. Notifications
// raised purely inside a service worker are caught by polling
// registration.getNotifications() while the page lives (WA).
(function () {
  "use strict";
  if (window.__sodiumBridge) return;
  window.__sodiumBridge = true;

  function host() {
    try {
      return window.chrome && window.chrome.webview ? window.chrome.webview : null;
    } catch (e) {
      return null;
    }
  }
  function post(obj) {
    var h = host();
    if (!h) return;
    try {
      h.postMessage(JSON.stringify(obj));
    } catch (e) { /* host gone mid-navigation: drop the report */ }
  }
  function cap(s, n) {
    s = s == null ? "" : String(s);
    return s.length > n ? s.slice(0, n) : s;
  }

  // Liveness hello (v0.10.1): posted immediately — if the
  // host object is not up yet at document start, post()
  // drops this silently and the DOMContentLoaded hello
  // below still lands.
  function hello() {
    post({ v: 1, t: "hello" });
  }
  hello();
  try {
    document.addEventListener("DOMContentLoaded", hello);
  } catch (e) { /* the immediate hello already went out */ }

  // ------------------------------------------------------------
  // Notification recording (panel arrives in v0.11.0; Rust
  // keeps these in memory only for now). Two page-side doors:
  // the Notification constructor and
  // ServiceWorkerRegistration.showNotification — the call most
  // sites make from the page before the worker displays it.
  // ------------------------------------------------------------
  // v0.14.1: the report carries the notification's tag
  // when the page set one (options.tag), and a short
  // same-page dedupe lives here: one visible notification
  // can occasionally be reported twice from one page (a
  // site calling both hooked doors for one event), so an
  // identical report inside 2 s is dropped before it
  // leaves the page. The durable dedupe is Rust-side (see
  // record_notification in src-tauri/src/lib.rs) — this
  // only trims the obvious same-page echo.
  var lastNotifKey = "";
  var lastNotifAt = 0;
  function reportNotif(title, body, tag) {
    title = cap(title, 300);
    body = cap(body, 1000);
    tag = cap(tag, 200);
    var key = title + "\n" + body + "\n" + tag;
    var now = Date.now();
    if (key === lastNotifKey && now - lastNotifAt < 2000) return;
    lastNotifKey = key;
    lastNotifAt = now;
    post({ v: 1, t: "notif", title: title, body: body, tag: tag });
  }
  try {
    var NativeNotification = window.Notification;
    if (NativeNotification && !NativeNotification.__sodiumHooked) {
      var WrappedNotification = function (title, options) {
        try {
          reportNotif(title, options && options.body, options && options.tag);
        } catch (e) { /* never break the page's notification */ }
        return new NativeNotification(title, options);
      };
      WrappedNotification.prototype = NativeNotification.prototype;
      Object.setPrototypeOf(WrappedNotification, NativeNotification);
      WrappedNotification.__sodiumHooked = true;
      window.Notification = WrappedNotification;
    }
  } catch (e) { /* leave the native constructor alone */ }
  try {
    if (window.ServiceWorkerRegistration && ServiceWorkerRegistration.prototype.showNotification) {
      var origShow = ServiceWorkerRegistration.prototype.showNotification;
      if (!origShow.__sodiumHooked) {
        var wrappedShow = function (title, options) {
          try {
            reportNotif(title, options && options.body, options && options.tag);
          } catch (e) { /* never break the page's notification */ }
          return origShow.call(this, title, options);
        };
        wrappedShow.__sodiumHooked = true;
        ServiceWorkerRegistration.prototype.showNotification = wrappedShow;
      }
    }
  } catch (e) { /* leave the native method alone */ }


  // WhatsApp Web menampilkan notifikasi persisten dari service
  // worker; hook page-side saja tidak melihatnya. Poll daftar
  // notifikasi SW tiap 10 detik, laporkan yang baru saja.
  var seenSwNotifs = {};
  function pollSwNotifs() {
    try {
      if (location.hostname !== "web.whatsapp.com") return;
      if (!navigator.serviceWorker || !window.Notification || Notification.permission !== "granted") return;
      var regsPromise = navigator.serviceWorker.getRegistrations
        ? navigator.serviceWorker.getRegistrations()
        : navigator.serviceWorker.getRegistration().then(function (r) { return r ? [r] : []; });
      regsPromise.then(function (regs) {
        return Promise.all((regs || []).map(function (reg) {
          return reg && reg.getNotifications ? reg.getNotifications() : [];
        })).then(function (lists) {
          var list = [].concat.apply([], lists);
          (list || []).forEach(function (n) {
            var key = (n.tag || "") + "\n" + (n.title || "") + "\n" + (n.body || "") + "\n" + (n.timestamp || 0);
            if (seenSwNotifs[key]) return;
            seenSwNotifs[key] = 1;
            if (Object.keys(seenSwNotifs).length > 200) seenSwNotifs = { [key]: 1 };
            reportNotif(n.title, n.body, n.tag);
          });
        });
      }).catch(function () {});
    } catch (e) {}
  }
  setInterval(pollSwNotifs, 10000);
  setTimeout(pollSwNotifs, 1000);


  // ------------------------------------------------------------
  // Detail chat WhatsApp belum dibaca (v0.3.19-26).
  // Service worker hanya memberi event notifikasi; daftar chat
  // yang sudah lama unread tidak pernah jadi event. Karena itu
  // panel membaca baris daftar chat yang sedang dirender WA Web.
  // Daftar WA virtualized: snapshot ini jujur complete=false
  // kecuali seluruh daftar muat di viewport. UI merekonsiliasi
  // jumlah detail dengan badge judul dan menampilkan sisanya.
  // Tidak ada kirim/balas otomatis; klik hanya atas perintah
  // eksplisit pengguna dari panel Lokana.
  // ------------------------------------------------------------
  function waClean(s, n) {
    return cap(String(s == null ? "" : s).replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, " ").replace(/\s+/g, " ").trim(), n);
  }
  function waRows() {
    var pane = document.querySelector("#pane-side");
    if (!pane) return [];
    var rows = pane.querySelectorAll('[aria-label="Chat list"] [role="row"], [role="row"][data-testid^="list-item"], [role="listitem"]');
    if (!rows.length) rows = pane.querySelectorAll('[role="row"]');
    return Array.prototype.slice.call(rows);
  }
  function waName(row) {
    var el = row.querySelector('[data-testid="cell-frame-title"] span[title], [data-testid="cell-frame-title"] [title], span[title]');
    var name = el ? (el.getAttribute("title") || el.textContent) : "";
    if (!name) {
      var title = row.querySelector('[data-testid="cell-frame-title"]');
      name = title ? title.textContent : "";
    }
    return waClean(name, 120);
  }
  function waUnread(row) {
    var found = 0;
    var nodes = row.querySelectorAll("[aria-label], [data-testid*='unread'], [data-testid*='badge']");
    Array.prototype.forEach.call(nodes, function (el) {
      var label = String(el.getAttribute("aria-label") || "");
      var m = label.match(/(\d{1,4})\s*(?:pesan belum dibaca|unread messages?|mensajes no le[ií]dos)/i);
      if (m) found = Math.max(found, parseInt(m[1], 10) || 0);
      var testid = String(el.getAttribute("data-testid") || "");
      var text = waClean(el.textContent, 12);
      if (/unread|badge/i.test(testid) && /^\d{1,4}\+?$/.test(text)) {
        found = Math.max(found, parseInt(text, 10) || 0);
      }
    });
    if (!found) {
      Array.prototype.forEach.call(row.querySelectorAll("span"), function (el) {
        var text = waClean(el.textContent, 12);
        if (!/^\d{1,3}\+?$/.test(text)) return;
        var cls = String(el.className || "");
        var label = String(el.getAttribute("aria-label") || "");
        if (/unread|badge/i.test(cls + " " + label)) found = Math.max(found, parseInt(text, 10) || 0);
      });
    }
    return found;
  }
  function waTime(row, lines) {
    var el = row.querySelector('[data-testid="cell-frame-primary-detail"], [data-testid="cell-frame-secondary-detail"]');
    var value = el ? waClean(el.textContent, 40) : "";
    if (value) return value;
    for (var i = 0; i < lines.length; i++) {
      if (/^(\d{1,2}[.:]\d{2}|kemarin|yesterday|senin|selasa|rabu|kamis|jumat|sabtu|minggu|monday|tuesday|wednesday|thursday|friday|saturday|sunday|\d{1,2}[\/-]\d{1,2}([\/-]\d{2,4})?)$/i.test(lines[i])) return lines[i];
    }
    return "";
  }
  function waPreview(row, name, timeLabel, unread) {
    var el = row.querySelector('[data-testid="cell-frame-secondary"], [data-testid="last-message"], [data-testid="cell-frame-subtitle"]');
    var value = el ? waClean(el.textContent, 240) : "";
    if (value && value !== name) return value;
    var lines = String(row.innerText || row.textContent || "").split(/\n+/).map(function (x) { return waClean(x, 240); }).filter(Boolean);
    lines = lines.filter(function (line) {
      return line !== name && line !== timeLabel && line !== String(unread) && line !== unread + "+" &&
        !/^\d{1,4}\s*(pesan belum dibaca|unread messages?)$/i.test(line);
    });
    return lines.length ? lines[lines.length - 1] : "";
  }
  function waExtract(row, index, occurrence) {
    var name = waName(row);
    if (!name) return null;
    var unread = waUnread(row);
    if (!unread) return null;
    var lines = String(row.innerText || row.textContent || "").split(/\n+/).map(function (x) { return waClean(x, 240); }).filter(Boolean);
    var timeLabel = waTime(row, lines);
    var preview = waPreview(row, name, timeLabel, unread);
    var icons = Array.prototype.map.call(row.querySelectorAll("[data-icon]"), function (el) {
      return String(el.getAttribute("data-icon") || "");
    }).join(" ");
    var labels = Array.prototype.map.call(row.querySelectorAll("[aria-label]"), function (el) {
      return String(el.getAttribute("aria-label") || "");
    }).join(" ");
    var fingerprint = name.toLowerCase() + "|" + preview.toLowerCase();
    occurrence[fingerprint] = (occurrence[fingerprint] || 0) + 1;
    return {
      chat_key: fingerprint + "|" + occurrence[fingerprint],
      name: name,
      preview: preview,
      time_label: timeLabel,
      unread: unread,
      muted: /volume-off|mute|dibisukan|muted/i.test(icons + " " + labels),
      pinned: /(^|\s)pin($|\s)|pinned|disematkan/i.test(icons + " " + labels),
      order: index
    };
  }
  var lastWaChatsHash = "";
  function reportWaChats() {
    try {
      if (location.hostname !== "web.whatsapp.com") return;
      var pane = document.querySelector("#pane-side");
      if (!pane) return;
      var occurrence = {};
      var chats = [];
      waRows().forEach(function (row, index) {
        var chat = waExtract(row, index, occurrence);
        if (chat && chats.length < 40) chats.push(chat);
      });
      var scroller = pane.querySelector('[aria-label="Chat list"]') || pane;
      var complete = !scroller || scroller.scrollHeight <= scroller.clientHeight + 4;
      var payload = { v: 1, t: "wa-chats", complete: complete, chats: chats };
      var hash = JSON.stringify(payload);
      if (hash === lastWaChatsHash) return;
      lastWaChatsHash = hash;
      post(payload);
    } catch (e) {}
  }
  var waChatsTimer = 0;
  function scheduleWaChats() {
    if (waChatsTimer) return;
    waChatsTimer = setTimeout(function () { waChatsTimer = 0; reportWaChats(); }, 700);
  }
  try {
    if (location.hostname === "web.whatsapp.com") {
      setInterval(reportWaChats, 5000);
      setTimeout(reportWaChats, 1200);
      var waObserver = new MutationObserver(scheduleWaChats);
      var startWaObserver = function () {
        var pane = document.querySelector("#pane-side");
        if (pane) waObserver.observe(pane, { childList: true, subtree: true, characterData: true });
        else setTimeout(startWaObserver, 1500);
      };
      startWaObserver();
    }
  } catch (e) {}

  // Klik chat tepat atas perintah panel. Cari ulang saat klik,
  // gulir daftar virtual bila perlu, dan jangan klik bila
  // kandidat nama+preview ambigu.
  function waFindRow(name, preview, done, strict) {
    var wantedName = waClean(name, 120).toLowerCase();
    var wantedPreview = waClean(preview, 240).toLowerCase();
    var pane = document.querySelector("#pane-side");
    var scroller = pane && (pane.querySelector('[aria-label="Chat list"]') || pane);
    var originalScroll = scroller ? scroller.scrollTop : 0;
    function candidates() {
      var exact = [], byName = [];
      waRows().forEach(function (row) {
        var chatName = waName(row);
        if (!chatName || chatName.toLowerCase() !== wantedName) return;
        var unread = waUnread(row);
        var lines = String(row.innerText || row.textContent || "").split(/\n+/).map(function (x) { return waClean(x, 240); }).filter(Boolean);
        var chatPreview = waPreview(row, chatName, waTime(row, lines), unread).toLowerCase();
        byName.push(row);
        if (!wantedPreview || chatPreview === wantedPreview) exact.push(row);
      });
      return strict ? exact : (exact.length ? exact : byName);
    }
    function fail(reason) {
      if (scroller) scroller.scrollTop = originalScroll;
      done(null, reason);
    }
    var step = 0;
    var strictHits = [];
    function search() {
      var found = candidates();
      if (strict) {
        // Mode kirim: pindai seluruh daftar dulu. Duplikat
        // nama+preview di bawah fold juga ambigu; preview
        // berubah = batal, tidak ada fallback nama saja.
        if (!wantedPreview) { fail("preview-changed"); return; }
        found.forEach(function () {
          strictHits.push(scroller ? scroller.scrollTop : 0);
        });
        var far = strictHits.some(function (a) {
          return strictHits.some(function (b) { return Math.abs(a - b) > 120; });
        });
        if (found.length > 1 || far) { fail("ambiguous"); return; }
        if (!scroller || step >= 40) {
          if (found.length === 1) { done(found[0], ""); return; }
          if (strictHits.length) {
            // Ketemu di posisi scroll sebelumnya: kembali
            // ke sana dan ambil barisnya.
            scroller.scrollTop = strictHits[0];
            setTimeout(function () {
              var again = candidates();
              if (again.length === 1) done(again[0], "");
              else fail(again.length > 1 ? "ambiguous" : "preview-changed");
            }, 200);
            return;
          }
          fail("preview-changed"); return;
        }
        var beforeS = scroller.scrollTop;
        scroller.scrollTop = beforeS + Math.max(240, scroller.clientHeight * 0.8);
        step++;
        setTimeout(function () {
          if (scroller.scrollTop === beforeS && step > 1) { step = 40; }
          search();
        }, 140);
        return;
      }
      if (found.length === 1) { done(found[0], ""); return; }
      if (found.length > 1) { fail("ambiguous"); return; }
      if (!scroller || step >= 40) { fail("not-found"); return; }
      var before = scroller.scrollTop;
      scroller.scrollTop = before + Math.max(240, scroller.clientHeight * 0.8);
      step++;
      setTimeout(function () {
        if (scroller.scrollTop === before && step > 1) {
          var again = candidates();
          if (again.length === 1) done(again[0], "");
          else fail(again.length > 1 ? "ambiguous" : "not-found");
          return;
        }
        search();
      }, 140);
    }
    if (scroller) scroller.scrollTop = 0;
    setTimeout(search, 80);
  }
  function waClickRow(row) {
    var target = row.querySelector('[data-testid="cell-frame-container"], [data-testid="cell-frame-title"]') || row;
    ["pointerdown", "mousedown", "pointerup", "mouseup", "click"].forEach(function (type) {
      try { target.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, view: window })); } catch (e) {}
    });
    if (typeof target.click === "function") target.click();
  }
  window.__lokanaOpenWaChat = function (name, preview) {
    waFindRow(name, preview, function (row, reason) {
      if (row) waClickRow(row);
      post({ v: 1, t: "wa-open-result", ok: !!row, reason: cap(reason || "", 80) });
    });
  };

  // Balas chat dari panel notifikasi (v0.3.20). Hanya jalan
  // atas perintah eksplisit pengguna sesudah konfirmasi di UI
  // Lokana; tidak ada auto-send. Pengaman berlapis:
  // 1) chat harus ketemu unik (nama+preview), ambigu = batal;
  // 2) header chat terbuka harus cocok nama tujuan;
  // 3) composer yang sudah berisi draft pengguna TIDAK
  //    ditimpa — batal dengan alasan composer-not-empty;
  // 4) sesudah klik kirim, terkirim diverifikasi (composer
  //    kosong kembali / bubble keluar terakhir berisi teks);
  //    tidak terverifikasi = dilaporkan gagal, bukan sukses.
  var waReplyBusy = false;
  var waReplyCancelled = false;
  window.__lokanaCancelWaReply = function () { waReplyCancelled = true; };
  window.__lokanaReplyWaChat = function (name, preview, text, nonce) {
    var wantedName = waClean(name, 120);
    var body = String(text == null ? "" : text).slice(0, 2000);
    function finish(ok, reason) {
      waReplyBusy = false;
      post({ v: 1, t: "wa-reply-result", nonce: cap(nonce || "", 80), ok: !!ok, reason: cap(reason || "", 80) });
    }
    if (!body.trim()) { finish(false, "empty"); return; }
    if (String(text == null ? "" : text).length > 2000) { finish(false, "too-long"); return; }
    if (waReplyBusy) { finish(false, "busy"); return; }
    waReplyBusy = true;
    waReplyCancelled = false;
    waFindRow(name, preview, function (row, reason) {
      if (waReplyCancelled) { finish(false, "cancelled"); return; }
      if (!row) { finish(false, reason || "not-found"); return; }
      waClickRow(row);
      var tries = 0;
      function composer() {
        return document.querySelector(
          '#main footer [data-testid="conversation-compose-box-input"], ' +
          '#main footer div[contenteditable="true"][data-tab], ' +
          '#main footer div[contenteditable="true"]');
      }
      function headerName() {
        var el = document.querySelector(
          '#main header [data-testid="conversation-info-header-chat-title"], ' +
          '#main header span[title], #main header [title]');
        return el ? waClean(el.getAttribute("title") || el.textContent, 120) : "";
      }
      function waitOpen() {
        var box = composer();
        var head = headerName();
        if (box && head && head.toLowerCase() === wantedName.toLowerCase()) { fill(box); return; }
        if (++tries > 40) { finish(false, head ? "wrong-chat" : "not-opened"); return; }
        setTimeout(waitOpen, 150);
      }
      var bubblesBefore = document.querySelectorAll('#main .message-out').length;
      function normText(v) { return waClean(v, 2100).replace(/\s+/g, " ").trim(); }
      function fill(box) {
        if (waReplyCancelled) { finish(false, "cancelled"); return; }
        var existing = waClean(box.innerText || box.textContent, 400);
        var pending = document.querySelector(
          '#main footer [data-testid="quoted-message"], #main footer [data-testid*="quote"], ' +
          '#main footer [data-testid*="attachment"]');
        if (existing || pending) { finish(false, "composer-not-empty"); return; }
        try { box.focus(); } catch (e) {}
        var inserted = false;
        try { inserted = document.execCommand("insertText", false, body); } catch (e) {}
        setTimeout(function () {
          // Tunggu dulu sebelum fallback: insertText yang
          // terbaca terlambat tidak boleh disisipkan dua kali.
          if (normText(box.innerText || box.textContent) !== normText(body)) {
            try {
              box.dispatchEvent(new InputEvent("beforeinput", { bubbles: true, cancelable: true, inputType: "insertText", data: body }));
            } catch (e) {}
          }
          setTimeout(function () {
            if (waReplyCancelled) { finish(false, "cancelled"); return; }
            // Verifikasi ulang sesaat sebelum klik kirim:
            // header masih chat tujuan dan isi composer
            // persis teks yang dikonfirmasi.
            var head = headerName();
            if (!head || head.toLowerCase() !== wantedName.toLowerCase()) { finish(false, "wrong-chat"); return; }
            var live = composer();
            if (!live || normText(live.innerText || live.textContent) !== normText(body)) {
              finish(false, "fill-failed"); return;
            }
            var send = document.querySelector(
              '#main footer [data-testid="send"], #main footer button[aria-label="Kirim"], ' +
              '#main footer button[aria-label="Send"], #main footer [data-icon="send"]');
            var btn = send && (send.tagName === "BUTTON" ? send : send.closest("button") || send);
            if (!btn) { finish(false, "send-not-found"); return; }
            btn.click();
            verify(0);
          }, 250);
        }, 250);
      }
      function verify(n) {
        var box = composer();
        var left = box ? waClean(box.innerText || box.textContent, 2100) : "";
        var bubbles = document.querySelectorAll('#main [data-testid="msg-container"] .message-out, #main .message-out');
        var lastOut = bubbles.length ? waClean(bubbles[bubbles.length - 1].innerText || bubbles[bubbles.length - 1].textContent, 2100) : "";
        if (!left && bubbles.length > bubblesBefore && lastOut.indexOf(waClean(body, 120)) >= 0) { finish(true, ""); return; }
        if (n > 30) { finish(false, "unverified"); return; }
        setTimeout(function () { verify(n + 1); }, 300);
      }
      setTimeout(waitOpen, 350);
    }, true);
  };

  // ------------------------------------------------------------
  // Outside-click signal for the notification drawer
  // (v0.12.2). The drawer leaves the service visible and
  // clickable beside it, but clicks on this page land in a
  // native webview whose events the UI can never see — so
  // the page reports its own pointerdowns and Rust decides
  // what they mean. Rust ignores the report entirely unless
  // the drawer is open; then the UI closes the drawer
  // through its normal close path (the same one the X
  // button and Escape use). The page is never told whether
  // the drawer is open: the gate lives in Rust, and this
  // listener runs the same on every page.
  //
  // Throttled to at most one report per 500 ms: a second
  // press inside the window could only repeat a close the
  // first one already triggered. The event itself is never
  // touched — the closing click still lands on the page,
  // exactly as a click outside a drawer should. Clicks
  // inside iframes happen in child documents and do not
  // reach this listener; that gap is known and accepted.
  // ------------------------------------------------------------
  var lastPointerAt = 0;
  // Esc/F11 dari dalam halaman (v0.3.20): host yang
  // memutuskan; fullscreen HTML5 tetap urusan Chromium.
  try {
    document.addEventListener("keydown", function (e) {
      var t = e.target;
      var typing = t && (t.isContentEditable || /INPUT|TEXTAREA|SELECT/.test(t.tagName || ""));
      if (typing) return;
      if (e.key === "F11" || e.key === "Escape") {
        post({ v: 1, t: "fs-key", key: e.key });
      }
    }, true);
  } catch (e) {}
  try {
    document.addEventListener("pointerdown", function () {
      var now = Date.now();
      if (now - lastPointerAt < 500) return;
      lastPointerAt = now;
      post({ v: 1, t: "pagepointer" });
    }, true);
  } catch (e) { /* no signal: the drawer keeps its X / Esc */ }
})();
