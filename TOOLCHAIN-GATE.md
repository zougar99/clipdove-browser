# Toolchain gate — what is needed before any implementation

**Status: BLOCKED / HOLD · Date:** 2026-12-13
**Branch:** `arena/274db89f-clipdove-browser` · **HEAD:** `865166f`
*(the HEAD figure is an assistant claim, not independently confirmed)*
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

## 0.5 What these results establish, and what they do not

The distinction matters and it is easy to lose:

**Established:**

- `rustc`, `cargo` and `rustup` are **absent from this environment**, by six
  commands returning 127 and by a filesystem search that found nothing.
- `cargo metadata --format-version 1 --locked` **did not run**, because the
  binary was not there. It was not a failed resolution; it was a failed
  invocation.
- No `cargo check` and no `cargo test` has ever produced a result here.

**Not established — and must not be inferred:**

| question | status |
| --- | --- |
| Is `Cargo.lock` correct? | **open.** Nothing was checked. |
| Is `Cargo.lock` broken? | **open.** Nothing was checked. |
| Does the project compile? | **no evidence either way** |
| Do the tests pass? | **no evidence either way** |
| Is the root-name mismatch (`browserworks-app` vs `clipdove-browser`) a cause? | **still unproven** — the user's standing rule |

**The scope of this result is the environment, not the project.** It shows that
*this* execution environment is blocked. It is **not** evidence that the project
cannot be built, on Windows or anywhere else. A blocked environment says
everything about the environment and nothing about the code.

## 0.6 The commands to run where Rust is installed

The exact sequence, with the exit code captured — `metadata`'s status decides
which file is worth reading:

```sh
git clone --branch arena/274db89f-clipdove-browser \
  --single-branch https://github.com/zougar99/clipdove-browser
cd clipdove-browser
git rev-parse HEAD
git status --short
rustc --version
cargo --version
rustup show
git status --short Cargo.lock          # BEFORE - evidence, not an echo
git rev-parse HEAD                     # BEFORE - the state status is relative to
git hash-object Cargo.lock             # BEFORE - content, not a diff against HEAD
stat -c %y Cargo.lock                  # BEFORE - mtime, to detect a write the hash hides
cargo metadata --format-version 1 --locked \
  > metadata.json 2> metadata.stderr.txt
metadata_exit=$?
echo "metadata exit=$metadata_exit"
git status --short Cargo.lock          # AFTER
git rev-parse HEAD                     # AFTER - must equal the BEFORE value
git hash-object Cargo.lock             # AFTER - must equal the BEFORE value
stat -c %y Cargo.lock                  # AFTER - mtime: detects a write the hash hides
git diff -- Cargo.lock
```

Two notes on the sequence itself:

- **`metadata_exit` is read from `$?` immediately**, on the same line boundary,
  before anything else runs. On PowerShell this is `$LASTEXITCODE` captured the
  same way — and never with `2>&1`, which changes what is being measured.
- **The clone is `--single-branch` on the working branch**, so `git rev-parse
  HEAD` reports the commit that was actually analysed rather than `main`.

If `metadata_exit=0` the JSON is worth reading. **If it is non-zero, read
`metadata.stderr.txt` before concluding anything** — a non-zero exit is not a
verdict about the lockfile until the message says which failure it was.

### 0.6.1 The same sequence in PowerShell

The project is developed on Windows, so this is the form that will actually be
run. Do not substitute `2>&1` — it merges the two streams and destroys the file
separation that makes the result diagnosable.

```powershell
git clone --branch arena/274db89f-clipdove-browser --single-branch https://github.com/zougar99/clipdove-browser
cd clipdove-browser
git rev-parse HEAD
git status --short
rustc --version
cargo --version
rustup show
git status --short Cargo.lock          # BEFORE
git rev-parse HEAD                     # BEFORE
git hash-object Cargo.lock             # BEFORE
(Get-Item Cargo.lock).LastWriteTimeUtc # BEFORE
cargo metadata --format-version 1 --locked > metadata.json 2> metadata.stderr.txt
$metadataExit = $LASTEXITCODE
"metadata exit=$metadataExit"
Get-Item metadata.json, metadata.stderr.txt | Select-Object Name, Length
git status --short Cargo.lock          # AFTER
git rev-parse HEAD                     # AFTER - must equal BEFORE
git hash-object Cargo.lock             # AFTER - must equal BEFORE
(Get-Item Cargo.lock).LastWriteTimeUtc # AFTER - must equal BEFORE
git diff -- Cargo.lock
```

**A non-empty `metadata.json` with exit 0 does not prove the file is JSON.**
`>` redirects stdout; it does not check that what arrived is valid. A partial
write, a truncated pipe, or a warning printed to the wrong stream all produce a
file with bytes in it that no parser will accept. So the next check is separate
and comes before reading any content:

```powershell
try {
    $meta = Get-Content metadata.json -Raw | ConvertFrom-Json
    if (-not ($meta.PSObject.Properties.Name -contains 'packages')) {
        "json parses but has no packages field - unexpected schema"
    } elseif ($meta.packages -isnot [array]) {
        "packages is not an array - unexpected schema"
    } else {
        "json ok - packages is an array of $($meta.packages.Count)"
    }
} catch {
    "json INVALID - read metadata.stderr.txt"
}
```

`packages.Count` on its own is not a validity check: in PowerShell `.Count` on a
single object returns `1`, on a missing field returns `$null` silently, and on a
string returns its length. **The field has to be present, and it has to be an
array**, before its length means anything.

Four things must hold before the JSON means anything, and each answers a
different question:

| check | question it answers |
| --- | --- |
| exit code is 0 | the command ran and reported success |
| `metadata.stderr.txt` is empty (or explained) | nothing was reported alongside |
| the file parses as JSON | the bytes are a complete document |
| `git diff -- Cargo.lock` is **read**, not interpreted alone | whether the file moved, and whether this command moved it |

**The fourth does not have a conclusion, and the earlier draft of this section
gave it one. Withdrawn.**

I wrote that a successful `metadata` with a changed `Cargo.lock` means "the
lockfile did not agree with the manifest". **That inference is not licensed**, and
it repeats the same error corrected elsewhere in this project: putting a
conclusion where a measurement belongs.

`--locked` does not mean "resolve and then write". It means **refuse to write**:
Cargo is supposed to *error* when the manifest would require a lockfile update.
So a lockfile that changed in the same run is not the natural consequence of
success — it is a contradiction that needs explaining before anything else:

| pre-state | exit code | lockfile after | meaning |
| --- | --- | --- | --- |
| clean | 0 | unchanged | normal success |
| clean | 0 | **changed** | contradicts `--locked`. Needs explaining. **Not yet a verdict.** |
| clean | non-zero | unchanged | refusal — read stderr for which one |
| clean | non-zero | changed | two things happened; find out what |
| **dirty** | any | any | **the diff was already there** — see below |

The first thing to establish is **that the command caused the change**, and that
is not knowable from one measurement. It needs the state before and after:

```powershell
git status --short Cargo.lock          # BEFORE  - must be empty
cargo metadata --format-version 1 --locked > metadata.json 2> metadata.stderr.txt
$metadataExit = $LASTEXITCODE
git status --short Cargo.lock          # AFTER
git diff -- Cargo.lock                 # what, if anything, moved
```

`git status --short Cargo.lock` **before** running anything is now a required
step, not an echo of `git status --short`. A tree that was already dirty produces
a diff that has nothing to do with this command, and the pre-check is the only
thing that distinguishes the two.

**`git status --short` alone is not enough, and this is the sharper version of the
same point.** Two reasons, both real:

1. **`status` compares against `HEAD`, and it does not say which `HEAD`.** A file
   can be "clean" against a `HEAD` that is not the commit anyone is discussing.
   Recording `git rev-parse HEAD` before and after makes the comparison
   self-describing instead of implicit.
2. **`status` is a diff, and a diff hides a change that was committed.** If
   `Cargo.lock` differs from what a previous run saw, but matches `HEAD`, `status`
   reports nothing. The content is still different from the file that was
   analysed an hour ago.

So the pre-state is captured three ways, because each answers a different
question:

| command | question |
| --- | --- |
| `git rev-parse HEAD` | which commit is `status` comparing against |
| `git status --short Cargo.lock` | does the working file differ from that commit |
| `git hash-object Cargo.lock` | **what the file contains right now**, independent of any commit |

`git hash-object` is the one that survives every confusing case: a checkout, a
stash, a commit, a reset all change `HEAD` or `status` output, but the blob hash
changes only if the bytes did. Comparing the hash before and after is the only
check that answers "did this command change this file" without qualifications.

**But it answers a narrower question than it looks like, and the difference
matters here.** A before/after hash comparison proves **the final content is
identical**. It does **not** prove the file was never written. A process that
rewrote `Cargo.lock` and then restored the same bytes — or an atomic write
followed by a revert — leaves the hash unchanged and is invisible to this check.

For a lockfile question that gap is not cosmetic. If `cargo metadata --locked`
had written the lockfile and then something put it back, the hash says "nothing
happened" while the `--locked` guarantee was still violated during the run.

**Cheap detector, added to the sequence:** the file's modification time.

```powershell
(Get-Item Cargo.lock).LastWriteTimeUtc    # BEFORE
(Get-Item Cargo.lock).LastWriteTimeUtc    # AFTER  - must equal BEFORE
```

Same content plus a **newer modification time** means the file was written.
That is the case worth investigating, and it is exactly the case the hash cannot
see. The reverse — unchanged mtime with changed content — would mean a filesystem
or a tool preserving timestamps, and is worth noting if it ever appears.

So the pre/post state has four readings, each with a different reach:

| reading | proves | cannot see |
| --- | --- | --- |
| `rev-parse HEAD` | which commit `status` is relative to | working-tree content |
| `status --short` | working file differs from `HEAD` | a change that matches `HEAD` |
| `hash-object` | final bytes are identical | a write that was undone |
| `LastWriteTimeUtc` | **whether the recorded modification time changed** | whether a write happened |

None of the four is redundant. **And none of them is an absolute proof that no
write happened**, including mtime.

### The mtime reading is an indicator, not a record

`LastWriteTimeUtc` changed is evidence that *something touched the file*, not proof
that a write occurred. It fails in both directions:

- a tool **writes and restores identical content** → mtime changes even though the
  bytes and the hash are the same;
- a tool **writes, restores the content, and also preserves the old mtime** → the
  mtime reading shows nothing;
- **filesystem timestamp resolution** can swallow two writes that land in the same
  tick.

So the honest table is what each measurement can be concluded to say:

| measurement | what can be concluded |
| --- | --- |
| `HEAD` before/after | whether the Git reference moved |
| `git status --short` | whether the working file differs from `HEAD` |
| `hash-object` before/after | whether the **final content** is identical |
| `mtime` before/after | whether the **recorded modification time changed** |

**Conclusion: the six before and six after readings make the check more reliable.
They do not, on their own, prove the absence of a transient write.** The only way
to know that is the exit code and the command's own output, which is why the
`--locked` step's exit code is read first and the file readings support it — not
the reverse.

If `HEAD` moved between the two readings, **that is a finding in itself** and it
must be explained before the lockfile evidence is read at all — something ran
during the measurement.

**What a changed lockfile under a successful `--locked` would mean is a question
for the evidence, not for this paragraph.** Candidates — a Cargo behaviour change
across versions, a `Cargo.lock` written by a different resolver, an unrelated
process writing the file — none of which can be ranked from here.

Three details that are not style:

- **`$LASTEXITCODE` is captured on the line immediately after the command.** Any
  intervening statement — including a `Select-String` or an `echo` that runs
  something — can overwrite it, and then the recorded exit code belongs to a
  different command.
- **`>` and `2>` on one line**, so `metadata.json` and `metadata.stderr.txt` stay
  separate files rather than one interleaved stream.
- **`Get-Item ... | Select Name, Length`** is not decoration. A `metadata.json`
  of 0 bytes with exit 0 is a different situation from a 0-byte file with a
  non-zero exit, and the byte count is the cheapest way to tell them apart
  before reading either.

## 0.6.2 What GitHub Actions already proves — and what it does not

The local environment is blocked, but **CI runs on GitHub's runners, and it has
been running on every push.** That is a second, independent measurement and it
was not being read. Results, from the API, 2026-12-14:

**Run `49191344051`, `head_sha cd58acf9`, `conclusion: failure`:**

| job | result | where it stopped |
| --- | --- | --- |
| Linux / test and build | **failure** | step 6 `Metadata (step 1 — was the lockfile accepted?)` → **exit 101** |
| Windows / test and build | **failure** | step 5 `Metadata (step 1 …)` → **exit 1** |
| Format and lints (NOT a gate) | success | — |

Six consecutive runs, on `865166f`, `632a9f1`, `28cce3e`, `4936199`, `cd58acf`,
all `failure`. In every one of them the metadata step is the failure and every
step after it is **skipped**: `Check`, `Unit tests`, `Self-tests (headless)`,
`Release build`.

**So this much is now measured, not inferred:**

1. The toolchain **exists** on GitHub's runners — `dtolnay/rust-toolchain@stable`
   and `Swatinem/rust-cache@v2` both succeed. The local block is a property of
   *this sandbox*, not of the project.
2. `cargo metadata --format-version 1 --locked` **fails on both Linux and Windows
   runners** — exit 101 on Linux (Cargo's failure code) and exit 1 on Windows.
3. Because step 1 fails, **no compile and no test has ever run in CI either**.
   `Check`, `Unit tests` and `Release build` are all `skipped`, not `success`.

### 0.6.3 The failure message — supplied by the user from the job logs

The log host is unreachable from this environment, so the message below was read
by the user from the run page. **Attributed to the user, not to a measurement made
here.**

Linux, exit 101:

```
error: cannot update the lock file
.../Cargo.lock because --locked was passed to prevent this
```

Windows, exit 1: the same message.

**This is the reason, not a code.** Cargo reached dependency resolution and
decided `Cargo.lock` must be updated; `--locked` refused. So the earlier reading
of exit 101 — "Cargo failed" — is now superseded by the actual message. Three
things stay precise:

1. exit 101 on Linux proves **Cargo failed**, and the message is what says why.
2. exit 1 on Windows proves **the step failed**. The user reports the same message
   on both; that is the user's observation, not something measured here.
3. Because Metadata failed, `Check`, `Unit tests` and `Release build` are
   **skipped**. **Nothing can be concluded about whether the code compiles.**

### 0.6.4 What the lockfile mismatch is, and is not

`Cargo.toml` names the package `clipdove-browser`; `Cargo.lock` records the root
package as `browserworks-app`, and has **no entry named `clipdove-browser`** among
its 317 packages. Present at both `cd58acf` and `60c8204`.

That is a **direct and strong explanation** for why Cargo wants to update the
lockfile: the root package name changed and the lockfile still carries the old one.

What is still **not** established:

- **which** manifest or dependency change forced the rewrite — the name mismatch
  is an explanation, not a proof that it is the only one;
- that this is the **only** thing `--locked` would refuse — a second discrepancy
  could exist behind the first, and would only surface after this one is fixed.

### 0.6.5 The run tested a merge commit, not the PR head

Corrected from the API, not from assumption:

| field | value |
| --- | --- |
| `event` | **`pull_request`** (not `push`) |
| `head_sha` | `cd58acf` (at the time of the run) |
| tested ref | merge commit **`77cc413`** = `cd58acf` merged into `89e533a0` |
| current PR head | `60c8204` |

So run `49191344051` did **not** test `60c8204` directly. The name mismatch is
present in both, but **that is not the same as saying the run measured
`60c8204`**, and the two must not be conflated when the fix is re-run.

**What it does not prove, and must not be read as:**

- **Why** metadata fails. Exit 101 is "Cargo failed"; it is not a reason. The job
  log that contains the message is on a host this environment cannot reach
  (`blob.core.windows.net` returns EOF), so the specific error text is **not
  available here**. The `browserworks-app` root-name mismatch remains a
  **hypothesis** — this is the first evidence that *something* in resolution
  fails, not evidence about *what*.
- **That `Cargo.lock` is valid or invalid.** The lockfile has not been examined;
  the command that would examine it errors.
- **That the local `metadata` check is unnecessary.** A CI failure on a runner is
  not a local measurement of the same file at the same moment, and the earlier
  rule stands: results are tied to the same `HEAD`, and local and CI evidence are
  kept separate.

**This changes the priority, not the status.** The lockfile question is no longer
blocked on a local toolchain alone — **it is reproducible on GitHub's runners**,
where the full error message exists. Extracting that message (an artifact, or the
log line) is the shortest path to the answer, and it is not something this
environment can do.

## 0.7 Phase status — the single authority

Anything not in this table is not agreed. If another document disagrees with it,
this one is right and the other is stale.

| item | status | evidence |
| --- | --- | --- |
| ADR-001 local network access | **Accepted** | four decisions, §5.1 |
| ADR-002 mixed resolution sets | **Accepted — Option C** | normative rule, §3.1 |
| `SKELETON-REVIEW.md` | **Stable** | design agreed; no code written from it |
| `TOOLCHAIN-GATE` | **BLOCKED / HOLD** | six commands, six 127 |
| `Cargo.lock` validation | **reason known, not fixed** | `--locked` refuses: root package name mismatch (`browserworks-app` vs `clipdove-browser`) |
| Compilation / Tests | **not run** | locally no result; in CI all steps after `Metadata` are **skipped** |
| Tests | **not done** | no `test` result exists |
| Code changes | **none** | `git status --short` empty |

### 0.7.0 The order the evidence is read in

Fixed, so a later reading cannot quietly reorder it:

1. `HEAD` **before** the run, and the same value **after**. A moved `HEAD`
   **stops** the lockfile reading until the move is explained — something ran
   during the measurement, and its effect is unknown.
2. `git status --short Cargo.lock` **before** the run.
3. `git hash-object` and the modification time **before** the run.
4. `metadata` exit code, and the size of both output files.
5. JSON validity, and that `packages` is present **and an array**.
6. `git status --short Cargo.lock` **after**, plus hash and mtime, plus the diff.

Step 3 is read as a **pair**, and the pair is what carries the meaning:

- same hash, same mtime → nothing observed changed; **not** proof of no write
- same hash, **newer mtime** → something touched the file and the bytes came
  back. The hash cannot see this case, and it is the one that would matter for a
  `--locked` guarantee
- different hash → the content changed; the diff says how

**A before/after hash proves the final content is identical. It does not prove
nothing was written.** That distinction is the reason mtime is in the list.

**No verdict on the lockfile from the exit code alone, and none from the diff
alone.** Either one on its own is a fact about one file at one moment; the
question is whether *this command* changed *this file*, and that needs the
before/after pair.

### 0.7.1 Next step: a reviewed lockfile change, not a guess

The diagnosis is ahead of the fix, and the fix has not been made.

**What is decided:** prepare a change to `Cargo.lock` derived from the correct
manifest, then **review the entire diff before accepting it**, then re-run CI
against `60c8204` or the fix commit.

**What is not decided and must not be assumed:**

- **How** the lockfile is regenerated. `cargo generate-lockfile` was **rejected**
  earlier in this project and stays rejected. Whether the change is a targeted
  root-name edit, or a tool-generated lockfile reviewed line by line, is a choice
  that depends on the actual diff — and the diff does not exist yet.
- That the root-name mismatch is the **only** refusal — see 0.6.4.

**No file is changed yet.** Diagnosis advanced; the fix and its verification are
still to be done.

**Design is frozen until new evidence arrives.** The standing rule: ADR-001 and
ADR-002 are not reopened without new evidence or an explicit change in
requirements. Neither has been reopened since acceptance.

**Phase decision: HOLD.** There is no technical justification for moving to
implementation before results arrive from a machine with a working Rust
toolchain. The five points below are the ones that must stay true for that to
remain correct:

1. `cargo metadata` did not run — there is **no** result on whether `Cargo.lock`
   is sound.
2. The `browserworks-app` name mismatch is a **hypothesis**, not an established
   cause. It stays a hypothesis until the real resolver output is seen.
3. ADR-001 and ADR-002 are **accepted and frozen**.
4. **No code change, no build claim, no test-success claim.**
5. Any other document that contradicts this table is **stale until proven
   otherwise** — including earlier sections of this one.

**One step is outstanding, and it is not mine to take:** `metadata.json`,
`metadata.stderr.txt`, and `git diff -- Cargo.lock` from a machine with a working
Rust toolchain. Nothing in the code changes until the dependency graph and the
lockfile can be checked.

### 0.7.2 A note on `HEAD`

This session reports `HEAD = a026fee` (`a026feec213caa711fdadbca315b4a33ec1782b7`)
on `arena/274db89f-clipdove-browser`, with a clean tree and a **shallow** clone.

That is a claim from the assistant about a workspace the user cannot see. **It is
not independently confirmed**, and it should not be treated as verified. `git
rev-parse HEAD` on the user's own clone is the authority; the sequence in §0.6
prints it as its third command for exactly that reason.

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
