# Brief

**Question:** Take the panel and menu features the person names — account, settings, menu, developer tools, and other useful ones — from the two open-source browsers they linked (Waterfox and Firefox) and gather them into our own browser.

**Purpose:** The person supplied the open-source repositories of the original and of the browser it is based on, and wants the features they name (account, settings, menu, developer tools, plus other ideas) gathered into their own browser.

**Targets:**
- https://github.com/BrowserWorks/waterfox
- https://github.com/mozilla-firefox/firefox
- C:\Program Files\Waterfox\waterfox.exe
- D:\

**Constraints:**
- Rust + eframe/egui app living directly in the workspace root D:\ (no app/ subfolder)
- Never modify anything outside the workspace except reading the target
- No copying logos or brand names; neutral placeholders; our own wording throughout
- Must keep --screenshot <file.png> working and cargo build clean with zero warnings

**Done when:** The app carries the gathered features — a fuller menu, settings split into categories, a developer-tools panel listing several past requests, an account area, and reopen-closed-tab — and builds clean with a passing --selftest.
