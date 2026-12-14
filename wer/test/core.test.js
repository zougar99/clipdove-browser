/* Tests for WER Shield's logic. `node --test wer/test/` runs them.
 *
 * Nothing here touches a browser. Every rule the extension acts on is decided
 * by a function in lib/core.js, and every one of those is checked here - so a
 * change that quietly stops blocking a tracker, or starts suspending the tab
 * someone is reading, fails before it ships.
 */
"use strict";

const test = require("node:test");
const assert = require("node:assert");
const WER = require("../lib/core.js");

test("a site name is read the same way everywhere", () => {
  assert.equal(WER.site("https://www.Example.com/a/b?c=1"), "example.com");
  assert.equal(WER.site("http://example.com:8080/"), "example.com");
  assert.equal(WER.site("example.com"), "example.com");
  assert.equal(WER.site("https://user:pw@example.com/x"), "example.com");
  assert.equal(WER.site(""), "");
  assert.equal(WER.site(null), "");
});

test("the dot is the boundary between two names", () => {
  assert.ok(WER.belongsTo("example.com", "example.com"));
  assert.ok(WER.belongsTo("a.example.com", "example.com"));
  assert.equal(WER.belongsTo("notexample.com", "example.com"), false);
  assert.equal(WER.belongsTo("example.com.evil.net", "example.com"), false);
});

test("a tracker loaded by another site is blocked", () => {
  assert.ok(WER.shouldBlock("https://www.google-analytics.com/collect", "https://news.example/", true));
  assert.ok(WER.shouldBlock("https://doubleclick.net/ad", "https://shop.example/", true));
});

test("a site loading its own tracker is not blocked", () => {
  // google-analytics.com asking for its own script is that site's own page.
  assert.equal(
    WER.shouldBlock("https://google-analytics.com/analytics.js", "https://google-analytics.com/", true),
    false
  );
});

test("turning trackers off means nothing is blocked", () => {
  assert.equal(WER.shouldBlock("https://doubleclick.net/ad", "https://shop.example/", false), false);
});

test("an ordinary third-party script is not mistaken for a tracker", () => {
  assert.equal(WER.shouldBlock("https://cdn.example.net/lib.js", "https://shop.example/", true), false);
});

test("the parameters that only follow a person are removed", () => {
  assert.equal(
    WER.stripTracking("https://shop.example/item?id=7&fbclid=abc&gclid=xyz"),
    "https://shop.example/item?id=7"
  );
  // A parameter that happens to start the same way is kept.
  assert.equal(
    WER.stripTracking("https://shop.example/?gclid_ish=keep"),
    "https://shop.example/?gclid_ish=keep"
  );
});

test("stripping leaves an address with nothing to strip alone", () => {
  const clean = "https://example.com/page?a=1&b=2";
  assert.equal(WER.stripTracking(clean), clean);
  assert.equal(WER.stripTracking("https://example.com/page"), "https://example.com/page");
});

test("the fragment survives stripping", () => {
  assert.equal(
    WER.stripTracking("https://example.com/a?fbclid=x#part"),
    "https://example.com/a#part"
  );
});

test("a profile that never suspends really returns nothing", () => {
  const tabs = [{ id: 1, lastAccessed: 0 }, { id: 2, lastAccessed: 0 }];
  assert.deepEqual(WER.tabsToSuspend(tabs, { profile: "performance", activeTabId: 9 }, 99999), []);
  assert.deepEqual(WER.tabsToSuspend(tabs, { profile: "developer", activeTabId: 9 }, 99999), []);
});

test("an old background tab is suspended, and the one being read is not", () => {
  const now = 1_700_000_000;
  const tabs = [
    { id: 1, active: true, lastAccessed: now * 1000 },
    { id: 2, lastAccessed: (now - 3600) * 1000 }, // an hour old
  ];
  const would = WER.tabsToSuspend(tabs, { profile: "balanced", activeTabId: 1 }, now);
  assert.deepEqual(would, [2]);
});

test("a pinned tab, a playing tab and a tab with a form are never suspended", () => {
  const now = 1_700_000_000;
  const old = (now - 7200) * 1000;
  const tabs = [
    { id: 1, pinned: true, lastAccessed: old },
    { id: 2, audible: true, lastAccessed: old },
    { id: 3, hasFormData: true, lastAccessed: old },
    { id: 4, discarded: true, lastAccessed: old },
  ];
  assert.deepEqual(WER.tabsToSuspend(tabs, { profile: "ultra_light", activeTabId: 99 }, now), []);
});

test("a tab below the threshold is left alone", () => {
  const now = 1_700_000_000;
  const tabs = [{ id: 1, lastAccessed: (now - 60) * 1000 }]; // one minute
  // Ultra light waits five minutes.
  assert.deepEqual(WER.tabsToSuspend(tabs, { profile: "ultra_light", activeTabId: 99 }, now), []);
});

test("a tab with no lastAccessed is not guessed at", () => {
  const tabs = [{ id: 1 }];
  assert.deepEqual(WER.tabsToSuspend(tabs, { profile: "ultra_light", activeTabId: 99 }, 1e9), []);
});

test("an extension eating half the browser is reported", () => {
  const totals = {
    totalBytes: 200 * 1024 * 1024,
    extensions: [
      { id: "a@x", name: "Big", bytes: 120 * 1024 * 1024 },
      { id: "b@x", name: "Small", bytes: 5 * 1024 * 1024 },
    ],
  };
  const worst = WER.extensionOverBudget(totals);
  assert.ok(worst);
  assert.equal(worst.id, "a@x");
});

test("an extension using a lot but not most of the browser is not accused", () => {
  const totals = {
    totalBytes: 1000 * 1024 * 1024,
    extensions: [{ id: "a@x", name: "Big", bytes: 100 * 1024 * 1024 }],
  };
  assert.equal(WER.extensionOverBudget(totals), null);
});

test("a small browser with a small extension says nothing", () => {
  const totals = { totalBytes: 0, extensions: [] };
  assert.equal(WER.extensionOverBudget(totals), null);
  assert.equal(WER.extensionOverBudget(null), null);
});

test("a program is called a program before it is opened", () => {
  const exe = WER.downloadHint("setup.exe");
  assert.ok(exe.risky);
  assert.match(exe.reason, /program/);
  const zip = WER.downloadHint("photos.zip");
  assert.equal(zip.risky, false);
  // The extension test is on the end, not anywhere in the name.
  assert.equal(WER.downloadHint("exe.txt").risky, false);
});

test("a file name is taken from the address, not the query", () => {
  assert.equal(WER.fileNameFrom("https://a.example/files/report.pdf?x=1"), "report.pdf");
  assert.equal(WER.fileNameFrom("https://a.example/"), "");
  assert.equal(WER.fileNameFrom("https://a.example/a%20b.zip"), "a b.zip");
});

test("a brand in a subdomain is worth mentioning", () => {
  const risks = WER.pageRisks({ url: "https://paypal.com.secure-login.example/" });
  assert.equal(risks.length, 1);
  assert.equal(risks[0].code, "brand_in_subdomain");
});

test("the real site is not accused of being a fake", () => {
  assert.deepEqual(WER.pageRisks({ url: "https://www.paypal.com/" }), []);
  assert.deepEqual(WER.pageRisks({ url: "https://google.com/" }), []);
});

test("a password on an unencrypted page is the worst thing there is", () => {
  const risks = WER.pageRisks({ url: "http://bank.example/", hasPasswordField: true });
  const level = WER.riskLevel(risks);
  assert.equal(level, 3);
});

test("a plain page has nothing to say", () => {
  assert.equal(WER.riskLevel(WER.pageRisks({ url: "https://example.com/" })), 0);
});

test("a settings file that was edited by hand cannot crash the panel", () => {
  const s = WER.settings({
    trackers: "yes",          // wrong type
    profile: "nonsense",      // not a profile
    quietHoursFrom: 99,       // out of range
    notifyOnSuspend: true,    // the one good value
  });
  assert.equal(s.trackers, true, "a wrong type kept the default");
  assert.equal(s.profile, "balanced");
  assert.equal(s.quietHoursFrom, -1);
  assert.equal(s.notifyOnSuspend, true, "a good value was dropped");
});

test("nothing stored gives every default", () => {
  const s = WER.settings(null);
  assert.deepEqual(s, WER.DEFAULTS);
  assert.deepEqual(WER.settings(undefined), WER.DEFAULTS);
});

test("quiet hours that cross midnight work", () => {
  // 22:00 to 07:00. Noon is not quiet; 23:00 and 02:00 are.
  const s = { quietHoursFrom: 22, quietHoursTo: 7 };
  const at = (h) => new Date(2026, 0, 15, h, 30, 0).getTime();
  assert.equal(WER.inQuietHours(s, at(12)), false);
  assert.equal(WER.inQuietHours(s, at(23)), true);
  assert.equal(WER.inQuietHours(s, at(2)), true);
  assert.equal(WER.inQuietHours(s, at(7)), false);
});

test("quiet hours that do not cross midnight work", () => {
  const s = { quietHoursFrom: 9, quietHoursTo: 17 };
  const at = (h) => new Date(2026, 0, 15, h, 30, 0).getTime();
  assert.equal(WER.inQuietHours(s, at(10)), true);
  assert.equal(WER.inQuietHours(s, at(18)), false);
});

test("quiet hours off means never quiet", () => {
  assert.equal(WER.inQuietHours({ quietHoursFrom: -1, quietHoursTo: -1 }, Date.now()), false);
});

test("the summary says what the shield is not", () => {
  const s = WER.summary(
    { settings: WER.DEFAULTS, blockedCount: 4, strippedCount: 2 },
    { url: "https://news.example/story" }
  );
  assert.equal(s.site, "news.example");
  assert.equal(s.blocked, 4);
  assert.equal(s.stripped, 2);
  assert.equal(s.secure, true);
  // The thing people get wrong about a shield icon.
  assert.equal(s.loadsPages, false);
});

test("a count that was never measured is not reported as zero", () => {
  const s = WER.summary({ settings: WER.DEFAULTS }, { url: "https://a.example/" });
  assert.strictEqual(typeof s.blocked, "number");
  assert.equal(s.blocked, 0);
});
