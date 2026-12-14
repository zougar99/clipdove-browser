/* Checks the extension's own paperwork.
 *
 * A manifest is the part of an extension that fails at install time, in a
 * browser, in front of a person - and it fails for boring reasons: a file that
 * does not exist, an icon at a size Firefox does not accept, a permission that
 * was renamed between versions. Everything checkable here is checked here, so
 * `web-ext lint` has less to find and the first install is not the first test.
 */
"use strict";

const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.join(__dirname, "..");
const manifest = JSON.parse(fs.readFileSync(path.join(ROOT, "manifest.json"), "utf8"));

const exists = (rel) => fs.existsSync(path.join(ROOT, rel));

test("the manifest is Manifest V2, which is what a background page needs", () => {
  // MV3 in Firefox replaces background pages with service workers, which
  // cannot use a blocking webRequest listener - the thing this extension is
  // built on. V2 is the right choice here, not an oversight.
  assert.equal(manifest.manifest_version, 2);
});

test("the extension has an id, so it can be installed permanently", () => {
  assert.ok(manifest.browser_specific_settings, "no browser_specific_settings");
  const gecko = manifest.browser_specific_settings.gecko;
  assert.ok(gecko, "no gecko settings");
  assert.match(gecko.id, /@/, "the id should look like name@domain");
  assert.ok(gecko.strict_min_version, "no minimum Firefox version");
  // Firefox now asks a new extension to declare what it collects. This one
  // collects nothing, and saying so is what keeps the store from flagging it.
  assert.deepEqual(gecko.data_collection_permissions.required, ["none"]);
});

test("the minimum version is one that actually supports every key", () => {
  // data_collection_permissions arrived in Firefox 140, so declaring it while
  // promising 115 made the linter report the manifest as unsupported. The
  // declared floor has to be high enough for the keys above it.
  const [major] = manifest.browser_specific_settings.gecko.strict_min_version.split(".").map(Number);
  assert.ok(major >= 140, "the declared floor is older than a key the manifest uses");
});

test("every file the manifest names exists", () => {
  const named = [];
  if (manifest.background && manifest.background.scripts) {
    named.push(...manifest.background.scripts);
  }
  named.push(manifest.browser_action.default_popup);
  named.push(manifest.options_ui.page);
  for (const size of Object.keys(manifest.icons)) named.push(manifest.icons[size]);
  for (const size of Object.keys(manifest.browser_action.default_icon)) {
    named.push(manifest.browser_action.default_icon[size]);
  }
  for (const file of named) {
    assert.ok(exists(file), "the manifest names " + file + " and it is not there");
  }
});

test("the icons are the sizes browsers ask for", () => {
  const sizes = Object.keys(manifest.icons).map(Number);
  // 48 and 96 are what Firefox uses for the toolbar and the add-ons page.
  assert.ok(sizes.includes(48), "no 48px icon");
  assert.ok(sizes.includes(96), "no 96px icon");
});

test("an icon is a real PNG of the size it claims", () => {
  const bytes = fs.readFileSync(path.join(ROOT, manifest.icons["96"]));
  assert.deepEqual(
    Array.from(bytes.slice(0, 8)),
    [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a],
    "that file does not start like a PNG"
  );
  // The IHDR chunk carries the width and height at bytes 16..24.
  const width = bytes.readUInt32BE(16);
  const height = bytes.readUInt32BE(20);
  assert.equal(width, 96);
  assert.equal(height, 96);
});

test("the permissions are the ones the code actually uses", () => {
  const required = ["storage", "tabs", "notifications", "webRequest", "webRequestBlocking"];
  for (const p of required) {
    assert.ok(manifest.permissions.includes(p), "the code needs " + p + " and it is not asked for");
  }
  // Everything is asked for, or the shield cannot see a first-party request to
  // a tracker at all. There are no host permissions beyond this.
  assert.ok(manifest.permissions.includes("<all_urls>"));
});

test("no permission is asked for that nothing uses", () => {
  const used = {
    storage: ["background.js"],
    tabs: ["background.js"],
    notifications: ["background.js"],
    webRequest: ["background.js"],
    webRequestBlocking: ["background.js"],
    "<all_urls>": ["background.js"],
  };
  for (const permission of manifest.permissions) {
    assert.ok(used[permission], "permission " + permission + " is asked for and used by nothing");
  }
});

test("the content security policy forbids remote script and inline script", () => {
  const csp = manifest.content_security_policy;
  assert.match(csp, /script-src 'self'/);
  assert.equal(/unsafe-inline/.test(csp), false, "inline script was allowed");
  assert.match(csp, /object-src 'none'/);
});

test("every script the pages load is a file in the extension", () => {
  for (const page of ["ui/popup.html", "ui/settings.html"]) {
    const html = fs.readFileSync(path.join(ROOT, page), "utf8");
    const srcs = [...html.matchAll(/<script\s+src="([^"]+)"/g)].map((m) => m[1]);
    assert.ok(srcs.length > 0, page + " loads no script at all");
    for (const src of srcs) {
      const resolved = path.join(ROOT, "ui", src);
      assert.ok(fs.existsSync(resolved), page + " loads " + src + " which is not there");
    }
    // No inline script: the policy above would block it, so it must not exist.
    assert.equal(/<script(?![^>]*src=)[^>]*>/.test(html), false, page + " has inline script");
  }
});

test("nothing in the extension reaches out to a remote host", () => {
  // An extension that fetches from a server is an extension that can be made
  // to phone home. This one talks to the browser and to nothing else.
  const files = ["background.js", "lib/core.js", "ui/popup.js", "ui/settings.js"];
  for (const file of files) {
    const text = fs.readFileSync(path.join(ROOT, file), "utf8");
    // A real address has a scheme and a dot. `xmlhttprequest` as a request
    // *type* is not one, and the first version of this test said it was -
    // a false alarm that would have had me "fixing" working code.
    assert.equal(
      /fetch\s*\(|XMLHttpRequest\s*\(/.test(text),
      false,
      file + " makes a network call"
    );
    assert.equal(
      /\bhttps?:\/\/[a-z0-9-]+\.[a-z]{2,}/i.test(text),
      false,
      file + " contains a remote address"
    );
  }
});

test("the settings page explains the limits, not just the switches", () => {
  const html = fs.readFileSync(path.join(ROOT, "ui/settings.html"), "utf8");
  // The three things a security panel most often gets wrong by silence.
  assert.match(html, /does not do/i, "the page never says what it does not do");
  assert.match(html, /not a VPN|is not a VPN/i, "it never says it is not a VPN");
  assert.match(html, /[Bb]locklist|not uBlock/, "it never says its list is short");
});
