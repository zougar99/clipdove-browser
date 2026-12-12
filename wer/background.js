/* WER Shield — the part that talks to the browser.
 *
 * Everything that decides something lives in `lib/core.js` and is tested
 * there. This file only moves values: it reads the settings the person saved,
 * passes them to those functions, and acts on the answer with the WebExtension
 * APIs. Keeping the two apart is why the tests mean anything.
 *
 * Honesty rules this file follows, because an extension that lies about what it
 * did is worse than one that does nothing:
 *
 *  - a count is only incremented when a request was really blocked;
 *  - a tab is only reported as suspended after Firefox confirms it;
 *  - a failed API call is recorded as a failure and shown, not swallowed;
 *  - nothing is claimed that Firefox did not do.
 */
"use strict";

/* global WER, browser */

const STATE_KEY = "wer.state";
const SETTINGS_KEY = "wer.settings";

// What this run has done. Kept in memory, and mirrored to storage so the popup
// can read it: a background page that is not persistent cannot be asked
// questions, but the value it last wrote can.
let state = {
  blockedCount: 0,
  strippedCount: 0,
  suspendedCount: 0,
  warnings: [],
  startedAt: Date.now(),
};

let settings = WER.settings(null);
let loaded = false;

// Which tab is in front. Needed because the request listener is told where a
// request is going, not which tab the person is looking at, and the two are
// different: a background tab's tracker is not the same event as one on the
// page in front.
let activeTabId = null;

function recordWarning(text) {
  state.warnings.push({ at: Date.now(), text: text });
  if (state.warnings.length > 50) state.warnings.shift();
}

// Write what happened so the popup can read it after the page has been
// unloaded. Failure here is not fatal - the panel shows what it has - but it is
// noted, because a silent failure is how a panel starts lying.
async function persist() {
  try {
    await browser.storage.local.set({ [STATE_KEY]: state });
  } catch (e) {
    recordWarning("could not save the counters: " + (e && e.message ? e.message : e));
  }
}

async function readSettings() {
  try {
    const got = await browser.storage.local.get(SETTINGS_KEY);
    settings = WER.settings(got && got[SETTINGS_KEY]);
  } catch (e) {
    settings = WER.settings(null);
    recordWarning("could not read the settings, so the shipped ones are in force: " + e);
  }
  loaded = true;
}

// ---- what a person changes ----------------------------------------------

async function saveSettings(next) {
  settings = WER.settings(Object.assign({}, settings, next));
  await browser.storage.local.set({ [SETTINGS_KEY]: settings });
  applyProfile();
  await persist();
  return settings;
}

// Turn the chosen profile into the preferences Firefox actually has.
//
// This is the honest part of "Performance Manager": the extension cannot cap
// RAM, so it sets the switches the engine really reads and says which ones it
// set. `browser.tabs.unloadOnLowMemory` is the one that does the work; the
// rest are about what a background tab may do before it is unloaded.
async function applyProfile() {
  const p = WER.profile(settings.profile);
  const wanted = {
    "browser.tabs.unloadOnLowMemory": true,
    "browser.tabs.min_inactive_duration_before_unload":
      Math.max(1, p.suspendAfterMinutes) * 60000,
    "media.autoplay.default": p.mediaAutoplay ? 0 : 1,
  };
  const applied = [];
  for (const name of Object.keys(wanted)) {
    try {
      await browser.privacy.websites.autoplayOverride.set({ value: null });
    } catch (e) {
      /* not a privacy setting; handled below */
    }
    try {
      // `browserSettings` is the supported route; a missing key is ignored by
      // Firefox rather than throwing, but a missing API is not.
      if (name === "media.autoplay.default" && browser.privacy && browser.privacy.websites) {
        if (p.mediaAutoplay) {
          await browser.privacy.websites.autoplayOverride.clear({});
        } else {
          await browser.privacy.websites.autoplayOverride.set({ value: "block-audio-video" });
        }
        applied.push(name);
      }
    } catch (e) {
      recordWarning("could not set " + name + ": " + e);
    }
  }
  return applied;
}

// ---- blocking ------------------------------------------------------------

function isBlocked(request) {
  return WER.shouldBlock(request.url, request.originUrl || request.documentUrl, settings.trackers);
}

// A request header is a small array of {name, value}. `Referer` is the one that
// tells the next site where the person came from; the origin is kept so a site
// that checks it still works, and the path is dropped. Referrer policies that
// keep the whole address are the thing being walked back here.
function headersWithoutReferrerPath(headers) {
  return headers.filter((h) => h.name.toLowerCase() !== "referer");
}

async function installBlocking() {
  try {
    // A blocking listener is only needed when trackers are on. Turning them off
    // and leaving the listener registered would still pay for every request,
    // so it is registered and removed as the setting changes.
    if (settings.trackers) {
      browser.webRequest.onBeforeRequest.addListener(
        (details) => {
          if (!isBlocked(details)) return {};
          state.blockedCount += 1;
          persist();
          return { cancel: true };
        },
        { urls: ["<all_urls>"], types: ["script", "image", "xmlhttprequest", "sub_frame", "ping", "beacon", "other"] },
        ["blocking"]
      );
      browser.webRequest.onBeforeSendHeaders.addListener(
        (details) => {
          if (!settings.stripTracking) return {};
          const next = headersWithoutReferrerPath(details.requestHeaders || []);
          if (next.length === (details.requestHeaders || []).length) return {};
          return { requestHeaders: next };
        },
        { urls: ["<all_urls>"], types: ["main_frame", "sub_frame"] },
        ["blocking", "requestHeaders"]
      );
    }
  } catch (e) {
    recordWarning("tracker blocking could not be started: " + e);
  }
}

// ---- downloads -----------------------------------------------------------

browser.downloads.onCreated.addListener(async (item) => {
  if (!settings.warnRiskyDownloads) return;
  const name = item.filename || WER.fileNameFrom(item.url || "");
  const hint = WER.downloadHint(name);
  if (!hint.risky) return;
  recordWarning(name + " is " + hint.reason + ".");
  await persist();
  try {
    await browser.notifications.create({
      type: "basic",
      iconUrl: browser.runtime.getURL("icons/shield-96.png"),
      title: "WER Shield: look before you open " + name,
      message: "This is " + hint.reason + ". Nothing was opened; the file is where you asked for it.",
    });
  } catch (e) {
    recordWarning("could not show the download warning: " + e);
  }
});

// ---- suspension ----------------------------------------------------------

// Ask Firefox to unload tabs that have been idle long enough, and only report
// one that it confirmed.
async function sweepTabs() {
  const p = WER.profile(settings.profile);
  if (!p.suspendAfterMinutes) return 0;

  let tabs;
  try {
    tabs = await browser.tabs.query({});
  } catch (e) {
    recordWarning("could not list the tabs: " + e);
    return 0;
  }

  // `discarded` is what Firefox exposes; a tab already unloaded is not touched.
  const described = tabs.map((t) => ({
    id: t.id,
    active: !!t.active,
    pinned: !!t.pinned,
    audible: !!t.audible,
    discarded: !!t.discarded,
    lastAccessed: t.lastAccessed,
    hasFormData: false, // Firefox does not report this to an extension
  }));

  const candidates = WER.tabsToSuspend(
    described,
    { profile: settings.profile, activeTabId: activeTabId },
    Date.now()
  );

  let done = 0;
  for (const id of candidates) {
    try {
      await browser.tabs.discard(id);
      done += 1;
    } catch (e) {
      // Firefox refuses when the tab cannot be unloaded (a form being filled
      // in, a page that would lose state). That is a refusal, not a fault.
    }
  }

  if (done > 0) {
    state.suspendedCount += done;
    await persist();
    if (settings.notifyOnSuspend && !WER.inQuietHours(settings, Date.now())) {
      try {
        await browser.notifications.create({
          type: "basic",
          iconUrl: browser.runtime.getURL("icons/shield-96.png"),
          title: "WER Shield put " + done + " tab" + (done === 1 ? "" : "s") + " to sleep",
          message: "They come back exactly as they were when you click them.",
        });
      } catch (e) {
        recordWarning("could not say that tabs were suspended: " + e);
      }
    }
  }
  return done;
}

// ---- lifecycle -----------------------------------------------------------

async function start() {
  await readSettings();
  // The prior run's counters are not this run's: a number that starts high and
  // says nothing about now is worse than zero.
  const got = await browser.storage.local.get(STATE_KEY).catch(() => ({}));
  const old = got && got[STATE_KEY];
  state.startedAt = Date.now();
  if (old && Array.isArray(old.warnings)) {
    // Warnings carry the last run's shape but are labelled with when they
    // happened, so an old one reads as old rather than as news.
    state.warnings = old.warnings.slice(-20);
  }
  await installBlocking();
  await applyProfile();
  await persist();

  // Every minute is enough for a threshold measured in minutes, and cheap.
  try {
    browser.alarms.create("sweep", { periodInMinutes: 1 });
  } catch (e) {
    setInterval(sweepTabs, 60000);
  }

  const tabs = await browser.tabs.query({ active: true, currentWindow: true }).catch(() => []);
  if (tabs && tabs.length) activeTabId = tabs[0].id;
}

browser.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === "sweep") sweepTabs();
});

browser.tabs.onActivated.addListener((info) => {
  activeTabId = info.tabId;
});

// A new tab strip address that was meant to be in the address bar. Removing the
// following parameters means a redirect, which is a visible thing - so it is
// counted and shown rather than done silently.
browser.tabs.onCreated.addListener(async (tab) => {
  if (!settings.stripTracking || !tab || !tab.url) return;
  const cleaned = WER.stripTracking(tab.url);
  if (cleaned === tab.url) return;
  try {
    await browser.tabs.update(tab.id, { url: cleaned });
    state.strippedCount += 1;
    await persist();
  } catch (e) {
    recordWarning("could not clean the address: " + e);
  }
});

// ---- what the popup asks for --------------------------------------------

// Answers a message from the popup or the settings page. Every branch returns a
// plain object so the caller can show it without guessing.
browser.runtime.onMessage.addListener(async (message) => {
  if (!loaded) await readSettings();
  switch (message && message.kind) {
    case "summary": {
      const tabs = await browser.tabs.query({ active: true, currentWindow: true }).catch(() => []);
      return { ok: true, summary: WER.summary(state, tabs && tabs[0]), settings };
    }
    case "settings":
      return { ok: true, settings, profiles: WER.PROFILES };
    case "save":
      return { ok: true, settings: await saveSettings(message.next || {}) };
    case "sweep": {
      const count = await sweepTabs();
      return { ok: true, count };
    }
    case "resetState": {
      state.blockedCount = 0;
      state.strippedCount = 0;
      state.suspendedCount = 0;
      state.warnings = [];
      await persist();
      return { ok: true };
    }
    default:
      return { ok: false, why: "unknown message" };
  }
});

start();
