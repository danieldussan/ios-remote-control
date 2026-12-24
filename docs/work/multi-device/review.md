# Blind review of 6cce795: changes requested (3 major)

## Fix
1. `config.rs` `Config::load` via `phones.rs`: with `agent.json` missing, broken or unreadable, the MCP falls back to one `default` iPhone and acts on the first one cabled, under the wrong lock. Give the MCP a load that errors (only a valid 1.x file or a file that never existed means `default`); refuse an id the app does not list.
2. `agent/secret_api.rs` `typed`: types without the iPhone's lock (a 1.x MCP can type into what another AI is doing). A 2.0 MCP says it holds the lock; for any other caller the agent takes it or answers `ai_busy`.
3. `turn/person.rs`: the person's 5 s lock expires while a finger or key is still held. Do not start the 5 s while a contact or key is down; clear it when the viewer disconnects or after a cap. Update contracts §5.

## Decided on the doubts
- Going back to 1.x and forward: never overwrite an existing `agent.v1.json`.
- A migrated 1.x entry in `usb` mode takes whichever iPhone is cabled, as 1.x did (spec criterion 1).
- "Take control" while a secret waits for approval withdraws the request and takes the iPhone.
