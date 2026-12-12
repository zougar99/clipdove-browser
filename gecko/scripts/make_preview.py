#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
"""Draw a single picture that shows what ClipDove's branding looks like.

It renders the brand sheet directly - the About box, the icon ladder on light
and dark, a toolbar mock and the palette - with no browser needed, so it works
in any environment that has Pillow and a DejaVu font.

    python3 gecko/scripts/make_preview.py [output.png]
"""

import os
import sys

try:
    from PIL import Image, ImageDraw, ImageFont
except ImportError:
    sys.exit("Pillow is needed: python3 -m pip install --user pillow")

HERE = os.path.dirname(os.path.abspath(__file__))
BRAND = os.path.normpath(os.path.join(HERE, "..", "branding", "clipdove"))

FONT_DIR = "/usr/share/fonts/truetype/dejavu"
if not os.path.isdir(FONT_DIR):
    for candidate in ("/usr/share/fonts/dejavu", "/usr/local/share/fonts/dejavu"):
        if os.path.isdir(candidate):
            FONT_DIR = candidate
            break


def font(size, bold=False):
    name = "DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf"
    path = os.path.join(FONT_DIR, name)
    try:
        return ImageFont.truetype(path, size)
    except OSError:
        return ImageFont.load_default()


TEAL = (15, 118, 110)
TEAL_LIGHT = (20, 184, 166)
INDIGO = (67, 56, 202)
NIGHT = (15, 23, 42)
PRIVATE = (76, 42, 122)
SLATE = (100, 116, 139)
SLATE_LIGHT = (148, 163, 184)
PAPER = (246, 248, 251)
CARD = (255, 255, 255)
EDGE = (230, 235, 242)


def rounded(draw, box, radius, fill=None, outline=None, width=1):
    draw.rounded_rectangle(box, radius=radius, fill=fill, outline=outline, width=width)


def main() -> None:
    out_path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "docs", "branding-preview.png")
    out_path = os.path.normpath(out_path)

    master = Image.open(os.path.join(BRAND, "assets", "clipdove-logo-master.png")).convert("RGBA")
    W, H = 1120, 1560
    sheet = Image.new("RGB", (W, H), PAPER)
    d = ImageDraw.Draw(sheet)

    M = 76  # page margin

    # ---- header
    d.text((M, 58), "C L I P D O V E", font=font(15, True), fill=SLATE)
    d.text((M, 80), "ClipDove Browser", font=font(38, True), fill=(17, 24, 39))
    d.text((M, 130), "What the branding looks like, drawn from the files in gecko/branding/clipdove/",
           font=font(16), fill=SLATE)

    y = 196

    # ---- the About box
    about_h = 216
    rounded(d, (M, y, W - M, y + about_h), 20, fill=NIGHT)
    logo = master.resize((112, 112), Image.LANCZOS)
    sheet.paste(logo, (M + 34, y + 34), logo)

    tx = M + 34 + 112 + 32
    d.text((tx, y + 36), "ClipDove Browser", font=font(30, True), fill=(255, 255, 255))
    d.text((tx, y + 78), "Version 164.0  ·  built on Gecko", font=font(16), fill=SLATE_LIGHT)
    d.text((tx, y + 116),
           "ClipDove is our own browser. It renders pages with the open source",
           font=font(15), fill=SLATE_LIGHT)
    d.text((tx, y + 138),
           "Gecko engine, developed by Mozilla and contributors.",
           font=font(15), fill=SLATE_LIGHT)
    d.text((tx, y + 168), "Release notes", font=font(15, True), fill=(94, 234, 212))

    y += about_h + 56

    # ---- icon ladder
    d.text((M, y), "ONE PICTURE, EVERY SIZE THE BUILD ASKS FOR", font=font(13, True), fill=SLATE_LIGHT)
    y += 30

    sizes = [16, 22, 24, 32, 48, 64, 128, 256]
    rounded(d, (M, y, W - M, y + 150), 18, fill=CARD, outline=EDGE)
    x = M + 26
    for s in sizes:
        icon = Image.open(os.path.join(BRAND, f"default{s}.png")).convert("RGBA")
        shown = s if s <= 64 else 96
        im = icon.resize((shown, shown), Image.LANCZOS)
        by = y + 20 + (96 - shown)
        sheet.paste(im, (x, by), im)
        label = f"{s}"
        tw = d.textlength(label, font=font(12))
        d.text((x + (shown - tw) / 2, y + 126), label, font=font(12), fill=SLATE_LIGHT)
        x += max(shown, 40) + 26

    y += 150 + 14

    # dark strip
    rounded(d, (M, y, W - M, y + 150), 18, fill=(11, 16, 32))
    x = M + 26
    for s in sizes:
        icon = Image.open(os.path.join(BRAND, f"default{s}.png")).convert("RGBA")
        shown = s if s <= 64 else 96
        im = icon.resize((shown, shown), Image.LANCZOS)
        by = y + 20 + (96 - shown)
        sheet.paste(im, (x, by), im)
        label = f"{s}"
        tw = d.textlength(label, font=font(12))
        d.text((x + (shown - tw) / 2, y + 126), label, font=font(12), fill=(71, 85, 105))
        x += max(shown, 40) + 26

    y += 150 + 52

    # ---- in the window: a toolbar mock
    d.text((M, y), "IN THE WINDOW", font=font(13, True), fill=SLATE_LIGHT)
    y += 30
    rounded(d, (M, y, W - M, y + 116), 18, fill=CARD, outline=EDGE)
    # window buttons
    for i, col in enumerate([(252, 165, 165), (253, 211, 77), (110, 231, 183)]):
        d.ellipse((M + 20 + i * 18, y + 18, M + 28 + i * 18, y + 26), fill=col)
    # address bar
    rounded(d, (M + 86, y + 12, W - M - 20, y + 52), 10, fill=(241, 245, 249))
    i16 = Image.open(os.path.join(BRAND, "default16.png")).convert("RGBA")
    sheet.paste(i16, (M + 100, y + 24), i16)
    d.text((M + 126, y + 24), "example.com", font=font(14), fill=(71, 85, 105))
    # tabs
    rounded(d, (M + 20, y + 70, M + 132, y + 100), 8, fill=(238, 247, 245))
    d.text((M + 36, y + 79), "Example", font=font(13, True), fill=TEAL)
    d.text((M + 146, y + 79), "A second tab", font=font(13), fill=SLATE)

    y += 116 + 52

    # ---- palette
    d.text((M, y), "THE PALETTE", font=font(13, True), fill=SLATE_LIGHT)
    y += 30
    swatches = [
        ("ClipDove teal", "#0f766e", TEAL),
        ("Light teal", "#14b8a6", TEAL_LIGHT),
        ("Indigo", "#4338ca", INDIGO),
        ("Night", "#0f172a", NIGHT),
        ("Private", "#4c2a7a", PRIVATE),
    ]
    gap = 14
    sw_w = (W - 2 * M - gap * 4) // 5
    for i, (name, hexs, col) in enumerate(swatches):
        x0 = M + i * (sw_w + gap)
        rounded(d, (x0, y, x0 + sw_w, y + 108), 14, fill=col)
        d.text((x0 + 16, y + 60), name, font=font(13, True), fill=(255, 255, 255))
        d.text((x0 + 16, y + 80), hexs, font=font(12), fill=(255, 255, 255))

    y += 108 + 52

    # ---- the two columns of "what changed"
    d.text((M, y), "WHAT CHANGED FROM THE ENGINE'S DEFAULT", font=font(13, True), fill=SLATE_LIGHT)
    y += 30
    col_w = (W - 2 * M - 18) // 2
    rows_left = [
        ("Program name", "ClipDove"),
        ("Full name", "ClipDove Browser"),
        ("Icons", "16-256 px, .ico, .icns"),
        ("Start page", "about:home, ours"),
        ("Update checks", "off, no server of ours"),
    ]
    rows_right = [
        ("Telemetry upload", "off"),
        ("Sponsored tiles", "off"),
        ("Pocket, Firefox account", "off"),
        ("Tracking protection", "strict"),
        ("DNS-over-HTTPS", "system resolver"),
    ]
    for ci, rows in enumerate((rows_left, rows_right)):
        x0 = M + ci * (col_w + 18)
        card_h = 26 + len(rows) * 34 + 8
        rounded(d, (x0, y, x0 + col_w, y + card_h), 16, fill=CARD, outline=EDGE)
        for ri, (k, v) in enumerate(rows):
            ry = y + 22 + ri * 34
            d.text((x0 + 22, ry), k, font=font(14), fill=SLATE)
            d.text((x0 + 22 + col_w * 0.44, ry), v, font=font(13, True), fill=(17, 24, 39))
            if ri < len(rows) - 1:
                d.line((x0 + 22, ry + 26, x0 + col_w - 22, ry + 26), fill=(238, 242, 247))

    # footer
    d.text((M, H - 56), "gecko/branding/clipdove  ·  65 files  ·  checked by scripts/check-branding.py",
           font=font(13), fill=SLATE_LIGHT)

    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    sheet.save(out_path)
    print(f"wrote {out_path}  ({W}x{H})")


if __name__ == "__main__":
    main()
