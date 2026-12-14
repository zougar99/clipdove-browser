# WER Shield

An add-on for Firefox that does four small, checkable things, and says so when
asked what it does not do.

It is not a browser. It runs inside Firefox and can only reach what Firefox
exposes to extensions. That boundary is the whole design.

## What it actually does

1. **Blocks requests to known tracking hosts.** A short list of 20 hosts, matched
   by the site boundary (a tracker under `example.com` is matched, `notexample.com`
   is not), and only for third-party requests — a site loading itself is never
   blocked. This is a blocklist, not uBlock Origin, and it is not a substitute
   for one.
2. **Strips tracking parameters from addresses you open.** 17 parameters
   (`utm_*`, `fbclid`, `gclid`, `msclkid`, …). The fragment is kept and clean
   addresses come back untouched.
3. **Warns before a download of a risky type.** Decided by the trailing
   extension only, so `invoice.exe.txt` is a text file.
4. **Suspends tabs that are idle and not in use,** using the browser's own
   discard mechanism. Firefox decides when; the extension cannot cap RAM, cannot
   use fewer than one process, and will not promise a number.

Plus a risk readout for the page you are on: password fields over plain HTTP,
brand names in a subdomain of a different domain, `javascript:` links. It
describes. It does not block, and it cannot make a page safe.

## What it does not do, on purpose

- **It is not a VPN.** A VPN is a tunnel through the operating system. An
  extension cannot make one, so there is no button pretending to.
- **It has no fingerprinting protection.** Firefox's own resistFingerprinting
  does that; a shim on top would only make the fingerprint distinctive.
- **It has no malware database.** The download warning is a file-extension
  heuristic with nothing behind it.
- **It does not stop a site's own scripts,** and it does not hide your address
  from the site you typed.

## Loading it

Temporary, for testing:

1. `about:debugging#/runtime/this-firefox`
2. **Load Temporary Add-on…**
3. Pick `wer/manifest.json`

Temporary add-ons are removed when Firefox closes. For a permanent install,
build the zip and sign it as an unlisted add-on.

## Building

```sh
./build.sh          # tests, lint, package into dist/
```

`build.sh` runs `web-ext lint` every time. A package that lints clean is one
Firefox will install; a package that was only zipped is a guess.

Requirements: Node 18+ for the tests, `web-ext` on `PATH` (or set `WEB_EXT`).

## Tests

```sh
node --test "test/*.test.js"
```

42 tests, no browser needed. The split is deliberate: every decision is a pure
function in `lib/core.js`, `background.js` only moves values between that and
the `browser.*` APIs, and the pages only render. That is what makes the tests
mean something without launching Firefox.

Run the quoted glob, not the bare directory: `node --test test/` treats the
directory as a module path and fails with `MODULE_NOT_FOUND`.

## Layout

```
manifest.json      MV2, because a background page is what a blocking
                   webRequest listener needs
lib/core.js        all decisions; no browser APIs at all
background.js      the only file that calls browser.*
ui/                popup and settings; render only, decide nothing
test/              core.test.js (logic) and manifest.test.js (paperwork)
```

## Compatibility

Firefox 140 and later, desktop. The floor is 140 because the manifest declares
`data_collection_permissions`, which arrived in 140 — the linter rejects a
version floor older than the keys above it. Android is declared at 142.
