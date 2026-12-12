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

## The menu, and what backs each item

- **New tab**, **Open the last closed tab**, **Put back the last session**
- **New private window** — its own window, keeps nothing
- **Files brought in** — the downloads list
- **Everything kept**, **Everything visited** — kept pages and history
- **Find on this page**, **Links on this page**
- **Settings and profiles** — seven groups: General, Reading, Search,
  Downloads, Account, Privacy, Advanced
- **Profiles on this computer** — add, switch, remove
- **Every setting** — the full list, with a filter and a changed-only switch
- **Tools for developers**, **What this program is**, **Keyboard shortcuts**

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
- `--selftest` — 55 checks over the rules that matter, run without a window
- 98 unit tests across eleven modules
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

## Still open

- Wiring the download fetch to the page layer.
- The reading settings are stored and follow the profile, but the page drawer
  does not yet read all of them per block.
- `side_panel_body` is long; it draws every panel in one function.
