# GitHub access: what this session can and cannot do

**Date:** 2026-12-12 · Read-only investigation. Nothing changed.

You asked whether I have Admin or Write. The honest answer is that the question
has a third answer, and it is the one that matters.

---

## The measured facts

```
gh api repos/zougar99/clipdove-browser --jq .permissions
  → {"admin": true, "maintain": true, "push": true, "pull": true, "triage": true}

gh api repos/.../actions/permissions
  → 403 "Resource not accessible by integration"

gh api repos/.../actions/workflows   → total_count 0   (readable)
gh api repos/.../actions/runs        → total_count 0   (readable)

x-oauth-scopes:                          (empty)
x-accepted-github-permissions:           allows_permissionless_access=true
github-authentication-token-expiration:  2026-12-13 08:33:43 UTC
```

## What that means

**The credential is a GitHub App installation token, not a personal access
token.** Three consequences:

1. **`admin: true` on the repository is real** — it is the repository
   *permission* the token's owner has. It is not a claim about the token.
2. **`x-oauth-scopes` is empty.** For an App token that is normal, and it means
   "the permission set is fixed by the App installation, not by a user's scopes."
   There is no scope I can add.
3. **The Actions permissions endpoints return 403.** The installation was
   granted `contents` (which is why `git push` works) but **not `actions`**.
   Reading workflow *runs* works; changing Actions *settings* does not.

So: **Admin permission, Write capability, no Actions control, and it expires in
under 24 hours.**

## The specific question: can I add and enable a workflow?

Two separate things, and they have different answers.

| action | possible? |
| --- | --- |
| write `.github/workflows/ci.yml` and push it | **yes** — that is a contents write |
| GitHub to start running it | **depends on a repo setting I cannot read** |
| enable Actions, if disabled at the repo level | **no** — needs `actions` permission |
| add a runner label, change retention, add secrets | **no** — same reason |

The middle row is the one that decides whether CI actually happens, and it is
the one thing I could not measure. `403` on `/actions/permissions` does not tell
us whether Actions is **off** or whether it is **on and I simply may not read the
setting**. Those two cases have opposite outcomes for the same pushed file: in
one, the workflow runs on the next push; in the other, nothing happens and the
file sits there looking like CI.

I will not guess at that, because guessing is exactly the failure mode this
project has been avoiding — a green-looking artefact that proves nothing.

## What this means for your precondition 3

Your condition was: *no patch counts as fixed until CI is green on Windows and
Linux.* Taken literally, **the precondition is not currently satisfiable**, and it
is worth saying that plainly rather than pushing code and calling the gate met.

## Three ways forward, in order of preference

**A. You add the workflow file through the web UI (5 minutes).**
GitHub's UI writes workflows with your full permissions, so it bypasses the App
token limitation entirely. This is the only route where the CI genuinely exists
and I can then read its runs with the permissions I *do* have. I can prepare the
exact `ci.yml` content for you to paste.

**B. You grant the App the `Workflow` / `Actions` permission.**
Then pushing `.github/workflows/ci.yml` from here works. Requires you to edit the
App installation, and note the token expires tomorrow regardless.

**C. I push the workflow, and we see.**
The file is inert if Actions is off. This is a **test**, not a solution: if the
next push produces a run, A was unnecessary; if it produces nothing, we learned
the setting and lost nothing. I would do this only with your explicit yes,
because a workflow file that never runs is a piece of CI theatre.

## The honest summary for your decision

- Your six-step order is accepted and unchanged.
- **Step 1 (CI) is the blocker and it needs one of your two hands**, not mine.
- Everything after it — S-01, F-01, F-03, F-02, F-04 — is writable by me today.
- None of them can be *marked fixed* before step 1, by your own rule, which is
  the correct rule.
