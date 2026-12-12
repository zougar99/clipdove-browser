# ClipDove — where it stands

A browser written from scratch in Rust on `eframe`. It fetches a page over
plain HTTP/1.1 with TLS, turns the markup into readable blocks, and draws it.
It is not Firefox underneath, and it does not claim to be: the Gecko fork in
`gecko/` is a separate body of work.

## What is built

| Part | What it does |
|---|---|
| `app.rs` | Tabs, address bar, find bar, side panels, settings, menu |
| `page.rs` | Loads a page or a built-in `bwc://` page; decides what may reach this machine |
| `net.rs` | HTTP/1.1, TLS, redirects, compression, charset |
| `htmltext.rs` | Markup to blocks of words and links |
| `ui_doc.rs` | Blocks to pixels: wrapping, links, find highlighting |
| `storage.rs` | Kept pages, visits, settings, prefs — on disk |
| `prefs.rs` | Typed, bounded settings with defaults and a text form |
| `about_config.rs` | The whole setting list, filterable, changeable |
| `engines.rs` | Search engines as validated `%s` templates |
| `safety.rs` | Which addresses are this machine or this network |
| `account.rs` | Local profiles with folders that cannot collide or escape |
| `portable.rs` | One profile packed into a text file a person can carry |
| `downloads.rs` | Progress, honest unknown sizes, names that cannot escape |
| `session.rs` | What was open, offered back at the next start |
| `reader.rs` | Reading sizes, line spacing, find-as-you-type |
| `devtools.rs` | The requests this run made, and what came back |
| `tracking.rs` | Which requests follow a person from site to site |
| `vault.rs` | Saved passwords, kept as fingerprints so the words are not in the file |
| `permissions.rs` | What each site may do, decided once and remembered |
| `suggest.rs` | What to offer under the address bar, from what is already here |
| `window.rs` | Popup gate, and how an address is written |

## The menu, and what backs each item

- **New tab**, **Open the last closed tab**, **Put back the last session**
- **New private window** — its own window, keeps nothing
- **Files brought in** — the downloads list
- **Everything kept**, **Everything visited** — kept pages and history
- **Find on this page**, **Links on this page**
- **What sites may do** — switches per site, plus who has been asking
- **Saved passwords** — which sites have one; a password is never shown
- **Settings and profiles** — seven groups: General, Reading, Search,
  Downloads, Account, Privacy, Advanced
- **Profiles on this computer** — add, switch, remove
- **Every setting** — the full list, with a filter and a changed-only switch
- **Tools for developers**, **What this program is**, **Keyboard shortcuts**

## What the new parts decide

**Tracking.** A request from a third party is refused when its site is on a
short known list, when the name is an address in disguise
(`1.2.3.4.example.com`), or when it has been asked by more sites than a
content network ever is. The check runs once, before anything goes out, so a
refusal costs nothing on the network. A private window turns it off, because
there is no history there to follow.

**Site permissions.** Nothing is granted or refused by default. Each kind -
where you are, camera, microphone, notifications, sound, keeping data - starts
at *ask*, which means the panel can show honestly that no decision has been
made. Sound is the one that can be started at blocked from settings.

**Passwords.** A saved password is a fingerprint, not a word. That is enough
to check one you type and not enough to read one back, so the list can never
show a password and a log line cannot carry one. It is **not** an encrypted
vault: somebody who owns the machine can still try words against the file, and
the panel says so rather than implying more.

**Suggestions.** Every row comes from a kept page, a visit, or the page on
screen. Nothing under the address bar reaches the network, so a half-typed
word cannot become a request until Enter is pressed.

**Popups.** A page may open one window, and only from a click. The rest are
refused and counted, and a private window opens none. This program has one
window, so an allowed popup becomes a tab - the gate is what protects, not a
second copy of everything.

## Two honest limits

**The account area does not sign in to anything.** There is no server, so
there is nothing to sign in to. What is there is real and local: separate
profiles with separate kept pages, history, and settings, and a text file you
can pack one into and carry. A real account that follows you between computers
needs a server, a password form over HTTPS, and a record per person. That is a
separate service, and saying so plainly is better than a form that pretends.

**Downloads are listed, not yet fetched.** `downloads.rs` holds the progress
model, the safe naming, and the panel. The fetch itself is not wired to the
page layer yet, because nothing in the current reader follows a file link to
its bytes.

## Checks

- `cargo build` — clean, no warnings
- `--selftest` — 74 checks over the rules that matter, run without a window
- 161 unit tests across sixteen modules
- `--screenshot <file.png>` — unchanged

## Bugs the checks caught

Each of these was real, and each now has a check that would fail if it came
back:

1. **Find said "3 of 5".** The count ran over the joined text while the jump
   ran per block, so matches that spanned two blocks were counted and could
   never be pointed at. The count also advanced by characters while slicing by
   bytes, which could land mid-character on text with accents.
2. **Redirects were remembered in a thread-local.** Two tabs sharing a thread
   could follow each other's redirect, and a request that failed before setting
   it would read the previous request's header and jump somewhere nobody asked
   to go. The header now travels with the answer that carried it.
3. **A name and password in an address were kept.** `https://user:pass@host/`
   parsed the host correctly and then sent the password on anyway.
4. **The built-in pages were recorded in history.** The branch that was meant
   to skip them was an empty `if` with a comment inside.
5. **`localhost:8080` was searched for.** The rule insisted on a dot in the
   name, so the one machine a person knows is there was the one it would not
   open.
6. **New visits were capped by dropping the newest.** The list was sorted
   oldest-first and then truncated, so a busy day erased itself.
7. **A suggestion could have nowhere to go.** A kept page with no address was
   still offered, so pressing it did nothing. Found by a check that asked what
   a row with an empty address should do.
8. **`co.uk` was read as a site of its own.** `en.gb.example.co.uk` was then
   "flagged as suspicious" - the same mistake the disguise trick relies on, in
   reverse. A country ending now keeps its whole name.
9. **Two borrow-checker errors in the new code**, both from reading a tab's
   field in place while asking `self` to do something with it. Both found by
   compiling rather than by reading.

## Still open

- Wiring the download fetch to the page layer.
- The reading settings are stored and follow the profile, but the page drawer
  does not yet read all of them per block.
- `side_panel_body` is long; it draws every panel in one function.
- The tracking check judges the page's own address, not each subresource it
  asks for, because the reader does not fetch subresources yet. When it does,
  the same `Roll` is the place to ask.
- Permissions are recorded and shown, but no page can ask yet for the same
  reason: there is no script, so there is nothing to ask with.
- A saved password is checked, not filled in; filling one in needs a form to
  fill, and the reader draws pages rather than forms.
