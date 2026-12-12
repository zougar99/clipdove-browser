# Mechanics in this build, and where each one came from

Everything here was found by reading the original program's own files and code
with the investigation tools. Values marked **estimated** are the ones I looked
for in the code and could not read; they are our own sensible choice, not the
original's.

## 1. What the original program is

- `waterfox.exe` is 1,545,400 bytes and is a Windows x86_64 program; its symbols
  are stripped. It is the launcher only.
- The install folder holds the browser engine itself (a multi-hundred-megabyte
  engine library, the browser's own interface archives, and a page renderer), so
  the actual browser is that engine, not the launcher.
  - Evidence: ev_2e2546a76dc9e7cd844a9bd55d1b2f6508461ebd05955adb54ac8268db565e56 (triage),
    ev_30ad578b240f0b79ef05aa712e9afb3990d3280559dd0bd5e5550f5d3a0fd0b5 (install folder inventory).
- Version 153.9.0, in its own program description file.
  - Evidence: ev_9be0526f85f82a91bf403f04182014546d78fe64602e24a4926d681f30aef127.

Because the original's user interface and its number defaulting live inside the
engine's compressed archives (which our archive readers cannot open), the
mechanics below come from two places: the launcher's own code, and honest
estimates where nothing could be read.

## 2. How it is started: the launcher's switches

Function **0x140005220** is the launcher's argument check. It compares each
argument case-insensitively, allowing one or two leading dashes or a leading
slash, and it recognises:

| switch | takes a value | what it does |
| --- | --- | --- |
| `-osint` | no | flag |
| `-url <address>` | exactly one | opens that address |
| `-private-window <address>` | exactly one | opens a private window |
| `-attempting-deelevation` | no | flag |

- The value must not itself start with `-` or `/` (otherwise it is refused), and
  the launcher requires exactly one value for `-url` and `-private-window`.
- Evidence: ev_940f9a22f859fb7fd5c4a1e95668f0fb6813c0939eb88d6f9f9700ed52aaddc0
  (pseudo-C of 0x140005220).

This build keeps those exact names and the same value rule, and adds the
`--screenshot <file.png>` option the check needs.

## 3. Session history (Back / Forward)

- The pref name `browser.sessionhistory.max_entries` is present in the engine
  library, found once by a byte search. Its default **value** could not be read:
  the engine's default preferences live in its compressed interface archives,
  which our readers refuse.
  - Evidence: ev_714dfa7497a1c2de0d7369a94a00c54debd3708746ecd9f05fc388647c36493d (found: 1 match).
- Our value: **50 entries per tab** — **estimated**.
- Behaviour: Back and Forward walk the pages already seen in that tab and do not
  fetch them again; going to a new page from the middle of the list drops
  whatever was ahead (the usual behaviour).
- Ours also remembers **how far down** each page was read, so Back returns you
  to the same place rather than the top. That is our own addition.

## 4. Tab strip sizing

- `browser.tabs.tabMinWidth` was searched for and **not found** in the launcher
  (0 matches) or in the engine library. Absence is not proof: the sizes are
  almost certainly in the interface archive we cannot open.
  - Evidence: ev_cf5af87ee6213525a297472fc3878cf5c287b52fb7b939ff0e17200a62610a66 (launcher: 0 matches),
    ev_3f2a69fc0d5d66a8a62c8cb0b1445946fd350a953ed602145bce144b2489797a (engine library: 0 matches).
- Our values: tabs are shared out evenly between **96 px and 220 px** wide —
  **estimated**.
- Behaviour: middle-clicking a tab closes it; the last tab never closes the
  window.

## 5. Address bar

- The launcher accepts a bare address on its command line as well as `-url`.
- Our rule for what is typed in the bar — **ours, estimated**:
  - contains `://` or starts with `bwc://` → treat as an address;
  - `about:pages` → our own pages;
  - no spaces, has a dot, and only address-safe characters → a site name, opened
    with `https://` (but `localhost` and `127.0.0.1` use `http://`);
  - anything else → sent to the search engine, with the words escaped
    (`%s` is replaced; spaces become `+`).
- Search engine address: `https://duckduckgo.com/html/?q=%s` — **estimated**,
  changeable in the settings panel.

## 6. Kept visits

- History: **5,000 visits**, newest first — **estimated** (changeable).
- History is per profile, kept in a plain text file in the program's data
  folder; a private window keeps nothing on disk.

## 7. What is drawn

- Text column **1000 px wide**, capped by the window; body text 15.5 px;
  headings 30 / 24 / 20 / 17.5 / 16.5 px.
- Line spacing 1.5 times the text size; paragraphs breathe 12 px, list rows 4 px.
- These are our own choices — **estimated** — since none could be read out of
  the original's interface archives.

## 8. Following a site's redirect

- Sites often answer "it's over there" instead of the page (status 301, 302,
  303, 307, 308 with a `Location:` header). The original, being a browser,
  follows that. Ours does too, up to 6 hops, never in a circle, and the address
  it lands on is what the tab remembers and what Back returns to.
- Seen working: `http://github.com` came back as `https://github.com/`.
- Our own choice, **estimated** — the hop limit is ours; nothing in the original
  was readable about it.

## 9. Tools for developers

- Our own panel (Ctrl+Shift+I or F12), showing three things:
  - a list of the requests this run made, newest first (up to **30 kept**), and
    for the chosen one: address, where it landed, status, kind, text encoding,
    size, time taken and any error;
  - the chosen page as the text that actually arrived, with a filter;
  - a running log of errors and redirects, newest last.
- Caps: the log keeps the newest **300 lines**; the raw view shows **400 lines**
  at a time; one page's kept text is cut at **64 KiB** — **ours, not read from
  the original**.
- Pages this program writes itself appear in the list too, marked "own", so the
  panel never looks empty while browsing offline.
- The original's own developer tools live in its page engine and its own
  compressed archives; nothing of theirs was read or copied. Its public source
  tree was offered as a reference, but this session had no access to the
  network, so nothing in this panel comes from reading it.

## 10. The account area

- The original signs in to its maker's account service. That service, its name
  and its sign-in flow are theirs; this build neither copies them nor pretends
  to offer them.
- What is offered instead: a **name for this profile**, kept in the profile
  file on this computer, and a plain statement that no online sign-in exists.
- Why a real account is out of reach here: it needs a server, a password form
  over HTTPS, a record per person, and a way to carry kept pages between
  computers (sync). None of that is built.
- Seen working: the name survives a restart (`--selftest` checks it).

## 11. Limits I could not settle

- The engine's default preferences (tab widths, session history size, toolbar
  text) sit in compressed archives our readers cannot open, so their exact
  values remain unknown; they are marked estimated above.
- The original runs a site's scripts and draws its layout; this build shows a
  page's words, headings, lists, links, quotes and preformatted text instead.
