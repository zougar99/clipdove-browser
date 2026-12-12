# Handoff

WHERE THINGS STAND (revision 19)
BrowserWorks lives directly in the workspace root D:\ (Cargo.toml, src/, README.md, MECHANICS.md, mechanics.json, shots/). Package browserworks-app. `cargo build` AND `cargo build --release` are CLEAN with zero warnings. `--selftest` is now 14 checks, all passing in debug and release.

IMPORTANT LIMITATION FROM THIS TURN
The person linked two GitHub repositories (their Waterfox fork and mozilla-firefox/firefox) and asked to gather features from them. `web_site_open` was REFUSED (consent_required: a build session may not run tools needing the person's consent), so NOTHING was read from either repo. Every design decision this turn is therefore our own, informed only by the already-known behaviour of browsers. Recorded as unk_aa546202bc09d91a (medium, open). Do NOT claim anything was copied from or matched against those repos. If a later turn has network access, read them then and compare.

WHAT THIS TURN CHANGED
1. src/devtools.rs rewritten — the panel now keeps a LIST of requests, not just the last one. `FetchRecord { url, final_url, status, content_type, charset, bytes, took_ms, redirects, error, text }`; `DevTools { open, requests, selected, log, show_raw, filter }` with `KEEP_REQUESTS = 30` and `KEEP_TEXT_BYTES = 65_536`. Methods: `record_fetch`, NEW `record_own_page(url, title, blocks)` (so bwc:// pages appear too, marked "own"), `chosen()`, `clear_requests()`, `note`, `clear_log`, `outline`. draw() = request list (selectable rows, failed ones in red) + a "What came back" grid for the chosen one + page text with filter (400 lines) + the log (300 lines).
   NOTE: FetchRecord has no `..Default::default()` escape for `charset` — it is String and there is no Default impl for the struct beyond the manual `impl Default`; struct-update syntax works but every field must be covered by the literal or the default. Keep the manual `impl Default` if you add fields.
2. src/app.rs — `SettingsTab { General, Search, Account, Privacy }` + `App.settings_tab`; the Settings panel is now four selectable category buttons, each showing only its own group, with one shared "Save settings" button at the bottom.
   `MenuItem` enum added; the Menu panel uses `[(&str, &str, MenuItem); 16]` with "__" rows drawing a separator; 13 working rows grouped as tabs / pages+finding / settings+tools / reading size. "New private window" is a disabled row because a private window is a separate process.
   `App.closed_tabs: Vec<String>` (cap 25) + `reopen_closed_tab()`, wired to Ctrl+Shift+T (`ctrl_shift_t`). `close_tab` pushes the closed URL.
   NEW `looks_like_address(&self, input)` helper — ONE rule used by both `address_to_url` and the search-in-new-tab decision. `navigate` sends words (not addresses) to a new tab when `store.settings.new_tab_for_search` is set, capped at 32 tabs.
   `SettingsDraft.search_in_new_tab` added (maps to `Settings.new_tab_for_search`).
   `open_panel` also accepts account / privacy / search, which set `panel = Settings` plus the matching `settings_tab`.
3. src/page.rs — bwc://help now lists Ctrl+Shift+T, Ctrl+Shift+I / F12, the Ctrl+click new-tab tip, and zoom keys.
4. main.rs — 5 new self-test checks (tools panel keeps requests, an older request is re-readable, the log order, a sentence stays words, a dotted name is a site). 14 total.
5. Docs: README (tools list, --panel values incl. account/search/privacy, Ctrl+Shift+T); MECHANICS.md section 9 rewritten (30 requests, 300 log lines, 400 raw lines, 64 KiB kept text, "own" pages, and the explicit statement that the linked repos were not readable); mechanics.json gained 3 values (requests kept 30, kept text 65536 bytes, closed tabs 25).

PROOF (do not re-derive)
- screenshots: shots/g-menu.png, g-general.png, g-account.png, g-privacy.png, g-tools.png (example.com), g-tools2.png (bwc://help), g-release.png.
- pixel comparisons: menu vs general 9.1% differ (ev_b6295c87…), account vs privacy 3.9% (ev_0fd17295…), tools example vs tools bwc://help 5.4% (ev_db298fe1…), release vs debug 87 px = 0.009%, only the ms figure (ev_7c1f8ac2…).
- finding fnd_9 records all of this.

TRAPS TO AVOID
- The workspace root IS the app folder. NEVER create or use an app/ subfolder. Never touch craft.json, feed.json, inbox/, checks/, capture/, reference/, transcript.json, usage.json, investigation.cany, build-activity.log, $RECYCLE.BIN, System Volume Information, autorun.inf.
- NEVER run `cargo clean`; use `2>nul` for app runs, `2>&1` for builds; no tail, no unix pipes.
- `web_site_open` / anything consent-gated is REFUSED in this build session. Do not spend turns retrying it.
- `Settings` has `new_tab_for_search`; `SettingsDraft` has `search_in_new_tab`. Do not swap the names.
- No logos, no brand names, no copied text. The name is "BrowserWorks". The account area must never claim to sign in to anything.
- `Document::links()` returns `(words, address)` pairs.

NEXT STEPS IF ASKED
1. Read the two linked repos in a session that has network access, then align panel grouping with what they actually show.
2. A page's own pictures: draw a thumbnail where "[picture: alt]" appears today.
3. A real account: local server + HTTPS sign-in + per-person record + sync — a separate project.
4. Real page layout needs a full engine (WebView2 / Servo); say that plainly.
