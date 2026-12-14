# `cargo check --locked`: what I could and could not run

**Date:** 2026-12-12 · **Mode:** read-only. `git status` shows only the
untracked `.github/`. `Cargo.lock` unmodified. HEAD `e22b3dc`.

---

## The short answer

**I could not run `cargo check --locked`.** Here is exactly how far I got and
what each step proved, because a failed attempt that is documented is worth
more than a claim that skips it.

---

## What I had to build first

There is no `cargo` or `rustc` in this environment. I extracted `cargo 1.100.1`
from the `rustc-bin` wheel on PyPI — enough to run cargo's own logic — but
`rustc` itself cannot start:

```
./rust/bin/rustc: error while loading shared libraries:
librustc_driver-4f6ebaf8368ebbbd.so: cannot open shared object file
```

So I wrote a stub `rustc` that answers only the queries cargo makes before it
compiles anything (`-vV`, `--print=...`). **The stub cannot compile a line of
Rust and says so.**

---

## Step 1 — `cargo metadata --no-deps --locked` → exit 0

```
{"packages":[{"name":"clipdove-browser","version":"0.1.0", ...
 "dependencies":[ eframe ^0.32, egui ^0.32, flate2 ^1, image ^0.25,
                  rustls ^0.23, webpki-roots ^0.26 ] ...}]}
```

Reads the manifest correctly. **But it does not check the lockfile**, and I did
not take its exit code as evidence. I tested that:

```
overwrote Cargo.lock with a single bogus package `totally-wrong 9.9.9`
cargo metadata --no-deps --locked  →  exit 0
```

**`--no-deps` ignores the lockfile entirely.** Its `--locked` is decorative.
If I had stopped at step 1, I would have reported "the lockfile is fine" on the
strength of a command that never looked at it. That is the same shape as the
F-01 false negative: a tool agreeing with the code for the wrong reason.

## Step 2 — `cargo check --locked --offline` → exit 101, wrong reason

```
error: output of --print=file-names missing when learning about
       target-specific information from rustc
```

Cargo probes `rustc` for target info **before** it resolves dependencies, so it
dies on my stub. I tried to make the stub satisfy the probe; it expects one
output line per `--crate-type` flag and I could not get the protocol right in
reasonable time. This avenue needs a real `rustc` and I stopped.

## Step 3 — `cargo update --locked` → exit 101, and this is the real answer

`cargo update --locked` does dependency resolution **first** and only then
compiles. So it reaches the lockfile check before any compiler problem. It got
past the probe (unlike step 2) and then:

```
Updating crates.io index
warning: spurious network error (3 tries remaining):
  [35] SSL connect error (TLS connect error:
   error:0A000126:SSL routines::unexpected eof while reading)
... exit 101
```

**`index.crates.io` is unreachable from this sandbox.** The cargo HTTP client
cannot complete a TLS handshake with it. So:

> The lockfile check needs the registry index, the registry index is blocked
> here, and therefore **`--locked` cannot be verified in this environment by
> any route I have.**

Not "it passed". Not "it probably passes". Unverifiable, for a named reason.

---

## What the evidence still supports, and what it does not

**Superseded:** my earlier claim that "the lockfile describes a different
project". A hand-check of the file showed the root package lists exactly the six
manifest dependencies at satisfying versions. That stands as a **file read**,
not as a resolver's opinion.

| claim | status |
| --- | --- |
| `Cargo.toml` declares 6 direct deps | **verified** — `cargo metadata --no-deps` |
| the lockfile's root lists the same 6 | **verified by reading the file** |
| versions satisfy the manifest ranges | **verified by reading the file** |
| root package name is `browserworks-app`, not `clipdove-browser` | **verified** |
| `cargo check --locked` passes | **NOT VERIFIED — registry blocked** |
| the dependency graph resolves identically | **NOT VERIFIED** |

## What this means for the CI file

The `ci.yml` comment says `--locked` is absent because the root name differs.
That reasoning is sound but **it is now the only reasoning available**, because
the command that would confirm it cannot run here. First CI run answers it —
which is the argument for the CI existing at all.

If you want `--locked` in the workflow now, that is a reasonable choice: it would
make the first CI run **fail loudly** if my file reading is wrong, instead of
silently rewriting the lockfile. Fail-loud on the first run is arguably the
better default for a project whose whole problem has been silent success.

**That is a decision for you, not for me.** I would not put `--locked` in
without saying that I could not test it here.
