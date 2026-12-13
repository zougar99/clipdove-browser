# CI status: measured, read-only

**Date:** 2026-12-12 · **Actual HEAD:** `d0f0100` (not `cee8c1d`) · Nothing changed.

You asked to start by inspecting the current CI and `HEAD` before touching
anything. Done. Four facts, then what they mean for the workflow that does not
exist yet.

---

## 0. First, the HEAD correction

`cee8c1d` is **one commit behind**. The branch is at `d0f0100`:

```
d0f0100  record what the GitHub credential can and cannot do   ← HEAD
cee8c1d  S-01: refuse over-limit decompression, do not truncate
a1469f5  prove F-01 is an exploit, ...
```

The difference is one file, `ACCESS-REPORT.md`. And:

```
git diff --stat cee8c1d HEAD -- src/   → empty
git diff --stat be5fb99 HEAD -- src/   → empty
```

So every audit finding holds at `HEAD`, and reviewing either commit reviews the
same Rust tree. Noted rather than silently substituted.

---

## 1. There is no CI. Not "not configured" — absent.

```
git log --all --oneline -- '.github/workflows/*'   → no output
ls -a | grep -i 'github|gitlab|travis|circle|appveyor|azure'   → nothing
gh api repos/.../actions/workflows --jq .total_count   → 0
gh api repos/.../actions/runs      --jq .total_count   → 0
```

Workflow history is empty across **all** refs, so this is not a workflow that was
added and removed. CI has never existed in this repository.

**Consequence for your precondition 3:** it cannot be "satisfied" because there is
nothing to be green. Not a technicality — it means every figure in `AUDIT.md` and
`SECURITY-REAUDIT.md` remains static analysis, exactly as those documents say.

## 2. The repository is buildable in principle, and it needs system packages

`Cargo.toml:11`:

```toml
eframe = { version = "0.32", default-features = false,
           features = ["default_fonts", "glow", "wayland", "x11"] }
```

`x11` and `wayland` are **enabled features**, so a Linux CI job needs the X11 and
Wayland development headers, not just a Rust toolchain:

```
libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev
```

and `xkbcommon-dl` appears in `Cargo.lock`, which confirms the runtime linkage.
On Windows, the job needs only the Rust toolchain plus MSVC.

This is the part that usually turns "add CI" into an afternoon: a workflow that
runs `cargo test` on a bare `ubuntu-latest` fails at link time even though the
Rust code is perfect.

## 3. The tests do not need a display — and this is a real, checkable win

`src/main.rs:1093` calls `eframe::run_native`. That would need a window. But
`--selftest` returns **before** it:

```rust
println!("{ok} passed, {bad} failed");
if bad > 0 { std::process::exit(1); }
return Ok(());          // main.rs:1050
```

So on CI:

- `cargo test` — 342 `#[test]` functions, no display needed
- `cargo run -- --selftest` — 103 assertions, no display needed, **non-zero exit
  on failure**
- `cargo build --release` — a headless build exercising the whole dependency graph
- `clipdove-browser` — **not** runnable on CI, and it should not be. A browser that
  opens a window is the one thing CI cannot verify.

That last point belongs in the workflow as a comment, so nobody later "fixes" CI
by adding a virtual display to a test that cannot pass.

## 4. `--selftest` exiting 1 is what makes it a gate

Worth stating because it is the difference between a test and a log: `main.rs:1048`
exits non-zero when anything fails. A CI job can therefore trust the exit code
rather than grep the output.

---

## What I will and will not claim

**Will:** the workflow file can be written now, and its content is settled by the
four facts above — three jobs (Linux, Windows, and a formatting/lint job), system
packages on Linux, `--selftest` as a gate, no display.

**Will not:** that pushing it produces a run. `gh api .../actions/permissions`
returns `403 Resource not accessible by integration`, and that error **cannot
distinguish** "Actions is off for this repository" from "Actions is on and this
credential may not read the setting". Your own reading of the connector matches
mine: reading runs is available, changing Actions settings is not.

So the plan stays exactly as you set it:

1. I write `.github/workflows/ci.yml`, you approve the diff, **before** it is
   pushed — so you see the file rather than a side effect.
2. Push. Then check whether a run appeared.
3. If no run appears, that is a **finding about the repository settings**, not a
   failure of the file, and enabling Actions is yours to do in the UI.

I am not calling step 1 complete until step 2 or 3 resolves, because a workflow
that never runs is the CI version of a feature that exists only as a setting.
