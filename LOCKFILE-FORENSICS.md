# Lockfile Forensic Audit — read only

**Date:** 2026-12-14 · **HEAD audited:** `0b022cb` (branch `arena/274db89f-clipdove-browser`)
**Mode:** read-only · **No file was changed** · **`cargo generate-lockfile` not run**
**Status:** awaiting approval for a repair plan

---

## 0. The question being answered

Cargo, on GitHub's Linux and Windows runners, said:

```
error: cannot update the lock file ... because --locked was passed to prevent this
```

This audit answers: **what does the manifest require that the lockfile does not
satisfy, and is the name mismatch the only difference?**

Everything below is a reading of the two files at `0b022cb`. Nothing is inferred
from a command that could not run here.

---

## 1. The mismatch, stated once

| source | root package name |
| --- | --- |
| `Cargo.toml:2` | `clipdove-browser` |
| `Cargo.lock:172` | `browserworks-app` |

`Cargo.lock` has 317 `[[package]]` entries. **None is named `clipdove-browser`**;
`grep -c clipdove Cargo.lock` returns **0**. The lockfile has never contained the
new name.

Both files came in unchanged from the initial commit `fedf9b5`:

```
git log --oneline fedf9b5..HEAD -- Cargo.toml Cargo.lock   →  (nothing)
```

So the lockfile was generated for a package called `browserworks-app` and the
manifest was renamed afterwards, in the same commit, without regenerating it.

---

## 2. Is the root name the *only* difference? — findings

**Verdict: the root package name is the only difference a static reading found.**

That sentence has to stay scoped. It means: **the only difference this static
analysis of the two files revealed** — not "the only difference Cargo will
discover during resolution". A static reading does not stand in for Cargo; Cargo
can find an additional discrepancy in metadata, resolution, or package features
that reading text cannot see. See §5.

### 2.1 Everything that is consistent

| check | result |
| --- | --- |
| package count | 317 |
| `Cargo.lock` format | `version = 4` |
| packages without `source`/`checksum` (non-root) | **none** — every registry package has both |
| duplicate `name + version` pairs | none |
| dependencies of the root | `eframe, egui, flate2, image, rustls, webpki-roots 0.26.11` — **same set** as `Cargo.toml`'s six dependencies |
| every dependency reference resolves to a package in the file | **316/316**, no unresolved name |
| multi-version packages | 21 (e.g. `bitflags 1.3.2`/`2.13.2`, `getrandom 0.2.17`/`0.4.4`) — normal, 45 references are version-pinned and all resolve |
| orphan packages (reachable from root? ) | **0** — all 317 are reachable from the root entry |
| manifest version constraints vs resolved | all satisfied: `eframe 0.32→0.32.3`, `egui 0.32→0.32.3`, `image 0.25→0.25.10`, `flate2 1→1.1.11`, `rustls 0.23→0.23.49`, `webpki-roots 0.26→0.26.11` |
| `webpki-roots` appears twice in the graph | `0.26.11` and `1.0.12`; the root pins `0.26.11`, matching the manifest |
| `[workspace]`, `[patch]`, `[replace]`, `build.rs`, `src/bin/` | none exist |
| other `Cargo.toml`/`Cargo.lock`/`rust-toolchain` files | **none in the tree** |
| references to `browserworks` elsewhere in `src/` | **none** |

The dependency graph is internally coherent. The only thing that does not match
the manifest is the root package's name.

### 2.2 The one thing Cargo will certainly want to rewrite

A `Cargo.lock` records the root package with the name the manifest gave it. When
the manifest says `clipdove-browser` and the lockfile's root is
`browserworks-app`, the lockfile **cannot** be accepted: Cargo would have to
rename the entry, which is a lockfile update, and `--locked` forbids it. That is
a sufficient explanation for the exact error message on both platforms.

### 2.3 Package ordering — checked, and it is correct

**A correction to my own first pass.** I initially reported three pairs as
out of order:

```
linux-raw-sys   0.4.15   then   0.12.1
windows-link    0.2.1    then   0.101.0
windows-sys     0.61.2   then   0.101.0
```

That was a **lexicographic string comparison, and it was the wrong comparison.**
Cargo sorts by name, then by **numeric semver** — `0.4.15` before `0.12.1`
because `4 < 12`. Checked numerically across all 317 entries:

```
semver-order violations: none
sorted by (name, numeric semver): True
```

So there is **no ordering anomaly**, and nothing for a repair to reorder. The
three pairs were a false finding produced by my own comparison.

---

## 3. The repair plan — for approval, not executed

**Principle:** the lockfile is regenerated **from the correct manifest**, not
hand-edited to silence Cargo, and the diff is reviewed before anything is kept.

### 3.1 What the diff is expected to contain

Based on the findings above, a correct regeneration at `0b022cb` should change:

1. **the root `[[package]]` name** from `browserworks-app` to `clipdove-browser`
   — certain to change;
2. **possibly nothing else** — all 317 packages resolve, are reachable, and
   satisfy the manifest, and the ordering is already correct (§2.3).

If the real diff shows a new or changed **dependency version**, that means the
registry moved since the lockfile was written (the manifest uses semver ranges,
and a fresh resolve may pick newer compatible versions). **That would be a finding
to stop and review, not to accept**, and it is the main reason the diff must be
read in full rather than summarised.

### 3.2 The one hard requirement for the repair

> **The dependency graph must not be changed by the repair unless it is intended
> and reviewed.** The `--locked` refusal exists to prevent silent graph changes.
> A repair that quietly upgrades packages while fixing a name would defeat the
> check it was meant to satisfy.

### 3.3 Method — not chosen here

`cargo generate-lockfile` was **rejected earlier in this project and stays
rejected.** Also, it would resolve **current** registry state, which is exactly
the graph-change risk in §3.1(3).

Options, all needing review of the produced diff:

- **A. Re-run resolution where Rust exists, compare the diff.** If the only
  change is the root name, accept exactly that.
- **B. Hand-edit the one entry** (`browserworks-app` → `clipdove-browser`),
  then let a real `cargo metadata --locked` prove Cargo accepts the result. If it
  still refuses, the remaining error is the second discrepancy, if one exists.

`B` is the narrower change and proves the hypothesis in one step; `A` is the
truthful "what would Cargo write" answer. **Neither is chosen until you pick
one**, and neither is done now.

### 3.4 How the fix is verified — the only acceptable proof

1. The diff is reviewed in full, line by line.
2. `cargo metadata --format-version 1 --locked` **exits 0** on Linux **and**
   Windows.
3. Only then does CI proceed past step 1 into `Check`, `Unit tests`,
   `Release build` — which have never run yet.
4. The re-run must be tied to the fix commit, not the PR merge commit
   (`TOOLCHAIN-GATE.md` §0.6.5: run `49191344051` tested merge `77cc413`, not the
   PR head).

**A green metadata step is the end of this audit, not the end of the build.**
Passing step 1 says the lockfile is accepted; it says nothing about whether the
code compiles or the tests pass.

---

## 4. What this audit does not establish

- **That the name mismatch is the *only* refusal.** It is the only discrepancy a
  reading found, and it is sufficient to explain the message. A second one could
  exist behind it and would only surface after the first is fixed (§3.4 step 2).
- **That the project compiles or its tests pass.** No compile has (yet) been
  attempted — steps 2–4 are `skipped`.
- **What Cargo would actually write.** Not run here; the predicted diff in §3.1
  is a reading, marked as expectation.

---

## 4.1 Decision: method B — manual root-package rename only

**Selected over A. Not executed — awaiting explicit approval to edit the file.**

Why B: the goal is to correct the root name, not to update dependencies. A
re-runs resolution and can move the dependency graph; B cannot, because it edits
one identifier and touches nothing else.

**The change, exactly:** `Cargo.lock:172`, `browserworks-app` → `clipdove-browser`.

The target was checked before writing this down:

| check | result |
| --- | --- |
| occurrences of `browserworks` in `Cargo.lock` | **1** — line 172 only |
| other packages referencing `browserworks-app` as a dependency | **none** |
| line endings around it | LF, no CRLF anywhere in the file |
| `.gitattributes` | none; `core.autocrlf` unset |

So the diff is one line, and there is no second reference to miss.

### 4.2 Acceptance conditions for B — all six, or it does not count

1. **The only change is `browserworks-app` → `clipdove-browser`** inside
   `Cargo.lock`.
2. **No version, checksum, source or dependency reference changes** — not one
   byte elsewhere.
3. **`git diff -- Cargo.lock` is reviewed line by line** before anything is kept.
4. **`cargo metadata --format-version 1 --locked` exits 0 on Linux and Windows.**
5. **If it fails: HOLD.** Do **not** fall back to A and do **not** generate a new
   lockfile. Read the error message first, and analyse it before anything else.
6. **A green metadata step is not a build.** Compilation and tests are separate
   stages and remain `not run` until they actually run.

**B is not "successful" because the edit is small.** Success means **Cargo
accepts the file on both platforms** (§4.2.4). Nothing less.

## 5. Caveats on "the root name is the only difference"

Two honest limits:

1. **This audit read text, it did not run a resolver.** Coherence checks (§2.1)
   show nothing else is *visibly* wrong. They cannot prove Cargo agrees, because
   they do not apply Cargo's resolution algorithm or check the live registry.
2. **The registry has moved since the lockfile was written.** The manifest uses
   semver ranges (`flate2 = "1"`, `image = "0.25"`). `--locked` checks the
   lockfile against the manifest, not against the registry — so a stale lockfile
   with all constraints satisfied is still acceptable to `--locked`. This is why
   §3.1(3) exists: a fresh resolve might pick newer versions, and that diff would
   mean something different from the name change.

## 6. Status

**Method B: Accepted. Execution: not approved.** These are two separate steps and
neither implies the other.

| | |
| --- | --- |
| Method | **B — accepted** |
| Target | `Cargo.lock:172` only |
| Expected diff | one line |
| Code changes | none |
| ADR-001 / ADR-002 | frozen |
| Toolchain gate | HOLD |
| Metadata / compilation / tests | not run |

Accepting B adopts **the method and the six conditions in §4.2**. It is not
permission to write the file. The edit to `Cargo.lock:172` still waits for a
separate, explicit instruction; nothing in this document asks for or grants it.

What remains decided: the method, the one-line change, and the six acceptance
conditions in §4.2.

What is still unproven, and what the next measurement has to settle: **that
`cargo metadata --locked` accepts the renamed file on Linux and Windows.** Until
that returns 0 on both, the root-name explanation remains the strongest available
hypothesis and not a confirmed verdict.

**HOLD continues. ADR-001 and ADR-002 are untouched — a lockfile repair does not
affect them.**
