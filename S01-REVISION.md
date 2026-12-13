# S-01 revision: refuse, do not truncate

**Date:** 2026-12-12 · **Mode:** specification only. No source changed.

Your correction is right and my original one-liner was wrong. `.take(MAX_BODY as
u64)` alone bounds the *allocation* but **silently truncates**, so a truncated
HTML page or a half-gzip is then parsed as though it were complete. That is a
correctness bug wearing a security fix's clothes. Rejecting is the better
answer, and this project already contains the correct pattern — in the module
nobody was looking at.

---

## 0. The commit discrepancy — checked, and now recorded

You were right to flag it. Verified:

```
git diff --stat be5fb99 HEAD -- src/     → empty
d8a2abc  adds AUDIT.md, SECURITY-REAUDIT.md, FEATURE-DESIGN.md, audit-security.py
a1469f5  adds F01-EXPLOIT-PROOF.md, prove-ssrf-ipv6.py
```

**`src/` is byte-identical across `be5fb99`, `d8a2abc` and `a1469f5`.** Every
finding in `SECURITY-REAUDIT.md` is still true at `HEAD`. The document is now
annotated to say so explicitly, so a reader never has to run `git diff` to find
out whether the audit and the tree still agree.

---

## 1. The standard this project already sets

`src/archive.rs:283–300` — written before any of this, and it is exactly your rule:

```rust
loop {
    match d.read(&mut buf) {
        Ok(0) => break,
        Ok(n) => {
            out.extend_from_slice(&buf[..n]);
            // Stop before the output can pass what a single file may be,
            // whatever the list claimed.
            if out.len() > MAX_FILE {
                return None;          // <-- REFUSED, not truncated
            }
```

with `MAX_ARCHIVE = 10 MB` and `MAX_FILE = 8 MB` (`archive.rs:29,34`), and a
size check *before* allocating at `archive.rs:80`.

So `net.rs` is not missing a concept — it is violating one the codebase already
holds. That makes S-01 a **consistency** defect as well as a security one, and it
means the fix has an internal precedent to point at rather than a new invention.

---

## 2. Measured, not asserted

The ratios, so the cap is chosen against a number:

```
100 MB of zeros, zlib -9
  original   104,857,600 bytes
  compressed     101,929 bytes
  ratio           1,028x
```

So a body that passes the current `MAX_BODY` check at 3 MB can expand to
**~3.0 GB**. Reading with a bound of `MAX_BODY + 1` stops at 3,145,729 bytes and
the flag `out.len() > MAX_BODY` is true — the rejection is decidable without a
second allocation.

---

## 3. The specification

**Rule: decompression either yields a complete body of at most `MAX_BODY`, or it
yields a refusal. It never yields a short body.**

```rust
/// Decompress, or refuse. There is no third outcome: a half-inflated page is
/// not a page, and handing one to the parser would show the person truncated
/// content as though the site had sent it that way.
fn bounded<R: Read>(mut d: R) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    // Read one byte past the limit. That single byte is what distinguishes
    // "exactly at the limit" (fine) from "over the limit" (refuse), and it
    // costs one allocation of MAX_BODY+1 at worst, never the expanded size.
    d.take((MAX_BODY as u64) + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("could not unpack the page ({e})"))?;
    if out.len() > MAX_BODY {
        return Err(format!(
            "the page expands past {} bytes and was refused",
            MAX_BODY
        ));
    }
    Ok(out)
}
```

Call sites at `net.rs:456–457` change from `unwrap_or(body)` to `?`-style
propagation.

### Three parts of this that are not obvious

**a. `Take` bounds the allocation; it does not decide.** `Take` is a *reader*
that stops. The decision is the `out.len() > MAX_BODY` test afterwards. My
original text conflated the two, which is what made it sound like truncation.

**b. `MAX_BODY + 1`, not `MAX_BODY`.** With a bare `take(MAX_BODY)`, a body of
exactly `MAX_BODY` bytes and a body of 3 GB both produce a full buffer — and
"exactly at the limit" must be **accepted**. The `+1` is the entire difference
between a correct comparison and an off-by-one that refuses legitimate pages.

**c. `unwrap_or(body)` must go.** Today a decode failure silently keeps the
compressed bytes and hands them to the HTML parser. That is why the current bomb
is not even visible as an error. The `?` makes it a message.

### The compressed side keeps its own bound

`read_response` (`net.rs:385–393`) already stops at `MAX_BODY` on the wire. That
is correct and stays — but it is a **different** limit on a **different** thing.
The finding is that only one of the two existed. After this change both do, and
the error messages name which one fired.

Reasonable constants: transport `MAX_BODY = 3 MB` (unchanged), decompressed
`MAX_DECOMPRESSED = MAX_BODY` (new, explicit, and separately named so a future
reader sees two limits and not one).

---

## 4. Tests that must fail before the fix and pass after

Ranked by what they actually catch, not by how easy they are.

**T1 — the bomb is refused, not truncated.**  
1 KB gzip of 100 MB of zeros. Expect `Err` whose message names the expanded
limit. *Before the fix:* returns `Ok` with ~3 GB allocated (`unwrap_or` path) or
produces the OOM the fix is for. This is the test that proves S-01.

**T2 — the boundary is exact.**  
A body that decodes to exactly `MAX_BODY` bytes is **accepted**, byte-for-byte
equal to the uncompressed original.  
A body that decodes to `MAX_BODY + 1` is **refused**.  
*Catches:* the off-by-one that `take(MAX_BODY)` alone would introduce, and any
future change of `+1` to `+0`.

**T3 — deflate and gzip follow the same rule.**  
Both `Content-Encoding` values, same two cases. *Catches:* fixing one branch and
leaving the other — which is exactly the shape of F-02.

**T4 — a corrupt stream is an error, not a fallback.**  
A `Content-Encoding: gzip` body that is not valid gzip must produce an error.
*Before the fix:* `unwrap_or(body)` returns the raw compressed bytes and the
parser receives binary garbage. **This test also documents why nobody noticed.**

**T5 — memory actually stays bounded.**  
Not a timing test. Assert on the returned length and, where the harness allows,
that `Vec::capacity()` of the result never exceeded `MAX_BODY + 1`. A `take`
that is correct but pre-allocates from a `Content-Length`-style hint would pass
T1 and still allocate 3 GB — so the capacity assertion is the one that would
catch a "clever" future rewrite.

**T6 — the transport bound is unchanged.**  
A 10 MB body on the wire (no encoding) still stops at `MAX_BODY`, so the fix has
not moved a limit that was already doing its job.

**T7 — a legitimate large page still works.**  
A real 2 MB HTML page, gzipped, decodes and parses. A security fix that breaks
the common case is not accepted.

### On "measuring memory"

You asked for a memory measurement. In Rust the honest assertion is on
**allocation size**, not RSS: `Vec::capacity()` and the returned length are
deterministic and testable; process RSS is not, and would make the test flaky on
CI across three platforms. So T5 asserts capacity, and T1 asserts refusal. If you
want an RSS-based check as well, it belongs in a separate, `#[ignore]`d
diagnostic — not in the gate.

---

## 5. S-02 correction: "always 0644" was imprecise

You are right and I overstated it. The precise statement:

- On Unix, `File::create` uses `0666 & !umask`. With the common `umask 022`
  that is `0644`; with `umask 077` it is `0600`. **The project does not set it,
  so it inherits whatever the user's shell decided** — which is the actual
  defect: the security of a cookie jar should not depend on a shell setting.
- On Windows, ACLs are inherited from the parent directory and `0644` has no
  meaning. A Unix-only fix would be a no-op there and would look like a fix.

So the requirement is **per-platform, and directory-first**:

| platform | what to do |
| --- | --- |
| Unix | profile dir `0700` at creation (`fs::DirBuilder::mode`), then each sensitive file `0600` |
| Windows | no mode bits; the profile lives under `%APPDATA%`, whose ACL already excludes other users. Set a restrictive ACL only if the directory is somewhere else — and say so rather than pretend |
| both | verify after write that the mode is what was intended, and **report a mismatch** instead of assuming |

The verification is the part I would insist on: a `set_permissions` that silently
fails is worse than none, because it reads as done. Same `let _ =` habit as S-05.

---

## 6. S-03 — agreed, and the distinction matters

Stated the way you put it, which is the accurate way:

- The algorithm is unsuited to offline guessing: **confirmed** (FNV-1a ×40k,
  64-bit digest, site-derived salt).
- Passwords are stored in plaintext: **false** — `vault.rs:166–179` writes site,
  label, salt, digest and nothing else.

`argon2` migration therefore needs: a version bump on the `clipdove-logins 1`
header, a reader for v1, re-hash on next successful login, and **never** a
destructive rewrite — old entries stay readable until they are re-hashed by use.
A migration that cannot lose data is the only acceptable one, and it is also the
only one that can be tested without the original passwords.

---

## 7. Acceptance, restated with your conditions

I accept all three of your preconditions, unchanged:

1. **S-01** = refuse an over-limit decompressed body, never truncate it. Both
   encodings. T1–T7.
2. **S-02** = per-platform profile protection, directory and files, with
   verification that the mode took effect.
3. **P0-b** = CI builds and tests on Windows **and** Linux. **No patch counts as
   fixed until it has a green build and a green test run.** I cannot enable
   Actions myself; that gate needs you.

The one thing I would add, because this report is the evidence for it: **land
`prove-ssrf-ipv6.py`'s scenarios as Rust tests in the F-01 commit**, so the
exploit proof stops depending on a Python transcript and becomes something CI
re-runs on every push.

---

## 8. What I am not doing

Not writing the patch until you say go. Not claiming any of T1–T7 has run: there
is still no `rustc` here, so they are a specification of tests, not their
results — and per your precondition 3, that is exactly the state in which a patch
must not be called fixed.
