/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

// Branding-specific preferences for ClipDove.
//
// The first page a new profile sees is our own; the "what's new" and update
// links point at the project, never at another browser's servers.

pref("startup.homepage_override_url", "");
pref("startup.homepage_welcome_url", "about:welcome");
pref("startup.homepage_welcome_url.additional", "");

// ClipDove is built from the tree as a whole and does not run an update
// server of its own, so the automatic check is switched off by default. A
// person can still turn it back on in about:config.
pref("app.update.auto", false);
pref("app.update.enabled", false);
pref("app.update.url.manual", "https://github.com/zougar99/clipdove-browser/releases");
pref("app.update.url.details", "https://github.com/zougar99/clipdove-browser/releases");
pref("app.releaseNotesURL", "https://github.com/zougar99/clipdove-browser/releases");
pref("app.releaseNotesURL.aboutDialog", "https://github.com/zougar99/clipdove-browser/releases");
pref("app.releaseNotesURL.prompt", "https://github.com/zougar99/clipdove-browser/releases");

// Where the Help menu's support entry goes.
pref("app.support.baseURL", "https://github.com/zougar99/clipdove-browser/wiki/");

// Number of usages of the web console.
// If this is less than 5, then pasting code into the web console is disabled.
pref("devtools.selfxss.count", 0);
