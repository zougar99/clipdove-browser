# Toolchain gate — what is needed before any implementation

**Date:** 2026-12-13 · **Branch:** `arena/274db89f-clipdove-browser`
**Blocks:** stages 1–6 of `SKELETON-REVIEW.md` §4.1

Implementation is stopped until the checks below actually run. The reason is not
caution in general: the last two corrections in this project came from claims
written without a compiler — a "compile error" that compiles, and a `getaddrinfo`
measurement offered as proof about Rust. Writing 500 lines of Rust against a
security boundary and a concurrency state machine, unverified, would repeat that
twice more.

---

## 0. The gate, executed — 2026-12-13, requested by the user

Run from the repository root, in order. **Full results, verbatim.**

| # | command | exit | stdout / stderr |
| --- | --- | --- | --- |
| 1 | `rustc --version` | **127** | `rustc: command not found` |
| 2 | `cargo --version` | **127** | `cargo: command not found` |
| 3 | `rustup show` | **127** | `rustup: command not found` |
| 4 | `cargo metadata --format-version 1 --locked` | **127** | `cargo: command not found` · **stdout: 0 bytes** |
| 5 | `cargo check --locked` | **127** | `cargo: command not found` |
| 6 | `cargo test --locked` | **127** | `cargo: command not found` |

**There is no `metadata` output to analyse.** The command produced zero bytes of
stdout. Priority 1 of this phase — the real `Cargo.lock` diff — remains
**unmeasured**, and it is unmeasurable in this environment rather than merely
undone.

### 0.1 What the environment is

```
PATH          /usr/local/bin:/usr/bin:/bin:/usr/local/games:/usr/games
OS            Linux 6.1.158+ x86_64
              Debian GNU/Linux 12 (bookworm)
uid           1001 (not root)
env           no RUSTUP_*, no CARGO_* variables set
```

### 0.2 Every place a toolchain could be, checked

```
~/.cargo                    does not exist
~/.rustup                   does not exist
/usr/local/cargo            does not exist
/usr/local/rustup           does not exist
/opt/rust                   does not exist
/usr/lib/rustlib            does not exist
find / -maxdepth 6 -name 'rustc' -o -name 'cargo' -o -name 'rustup'   →  nothing
```

Not "not on PATH" — **not present anywhere on the filesystem.**

### 0.3 Whether it can be installed here

| route | measurement |
| --- | --- |
| `apt-get` | binary exists, but **uid 1001** — not root, so no system install |
| `static.rust-lang.org` | `SSL_ERROR_SYSCALL`, http 000 — blocked |
| `sh.rustup.rs` | `SSL_ERROR_SYSCALL`, http 000 — blocked |
| `deb.debian.org` | `Empty reply from server`, http 000 — blocked |
| `wine` / `wine64` | not installed |

Every install route is closed: no privilege, and the three hosts that would
carry a toolchain are unreachable. This is not a configuration problem I can
fix. **It is a hard stop.**

### 0.4 What is *not* blocked

`api.github.com` and `registry.npmjs.org` are reachable. Earlier attempts to get
a working compiler from those are recorded in the session as dead ends
(`pypi.org/pypi/rustc-bin` ships `cargo` and `libstd` but **no
`librustc_driver`**; the npm packages carry no usable Linux `rustc`). Not
retried.

## 1. State of this environment

Measured, not assumed:

| check | result |
| --- | --- |
| `rustc --version` | **command not found** |
| `cargo --version` | **command not found** |
| `rustup show` | **command not found** |
| `~/.cargo/bin` | does not exist |
| `/usr/local/rustup` | does not exist |
| `find / -name rustc -type f` | nothing |
| `find / -name 'librustc_driver*'` | nothing |

An earlier session note recorded `cargo 1.100.1` present here but dying at
`rustc -vV`. **That is no longer true** — the binary is gone entirely. The
earlier note is superseded by this measurement.

Network walls also apply: `static.rust-lang.org`, `static.crates.io`,
`index.crates.io`, and `files.pythonhosted.org` are unreachable from here, so
`rustup` cannot bootstrap and `cargo` could not fetch a single crate.

**Conclusion: this environment cannot verify anything in Rust. It is not a
toolchain problem to solve; it is a place where the work cannot be done.**

---

## 2. What the toolchain has to satisfy

### 2.1 The project's real target

`clipdove-browser` is an `eframe`/`egui` desktop application. It builds on
**Windows** as the primary target and needs, on Linux, at least:

```
build-essential pkg-config libxkbcommon-dev libwayland-dev
libx11-dev libgl1-mesa-dev
```

A container that can run `cargo test` for this crate needs a display stack's
development headers, not just a Rust compiler. This is not a pure-logic crate.

### 2.2 The four gates, in order

```sh
rustc --version
cargo --version
rustup show
```

must all succeed, then:

```sh
cargo metadata --format-version 1 --locked     # 1. resolution, unchanged lockfile
cargo check --locked                           # 2. compiles
cargo test  --locked                           # 3. tests run
```

`--locked` is non-negotiable and stays. A failure at step 1 is **read**, not
worked around — dropping `--locked` to get a green tick was rejected earlier and
stays rejected.

**`metadata --locked` is not a build check.** It proves the lockfile resolves and
that the manifest agrees with it. It says nothing about whether a single line
compiles. The order below is the corrected one, and each step proves something
the previous one did not:

| # | command | proves |
| --- | --- | --- |
| 1 | `cargo metadata --format-version 1 --locked` | the lockfile resolves and matches the manifest — **nothing about compiling** |
| 2 | `cargo check --locked` | the code compiles, with type checking |
| 3 | `cargo test --locked` | tests build and run |
| 4 | integration tests on Windows | the state machine and the gate behave the same on the real target |

Step 1 passing while step 2 fails is the normal case for any real code change, and
it is why the earlier framing of metadata as "the gate" was too strong.

### 2.3 Windows is a first-class target, not an afterthought

`rustup show` has to list a Windows target, and the acceptance rule is unchanged:
**green on Windows and green on Linux.** A change verified only on Linux is not
verified, because the project is developed on Windows and the failure modes
(drive letters, path separators, `cfg(windows)` branches, atomic rename
semantics) differ.

On Linux, `rustup target add x86_64-pc-windows-gnu` plus
`cargo check --target x86_64-pc-windows-gnu` catches **compile-time** Windows
breakage. It does **not** run the tests and does **not** catch behavioural
differences. It is a partial gate and must be described as one.

---

## 3. What happens when the toolchain exists

The order in `SKELETON-REVIEW.md` §4.1 stands, unmodified. Restated so there is
no ambiguity about what "implementation" means:

1. **Re-read the skeleton against the call sites first.** Two of the numbers in
   that document were read in a session whose repository state can no longer be
   confirmed from here. `app.rs:720`, `app.rs:3540`, `fetcher.rs:97`,
   `page.rs:203`, `prefs.rs:283` — confirm each line still says what the document
   claims before editing. **Line numbers drift; the design should not have to.**
2. Stages 1+2 as one atomic commit; stages 3–6 in order.
3. Nothing is pushed until `cargo test --locked` is green on both platforms.
4. The eight acceptance criteria in ADR-001 §4 and the four claims in
   `SKELETON-REVIEW.md` §4.2 are the definition of done — as **executed** tests,
   not as assertions in a document.

---

## 4. What cannot be done here, stated plainly

- I cannot compile. I cannot run a test. I cannot produce the `Cargo.lock` diff
  that is priority 1 of this phase.
- Therefore **I cannot write the patch and call it verified**, and I will not.
- Documents produced in this phase (`ADR-001`, `SKELETON-REVIEW`, this file) are
  **design and measurements of source text**. They are not evidence that the
  program compiles, passes, or is safe. Several of their own claims have already
  had to be withdrawn for exactly that reason.

Session memory records `HEAD = 60f9316`. **That is a claim from the assistant,
not something the user has independently confirmed**, and this document does not
ask anyone to treat it as verified. `git log -1` on the user's own machine is the
authority.
