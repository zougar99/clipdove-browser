# Security re-audit: verifying each claim against the source

**Date:** 2026-12-12 · **Branch:** `arena/274db89f-clipdove-browser` · **Commit:** `be5fb99`
**Mode:** read-only. No file changed, nothing committed.

> **Note on the commit reference.** This audit was written against `be5fb99`.
> It was then checked against `d8a2abc` and `a1469f5` with
> `git diff --stat be5fb99 <rev> -- src/`, which is **empty for both**: the Rust
> tree is byte-identical across all three, because those two commits add
> documents only. Every finding below therefore still holds at `HEAD`. If the
> diff is ever not empty, this note is stale and the audit must be re-run —
> which is why the command is written down rather than the conclusion.

The 15-feature specification arrived with a §6 table of seven pre-existing
defects, four of which were not in `AUDIT.md`. This file checks each one against
the source rather than adopting the table.

**Verdict in one line: five of the seven are confirmed, one is overstated, one
is wrong as stated but points at a real and worse problem elsewhere.**

---

## The table, checked

| # | claim | verdict | evidence |
| --- | --- | --- | --- |
| 1 | password hashing weak in `vault.rs` | **CONFIRMED** (design, documented) | `vault.rs:43–58` |
| 2 | cookies stored unencrypted | **CONFIRMED** — plaintext values | `cookies.rs:361` |
| 3 | IPv6 private-address checks incomplete | **CONFIRMED** — total bypass | `net.rs:220–227` |
| 4 | decompression without adequate size limit | **CONFIRMED — this is the worst one** | `net.rs:521–524` |
| 5 | some writes not atomic | **CONFIRMED** — none are | `storage.rs:178–241` |
| 6 | `app.rs` large, needs splitting | **CONFIRMED** by size, **overstated** as risk | `app.rs` 3,852 lines, 0 tests |
| 7 | Gecko update strategy unresolved | **CONFIRMED**, and correctly out of scope here | `gecko/mozconfig/` |

---

## S-01 — Decompression bombs: no limit at all

**CONFIRMED. Severity: HIGH.** This is the finding I would fix first, and it was
not in my Phase-1 audit.

`src/net.rs:35` declares a limit:

```rust
const MAX_BODY: usize = 3 * 1024 * 1024;
```

`read_response` (`net.rs:385–393`) enforces it **on the compressed bytes**. Then:

```rust
// src/net.rs:456-457
"gzip" | "x-gzip" => gunzip(&body).unwrap_or(body),
"deflate" => inflate(&body).unwrap_or(body),
```

and `gunzip` (`net.rs:519–524`) is:

```rust
let mut out = Vec::new();
let mut d = flate2::read::GzDecoder::new(data);
d.read_to_end(&mut out).ok()?;      // <-- no limit anywhere
Some(out)
```

The truncation at `net.rs:460–461` happens **after** `read_to_end` has already
allocated. `flate2` will expand to whatever the stream says. gzip's maximum
ratio is about 1032:1, so a 3 MB body can expand to roughly **3 GB** in one
allocation, per tab, before a single byte of HTML is parsed.

**This is a one-request denial of service against the whole machine**, and it
is reachable from any page that gzips a small body of zeros. The `unwrap_or(body)`
makes it worse: the failure path silently keeps the compressed bytes, so a
partially-expanded bomb plus a decode error is not even visible.

**Fix:** `GzDecoder::new(data).take(MAX_BODY as u64)` and read through the
`Take`. Same for `inflate`. Then `unwrap_or` becomes unnecessary because there
is no unbounded path left.

**Tests:** a 1 KB gzip of 100 MB of zeros must be refused, not allocated;
`Content-Length`-lying streams must stop at `MAX_BODY`.

---

## S-02 — Cookies written to disk in clear text

**CONFIRMED. Severity: HIGH.**

`src/cookies.rs:349–372` serialises every cookie, and line 361 is:

```rust
clean(&c.value),
```

So `storage.rs:195` writes, to `<profile>/cookies.tsv`:

```
clipdove-cookies 1
example.com\t/\tsessionid\tA3F9...\t1\t1\t1\tLax\t-\t...
```

That file is a complete session-hijack set for every site the person is logged
into. Two aggravating factors, both confirmed:

1. **No file permissions are set anywhere in the project.**
   `grep set_permissions|0o600|0o700` across `src/` → **0 hits**. On Unix,
   `File::create` uses `0666 & !umask`, so the effective mode is whatever the
   user's shell chose — `0644` under the common `umask 022`, `0600` under
   `umask 077`. **The defect is not one particular mode; it is that the
   confidentiality of a cookie jar depends on a shell setting the project never
   inspects.** On Windows there are no mode bits at all and ACL inheritance
   applies, so a Unix-only fix would be a silent no-op there. See
   `S01-REVISION.md` §5 for the per-platform requirement.
2. **The vault next door does the opposite.** `vault.rs:12–15` says plainly "What
   it is not: an encrypted vault", throws the password away and stores only a
   fingerprint. Passwords are treated more carefully than session cookies —
   which is backwards, because a stolen cookie is a valid login with no
   second factor.

**Honest scope:** this is what Firefox does too — Firefox's `cookies.sqlite`
is not encrypted either, and it relies on file permissions (and on OS keychain
only for passwords). So the *finding is real* but the fix is not "encrypt the
jar"; it is "restrict the file" — `0700` on the profile directory, `0600` on the
files. Encrypting a jar with a key that also sits on the same disk buys little.

**Fix order:** file permissions first (small, certain), encryption later if ever
— and if it is done, the key must come from the OS keychain, not from a file
beside the jar.

---

## S-03 — Password fingerprints use a non-cryptographic hash

**CONFIRMED, and the module says so itself.**

`src/vault.rs:43–58`:

```rust
/// FNV-1a, repeated. It is not a cryptographic hash: the mixing has no
/// proof behind it, and this says so rather than borrowing a name.
pub fn of(password: &str, salt: u64) -> Fingerprint {
    ...
    for _ in 0..ROUNDS {          // ROUNDS = 40_000
        for byte in password.as_bytes() {
            state ^= u64::from(*byte);
            state = state.wrapping_mul(0x100_0000_01b3);
        }
        state ^= state >> 29;
    }
```

Two real defects beyond the honest label:

- **The digest is 64 bits.** Even a perfect 64-bit hash is a birthday-problem
  shrug; FNV is worse, because its avalanche is weak. `state ^= state >> 29` at
  the end of *each round* is doing work that a real hash does by construction.
- **40,000 rounds of FNV is not 40,000 rounds of PBKDF2.** The cost per candidate
  is far lower, so the offline guessing rate is much higher than the round count
  suggests.

**But note what it is not:** it is not a plaintext store. `to_text`
(`vault.rs:166–179`) writes site, label, salt and digest — no password. So
"password hashing is weak" is accurate; "passwords are stored insecurely"
would be.

**Fix:** this is the one place where a new dependency is genuinely justified —
`argon2` (pure Rust, no C, small). It is a **format change**, so it needs a
version bump on the `clipdove-logins 1` header and a migration path: read v1,
re-hash on next successful login, write v2.

**Do not** do this before S-02's permission fix — the file is the easier hole.

---

## S-04 — IPv6 bypass of the local-address check

Already detailed as **F-01** in `AUDIT.md`. Re-confirmed here.

`net.rs:220–227` maps `SocketAddr::V6(_)` to `None`, and `None` means *not
filtered*, i.e. treated as public. `Target::parse` keeps the brackets, and
`"[::1]:80".to_socket_addrs()` resolves fine.

**Fix:** route both the typed-URL check (`safety::is_local`) and the resolved
check through **one** predicate. Two implementations that disagree is how this
happened; a third would be worse.

---

## S-05 — No atomic writes

**CONFIRMED. Severity: MEDIUM.**

`src/storage.rs:178–241` — nine `std::fs::write` calls, all direct:

```rust
let _ = std::fs::write(dir.join("logins.tsv"), self.logins.to_text());
```

`fs::write` truncates and then writes. A crash, a kill, or a full disk between
the two leaves a half-written file. `from_text` (`vault.rs:182`) survives a
truncated line by skipping it, so the failure is *degraded*, not *fatal* — but
"lost the last N logins on abrupt shutdown" is still data loss.

Also: the `let _ =` discards the error. A read-only home directory looks exactly
like a successful save.

Second consequence, and it matters for the Recovery feature: **the `logins.tsv`
that S-01's bomb can OOM-kill mid-write is the same file**. Non-atomic + easy
OOM is a data-loss pair.

**Fix:** write to `name.tmp` in the same directory, `sync_all`, then
`fs::rename` (the pattern already used correctly for downloads at
`fetcher.rs:654`). Return the error instead of discarding it.

---

## S-06 — `app.rs`

**CONFIRMED as size, OVERSTATED as risk.** 3,852 lines, 0 tests — that is in my
audit as F-10. But the spec calls it a prerequisite for Phase 0 and I would not
rank it above S-01 or S-02. A large file does not lose a user's cookies or
exhaust their memory. It slows the people writing the next 15 features.

**Correct sequencing:** S-01 → S-02 → S-04 → S-05 are each a small, testable
diff that can land and be verified independently. Splitting `app.rs` is a large
diff that cannot be verified here at all, because there is no compiler. Doing the
unverifiable refactor first, in a repository with no build, is the riskiest
ordering available.

---

## S-07 — Gecko update strategy

**CONFIRMED and correctly scoped.** `gecko/mozconfig/*` sets
`--disable-updater` and the pref file sets `app.update.auto false`. That is a
deliberate choice, documented in `gecko/README.md`. It becomes a security
problem only when someone ships a build and never rebuilds — at which point the
browser is stuck on a Gecko with known CVEs. There is no fix inside this repo;
the fix is a release process. Not Phase 0 for the code.

---

## Two findings the table does not have

### S-08 — `--selftest` counts an uncompiled module
`keepalive.rs` (266 lines, 10 tests) is not in `main.rs:14–44`. The project's
"342 tests" figure includes tests that have never been compiled. Already F-04.

### S-09 — the identity split reaches the wire
`net.rs:376` and `fetcher.rs:305` send `User-Agent: ClipDove/0.1`. Every site
the reader visits is told the old name. Already F-08, but worth restating now
that the product is WER: it is a three-character diff in two places.

---

## What I will not do

- I will not write "Critical" against `vault.rs` and then rank it first. It is
  a real weakness in a **locally-stored, login-checking helper**, the file it
  writes is already the weaker link, and S-01/S-02 are both live and reachable
  by a remote page.
- I will not claim any of these fixes is verified. There is no `rustc` in this
  environment. Every patch I write for `src/` arrives with "not compiled"
  attached, and the only way out is a build I cannot run — see the CI proposal
  in `AUDIT.md` §J, Phase 0.
