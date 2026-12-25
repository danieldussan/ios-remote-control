# Review: passcode-prompts

## Round 1

`ac2fe558d2cfff44dfb688019538234f8467b7f4` | base `main` | tier **high** | reviewer: **blind**
Lenses: Risk, Resilience, Reliability.

**Verdict: CHANGES_REQUESTED**

Checks: panel 46 tests, check, build ok; `cargo fmt --check`, clippy, `cargo test` pass. Findings 1-4 reproduced through the HTTP routes with a fake iPhone, 5 by mutation.

| # | Severity | Where | Failure | Fix |
|---|---|---|---|---|
| 1 | Blocker | `rust/src/agent/prompt.rs:53-65` | After the passcode changes in iOS, each request types the old PIN again (6 requests, 6 typed). Can lock the owner out. | Owner decides the limit per automatic unlock |
| 2 | Major | `rust/src/agent/prompt.rs:58-59` | `Sent::Lost` answers `completed:true` and logs "ok" when nothing was typed. | Distinct "may or may not have been typed" failure, attempt spent |
| 3 | Major | `rust/src/agent/prompt_api.rs:97-106` | Client disconnects after the PIN is sent: typed, no activity entry, marker left behind. | Run and record in a task that outlives the request |
| 4 | Major | `rust/src/agent/unlock_api.rs:409-441`, `unlock.rs:206-212` | A new PIN saved while an unlock waits gets marked proven without opening anything. | Hold `device.unlocking` in `set` |
| 5 | Major (test) | `rust/src/agent/prompt.rs:55` | Removing the last `steps.check()` leaves every test green. | Test takeover and option off during `pin()` |

Doubts:
1. With a text field focused and no dialog, the PIN lands there and a screenshot shows it. The switch text does not say so.
2. A PIN queued behind a slow command is still typed after a person takes control.
3. No one has tried the real iOS dialog yet.
