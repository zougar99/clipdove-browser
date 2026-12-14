/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

// WER's product preferences.
//
// This file is the one the build actually packs: browser/branding/<name>/moz.build
// calls FirefoxBranding(), which puts pref/firefox-branding.js into
// browser/defaults/preferences/. Those values are read at every start, before
// anything the person has set, so they are defaults and never overrides.
//
// It was previously split across distribution/defaults/preferences/, which is
// the *distribution* directory - prefs pinned by a repackager, not packed into
// a build made from source. A from-source WER build would have sailed past it
// and shipped with telemetry on. Two files, one of which does nothing, is worse
// than one that does.

// --- who we are, and what a click on Help or Update opens -------------------
// WER has no update server; builds are updated by building again.
pref("app.update.auto", false);
pref("app.update.enabled", false);
pref("app.update.url.manual", "https://github.com/zougar99/clipdove-browser/releases");
pref("app.update.url.details", "https://github.com/zougar99/clipdove-browser/releases");
pref("app.releaseNotesURL", "https://github.com/zougar99/clipdove-browser/releases");
pref("app.releaseNotesURL.aboutDialog", "https://github.com/zougar99/clipdove-browser/releases");
pref("app.releaseNotesURL.prompt", "https://github.com/zougar99/clipdove-browser/releases");
pref("app.support.baseURL", "https://github.com/zougar99/clipdove-browser/wiki/");
pref("devtools.selfxss.count", 0);

// --- the first page a new profile sees --------------------------------------
pref("startup.homepage_override_url", "");
pref("startup.homepage_welcome_url", "about:home");
pref("startup.homepage_welcome_url.additional", "");
pref("browser.startup.homepage", "about:home");
pref("browser.startup.page", 1);

// --- a quiet first run: no interstitials, no self-promotion, no studies -----
pref("browser.aboutwelcome.enabled", false);
pref("browser.messaging-system.whatsNewPanel.enabled", false);
pref("browser.newtabpage.activity-stream.asrouter.userprefs.cfr.addons", false);
pref("browser.newtabpage.activity-stream.asrouter.userprefs.cfr.features", false);
pref("app.shield.optoutstudies.enabled", false);
pref("app.normandy.enabled", false);

// --- nothing is reported anywhere -------------------------------------------
pref("datareporting.healthreport.uploadEnabled", false);
pref("datareporting.policy.dataSubmissionEnabled", false);
pref("toolkit.telemetry.unified", false);
pref("toolkit.telemetry.enabled", false);
pref("toolkit.telemetry.server", "data:,");
pref("browser.ping-centre.telemetry", false);

// --- no sponsored tiles and no sponsored links ------------------------------
pref("browser.newtabpage.activity-stream.showSponsored", false);
pref("browser.newtabpage.activity-stream.showSponsoredTopSites", false);
pref("browser.newtabpage.activity-stream.feeds.topsites", true);

// --- search ------------------------------------------------------------------
pref("browser.search.separatePrivateDefault", true);

// --- how it looks and feels --------------------------------------------------
pref("browser.tabs.tabMinWidth", 96);
pref("browser.uidensity", 0);
pref("browser.compactmode.show", true);
pref("browser.toolbars.bookmarks.visibility", "newtab");
pref("browser.urlbar.trimHttps", false);
pref("browser.urlbar.trimURLs", false);
pref("general.useragent.override", "");
pref("general.config.obscure_value", 0);

// --- privacy that is on from the first launch -------------------------------
pref("browser.contentblocking.category", "strict");
pref("privacy.trackingprotection.enabled", true);
pref("privacy.trackingprotection.socialtracking.enabled", true);
pref("privacy.trackingprotection.cryptomining.enabled", true);
pref("privacy.trackingprotection.fingerprinting.enabled", true);
pref("privacy.donottrackheader.enabled", true);
pref("network.cookie.cookieBehavior", 5);
pref("browser.privatebrowsing.forceMediaMemoryCache", true);
pref("media.memory_cache_max_size", 65536);

// DNS-over-HTTPS: the operating system's resolver by default, rather than
// quietly sending every lookup to a company. A person can change it.
pref("network.trr.mode", 5);

// --- keep updates and add-on fetching on this machine -----------------------
pref("extensions.update.autoUpdateDefault", false);
pref("extensions.getAddons.cache.enabled", false);

// --- Pocket and the bundled accounts are not part of WER --------------------
pref("extensions.pocket.enabled", false);
pref("browser.newtabpage.activity-stream.section.highlights.includePocket", false);
pref("identity.fxaccounts.enabled", false);
pref("services.sync.enabled", false);
