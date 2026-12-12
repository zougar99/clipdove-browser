// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

// Preferences that belong to ClipDove as a product, as opposed to the
// branding pictures and names. This file is copied into the build's
// defaults/preferences/ folder, so it is read on every start before the
// person's own settings.

// What the address bar and the search box use, and how names are reported to
// sites that ask (this keeps us from claiming to be another browser).
pref("general.useragent.override", "");
pref("general.config.obscure_value", 0);

// Our own start page. about:home is the built-in one; the welcome site is
// ours and can be changed or removed freely.
pref("browser.startup.homepage", "about:home");
pref("browser.startup.page", 1);

// A quiet first run: no interstitials, no self-promotion, no studies.
pref("browser.aboutwelcome.enabled", false);
pref("browser.messaging-system.whatsNewPanel.enabled", false);
pref("browser.newtabpage.activity-stream.asrouter.userprefs.cfr.addons", false);
pref("browser.newtabpage.activity-stream.asrouter.userprefs.cfr.features", false);
pref("app.shield.optoutstudies.enabled", false);
pref("app.normandy.enabled", false);

// ClipDove ships without a telemetry endpoint; the probes stay off and no
// report leaves the machine.
pref("datareporting.healthreport.uploadEnabled", false);
pref("datareporting.policy.dataSubmissionEnabled", false);
pref("toolkit.telemetry.unified", false);
pref("toolkit.telemetry.enabled", false);
pref("toolkit.telemetry.server", "data:,");
pref("browser.ping-centre.telemetry", false);

// No sponsored tiles and no sponsored links in the new tab page.
pref("browser.newtabpage.activity-stream.showSponsored", false);
pref("browser.newtabpage.activity-stream.showSponsoredTopSites", false);
pref("browser.newtabpage.activity-stream.feeds.topsites", true);

// Search: our default engine is set from the shipped engine list. Keep the
// list clean and let the person pick any other engine from the same panel.
pref("browser.search.separatePrivateDefault", true);

// A little of what makes ClipDove comfortable rather than plain.
pref("browser.tabs.tabMinWidth", 96);
pref("browser.uidensity", 0);
pref("browser.compactmode.show", true);
pref("browser.toolbars.bookmarks.visibility", "newtab");
pref("browser.urlbar.trimHttps", false);
pref("browser.urlbar.trimURLs", false);

// Privacy that is on from the start, all of it visible in the settings.
pref("browser.contentblocking.category", "strict");
pref("privacy.trackingprotection.enabled", true);
pref("privacy.trackingprotection.socialtracking.enabled", true);
pref("privacy.trackingprotection.cryptomining.enabled", true);
pref("privacy.trackingprotection.fingerprinting.enabled", true);
pref("privacy.donottrackheader.enabled", true);
pref("network.cookie.cookieBehavior", 5);
pref("browser.privatebrowsing.forceMediaMemoryCache", true);
pref("media.memory_cache_max_size", 65536);

// DNS-over-HTTPS: use the operating system's resolver by default instead of
// quietly sending lookups to a company. A person can change it.
pref("network.trr.mode", 5);

// Keep everything the browser downloads on this machine.
pref("app.update.auto", false);
pref("extensions.update.autoUpdateDefault", false);
pref("extensions.getAddons.cache.enabled", false);

// Pocket and the other bundled services are not part of ClipDove.
pref("extensions.pocket.enabled", false);
pref("browser.newtabpage.activity-stream.section.highlights.includePocket", false);
pref("identity.fxaccounts.enabled", false);
pref("services.sync.enabled", false);
