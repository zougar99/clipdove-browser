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
| `json.rs` | A JSON reader, because a manifest is JSON and there is no crate |
| `archive.rs` | A zip reader, because an extension is a zip |
| `addons.rs` | Firefox and Chrome manifests, one reader |
| `style.rs` | The part of CSS that acts on drawn text |
| `diagnostics.rs` | A report on this copy, for when something is wrong |
| `cookies.rs` | The notes sites leave, with the rules that keep them apart |
| `cache.rs` | Kept answers, and the rules that make a cache forget |
| `fetcher.rs` | Files brought in: written as they arrive, named safely, picked up again |
| `keys.rs` | Every shortcut, as one table the window and the help page both read |

## The menu, and what backs each item

- **New tab**, **Open the last closed tab**, **Put back the last session**
- **New private window** — its own window, keeps nothing
- **Files brought in** — the downloads list
- **Everything kept**, **Everything visited** — kept pages and history
- **Find on this page**, **Links on this page**
- **What sites may do** — switches per site, plus who has been asking
- **Saved passwords** — which sites have one; a password is never shown
- **Settings and profiles** — eight groups: Opening, Reading, Searching,
  Downloads, Profiles, Privacy, Advanced, Developer
- **Profiles on this computer** — add, switch, remove
- **Every setting** — the full list, with a filter and a changed-only switch
- **Tools for developers**, **What this program is**, **Keyboard shortcuts**

## The Developer settings

The last group of settings is the one that exists for when something is
wrong. It holds:

- The request list, reachable from here as well as from Ctrl+Shift+I.
- **A report** — real counts from this run and this profile, ready to paste
  into a message. Copy puts the whole thing on the clipboard.
- **A health check** — four lines that are each a real condition checked
  against this run, not a claim from a README: the profile can write, every
  extension could be read, the settings are not wildly changed, the page
  loaded.
- **Clearing up** — forget every visit, put every setting back at what
  shipped, forget every password. Each one takes a second click, because
  none of them can be undone.

**What the report promises not to contain.** No page address, no kept page,
no password, no name. A report gets pasted into a public place; a count of
visits is useful and the addresses are the person's reading. The last line of
every report says this, so nobody reading a pasted one has to assume.

**A fact that could not be read says `(could not be read)`.** A zero would
be read as "there are none", which is a different and confident answer. In a
report, a wrong zero sends the next hour in the wrong direction.

## Extensions, both families

Firefox ships a `.xpi` and Chrome a `.crx`; both are a zip with a
`manifest.json` at the root. One reader handles either and says which it
found:

| | Firefox | Chrome |
|---|---|---|
| background | `background.scripts` | `background.service_worker` |
| identified by | `browser_specific_settings.gecko.id` | version 3, `short_name` |
| version 2 files | works | works — reported as "Firefox and Chrome" |

Installing unpacks the archive beside the profile and turns **nothing** on.
Being installed and being on are two decisions, and the panel keeps them
apart. Every extension starts off and needs a person to tick it.

**What can actually work here.** The reader turns a page into blocks of text
and draws those; it does not run script. So an extension's JavaScript cannot
do its job, and the panel says so for each one rather than letting it look
installed and silently idle. What *can* work is the part that only changes
how a page looks — `content_scripts[].css` — and that is applied for real:
colour, size, width, line spacing, background, read through `style.rs` and
handed to the drawer. A rule that describes a layout (`display: grid`,
`position: sticky`) is counted and dropped, because half-applying a layout
would read as broken rather than as plain.

**Three things an archive cannot do:**

- A file name that climbs out (`../`, an absolute path, a drive letter) is
  **refused, not cleaned**. A silently renamed file is a file whose name in
  the panel is a lie.
- A size in the list that the data contradicts is refused before the bytes
  are trusted, and an archive over ten megabytes is not read at all.
- No pattern reaches `bwc://` or `about:` pages — including `<all_urls>`
  and `*://*/*`. The switches that turn an extension off live on those
  pages, so an extension that could reach them could turn itself back on.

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

**An extension's script does not run**, and neither does a page's. There is no
script engine here and there will not be one, so a form is a thing you fill in
and the program sends, not a thing a script builds. Everything else a form
needs is real: the fields are read from the markup, typed into real boxes,
sent as a `GET` in the address or a `POST` in the body, and the cookie that
comes back is kept and handed to the next request.

## Checks

- `cargo build` — clean, no warnings
- `--selftest` — 116 checks over the rules that matter, run without a window
- 332 unit tests across twenty-five modules
- every one of the four new rules was also run against a live server: a cookie
  set by a page came back on the next request, a form's fields arrived in the
  body, a page was served from the cache after a restart, and a download that
  the site cut short was reported rather than kept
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
10. **`<all_urls>` reached the program's own pages.** The pattern matched
    `bwc://settings` like any other address, so an extension could have
    changed the page that holds the switch to turn it off. Found by a check
    that asked what "every address" should mean.
11. **`gap` was dropped in silence.** A stylesheet using only layout rules
    said "nothing in it changes how text looks here" with no hint that three
    rules had been read and left out. Now the count is part of the line.
12. **A real archive found a real bug in my test rig, not in the code.** The
    stand-in inflater returned zero bytes, so a `.xpi` "opened" and held
    nothing. Rebuilt against the system zlib: both a Firefox `.xpi` and a
    Chrome `.crx` now open, unpack, and apply end to end.

## The network, and what is now real

The first version of this could only ask for a page and show it. Four things
stood between that and using a site, and all four are now wired:

**Cookies.** `cookies.rs` is the rule set, not an approximation: a site may
only write a cookie for itself or a domain it owns, the dot is the boundary
(`notexample.com` never matches `example.com`), a `Secure` cookie never travels
plain, `Max-Age` beats `Expires`, and an expired cookie is deleted when the
site says so rather than when it is read. The values are never shown in the
panel - a session note is as good as a password, and the panel says that
instead of printing it.

**Forms.** `htmltext` now reads `<form>`, `<input>`, and `<textarea>` into a
`Block::Form`, and the page area draws them as real boxes. A `GET` form becomes
the address with the fields on the end; a `POST` form becomes a request with
the fields in the body. `escape` writes a space as `+`, not `%20`, because a
site checking its own signature over the body refuses `%20`.

**A page cache.** `cache.rs` keeps an answer only when the answer said it could
be kept: `no-store`, `no-cache`, `private`, and any answer to a request that
carried a password are refused, an answer with no lifetime at all is not kept
rather than kept forever, `Cache-Control` beats `Expires`, and `Age` is counted
out of the lifetime. `Vary` means an answer belongs to the question it was
asked, so one page is not handed out for a different one. A private window's
cache is in memory only.

**Downloads.** `fetcher.rs` is the part that was missing: it writes to
`<name>.part` and renames only when the whole file has arrived, so a stopped
download never leaves a half file that looks complete. It reads
`Content-Disposition` so a file gets the name the site gave it, decodes a
chunked body rather than writing frame headers into the file, and refuses
anything past 2 GB before it starts. A site that promises 9 KB and sends 20
bytes is reported as a short file, not finished.

## The keyboard, and a help page that cannot lie

`bwc://help` was written by hand and listed a `Ctrl+Tab` and an `F5` the
program did not have. Both are now real, and the page is generated from
`keys::TABLE` - the same table the window reads, so a key cannot be
documented without being wired or wired without being documented.

New: `Ctrl+Tab` / `Ctrl+Shift+Tab` walk the tabs and wrap at both ends;
`Ctrl+1`…`Ctrl+8` go to that tab and `Ctrl+9` to the last; `Ctrl+Shift+R`
fetches the page again without answering from the cache (which `Ctrl+R` had
started doing, and which is a bug this had introduced itself); `Ctrl+/` opens
the list.

`Esc` now stops what is happening in the order a person means it: the page
that is still opening, then the files arriving, then the panel in the way.

## Picking a download up again

A stop used to throw the part file away, so a 500 MB download that broke at
90% started from nothing. It now keeps the part file, and a stopped row offers
"Pick it up": the request carries `Range: bytes=<n>-`, and a `206` appends to
what is there. A site that ignores `Range` and answers `200` is handled rather
than trusted - the part file is thrown away and the whole file is fetched, so
the result is never a file with its first half repeated. Both paths were run
against a live server: 12000 of 20000 bytes saved, resumed, and 20000 bytes
whole with a server that honours `Range`; and a server that ignores it gave
3000 whole rather than 4000 corrupt.

## Still open
- The reading settings are stored and follow the profile, but the page drawer
  does not yet read all of them per block.
- Two windows are two processes, so each has its own cookie jar and its own
  cache in memory. They agree on disk, but a window opened while another is
  running will not see the other's cookies until it asks for the page again.
- `side_panel_body` is long; it draws every panel in one function.
- The tracking check judges the page's own address, not each subresource it
  asks for, because the reader does not fetch subresources yet. When it does,
  the same `Roll` is the place to ask. That is also why cookies are only sent
  for the page itself: an image on another site cannot set one, because no
  image is fetched.
- **No script engine, no layout engine, no image decoding.** These three are
  the whole distance between this and Firefox, and they are not features that
  can be added; each is a separate body of work measured in years. Spelled out
  so the gap is not mistaken for a to-do list: no JavaScript (so no
  `uBlock Origin`, no web app, no button that does anything), no CSS layout
  (only colour, size, width, and background from a stylesheet), and `<img>`
  becomes its alternative text rather than a picture.
- Permissions are recorded and shown, but no page can ask yet for the same
  reason: there is no script, so there is nothing to ask with.
- A saved password is checked, not filled in; filling one in needs a form to
  fill, and the reader draws pages rather than forms.
- An extension's script does not run, because there is no script engine.
  The CSS part does. Adding a script engine is a separate body of work, not
  a switch.
- There is no file-picker dialog: a path is typed into a box. A picker is a
  large thing to add for two boxes, and typing a path is what people do with
  one file.
