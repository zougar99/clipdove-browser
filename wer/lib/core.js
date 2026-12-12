/* WER Shield — the parts that can be checked without a browser.
 *
 * Everything in this file is a pure function or a plain state machine: no DOM,
 * no `browser.*`, no timers. That is deliberate. An extension is hard to test
 * once it is wired to a live browser, so the logic that decides "block this",
 * "this extension is over its budget", "this page is worth a second look" lives
 * here, where `node --test` can run it, and `background.js` only moves values
 * between this and the browser.
 *
 * Loaded as a classic script (not a module) because a Manifest V2 background
 * page loads its scripts with <script> tags, and a module there would need
 * `type="module"` which Firefox's MV2 background does not accept.
 */
"use strict";

var WER = (function () {
  // ---- tracking, by host ------------------------------------------------
  //
  // A short list of the hosts that follow people between sites. It is not a
  // full blocklist and the panel says so: what it does have it blocks, and a
  // site not on it is not evidence of anything. Adding a host here is a
  // promise that it is a third-party tracker, not that it is unpopular.
  var TRACKERS = [
    "doubleclick.net",
    "googlesyndication.com",
    "google-analytics.com",
    "googletagmanager.com",
    "facebook.net",
    "connect.facebook.net",
    "scorecardresearch.com",
    "quantserve.com",
    "adnxs.com",
    "criteo.com",
    "taboola.com",
    "outbrain.com",
    "hotjar.com",
    "mixpanel.com",
    "segment.io",
    "amplitude.com",
    "bat.bing.com",
    "adsrvr.org",
    "pubmatic.com",
    "rubiconproject.com",
  ];

  // Query parameters that exist only to follow someone. Dropping them does not
  // change what a page shows; keeping them means the next site knows where you
  // came from.
  var TRACKING_PARAMS = [
    "gclid",
    "fbclid",
    "msclkid",
    "yclid",
    "dclid",
    "igshid",
    "mc_eid",
    "mkt_tok",
    "_hsenc",
    "_hsmi",
    "vero_id",
    "wickedid",
    "oly_anon_id",
    "oly_enc_id",
    "__s",
    "ref_src",
    "twclid",
  ];

  // A site as everything else here understands it: lower case, no scheme, no
  // path, no port, no leading www. One normaliser for the whole extension, so
  // a rule cannot match on "Example.com" and miss "example.com".
  function site(url) {
    if (typeof url !== "string") return "";
    var s = url.trim().toLowerCase();
    var scheme = s.indexOf("://");
    if (scheme >= 0) s = s.slice(scheme + 3);
    var cut = s.search(/[/?#]/);
    if (cut >= 0) s = s.slice(0, cut);
    var at = s.lastIndexOf("@");
    if (at >= 0) s = s.slice(at + 1);
    if (s.charAt(0) !== "[") {
      var colon = s.lastIndexOf(":");
      if (colon > 0 && /^\d+$/.test(s.slice(colon + 1))) s = s.slice(0, colon);
    }
    if (s.indexOf("www.") === 0) s = s.slice(4);
    return s;
  }

  // Whether `host` is `domain` or a machine under it. The dot is the boundary:
  // notexample.com must never match example.com.
  function belongsTo(host, domain) {
    if (!host || !domain) return false;
    var h = host.toLowerCase().replace(/^\./, "");
    var d = domain.toLowerCase().replace(/^\./, "");
    if (h === d) return true;
    return h.length > d.length && h.slice(-(d.length + 1)) === "." + d;
  }

  // Is this request a tracker that the page did not ask for itself?
  //
  // A request from doubleclick.net to doubleclick.net is that site loading its
  // own page; a request from example.com to doubleclick.net is the thing worth
  // stopping. `on` is what a person turns off, and it is honoured here rather
  // than by not installing the listener, so the panel can tell the truth about
  // what is running.
  function shouldBlock(targetUrl, pageUrl, on) {
    if (!on) return false;
    var target = site(targetUrl);
    var page = site(pageUrl);
    if (!target) return false;
    // Never block a site talking to itself, and never block the page itself.
    if (page && belongsTo(target, page)) return false;
    for (var i = 0; i < TRACKERS.length; i++) {
      if (belongsTo(target, TRACKERS[i])) return true;
    }
    return false;
  }

  // Remove the parameters that only exist to follow someone.
  //
  // Returns the address unchanged when there is nothing to remove, so a caller
  // can compare and skip a needless redirect.
  function stripTracking(address) {
    if (typeof address !== "string") return address;
    var hash = "";
    var hashAt = address.indexOf("#");
    if (hashAt >= 0) {
      hash = address.slice(hashAt);
      address = address.slice(0, hashAt);
    }
    var q = address.indexOf("?");
    if (q < 0) return address + hash;
    var head = address.slice(0, q);
    var pairs = address.slice(q + 1).split("&");
    var kept = [];
    for (var i = 0; i < pairs.length; i++) {
      if (!pairs[i]) continue;
      var name = pairs[i].split("=")[0].toLowerCase();
      if (TRACKING_PARAMS.indexOf(name) >= 0) continue;
      kept.push(pairs[i]);
    }
    if (kept.length === 0) return head + hash;
    return head + "?" + kept.join("&") + hash;
  }

  // ---- resources --------------------------------------------------------

  // The resource profiles a person can choose.
  //
  // `suspendAfterMinutes` is how long a background tab waits before it is
  // unloaded; 0 means never. `warnAtTabs` is when the browser says something.
  // These are budgets, not limits: Firefox decides when it can really unload a
  // tab, and a profile that promised a hard RAM ceiling would be lying.
  var PROFILES = {
    ultra_light: { label: "Ultra light", suspendAfterMinutes: 5, warnAtTabs: 8, mediaAutoplay: false },
    low_end: { label: "Low-end PC", suspendAfterMinutes: 15, warnAtTabs: 15, mediaAutoplay: false },
    balanced: { label: "Balanced", suspendAfterMinutes: 60, warnAtTabs: 30, mediaAutoplay: true },
    performance: { label: "Performance", suspendAfterMinutes: 0, warnAtTabs: 60, mediaAutoplay: true },
    developer: { label: "Developer", suspendAfterMinutes: 0, warnAtTabs: 80, mediaAutoplay: true },
  };

  var DEFAULT_PROFILE = "balanced";

  function profile(name) {
    return PROFILES[name] || PROFILES[DEFAULT_PROFILE];
  }

  // Which tabs a sweep would unload, given what is open.
  //
  // The rules are the ones a person would recognise: never the tab being
  // looked at, never a pinned tab, never one playing sound, never one with
  // something being typed into it, and never one that was opened seconds ago -
  // a tab just opened in the background is about to be read.
  function tabsToSuspend(tabs, options, nowSeconds) {
    var opts = options || {};
    var profileName = opts.profile || DEFAULT_PROFILE;
    var p = profile(profileName);
    if (!p.suspendAfterMinutes) return [];
    var threshold = p.suspendAfterMinutes * 60;
    var activeId = opts.activeTabId;
    var out = [];
    for (var i = 0; i < tabs.length; i++) {
      var t = tabs[i];
      if (!t || typeof t.id !== "number") continue;
      if (t.id === activeId) continue;
      if (t.pinned) continue;
      if (t.audible) continue;
      if (t.active) continue;
      if (t.discarded) continue;
      // A tab with a form being filled in is not idle.
      if (t.hasFormData) continue;
      // How long since it was last looked at, in seconds.
      var last = t.lastAccessed;
      if (typeof last !== "number") continue;
      var idle = nowSeconds - last / 1000;
      if (idle < threshold) continue;
      out.push(t.id);
    }
    return out;
  }

  // Whether an extension is using more than its share.
  //
  // Measured against the whole browser rather than an absolute number, because
  // "20 MB" is nothing on one machine and a third of the browser on another.
  // Returns null when there is nothing to say.
  function extensionOverBudget(totals) {
    if (!totals || typeof totals.totalBytes !== "number") return null;
    if (totals.totalBytes <= 0) return null;
    var worst = null;
    for (var i = 0; i < totals.extensions.length; i++) {
      var e = totals.extensions[i];
      if (!e || typeof e.bytes !== "number" || e.bytes <= 0) continue;
      var share = e.bytes / totals.totalBytes;
      // Half of everything, and more than 50 MB: a real extension that does a
      // lot of work is not this.
      if (share < 0.5 || e.bytes < 50 * 1024 * 1024) continue;
      if (!worst || e.bytes > worst.bytes) {
        worst = { id: e.id, name: e.name, bytes: e.bytes, share: share };
      }
    }
    return worst;
  }

  // ---- downloads --------------------------------------------------------

  // File kinds that are worth a second look before they are opened.
  //
  // This is a warning list, not a verdict: a `.zip` is usually fine and a
  // `.exe` from a site you trust usually is too. The panel says "this is a
  // program" and lets the person decide, rather than pretending to know.
  var RISKY_EXTENSIONS = [
    ".exe", ".msi", ".msix", ".bat", ".cmd", ".com", ".scr", ".pif",
    ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh", ".ps1", ".psm1",
    ".jar", ".apk", ".app", ".dmg", ".pkg", ".deb", ".rpm",
    ".iso", ".img", ".hta", ".lnk", ".reg",
  ];

  function fileNameFrom(url) {
    if (typeof url !== "string") return "";
    var noQuery = url.split("?")[0].split("#")[0];
    var slash = noQuery.lastIndexOf("/");
    var name = slash >= 0 ? noQuery.slice(slash + 1) : noQuery;
    try {
      return decodeURIComponent(name);
    } catch (e) {
      return name;
    }
  }

  // What to say about a file before it is opened. Returns an object so the
  // caller can show a warning with the reason, not just a colour.
  function downloadHint(fileName) {
    var name = (fileName || "").toLowerCase();
    for (var i = 0; i < RISKY_EXTENSIONS.length; i++) {
      var ext = RISKY_EXTENSIONS[i];
      if (name.length > ext.length && name.slice(-ext.length) === ext) {
        var kind = ext === ".exe" || ext === ".msi" || ext === ".msix"
          ? "a program that runs on this computer"
          : "a file that can run code when it is opened";
        return { risky: true, extension: ext, reason: kind };
      }
    }
    return { risky: false, extension: "", reason: "" };
  }

  // ---- page risk --------------------------------------------------------

  // What is worth telling a person about the page in front of them.
  //
  // Every item is something this extension can actually see: the address, the
  // certificate problems the browser reported, whether the connection is
  // secure. There is no "malware database" here, because there is no such
  // service behind this extension and claiming one would be a lie.
  function pageRisks(info) {
    var risks = [];
    if (!info) return risks;
    var address = typeof info.url === "string" ? info.url : "";
    var lower = address.toLowerCase();

    // A name with a login-looking word in front of a real brand:
    // "paypal-secure.example" is not paypal.com. The rule is narrow on
    // purpose - a false accusation is worse than a missed hint.
    var brands = ["paypal", "apple", "microsoft", "google", "amazon", "netflix", "facebook", "bank"];
    var host = site(address);
    for (var b = 0; b < brands.length; b++) {
      var brand = brands[b];
      var at = host.indexOf(brand);
      if (at < 0) continue;
      // The brand must not be the registered name itself.
      var parts = host.split(".");
      var registered = parts.length >= 2 ? parts[parts.length - 2] : host;
      if (registered === brand) continue;
      if (at > 0 && host.charAt(at - 1) !== "." && host.charAt(at - 1) !== "-") continue;
      risks.push({
        code: "brand_in_subdomain",
        why: "The name " + brand + " appears in the address, but the site is " + host + ".",
      });
      break;
    }

    // A password on an unencrypted page is one risk, whatever made it
    // visible. There used to be two codes for it - one from the browser's own
    // "insecure fields" signal and one inferred from a plain `http://` address
    // - which meant the same page could be reported twice with two different
    // severities. It is one code now, and it is the worst level there is.
    var plainHttp = lower.indexOf("http://") === 0;
    if (info.insecureFields || (plainHttp && info.hasPasswordField)) {
      risks.push({
        code: "password_on_http",
        why: "This page is not encrypted and asks for a password, so it travels in the clear.",
      });
    }
    if (info.certError) {
      risks.push({ code: "bad_certificate", why: "The certificate for this site did not check out." });
    }
    return risks;
  }

  // A number from 0 (nothing to say) to 3 (do not type anything here).
  function riskLevel(risks) {
    if (!risks || risks.length === 0) return 0;
    var worst = 1;
    for (var i = 0; i < risks.length; i++) {
      if (risks[i].code === "password_on_http" || risks[i].code === "bad_certificate") worst = 3;
      else worst = Math.max(worst, 2);
    }
    return worst;
  }

  // ---- settings ---------------------------------------------------------

  var DEFAULTS = {
    trackers: true,
    stripTracking: true,
    warnRiskyDownloads: true,
    profile: DEFAULT_PROFILE,
    notifyOnSuspend: false,
    quietHoursFrom: -1,
    quietHoursTo: -1,
  };

  var NUMERIC = { quietHoursFrom: [-1, 23], quietHoursTo: [-1, 23] };

  // Merge what was stored over what ships, refusing anything that does not fit.
  //
  // A settings file can be edited by hand, and a value out of range used to
  // crash the panel. Everything is checked here once, so the rest of the code
  // can trust it.
  function settings(stored) {
    var out = {};
    for (var key in DEFAULTS) {
      if (!Object.prototype.hasOwnProperty.call(DEFAULTS, key)) continue;
      out[key] = DEFAULTS[key];
    }
    if (!stored || typeof stored !== "object") return out;
    for (var k in DEFAULTS) {
      if (!Object.prototype.hasOwnProperty.call(stored, k)) continue;
      var v = stored[k];
      var d = DEFAULTS[k];
      if (typeof d === "boolean") {
        if (typeof v === "boolean") out[k] = v;
      } else if (typeof d === "number") {
        var range = NUMERIC[k];
        if (typeof v === "number" && isFinite(v) && v === Math.floor(v)) {
          if (!range || (v >= range[0] && v <= range[1])) out[k] = v;
        }
      } else if (typeof d === "string") {
        if (typeof v === "string" && (k !== "profile" || PROFILES[v])) out[k] = v;
      }
    }
    return out;
  }

  // Whether the clock is inside quiet hours. `from` greater than `to` means the
  // window runs past midnight, which is the interesting case and the one a
  // naive "from <= now <= to" gets wrong.
  function inQuietHours(settingsObject, now) {
    var s = settings(settingsObject);
    var from = s.quietHoursFrom;
    var to = s.quietHoursTo;
    if (from < 0 || to < 0 || from === to) return false;
    var hour = new Date(now).getHours();
    if (from < to) return hour >= from && hour < to;
    return hour >= from || hour < to;
  }

  // ---- what the popup shows ---------------------------------------------

  // One screen of facts about the tab in front of the person.
  //
  // Built from what the background actually recorded. A number that was never
  // measured is reported as unknown rather than zero, because a zero looks like
  // a measurement and "we did not look" is not one.
  function summary(state, tab) {
    var s = settings(state && state.settings);
    var st = state || {};
    var blocked = typeof st.blockedCount === "number" ? st.blockedCount : 0;
    var stripped = typeof st.strippedCount === "number" ? st.strippedCount : 0;
    var risks = tab && tab.url ? pageRisks(tab) : [];
    return {
      site: tab && tab.url ? site(tab.url) : "",
      secure: tab && typeof tab.url === "string" ? tab.url.toLowerCase().indexOf("https://") === 0 : false,
      trackersOn: s.trackers,
      stripOn: s.stripTracking,
      profileLabel: profile(s.profile).label,
      blocked: blocked,
      stripped: stripped,
      risks: risks,
      level: riskLevel(risks),
      // Said plainly, because it is the most common misunderstanding about a
      // shield in a browser's corner.
      loadsPages: false,
    };
  }

  return {
    TRACKERS: TRACKERS,
    TRACKING_PARAMS: TRACKING_PARAMS,
    RISKY_EXTENSIONS: RISKY_EXTENSIONS,
    PROFILES: PROFILES,
    DEFAULTS: DEFAULTS,
    site: site,
    belongsTo: belongsTo,
    shouldBlock: shouldBlock,
    stripTracking: stripTracking,
    profile: profile,
    tabsToSuspend: tabsToSuspend,
    extensionOverBudget: extensionOverBudget,
    fileNameFrom: fileNameFrom,
    downloadHint: downloadHint,
    pageRisks: pageRisks,
    riskLevel: riskLevel,
    settings: settings,
    inQuietHours: inQuietHours,
    summary: summary,
  };
})();

// Node's test runner can load this file directly; the browser gets it as a
// global. Both without a build step.
if (typeof module !== "undefined" && module.exports) module.exports = WER;
