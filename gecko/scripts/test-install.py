#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
"""Install WER onto a fake Mozilla tree and check where everything landed.

`check-branding.py` checks the folder we hand over. This checks the thing that
actually matters: that the folder lands where `mach build` looks for it, that
the preferences end up in the file the branding hook packs, and that the
mozconfig points at a path that will exist after the copy.

Those three are exactly the things that were wrong once, and none of them said
so: the branding folder was copied to the wrong directory, the preferences were
copied into `distribution/`, which a from-source build never reads, and the
`--with-branding` path named a location that only existed on our side. The
fixes are only real if something notices when they are undone.

    python3 gecko/scripts/test-install.py
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GECKO = os.path.normpath(os.path.join(HERE, ".."))
INSTALL = os.path.join(HERE, "install-branding.sh")
BRAND_SRC = os.path.join(GECKO, "browser", "branding", "wer")

failures = []
checks = 0


def check(condition, message):
    global checks
    checks += 1
    if not condition:
        failures.append(message)


def main():
    tree = tempfile.mkdtemp(prefix="wer-moztree-")
    try:
        # The smallest thing install-branding.sh will accept as a source tree:
        # the two markers it looks for, and a confvars.sh to rewrite.
        open(os.path.join(tree, "moz.configure"), "w").close()
        os.makedirs(os.path.join(tree, "browser"))
        confvars = os.path.join(tree, "browser", "confvars.sh")
        with open(confvars, "w") as fh:
            fh.write(
                "#!/bin/sh\n"
                "MOZ_APP_VENDOR=Mozilla\n"
                "MOZ_BRANDING_DIRECTORY=browser/branding/unofficial\n"
                "MOZ_OFFICIAL_BRANDING_DIRECTORY=browser/branding/official\n"
                "MOZ_APP_NAME=firefox\n"
            )

        result = subprocess.run(
            ["bash", INSTALL, tree], capture_output=True, text=True
        )
        check(result.returncode == 0, "install-branding.sh failed:\n" + result.stderr)

        dest = os.path.join(tree, "browser", "branding", "wer")

        # --- 1. it landed where the build looks -----------------------------
        # Mozilla's own branding folders all live under browser/branding/, and
        # branding-common.mozbuild does include("../branding-common.mozbuild"),
        # which only resolves from inside that directory.
        check(os.path.isdir(dest), "the branding did not land in browser/branding/wer")
        check(
            not os.path.exists(os.path.join(tree, "gecko", "branding", "wer")),
            "the branding was also copied to gecko/branding/, the old wrong place",
        )
        moz_build = os.path.join(dest, "moz.build")
        if os.path.exists(moz_build):
            with open(moz_build) as fh:
                moz = fh.read()
            check(
                'include("../branding-common.mozbuild")' in moz,
                "moz.build no longer includes ../branding-common.mozbuild",
            )
        # That include is relative to the branding folder, so the folder has to
        # be a direct child of browser/branding/ for it to resolve at all.
        check(
            os.path.dirname(dest).endswith(os.path.join("browser", "branding")),
            "the folder is not a sibling of branding-common.mozbuild",
        )

        # --- 2. the preferences are in the file the build packs -------------
        packed = os.path.join(dest, "pref", "firefox-branding.js")
        check(os.path.exists(packed), "pref/firefox-branding.js was not copied")
        if os.path.exists(packed):
            with open(packed) as fh:
                prefs = fh.read()
            check(prefs.count("pref(") >= 40, "the packed preferences look truncated")
            for needed in (
                "toolkit.telemetry.enabled",
                "datareporting.policy.dataSubmissionEnabled",
                "browser.contentblocking.category",
                "network.trr.mode",
                "extensions.pocket.enabled",
            ):
                check(
                    needed in prefs,
                    "the build would not get the " + needed + " default",
                )
        check(
            not os.path.exists(os.path.join(tree, "distribution")),
            "a distribution/ folder was created; a from-source build ignores it",
        )

        # --- 3. confvars.sh points at the folder that now exists ------------
        with open(confvars) as fh:
            conf = fh.read()
        match = re.search(r"^MOZ_BRANDING_DIRECTORY=(.*)$", conf, re.M)
        check(match is not None, "confvars.sh has no MOZ_BRANDING_DIRECTORY line")
        if match:
            declared = match.group(1).strip()
            check(
                declared == "browser/branding/wer",
                "confvars.sh declares " + declared,
            )
            check(
                os.path.isdir(os.path.join(tree, declared)),
                "confvars.sh points at " + declared + " and that folder does not exist",
            )
        check(
            "MOZ_APP_VENDOR=Mozilla" in conf and "MOZ_APP_NAME=firefox" in conf,
            "install-branding.sh touched lines that are not its business",
        )
        # A release build is told apart by this line. If the script rewrote it,
        # every build would claim to be official.
        check(
            "MOZ_OFFICIAL_BRANDING_DIRECTORY=browser/branding/official" in conf,
            "the official-branding line was rewritten",
        )
        check(
            os.path.exists(confvars + ".wer-orig"),
            "no backup of confvars.sh was left, so the change cannot be undone",
        )

        # --- 4. the mozconfig agrees with all of the above ------------------
        mozconfig = os.path.join(tree, ".mozconfig")
        check(os.path.exists(mozconfig), "no .mozconfig was written")
        if os.path.exists(mozconfig):
            with open(mozconfig) as fh:
                mz = fh.read()
            check(
                "--with-branding=browser/branding/wer" in mz,
                "the mozconfig does not name our branding folder",
            )
            check(
                "--enable-application=browser" in mz,
                "the mozconfig does not build the browser",
            )
            # The path in the mozconfig is relative to the source tree, so it
            # has to be one that exists there.
            for path in re.findall(r"--with-branding=([^\s]+)", mz):
                check(
                    os.path.isdir(os.path.join(tree, path)),
                    "--with-branding=" + path + " does not exist in the tree",
                )

        # --- 5. running it twice does not wreck the first run --------------
        again = subprocess.run(["bash", INSTALL, tree], capture_output=True, text=True)
        check(again.returncode == 0, "a second run failed:\n" + again.stderr)
        with open(confvars) as fh:
            check(
                fh.read() == conf,
                "a second run changed confvars.sh again",
            )
        check(
            not os.path.exists(confvars + ".wer-orig.wer-orig"),
            "a second run nested the backup",
        )

    finally:
        shutil.rmtree(tree, ignore_errors=True)

    for failure in failures:
        print("  - " + failure)
    if failures:
        print(f"\n{len(failures)} of {checks} checks failed")
        return 1
    print(f"{checks} checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
