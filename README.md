# ClipDove

Two browsers live in this repository, and they share a name and nothing else.

| | what it is | where |
| --- | --- | --- |
| **ClipDove on Gecko** | a real browser: Mozilla's Gecko engine, the engine Firefox and Waterfox are built on, rebuilt with ClipDove's own name, icons and settings | [`gecko/`](gecko/README.md) |
| **ClipDove Reader** | a small browser of our own written in Rust, which shows a page's words without running its scripts | [`src/`](src/) |

If you want **a browser with tabs, video, scripts and sign-in - the full
thing** - you want the first one. Read [`gecko/README.md`](gecko/README.md). In
one line:

```sh
./gecko/scripts/get-gecko.sh     # clone the engine and put ClipDove's name on it
cd ../firefox && ./mach bootstrap && ./mach build && ./mach run
```

The second one is a much smaller program, written from scratch, that reads a
page and shows its text. It needs no 3 GB toolchain and starts in a second. The
rest of this file describes that one.

---

## ClipDove Reader: the small one

A small desktop browser written in Rust with eframe/egui. It is our own
program, not a copy: the window, the tab strip, the reader that turns a page's
markup into readable text, the fetcher and the saved profile are all written
here. Nothing was taken from the original's files.

## Run it

```
cargo run
```

Options, mirroring the original program's own switch names:

```
cargo run -- -url https://example.com
cargo run -- -private-window https://example.com
cargo run -- -osint
cargo run -- --screenshot picture.png
```

`--screenshot <file.png>` opens the window without taking focus, draws a while,
saves a real picture of the window and quits. Ours also accepts:

```
--home <address>     start on that page
--dump <address>     print what a page became, then exit
--panel <name>       open a side panel: menu, kept, visited, settings,
                     account, search, privacy, links, tools
--selftest           check the parts that are easy to break, then exit
```

## What it does

- Tabs: open, close (× or middle-click), the last one never closes the window.
- Address bar: Back, Forward, Reload, Home, and typing. A word without dots goes
  to the search engine; a site name gets `https://`; `localhost` and `127.0.0.1`
  get `http://`; `bwc://` opens the built-in pages.
- Reading a page: headings, paragraphs, emphasis, quotes, lists, preformatted
  text and clickable links. A site's own redirect is followed.
- Find on page, with match case and a count.
- Bookmarks, kept visits, and a settings panel (start page, search address,
  history size, matching).
- Tools for developers (Ctrl+Shift+I or F12): a list of the requests this run
  made and what each answered with, the chosen page as plain received text, and
  a running log of errors and redirects.
- Your account: a name for this profile, kept on this computer. There is no
  online sign-in - see "What it does not do".
- Settings are split into Opening, Searching, Your account and Privacy.
- Reopen a tab you closed by accident with Ctrl+Shift+T.
- A private window keeps nothing on disk.
- Clicking a link with Ctrl held or the middle button opens it in a new tab.
- Going Back returns you to where you were on the page, not just to its top.
- Shortcuts: Ctrl+T/Shift+T/W/L/R/F/D/H/B, Alt+Left/Right, Esc, Ctrl +/-/0 to
  zoom, Ctrl+Shift+I or F12 for the tools panel.

## What it does not do

It does not run a page's scripts, lay out its design, play video, or sign in
anywhere. It shows a page's words, not its picture. Those live in the original's
page engine, which is hundreds of megabytes of separate software.

The account area names this profile; it does not sign in to anything. A real
account that carries your kept pages to another computer needs a server, a
password form over HTTPS and a record per person, none of which is built. Our
naming is our own: the original signs in to its maker's service, and we neither
copy that service nor its name.

## Where the pieces are

| file | what it holds |
| --- | --- |
| `src/main.rs` | switches and window set-up |
| `src/app.rs` | tabs, toolbar, panels, shortcuts, the picture mode |
| `src/page.rs` | one tab's state, Back/Forward, the built-in pages |
| `src/htmltext.rs` | markup to readable blocks and links |
| `src/ui_doc.rs` | drawing those blocks and hit-testing links |
| `src/net.rs` | HTTP/1.1 and TLS, gzip, redirects |
| `src/devtools.rs` | the tools panel: last request, raw text, running log |
| `src/storage.rs` | profile: visits, bookmarks, settings |
| `src/model.rs` | the block and word types |

`MECHANICS.md` and `mechanics.json` say where each number came from and which
ones are our own estimates.
