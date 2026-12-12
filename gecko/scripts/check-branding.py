#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
"""Check that the WER branding folder is complete and consistent.

Run it after changing a name, a picture or a build file:

    python3 gecko/scripts/check-branding.py

It looks for the files Mozilla's build system asks a branding folder for, and
for the mistakes that are easy to make and annoying to find later: an icon
whose size is wrong, a name that still says Firefox, a preference file with
the wrong comment syntax. Exit code 0 means everything it knows to look for is
in place.
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
GECKO = os.path.normpath(os.path.join(HERE, ".."))
BRAND = os.path.join(GECKO, "browser", "branding", "wer")

problems = []
notes = []


def need(rel, why):
    path = os.path.join(BRAND, rel)
    if not os.path.exists(path):
        problems.append(f"missing {rel}  ({why})")
    return path


def read(rel):
    path = os.path.join(BRAND, rel)
    if not os.path.exists(path):
        return ""
    with open(path, encoding="utf-8", errors="replace") as fh:
        return fh.read()


# --- 1. the files the build hooks ask for ------------------------------------
# Kept in step with python/mozbuild/mozbuild/nsis.py (NSIS_BRANDING_FILES,
# NSIS_STUB_BRANDING_FILES) and browser/branding/branding-common.mozbuild.
required = {
    "configure.sh": "sets MOZ_APP_DISPLAYNAME",
    "moz.build": "adds content/ and locales/, calls FirefoxBranding()",
    "branding.nsi": "Windows installer defines",
    "LICENSE": "the licence note that ships with the marks",
    "firefox.VisualElementsManifest.xml": "Windows Start menu tile",
    "private_browsing.VisualElementsManifest.xml": "Windows private tile",
    "pref/firefox-branding.js": "brand default preferences",
    "content/about-logo.png": "the about: logo",
    "content/about-logo.svg": "the scalable logo",
    "content/about-logo@2x.png": "the about: logo at 2x",
    "content/about-logo-private.png": "private window logo",
    "content/about-logo-private@2x.png": "private window logo at 2x",
    "content/about.png": "the wide picture in the About dialog",
    "content/about-wordmark.svg": "the wordmark",
    "content/firefox-wordmark.svg": "the wordmark the chrome asks for",
    "content/document_pdf.svg": "the PDF document icon",
    "content/aboutDialog.css": "About dialog colours",
    "content/jar.mn": "puts the pictures in browser.jar",
    "content/moz.build": "reads jar.mn",
    "locales/en-US/brand.ftl": "the name in the interface",
    "locales/en-US/brand.properties": "the name in older code paths",
    "locales/jar.mn": "packs the locale",
    "locales/moz.build": "reads locales/jar.mn",
    "wizHeader.bmp": "installer header",
    "wizHeaderRTL.bmp": "installer header, right to left",
    "wizWatermark.bmp": "installer watermark",
    "stubinstaller/bgstub.jpg": "stub installer backdrop",
    "stubinstaller/installing_page.css": "installer page style",
    "stubinstaller/profile_cleanup_page.css": "installer page style",
}
for rel, why in required.items():
    need(rel, why)

# Windows program icons: .ico files the installer and the shell pick up.
for name in ("firefox.ico", "firefox64.ico", "document.ico", "newwindow.ico",
             "newtab.ico", "pbmode.ico", "document_pdf.ico"):
    need(name, "Windows icon")
# macOS bundle icons.
for name in ("firefox.icns", "document.icns", "disk.icns"):
    need(name, "macOS icon")
# Linux / GTK icons at the sizes branding-common.mozbuild lists, plus 22/24/256
# which are used by window managers and the .desktop file.
for size in (16, 22, 24, 32, 48, 64, 128, 256):
    need(f"default{size}.png", "GTK icon")

# --- 2. the name is ours everywhere -----------------------------------------
FORBIDDEN = re.compile(r"Mozilla Firefox|Nightly|brandShortName=Firefox", re.I)
for rel in (
    "configure.sh",
    "locales/en-US/brand.ftl",
    "locales/en-US/brand.properties",
    "branding.nsi",
    "pref/firefox-branding.js",
):
    text = read(rel)
    # Comments are allowed to talk about what we are built on; only the values
    # that reach the screen must be ours.
    stripped = "\n".join(
        line for line in text.splitlines()
        if not line.lstrip().startswith(("#", "//", "/*", "*", "!"))
    )
    if FORBIDDEN.search(stripped):
        problems.append(f"{rel}: a value still names Firefox or Nightly")
    if "WER" not in text:
        problems.append(f"{rel}: never mentions WER")

if "MOZ_APP_DISPLAYNAME=WER" not in read("configure.sh"):
    problems.append("configure.sh: MOZ_APP_DISPLAYNAME must be exactly WER")

# brand.ftl needs the five names the interface looks up.
ftl = read("locales/en-US/brand.ftl")
for key in ("-brand-shorter-name", "-brand-short-name", "-brand-shortcut-name",
            "-brand-full-name", "-vendor-short-name"):
    if f"{key} =" not in ftl:
        problems.append(f"locales/en-US/brand.ftl: missing {key}")

# --- 3. moz.build wiring ----------------------------------------------------
moz = read("moz.build")
if 'DIRS += ["content", "locales"]' not in moz:
    problems.append('moz.build: needs DIRS += ["content", "locales"]')
if "FirefoxBranding()" not in moz:
    problems.append("moz.build: must call FirefoxBranding()")
if 'include("../branding-common.mozbuild")' not in moz:
    problems.append("moz.build: must include ../branding-common.mozbuild")

jar = read("content/jar.mn")
if "% content branding %content/branding/ contentaccessible=yes" not in jar:
    problems.append("content/jar.mn: needs the content branding line")
for icon in (16, 32, 48, 64, 128):
    if f"content/branding/icon{icon}.png" not in jar:
        problems.append(f"content/jar.mn: missing icon{icon}.png")

# --- 4. the pictures are the size they claim to be --------------------------
try:
    from PIL import Image
except ImportError:
    notes.append("Pillow not installed; icon sizes were not checked")
else:
    for size in (16, 22, 24, 32, 48, 64, 128, 256):
        path = os.path.join(BRAND, f"default{size}.png")
        if os.path.exists(path):
            with Image.open(path) as im:
                if im.size != (size, size):
                    problems.append(
                        f"default{size}.png is {im.size[0]}x{im.size[1]}, not {size}x{size}"
                    )
                if im.mode not in ("RGBA", "LA", "P"):
                    notes.append(f"default{size}.png has no alpha channel")
    for bmp, want in (("wizHeader.bmp", (150, 57)), ("wizWatermark.bmp", (164, 314))):
        path = os.path.join(BRAND, bmp)
        if os.path.exists(path):
            with Image.open(path) as im:
                if im.size != want:
                    problems.append(f"{bmp} is {im.size}, expected {want}")
    ico = os.path.join(BRAND, "firefox.ico")
    if os.path.exists(ico):
        with Image.open(ico) as im:
            if 256 not in im.info.get("sizes", set()) and (256, 256) not in getattr(im, "ico", None).sizes():
                notes.append("firefox.ico has no 256px layer")

# --- 5. product preferences -------------------------------------------------
# They live in pref/firefox-branding.js, because that is the file Mozilla's
# branding hook packs into browser/defaults/preferences/. Keeping a second copy
# under distribution/ looked tidy and was silently ignored by a from-source
# build: the browser would have shipped with telemetry on.
prefs = os.path.join(BRAND, "pref", "firefox-branding.js")
text = read("pref/firefox-branding.js")
if not os.path.exists(prefs):
    problems.append("pref/firefox-branding.js is missing")
else:
    # A .js prefs file uses // and /* */; a leading # would be a syntax error
    # to Firefox. (The lines below the rule are checks that would have caught
    # the split-file mistake this file was written after.)
    if text.count("pref(") < 10:
        problems.append("firefox-branding.js: suspiciously few preferences")
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("pref(") and not s.rstrip().endswith(";"):
            problems.append(f"firefox-branding.js: line without a semicolon: {s[:60]}")
    # Duplicates are not an error to Firefox - the last one wins - but they mean
    # two people edited two copies of the same intent.
    names = re.findall(r'pref\("([^"]+)"', text)
    dupes = sorted({n for n in names if names.count(n) > 1})
    if dupes:
        problems.append("firefox-branding.js: defined twice: " + ", ".join(dupes))
    # The privacy defaults are the reason this file exists; check they are there.
    for needed in ("toolkit.telemetry.enabled", "datareporting.policy.dataSubmissionEnabled",
                   "browser.contentblocking.category", "network.trr.mode"):
        if needed not in text:
            problems.append(f"firefox-branding.js: missing the {needed} default")

# --- 6. the mozconfigs point at our branding --------------------------------
for plat in ("linux", "macos", "windows"):
    path = os.path.join(GECKO, "mozconfig", f"mozconfig-{plat}")
    if not os.path.exists(path):
        problems.append(f"mozconfig/mozconfig-{plat} is missing")
        continue
    text = open(path, encoding="utf-8").read()
    if "--with-branding=browser/branding/wer" not in text:
        problems.append(f"mozconfig-{plat}: missing --with-branding=browser/branding/wer")
    if "--enable-application=browser" not in text:
        problems.append(f"mozconfig-{plat}: missing --enable-application=browser")

# --- report -----------------------------------------------------------------
files = sum(len(f) for _, _, f in os.walk(BRAND))
print(f"WER branding: {files} files under {os.path.relpath(BRAND)}")
for note in notes:
    print(f"  note: {note}")
if problems:
    print(f"\n{len(problems)} problem(s):")
    for p in problems:
        print(f"  - {p}")
    sys.exit(1)
print("everything checked is in place")
