#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
"""Turn the master picture into every icon size a Gecko browser wants.

Usage:
    python3 gecko/scripts/make_icons.py

It reads gecko/branding/clipdove/assets/clipdove-logo-master.png and writes the
whole icon set next to it in gecko/branding/clipdove/. The output names are the
ones Mozilla's build system looks for, so nothing else has to change:

    default16.png ... default256.png   window/toolbar/taskbar icons
    firefox.ico, firefox64.ico         Windows program icon (small + large)
    document.ico, newwindow.ico, ...   file/window document icons
    firefox.icns, document.icns        macOS bundle icons
    content/about-logo*.png            the about: logo
"""

import os
import sys

try:
    from PIL import Image, ImageDraw
except ImportError:  # pragma: no cover - guidance only
    sys.exit(
        "Pillow is needed: python3 -m pip install --user pillow\n"
        "(a virtualenv is fine: python3 -m venv .venv && .venv/bin/pip install pillow)"
    )

HERE = os.path.dirname(os.path.abspath(__file__))
BRAND = os.path.normpath(os.path.join(HERE, "..", "branding", "clipdove"))
MASTER = os.path.join(BRAND, "assets", "clipdove-logo-master.png")

# The sizes Mozilla ships in browser/branding/*/ and that our own moz.build
# and jar.mn list.
PNG_SIZES = [16, 22, 24, 32, 48, 64, 128, 256]

# Windows .ico files hold a few sizes each; these match what the installer,
# the taskbar and the Alt-Tab switcher pick.
ICO_SIZES = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]

# macOS .icns files hold a range of sizes too.
ICNS_SIZES = [16, 32, 64, 128, 256, 512]


def load_master() -> Image.Image:
    """Open the master art and trim it to a square with a transparent border.

    The generated master comes with a checkerboard-looking transparent margin
    around the rounded square; we crop to the drawn part so every icon is the
    same optical size.
    """
    im = Image.open(MASTER).convert("RGBA")

    # If the picture has real transparency, crop to it. If it is a flat RGB
    # render, keep the whole square and let the rounding happen in the artwork.
    alpha = im.getchannel("A")
    box = alpha.getbbox() if alpha.getextrema()[0] < 255 else None
    if box:
        im = im.crop(box)

    # Force a square canvas without distorting the art.
    side = max(im.size)
    square = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    square.paste(im, ((side - im.width) // 2, (side - im.height) // 2))
    return square


def rounded(im: Image.Image, size: int, radius_ratio: float = 0.22) -> Image.Image:
    """Resize to `size` and round the corners, so small sizes stay crisp."""
    out = im.resize((size, size), Image.LANCZOS)

    mask = Image.new("L", (size, size), 0)
    draw = ImageDraw.Draw(mask)
    radius = max(1, int(size * radius_ratio))
    draw.rounded_rectangle((0, 0, size - 1, size - 1), radius=radius, fill=255)

    rounded_out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    rounded_out.paste(out, (0, 0), mask)
    return rounded_out


def main() -> None:
    if not os.path.exists(MASTER):
        sys.exit(f"missing master picture: {MASTER}")

    master = load_master()

    for size in PNG_SIZES:
        icon = rounded(master, size)
        icon.save(os.path.join(BRAND, f"default{size}.png"))
        print(f"default{size}.png")

    # The about: dialog logo is the square art, unrounded, at 1x and 2x.
    for suffix, size in (("", 64), ("@2x", 128)):
        about = master.resize((size, size), Image.LANCZOS)
        about.save(os.path.join(BRAND, "content", f"about-logo{suffix}.png"))
        print(f"content/about-logo{suffix}.png")

    # Private-browsing variant of the about: logo: same art on a violet field,
    # the usual visual cue that the window keeps nothing.
    for suffix, size in (("", 64), ("@2x", 128)):
        art = master.resize((size, size), Image.LANCZOS)
        field = Image.new("RGBA", (size, size), (0, 0, 0, 0))
        draw = ImageDraw.Draw(field)
        draw.rounded_rectangle(
            (0, 0, size - 1, size - 1), radius=max(2, size // 5), fill=(76, 42, 122, 255)
        )
        field.alpha_composite(art)
        field.save(os.path.join(BRAND, "content", f"about-logo-private{suffix}.png"))
        print(f"content/about-logo-private{suffix}.png")

    # Windows program icons. Pillow writes a multi-size .ico from one image, so
    # we build the largest variant and let it downscale on demand.
    big = rounded(master, 256, radius_ratio=0.20)
    for name in (
        "firefox.ico",
        "firefox64.ico",
        "document.ico",
        "newwindow.ico",
        "newtab.ico",
        "pbmode.ico",
        "document_pdf.ico",
    ):
        big.save(os.path.join(BRAND, name), sizes=ICO_SIZES)
        print(name)

    # macOS bundle icons.
    for name in ("firefox.icns", "document.icns", "disk.icns"):
        big.save(
            os.path.join(BRAND, name),
            format="ICNS",
            sizes=ICNS_SIZES,
        )
        print(name)

    print("done")


if __name__ == "__main__":
    main()
