# Cargo.lock verification — the state of the question

**Document updated:** 2026-12-13 · **First CI run:** 2026-12-13 03:05 UTC
· **Environment measurements:** 2026-12-12
(the sandbox has Cargo 1.100.1, but no usable `rustc` toolchain and no
available crates.io registry/index access. No environment measurement was
repeated on 2026-12-13.)

Nothing in this file is a measurement that was not run.

## The first CI run: what it actually returned

The workflow was pushed at 03:05 UTC on 2026-12-13 and **it ran**. This is no
longer a design document about something untested — it is a record of a failure.

**Every commit in the measured range from `09d2cfa` through `d768ecc` triggered
one push run and one pull_request run, and both runs failed at `Metadata`.**

The range is part of the claim, not a detail: the workflow did not exist before
`09d2cfa`, so this says nothing about earlier commits, and nothing about future
ones. A commit after `d768ecc` is outside the measured range even if it failed
the same way.

The run count is deliberately not the headline, because it is a moving target:
**each new commit to this branch starts two more runs.** By the time you read
this, the number is already old. A document that tracks it would be chasing its
own tail, and each of these commits would make it wrong again — the commit that
edited this very paragraph did exactly that.

What is stable is the finding, so it is recorded per commit:

| commit | what it changed | push run | pull_request run | result |
| --- | --- | --- | --- | --- |
| `09d2cfa` | workflow + document | 49059681123 | 49059681447 | failure |
| `f87abf6` | document | 49059858969 | 49059863487 | failure |
| `6a76e49` | document **and** `ci.yml` comments | 49060019157 | 49060022401 | failure |
| `1fd00fd` | document | 49060223588 | 49060227369 | failure |
| `d768ecc` | document | 49060781076 | 49060785185 | failure |

**Every run failed at the same step, with the same behaviour.** The table above
is a fixed measurement, taken commit by commit; it is not a live count. The
`d768ecc` row was added after `2026-12-13T03:12Z`, when the first four rows were
measured. Rows for commits after `d768ecc` are **not** in this table by design —
each one would need the same edit, and the finding would not change. The table
is a record of what was observed, not a claim to be current.

**What each of those commits touched, precisely:**

- `09d2cfa` — the workflow **and** the verification document. This is the commit
  that introduced the `Metadata` step and the
  `cargo metadata --format-version 1 --locked` command.
- `6a76e49` — the verification document and **comments** inside `ci.yml`. The
  commentary changed; no cargo command changed.
- `f87abf6`, `1fd00fd`, `d768ecc` — the verification document only.

**No commit in this list changed `Cargo.lock`.** That is the claim, and it is
the one that explains the identical failures. Note the scope carefully: the
`Metadata` command was *introduced* in `09d2cfa` and stayed unchanged in every
commit after it — "unchanged in these commits" is not "never changed".

The distinction matters for reading the red CI status: it is not a signal that
something got worse between commits. It is the same one signal repeating.

**What would fix it is not known yet.** The discrepancy has to be resolved
between `Cargo.lock` and the inputs that determine dependency resolution —
updating the lockfile is *one* possible fix, and adjusting `Cargo.toml` or cargo
configuration so the existing lockfile matches is another. Until the
`cargo metadata` output without `--locked` is read, the required change is
**unknown**, and this document does not name a fix.

One more thing the repeating failure does **not** establish: that the rest of
the code is sound. Nothing has compiled and no test has run, so the red status
is not evidence of a regression, and the identical failures are not evidence of
correctness either.

Workflow `CI` (id 451819917), `state: active`, path `.github/workflows/ci.yml`.
So GitHub **does** execute this file — the "unknown — no run exists" row in the
status table below is now answered.

**Where it stopped.** Both build jobs failed at step 6 (Linux) / step 5
(Windows), the `Metadata` step, before `cargo check` ever ran:

| step | Linux | Windows |
| --- | --- | --- |
| checkout, toolchain, cache | success | success |
| System dependencies | success | **no such step** |
| **Metadata (step 1)** | **failure** | **failure** |
| Check (step 2) | skipped | skipped |
| Unit tests | skipped | skipped |
| Self-tests | skipped | skipped |
| Release build | skipped | skipped |

**Exit codes, from the check-run annotations** (the job logs themselves live on
a blob host that is not reachable from here, so the raw text was not read):

| job | exit code |
| --- | --- |
| Linux / test and build | **101** |
| Windows / test and build | **1** |
| Format and lints — clippy | **101** |
| Format and lints — rustfmt | **1** |

**What this establishes, and what it does not:**

- **Established:** `cargo metadata --format-version 1 --locked` requires a
  change to `Cargo.lock` and `--locked` prevented it. The lockfile is stale for
  this tree on both platforms. This is now measured, not hypothesised.
- **Not established:** *what* change Cargo wanted. The message says a change was
  refused; it does not say which. The root-package rename from
  `browserworks-app` to `clipdove-browser` remains a **candidate**, and nothing
  more. It is still not the proven cause.
- **Not established:** that compilation works on either platform. Nothing was
  compiled. `cargo check` never ran.
- **Not established:** the test suite. Not one of the 342 tests executed in CI.

**The lint job is the important trap here.** GitHub reports it **success**, and
that success means nothing:

| command | real result |
| --- | --- |
| `cargo fmt --all -- --check` | **failed, exit 1** — formatting differences in several files |
| `cargo clippy --locked --all-targets -- -D warnings` | **failed, exit 101** — the same lockfile refusal |

Both carry `continue-on-error: true`, so the job is green while both commands
are red. This is exactly what that job's own comment warned about, and it is now
observed rather than predicted. **The tree is not formatted and does not pass
clippy.** Neither fact may be reported as a pass.

## What a static check of the lockfile can and cannot rule out

Without `rustc` there is no resolver, but the lockfile can still be checked for
**internal consistency**. That was done, on the committed file, and it narrows
the hypothesis — but it does not close it.

**Checks run, all against `Cargo.lock` and `Cargo.toml` as committed:**

| check | result |
| --- | --- |
| every manifest dependency present in the lockfile | **yes** — eframe, egui, image, flate2, rustls, webpki-roots |
| every one at a version satisfying its manifest requirement | **yes** — 0.32.3 / 0.32.3 / 0.25.10 / 1.1.11 / 0.23.49 / 0.26.11 |
| root package's dependency list | exactly those six |
| packages reachable from the root | **317 of 317** — no orphans |
| dependency references that resolve to no package | **0** |
| root package has `source` or `checksum` | **no** — path package, as expected |
| the one thing that differs from `Cargo.toml` | **the root name: `browserworks-app` vs `clipdove-browser`** |

One thing this turned up that looks odd and is not: `webpki-roots 0.26.11` lists
`webpki-roots 1.0.12` as its own dependency. That is a compatibility shim inside
the crate, it is in the lockfile, and it resolves. It is not a duplicate-entry
error.

**What this establishes:** the lockfile is *statically* coherent, and the root
name is the only mismatch visible in the file. That makes the rename the leading
candidate by elimination of everything visible.

**What it does not establish:** that Cargo's resolver agrees. A resolver does not
read a file and compare strings — it re-resolves against the registry index and
compares the *result*. Feature unification, newer versions in the index, and
Cargo's own model of the root package can all differ from anything a text
inspection can see.

**To be exact about what has and has not run:** the resolver path *was* invoked,
in CI. `cargo metadata --format-version 1 --locked` ran on both platforms, Cargo
reached the index and attempted an update, and `--locked` refused it. So it is
not true that the resolver has never executed. What has never happened is a
**successful unrestricted resolution whose result was captured** — there is no
`cargo metadata` output without `--locked`, and no `git diff -- Cargo.lock`
showing what Cargo wanted changed.

So the required lockfile change remains **unidentified**, and this check cannot
substitute for it. It only proves that nothing else in the file is obviously
wrong.

## The distinction that matters

Two failures look similar and prove opposite things.

| | Environment failure | Lockfile-validation failure |
| --- | --- | --- |
| What happened | cargo started (it prints its version) but could not complete resolution: no usable `rustc`, no registry index | Cargo attempted to update `Cargo.lock`; `--locked` refused the update. **The log does not identify which change was required.** |
| What it proves | nothing about the lockfile | the lockfile is stale, on that platform, for that commit |
| Observed in the sandbox? | **yes** — in the resolution attempts that needed a usable `rustc` or a registry index; **not** in every Cargo command (`--version` and `--no-deps` succeeded) | **no** — the sandbox could not get far enough to provoke it |
| Observed in CI? | **no** | **yes** — every run, both platforms, at the `Metadata` step |

The second column used to say "never", and that was true only of the sandbox.
CI has since produced this failure on every run. **Scope matters:** the sandbox
finding and the CI finding are about different environments, and the "never"
belonged to the first one.

Everything below in this middle section is the **sandbox** column: the
pre-CI investigation. Nothing there is evidence about the lockfile itself.

## What was attempted, and the exact outcome

| # | command | exit | output |
| --- | --- | --- | --- |
| 1 | `rustc --version` | 127 | `rustc: command not found` |
| 2 | `cargo --version` | 0 | `cargo 1.100.1 (3acc79c0c 2026-11-05)` |
| 3 | `cargo metadata --format-version 1 --locked` | 101 | `could not execute process rustc -vV (never executed)` |
| 4 | `cargo metadata --no-deps --locked` | **0** | **worthless — see below** |
| 5 | `cargo metadata --locked --offline` (with stub rustc) | 101 | `output of --print=file-names missing` |
| 6 | `cargo check --locked --offline` | 101 | same probe failure |
| 7 | `cargo fetch --locked --offline` | 101 | `no matching package named eframe found` |
| 8 | `cargo update --locked` (network) | 101 | `Updating crates.io index` → `[35] SSL connect error` |

## Two independent blockers

**1. No `rustc`.** The tested `cargo metadata` and `cargo check` attempts failed
at the `rustc` target-information probe. This must **not** be generalised to
every Cargo command: `cargo fetch` (attempt 7) reached dependency lookup and
failed for a different reason — the registry index was unavailable. The blocker
is real, but its scope is "the commands this verification needs", not "all of
cargo".

Detail: `rustc-bin` from PyPI ships `cargo` + `libstd` but no
`librustc_driver`, so the real `rustc` cannot start. A stub was written to
emulate `-vV` and several `--print` flags, but cargo still rejected it at the
target-info probe, reporting missing output for `--print=file-names`. The
emulation was not what cargo wanted, so the attempt proves nothing about the
lockfile. Abandoned.

**2. No registry index and no crate cache.** `~/.cargo` does not exist. A
293-package lockfile cannot be resolved offline without it: attempt 7 proves
this, and it is the one attempt that actually reached dependency lookup. The
network route is blocked (`index.crates.io`, `static.crates.io`).

Blockers 1 and 2 are independent, and each alone is enough to make this
unverifiable here. Their scope is narrower than "cargo is broken": blocker 1
stopped the `metadata` and `check` commands this verification needs, and
blocker 2 stopped `fetch` in the recorded attempt. Neither is a general claim
about Cargo's behaviour.

## The control test that disqualifies attempt 4

`cargo metadata --no-deps --locked` returns **exit 0**. To find out whether that
meant anything, `Cargo.lock` was overwritten with a single bogus package:

```toml
[[package]]
name = "totally-wrong"
version = "9.9.9"
```

It still returned **exit 0.** `--no-deps` does not perform the dependency
resolution and lockfile validation this test needs, so its `--locked` result is
not evidence that the lockfile is valid. (What it does internally is not
observable from here; what matters is that a deliberately wrong lockfile
changed nothing.)

**Never cite `cargo metadata --no-deps` as evidence about a lockfile.** The file
was restored from backup and `git status Cargo.lock` is clean.

## What is verified, and how

| claim | status | how |
| --- | --- | --- |
| `Cargo.toml` declares 6 direct dependencies | **verified** | `cargo metadata --no-deps` |
| the lockfile's root lists the same 6, versions satisfying the manifest | **verified** | reading the file |
| the root name is `browserworks-app`, the manifest says `clipdove-browser` | **verified** | `Cargo.lock:172` vs `Cargo.toml:2` |
| the root name appears exactly once in the lockfile | **verified** | `grep -n` |
| the root entry has no `source` or `checksum` | **verified** | it is a path package |
| no other package depends on the root | **verified** | `grep -n browserworks-app` → one hit |
| `cargo check --locked` passes | **NOT VERIFIED** | blockers 1 and 2 |
| `--locked` refuses on the rename | **NOT VERIFIED** | blockers 1 and 2 |
| the graph resolves identically | **NOT VERIFIED** | blockers 1 and 2 |

The rename is **isolated** — one line, one package, no dependants. That makes
the hypothesis *strongly suggested*. It does not make it *tested*.

## Why attempt 7 does not settle it either

`cargo fetch --locked --offline` printed:

```
error: no matching package named `eframe` found
location searched: crates.io index
required by package `clipdove-browser v0.1.0 (/home/user/clipdove-browser)`
```

Two things follow, and only two:

- cargo **read** `Cargo.toml` and built a root package named `clipdove-browser`;
- cargo **could not look up** `eframe` because there is no index.

It is an index failure. It did not compare the lockfile, so it says nothing
about whether `--locked` would refuse the rename.

## A separate finding, from checking the example above

The example was not hypothetical, and verifying it turned up something that
matters for CI regardless of `--locked`.

**Verified dependency chain, from `Cargo.lock`:**

```
Cargo.toml:15   rustls = { features = ["aws_lc_rs", "std", "tls12"] }
Cargo.lock:1922 rustls 0.23.49        -> depends on aws-lc-rs
Cargo.lock:1949 rustls-webpki 0.103.17 -> depends on aws-lc-rs
Cargo.lock:111  aws-lc-rs 1.20.0      -> depends on aws-lc-sys
Cargo.lock:121  aws-lc-sys 0.48.0     -> depends on cc, cmake, dunce, pkg-config
Cargo.lock:314  cmake 0.1.58          -> a build-tool wrapper, invokes the cmake binary
```

`aws-lc-sys` compiles the AWS-LC C library. It reaches for `cmake` and a C
compiler at **build-script** time — after `cargo metadata` has already
succeeded. This is exactly the category the old wording collapsed into
"compilation or environment".

**Verified:** `ci.yml` does not install `cmake`. `grep -c cmake` → `0`. It
installs `build-essential`, `pkg-config`, and four X11/GL development
packages (`libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libgl1-mesa-dev`),
nothing else. `cmake` is simply absent.

**Correction to an earlier claim in this file:** it used to say `cmake` had been
*deliberately removed*. There is no evidence for that. No matching commit
history was found for `.github/` in the repository history currently available,
so no removal decision can be established from Git history. That is not the
same as proving the file was never committed anywhere: the search covers
reachable history only, and a rename or an earlier path would not appear under
`.github/`. The only verifiable statement is that `cmake` is not there now. Why
it is not there is unknown, and an unknown is not a decision.

Measured, and it makes the caveat concrete rather than theoretical:
`git rev-parse --is-shallow-repository` returns **`true`**. This checkout has 21
commits and is shallow, so the history is provably incomplete. An empty
`git log` here cannot distinguish "never happened" from "not in this shallow
window".

**NOT verified:** whether that omission actually breaks the build. GitHub's
`ubuntu-latest` and `windows-latest` images are commonly observed to ship
`cmake` and a C toolchain already, which would mask it here. That cannot be
checked from this sandbox — runner image contents are not reachable.

**Three separate things, and only the first is verified:**

| level | what it means | status |
| --- | --- | --- |
| 1 | the `cmake` **crate** is in `Cargo.lock` as a dependency of `aws-lc-sys` | **verified** |
| 2 | the `cmake` **executable** is present on the runner image | **not verified** — image contents are unreachable from here |
| 3 | `aws-lc-sys` actually **builds** AWS-LC on that image | **not verified** |

Level 1 says a build tool will be *wanted*. It does not say the tool is *there*,
and it does not say the build *works*. Do not collapse these.

**So the honest statement is:** the dependency chain is verified, the absence of
`cmake` from `ci.yml` is verified, and the consequence is not. If a run fails
inside `aws-lc-sys` with a cmake error, the addition of `cmake` to "System
dependencies" is the first thing to try — and it is still only a proposal until
a re-run goes green, as the next section says. Note also that CI has never
reached `aws-lc-sys` at all: it stops at `Metadata`, far earlier.

## Watchpoint: do not add `cmake` until the log says so

`cmake` is **not** to be added to `ci.yml` speculatively. It goes in only if a
runner log proves it is the cause. Until then it stays a watchpoint.

When the first run happens, the questions to answer from the log, in this order:

1. Did the build reach `aws-lc-sys`'s build script at all? If it failed earlier,
   this is the wrong question — handle that failure first.
2. Is the error specifically `cmake` not found? An error naming the `cmake`
   executable is that. A `cc` / `cl` / linker error is **not** — that is the C
   toolchain, a different fix.
3. Is the failure the same on both platforms? Linux and Windows are diagnosed
   independently. Do not assume a Windows-only failure is `nasm`, a toolchain,
   or anything else — name it from the log. `nasm` is one candidate because
   AWS-LC has assembly paths that can want it, and nothing more than that: it
   is a hypothesis to check, not a diagnosis. Assuming the cause is how a real
   cause gets missed.
4. Was `cmake` already on the image? If the log shows it was skipped as
   present, the hypothesis is dead and nothing should be added.

Only a "1 yes, 2 cmake, 3 reproduces, 4 absent" result justifies the one-line
addition to "System dependencies". Everything else needs its own diagnosis.

### The addition is a proposal, not a fix, until re-run

A log that says `cmake` is missing justifies **adding** `cmake`. It does not
prove **the build then succeeds.** Those are two different claims and the second
is the one that matters.

So the sequence after such a log is:

1. Add `cmake` to `System dependencies` for the affected platform only.
2. **Re-run the workflow.**
3. If green, the fix is confirmed — record the run.
4. If it still fails, `cmake` was necessary but not sufficient. Go back to the
   log and diagnose what is now failing: a C compiler, a linker, a target
   triple, `nasm`, or something else named in the output.

A green run after the addition is the only evidence the addition helped. Before
that re-run, `cmake` is an **unverified proposal** — the same category as the
`--locked` rename hypothesis, and it must be labelled that way rather than
described as fixed.

### Valid YAML is not a green CI run

Worth stating plainly because it keeps getting close to being conflated:

| | proves |
| --- | --- |
| `js-yaml` parses the file | the file is syntactically valid YAML |
| the job/step structure is as intended | the graph is what was designed |
| **a run on `ubuntu-latest` passes** | **the build works on Linux** |
| **a run on `windows-latest` passes** | **the build works on Windows** |

None of the first two implies the third or fourth.

This table used to end with "every row below them is empty". That was true
before 2026-12-13 03:05 UTC. It is no longer: every commit since has run the
workflow and failed at the `Metadata` step (per-commit table at the top; the
count itself is not quoted, because each commit adds to it). The bottom two rows
are still empty — nothing has passed on either platform — but they are now empty
for an observed reason rather than an untested one. See the first section.

## The procedure, for finding out what Cargo wants changed

The first CI run answered the part this procedure was written to answer: `--locked`
**does** refuse, and the lockfile **is** stale. What it did not answer is *what*
Cargo wants changed. That is what is left, and it needs a machine with a
toolchain — the sandbox still has none.

Run in this order and **record the full output of each**, not a summary.
Run step 3 before step 4: that isolates lockfile and dependency-resolution
validation from compilation and build-script execution. Reversing those two
destroys the distinction the whole procedure rests on.

**Bash (Linux, macOS, Git Bash):**

```
cargo metadata --format-version 1 --locked > metadata.json ; echo "exit=$?"
```

**PowerShell (Windows), which is not the same thing:**

```powershell
$PSVersionTable.PSVersion

cargo metadata --format-version 1 --locked 1> .\metadata.json 2> .\metadata.stderr.txt

$metadataExit = $LASTEXITCODE
Write-Output "metadata exit=$metadataExit"

Get-Content -Raw .\metadata.stderr.txt
```

`$PSVersionTable.PSVersion` comes **first** as **context, not as a setting** —
it does not change how anything is written, it records which version's
behaviour applies, and that decides how to read the result afterwards.

- **PowerShell 7.4 and later:** redirecting a native program's `stdout` to a
  file preserves the raw byte stream instead of decoding it to text and
  re-encoding it.
- **Before 7.4:** the output goes through a text conversion before it is
  written.

So `metadata.json` from 7.4 and from 7.3 are not necessarily byte-identical.
Session settings can also affect text encoding — for example
`$PSDefaultParameterValues['Out-File:Encoding']` — and none of that is captured
by the version number alone.

None of this changes Cargo's result or its exit code. It changes how to read the
file afterwards, and one line of record costs nothing.

Three separate pieces of evidence, deliberately not merged:

- `metadata.json` — Cargo's `stdout`. Byte preservation applies here from
  PowerShell 7.4 onward; before that it is a text conversion;
- `metadata.stderr.txt` — Cargo's `stderr`, captured separately. **Not claimed
  byte-for-byte**: the documented byte-preservation guarantee is for a native
  program's `stdout` from PowerShell 7.4 onward, not for every output stream. It
  is the error text as recorded, and that is what it is used for;
- `$metadataExit` — the real numeric exit code.

Plus one piece of context that is not evidence but decides how to read it: the
PowerShell version, from `$PSVersionTable.PSVersion`.

Two rules, both load-bearing:

- **`$?` must not be used.** In PowerShell it is a Boolean (`True`/`False`),
  not a numeric code, so it cannot tell 101 from 1 — and 101 is exactly what
  this test needs to read. `$LASTEXITCODE` is the real one.
- **Do not use `2>&1`.** Merging the streams puts Cargo's error text inside
  `metadata.json` and corrupts the artifact. Redirecting the two streams
  separately is supported and keeps them distinct.

Note on `$ErrorActionPreference`: it is **not** a fix here and must not be
presented as one. From PowerShell 7.2 onward it does not govern redirected
`stderr` from native programs at all, and older versions handle `stderr`
differently. It is a version- and situation-specific note, never a
prerequisite for this test. The two-stream redirection above is the reference
form.

Then, in either shell:

```
cargo check --locked
git diff -- Cargo.lock
```

**Record exactly these five items, and no more:**

1. the output of `rustc --version`;
2. the output of `cargo --version`;
3. the **full** error message from `metadata`, if there is one — complete and
   unparaphrased (on Windows this is the contents of `metadata.stderr.txt`, as
   captured; no claim that the captured file is byte-for-byte identical to what
   Cargo emitted);
4. the `metadata` **exit code**;
5. on Windows only, `$PSVersionTable.PSVersion` — context, not evidence: it
   helps identify which native-output redirection behaviour applies. It does
   **not** by itself establish the exact encoding of `metadata.json`: session
   settings such as `$PSDefaultParameterValues['Out-File:Encoding']` also
   matter, and the version alone does not reveal them.

The JSON itself does not need to be sent anywhere. Its exit code and its error
text are the evidence; the graph behind it is not in dispute. Keep
`metadata.json` and `metadata.stderr.txt` locally as a fallback — neither is
part of the report. What gets reported is the four items above, and on Windows
`metadata.stderr.txt` is where item 3 comes from.

**And the fourth branch of the decision tree, which was missing:** an error that
is neither a lockfile-must-update message nor a `rustc`/registry error is
classified **from its own text**. It is not automatically a lockfile failure.

Reading:

The three outcomes are **not symmetric**, and the asymmetry is the point:

| outcome | what it proves | what it does NOT prove |
| --- | --- | --- |
| exit 0 | Cargo accepted the current `Cargo.lock` under `--locked` in this environment. The hypothesis that **the root-package rename alone forces a lockfile update** is refuted. | that compilation or the full CI run will succeed |
| a lockfile-must-update message | a change is required, so the lockfile is stale for this environment | **that the rename is the cause.** `--locked` refuses any required change in dependency resolution; the root-package name is not the only thing that can require one. The message says *what* Cargo wants changed — read it, do not infer the reason. |
| a `rustc` or registry/index error | an environment failure | nothing at all about the lockfile or the rename |
| **any other error** | only what its own text says | do not file it as a lockfile failure by default. Classify it from the message. |

- **3 fails with a registry/network error** → environment failure. Nothing about
  the lockfile. Stop.
- **3 fails with a lockfile-must-update message** → the lockfile is stale.
  Record the message in full, as captured. Do **not** conclude the rename caused
  it until the message says so; something else in the graph may be the reason,
  and the fix depends on which.
- **3 succeeds** → Cargo accepted the lockfile for metadata resolution. The
  root-package rename hypothesis is **false**: the `--locked` failure
  anticipated from that rename will not occur. This does **not** establish that
  compilation, or the complete CI run, will succeed. Anything failing
  afterwards must be diagnosed on its own terms: it may be compilation, a
  build script, a target-triple problem, or the environment — not necessarily
  any single one of those.
- **3 succeeds and 4 fails** → not a lockfile problem. Read the actual error.

  A concrete example of why the old wording was wrong: this project builds
  `aws-lc-rs` (via `rustls`), whose `build.rs` wants `cmake` and a C compiler.
  A missing `cmake` fails at the build-script stage — long after metadata
  resolution succeeded, and it is neither "compilation of our code" nor
  "environment" in the sense that means "no toolchain". It is its own category,
  and the header now names it.

Only then, and only if the diff is the root name and nothing else:

```
cargo check                       # allow Cargo to update the lockfile
git diff -- Cargo.lock            # inspect every resulting change
```

The expected change is limited to the root package entry, but **this must be
confirmed from the actual diff.** Do not assume that no dependency resolution
occurred — `cargo check` may touch more than one line, and the diff is the only
thing that settles it.

`cargo check` is preferred over `cargo generate-lockfile`, which rewrites the
whole graph and may change many versions at once. Preferred is not the same as
proven safe: the diff is checked either way.

## Standing decision

- `--locked` **stays**. It is the point: a mismatch must fail loudly instead of
  being silently rewritten.
- A failed CI run is **read**, not worked around. Removing `--locked` to get a
  green tick is forbidden.
- `Cargo.lock` is edited only after its diff has been reviewed, and never
  before the cause of the first failure is known.
- What `--locked` does **not** mean: that the dependencies are safe, or that the
  build is reproducible. It means cargo may not change the lockfile mid-run.

## Files

- `.github/workflows/ci.yml` — **219 lines.** The review copy was promoted to the
  real workflow: `ci.new.yml` was moved into `.github/workflows/` and the
  157-line original replaced. `ci.new.yml` no longer exists; keeping both would
  have meant two diverging copies of the same file. It has since been corrected
  in three places after the first runs, because three comments in it described
  cargo in ways the runs disproved: "What this proves", "every cargo path", and
  the claim that `cargo check` does not re-resolve.
- `Cargo.lock` — **unchanged**, `git status` clean.

What changed relative to the 157-line original, in full:
  1. `cargo metadata --format-version 1 --locked > metadata.json` added as the
     **first cargo step** of both build jobs.
  2. `cargo check --locked` added as the **second**, renamed
     "Check (step 2 - compile and build scripts)".
  3. `--locked` added to `test`, `run --selftest`, `build` in both build jobs,
     and to `clippy`.
  4. `cargo fmt --check` deliberately has **no** `--locked` — it does not touch
     the graph. `--all-features` dropped (the manifest has no `[features]`).
  5. System packages are **byte-identical** to the original — verified by
     diffing the `apt-get` blocks. No `cmake` added.

  Rule applied throughout: **an order that is documented must be an order that
  is executed.** The header describes metadata-then-check; the workflow now
  runs metadata-then-check, as two named steps, so the log itself answers which
  stage failed.

The first run of this file has happened, four times, and failed four times — at
the `Metadata` step, before anything was compiled. The section at the top of
this document records it. What follows in the middle of the document (the
`--locked` investigation) is the pre-run history and is kept because it explains
*why* the workflow was built the way it is; it is not the current state.

## Status of every claim in this document

| claim | category |
| --- | --- |
| dependency chain rustls → aws-lc-rs → aws-lc-sys → cmake crate | verified by file |
| root name mismatch, isolated to one line, no dependants | verified by file |
| `cmake` executable absent from the runner image | **unknown** |
| `aws-lc-sys` builds on either runner | **unknown** |
| the resolver path ran in CI | **verified — Cargo reached the index, then `--locked` refused** |
| a successful unrestricted resolution was captured | **no — never** |
| `--locked` refuses the rename | **unknown — untestable here** |
| the rename is the *only* reason `--locked` could reject this lockfile | **unknown — not assumed** |
| the workflow runs metadata before check, in both build jobs | verified by reading `ci.yml` |
| the workflow's YAML syntax is valid | verified by `js-yaml` |
| job and step order matches the design | verified by reading the file |
| GitHub Actions accepts and executes the workflow | **verified — workflow id 451819917, active, runs on every push; per-commit run ids at the top** |
| `--locked` refuses because `Cargo.lock` needs an update | **verified — exit 101 (Linux) / 1 (Windows) at Metadata** |
| the rename is the change Cargo wanted | **unknown — the message does not name it** |
| the workflow passes on Linux | **no — fails at Metadata, nothing compiled** |
| the workflow passes on Windows | **no — fails at Metadata, nothing compiled** |
| the tree is formatted | **no — `cargo fmt --check` exit 1, non-gating** |
| the tree passes clippy | **no — exit 101, non-gating** |
| the CI workflow changes are verified end-to-end | **no — no successful GitHub Actions run exists yet** |
