# 04: fix review round 1

Read `../review.md` (findings 1-5) and this file. TDD: see each new test fail first.

## Owner decisions (2026-12-25)
1. **Limit: at most 3 prompt confirmations per automatic unlock that opened the iPhone with the PIN.** Spend the attempt durably *before* typing (count it even if the send is lost); if it cannot be persisted, type nothing. The fourth request types nothing and fails with a clear code and message ("lock the iPhone and let it unlock again"). Only a real unlock with the PIN restores the 3; saving the PIN again leaves it unproven.
2. **Switch text:** add in es, en and pt that if there is no dialog on screen but a text field is active, the PIN is written there and the AI can see it in a screenshot.

## Fix
- Finding 1: the limit above.
- Finding 2: `Sent::Lost` is its own failure ("the PIN may or may not have been typed, do not repeat, check with a screenshot"), logged with that code, never "ok".
- Finding 3: the typing and its activity entry finish even if the client disconnects; no marker left behind without an entry.
- Finding 4: `set` holds `device.unlocking` from deleting the proof until the PIN is stored and the marker cleared.
- Finding 5: tests for takeover and option turned off while `pin()` runs; removing the last check before typing must fail a test.
- Doubt 2: if cheap and contained, do not type a queued PIN after a person has taken control; if it needs changes to the input loop beyond that, leave it and say so.

Keep automatic unlock behaving as before. Update `docs/mcp.md`, the tool description (and its golden), READMEs, `../contracts.md` and `../status.md` to match.

## Check and commit
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` in `rust/`; `bun test`, `bun run check`, `bun run build` in `panel/`; `node rust/web/activity.check.js`, `node rust/web/i18n.check.js`. Run `/verify quick` before committing. One commit (`fix: ...`), include `review.md` and this file. No push. Never touch a real iPhone, the installed app or ports 8765/8766.
