# ClipDove on Gecko

This folder turns ClipDove from a small reader written in Rust into a real
browser: Mozilla's Gecko engine, the same engine Firefox and Waterfox use,
rebuilt with ClipDove's own name, icons, start page and settings on it.

That is how every Firefox-based browser is made. Waterfox, LibreWolf, Zen,
Floorp and Tor Browser are all the Mozilla source tree plus their own branding
and preferences. None of them rewrote a page engine. Neither do we.

![ClipDove branding: the About box, one picture at every icon size, a toolbar, the palette and the changed defaults](docs/branding-preview.png)

The one difference from a plain Firefox build is the name on the front. The
engine underneath is the open source Gecko engine, and the licences and
trademarks of Mozilla and its contributors still apply to it (see
`branding/clipdove/LICENSE`).

---

## What is in here

| path | what it holds |
| --- | --- |
| `branding/clipdove/` | our name, our pictures, our installer text - the folder Mozilla's build reads when `--with-branding` points at it |
| `branding/clipdove/configure.sh` | sets `MOZ_APP_DISPLAYNAME=ClipDove` |
| `branding/clipdove/locales/en-US/` | the strings that name the browser in the interface |
| `branding/clipdove/content/` | the about dialog, its logo and wordmark, the document icons |
| `branding/clipdove/pref/firefox-branding.js` | the brand's own default preferences |
| `branding/clipdove/moz.build` | tells the build which sub-folders and icons are ours |
| `branding/clipdove/branding.nsi` + `msix/` + `stubinstaller/` | Windows installer and Store artwork |
| `distribution/` | the product preferences copied into the build's `defaults/preferences/` |
| `mozconfig/mozconfig-*` | ready-made build configurations for Linux, macOS and Windows |
| `scripts/get-gecko.sh` | clone the source and install all of the above, in one command |
| `scripts/install-branding.sh` | install only - use it on a tree you already have |
| `scripts/make_icons.py` | re-cut every icon size from one 1024px master picture |
| `scripts/make-assets-car.sh` | build the macOS `Assets.car` (macOS only) |
| `scripts/check-branding.py` | check the whole folder for missing files and mistakes |
| `scripts/make_preview.py` | draw the brand sheet in `docs/` |

---

## Making it

A Gecko browser cannot be built in a small sandbox. It needs a C++ toolchain,
Rust, Node, a few gigabytes of disk and, on a normal laptop, one to three hours
of compiling. That is why this folder prepares everything and the build itself
runs on your machine.

### 1. Get the tools (once)

```sh
# inside the Mozilla source tree
./mach bootstrap
```

`mach bootstrap` installs the compiler, the Rust toolchain, `cbindgen`, Node,
and on Linux a long list of `-dev` packages. Answer the questions it asks; when
it offers a choice of build type, pick the browser.

### 2. Get the source and put ClipDove on it

From this repository:

```sh
./gecko/scripts/get-gecko.sh
```

That clones `mozilla-firefox/firefox` next to this repo (about 2-3 GB) and runs
`install-branding.sh` inside it, which:

- copies `branding/clipdove/` to `gecko/branding/clipdove/` in the tree,
- points `browser/confvars.sh` at that folder,
- copies the product preferences into `gecko/distribution/defaults/preferences/`,
- writes a `.mozconfig` for your operating system.

If you already have a Mozilla tree, point the script at it instead:

```sh
./gecko/scripts/install-branding.sh /path/to/firefox
```

### 2b. macOS only: build the asset catalogue

The macOS bundle needs an `Assets.car` next to the `.icns`, and only Apple's
`actool` can write one. Run this once on the Mac you build on:

```sh
./gecko/scripts/make-assets-car.sh
```

Linux and Windows builds skip this step entirely.

### 3. Build

```sh
cd /path/to/firefox
./mach build
```

### 4. Run it

```sh
./mach run
```

The window that opens is ClipDove: our icon in the task bar and dock, our name
in the title bar and the About box, our start page, our default settings.

### 5. Make an installer (optional)

```sh
./mach package
```

The result is in `obj-clipdove/dist/`: a `.tar.bz2` on Linux, a `.dmg` on macOS,
and on Windows an installer built with NSIS from `branding.nsi`.

---

## What the branding changes, and what it does not

Changed:

- the program's display name, window titles, About dialog, and the strings
  the interface uses for itself,
- every icon size, the Windows `.ico` set, the macOS `.icns`, the Store tiles,
  the wizard header and watermark, and the installer's progress colour,
- the first-run pages and the help/update links, all pointing at this project,
- the default preferences in `distribution/`: no telemetry upload, no sponsored
  tiles, no Pocket, no Firefox account, DNS-over-HTTPS left on the system
  resolver, tracking protection set to *strict*.

Not changed:

- the page engine. That is Gecko, and it is what makes the browser able to run
  scripts, lay out designs, play video and sign in to sites - the things the
  Rust reader in `../src/` deliberately does not do.
- the names and marks of Mozilla and Firefox, which belong to their owners.
  ClipDove is our own name; the About box says plainly what it is built on.

---

## Changing the name or the pictures

- **The name**: edit `branding/clipdove/configure.sh`,
  `branding/clipdove/locales/en-US/brand.ftl`,
  `branding/clipdove/locales/en-US/brand.properties` and
  `branding/clipdove/branding.nsi`, then run the install script again.
- **The icon**: replace `branding/clipdove/assets/clipdove-logo-master.png`
  with a square 1024px picture, then:

  ```sh
  python3 -m pip install --user pillow
  python3 gecko/scripts/make_icons.py
  ```

  Every size the build asks for is re-cut from the master, so the small
  toolbar icon and the big Store tile can never drift apart.
- **The colours**: the palette lives in `scripts/make_icons.py` and
  `content/aboutDialog.css`; teal `#0F766E` to indigo `#4338CA` is the brand.

---

## When something goes wrong

| what you see | what it means |
| --- | --- |
| `mach` says a package is missing | run `./mach bootstrap` again; on Debian/Ubuntu it also prints the `apt install` line |
| the build stops on memory | lower `MOZ_MAKE_FLAGS` in `.mozconfig` (e.g. `-j2`); Gecko links a lot at once |
| the window says *Nightly* | the branding was not picked up: check that `browser/confvars.sh` says `gecko/branding/clipdove` and that `.mozconfig` has the `--with-branding` line |
| the icon is the old one | the icon cache; close the browser, run `make_icons.py`, rebuild, and log out and back in on Windows |
| `install-branding.sh` refuses | it did not find `moz.configure` and `browser/`; pass the tree's path explicitly |

---

## Honest limits

- This folder holds the *fork layer*: everything that makes a Gecko build into
  ClipDove. It has been written against the current source tree, with the file
  names and build hooks that tree uses, and the install script has been run
  against a tree to check that it lands where the build looks. It has not been
  compiled here - that needs the toolchain and the hours described above.
- A first build always has surprises. `../MECHANICS.md` and the table above are
  the map; the errors `mach` prints are the ground truth.
- ClipDove does not run an update server. Builds are updated by building again.
