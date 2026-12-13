#!/usr/bin/env python3
"""Static security audit of the Rust tree.

This is Phase 1 work: it reads, it does not modify. Every finding it prints is
a pattern in the source, with the file and the line, so that a human can go and
confirm it. It cannot prove a program is safe; it can prove that certain
known-bad shapes are not present, which is the useful half.

    python3 gecko/scripts/audit-security.py

Exit code 1 if anything at CRITICAL was found, 0 otherwise.
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
SRC = os.path.join(ROOT, "src")

findings = []


def add(sev, ident, path, line, what, why, fix):
    findings.append(
        {
            "sev": sev,
            "id": ident,
            "file": os.path.relpath(path, ROOT),
            "line": line,
            "what": what,
            "why": why,
            "fix": fix,
        }
    )


def sources():
    for name in sorted(os.listdir(SRC)):
        if name.endswith(".rs"):
            path = os.path.join(SRC, name)
            with open(path, encoding="utf-8", errors="replace") as fh:
                yield path, fh.read().splitlines()


# --- SEC-01: TLS configuration rebuilt per request ---------------------------
# Building a `ClientConfig` per connection is not a correctness bug, but it
# means the root store is walked and the provider is constructed on every
# single HTTPS request. It is also the place where a future "accept invalid
# certs" flag would be added in two places instead of one.


def check_tls_rebuilt():
    for path, lines in sources():
        for i, line in enumerate(lines, 1):
            if "ClientConfig::builder_with_provider" in line:
                # look back for the enclosing function name
                for j in range(i - 1, max(0, i - 120), -1):
                    m = re.match(r"\s*(?:pub )?fn (\w+)", lines[j - 1])
                    if m:
                        add(
                            "MEDIUM",
                            "SEC-01",
                            path,
                            i,
                            f"a TLS ClientConfig is built inside `{m.group(1)}()`",
                            "the certificate root store is rebuilt for every "
                            "request rather than once; a change to TLS policy "
                            "has to be made in every copy",
                            "build the config once in a `OnceLock` and reuse it",
                        )
                        break


# --- SEC-02: certificate verification must not be switched off ---------------


def check_verification_off():
    bad = [
        (r"dangerous\(\)", "rustls's `dangerous()` escape hatch"),
        (r"set_certificate_verifier", "a custom certificate verifier"),
        (r"accept_invalid", "an accept-invalid-certs flag"),
        (r"verify_none|VerifyServerCert::none", "verification disabled"),
        (r"\.danger_accept", "danger-accept"),
    ]
    for path, lines in sources():
        for i, line in enumerate(lines, 1):
            for pattern, what in bad:
                if re.search(pattern, line):
                    add("CRITICAL", "SEC-02", path, i, what,
                        "certificate checking is the only thing that makes "
                        "HTTPS mean anything",
                        "remove it")


# --- SEC-03: secrets written to disk or logs --------------------------------


SECRET_NAMES = r"(password|passwd|token|secret|api_?key|private_key|session_id|auth)"
LOG_CALLS = r"(println!|eprintln!|print!|dbg!|log::|format!\(\"?)"


def check_secret_logging():
    for path, lines in sources():
        for i, line in enumerate(lines, 1):
            stripped = line.strip()
            if stripped.startswith("//") or stripped.startswith("///"):
                continue
            if re.search(r"eprintln!|println!", line):
                # Only a finding when the printed thing is named like a secret.
                if re.search(SECRET_NAMES, line, re.I):
                    add("HIGH", "SEC-03", path, i, "a secret-shaped value is printed",
                        "anything printed can end up in a terminal scrollback, a "
                        "bug report or a screen recording",
                        "print the fact, never the value")


# --- SEC-04: files written outside a chosen folder --------------------------
# Path traversal in archive extraction is the classic way a downloaded zip
# overwrites ~/.bashrc.


def check_traversal():
    for path, lines in sources():
        for i, line in enumerate(lines, 1):
            if re.search(r"\.\./|\"\.\.\"|Component::ParentDir", line):
                add("HIGH", "SEC-04", path, i, "a path component `..` appears",
                    "if this value came from a downloaded file it can escape "
                    "the folder it was meant to be written into",
                    "reject ParentDir, or canonically verify the result stays "
                    "inside the target folder")


# --- SEC-05: unbounded reads of attacker-controlled lengths -----------------


def check_unbounded_alloc():
    for path, lines in sources():
        for i, line in enumerate(lines, 1):
            m = re.search(r"with_capacity\((\w+)\)", line)
            if m:
                var = m.group(1)
                # Is it a number parsed from the wire?
                near = "\n".join(lines[max(0, i - 25) : i])
                if re.search(rf"{var}\s*=.*(parse|read_u|from_be|from_le)", near):
                    add("MEDIUM", "SEC-05", path, i,
                        f"`with_capacity({var})` where `{var}` is read from input",
                        "a declared length is a number the other side chooses; "
                        "trusting it lets a 10-byte reply ask for 4 GB",
                        "cap the value before allocating")


# --- SEC-06: blocking name resolution without a timeout --------------------


def check_dns():
    for path, lines in sources():
        for i, line in enumerate(lines, 1):
            if re.search(r"to_socket_addrs\(\)", line):
                add("MEDIUM", "SEC-06", path, i, "name resolution via `to_socket_addrs`",
                    "this is a blocking call with no timeout; a hostile or "
                    "broken resolver can hang the caller indefinitely",
                    "resolve through a bounded mechanism, or document the hang")


# --- SEC-07: shelling out ---------------------------------------------------


def check_shell():
    for path, lines in sources():
        for i, line in enumerate(lines, 1):
            if re.search(r"Command::new\(", line):
                add("MEDIUM", "SEC-07", path, i, "a subprocess is started",
                    "subprocesses inherit an environment and an argument list, "
                    "and a URL that reaches one is a command injection",
                    "verify no user-controlled string reaches the argument list")


# --- SEC-08: unsafe blocks ------------------------------------------------


def check_unsafe():
    for path, lines in sources():
        for i, line in enumerate(lines, 1):
            if re.search(r"\bunsafe\b", line):
                add("HIGH", "SEC-08", path, i, "an `unsafe` block",
                    "an unsafe block moves a proof obligation from the compiler "
                    "to the person reading it",
                    "justify it in a comment, or remove it")


# --- SEC-09: panics on input ---------------------------------------------
# `unwrap()` on a value that came from the network is a denial of service: the
# browser closes instead of showing an error.


def check_unwrap():
    count = 0
    examples = []
    for path, lines in sources():
        for i, line in enumerate(lines, 1):
            if re.search(r"\.unwrap\(\)", line):
                count += 1
                if len(examples) < 5:
                    examples.append(f"{os.path.relpath(path, ROOT)}:{i}")
    if count:
        add(
            "LOW",
            "SEC-09",
            os.path.join(SRC, "*.rs"),
            0,
            f"{count} `unwrap()` calls (first: {', '.join(examples)})",
            "an unwrap on a value that came from the network turns a bad reply "
            "into a closed browser",
            "keep unwraps for values proven not to be Option; use map_err/`?` "
            "on anything the network supplies",
        )


# --- SEC-10: HTTP accepted where HTTPS was meant ---------------------------


def check_downgrade():
    for path, lines in sources():
        for i, line in enumerate(lines, 1):
            if re.search(r"http://", line) and not re.search(
                r"^\s*(//|///|\*)", line
            ):
                add("LOW", "SEC-10", path, i, "a plain-http address appears in code",
                    "worth checking whether this is documentation or a request "
                    "that will actually be made unencrypted",
                    "confirm; if it is a real request, use https")


def main():
    check_tls_rebuilt()
    check_verification_off()
    check_secret_logging()
    check_traversal()
    check_unbounded_alloc()
    check_dns()
    check_shell()
    check_unsafe()
    check_unwrap()
    check_downgrade()

    order = {"CRITICAL": 0, "HIGH": 1, "MEDIUM": 2, "LOW": 3}
    findings.sort(key=lambda f: (order[f["sev"]], f["id"], f["file"], f["line"]))

    counts = {}
    for f in findings:
        counts[f["sev"]] = counts.get(f["sev"], 0) + 1

    print(f"scanned {len(list(sources()))} Rust files in src/")
    print(
        "  ".join(f"{s}: {counts.get(s, 0)}" for s in ("CRITICAL", "HIGH", "MEDIUM", "LOW"))
    )
    print()
    current = None
    for f in findings:
        if f["sev"] != current:
            current = f["sev"]
            print(f"--- {current} ---")
        where = f["file"] + (f":{f['line']}" if f["line"] else "")
        print(f"[{f['id']}] {where}")
        print(f"    {f['what']}")
        print(f"    why: {f['why']}")
        print(f"    fix: {f['fix']}")
    return 1 if counts.get("CRITICAL") else 0


if __name__ == "__main__":
    sys.exit(main())
