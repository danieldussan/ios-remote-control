# Status: ares-secrets

- [x] Owner answers Q1 to Q3 in plan.md (defaults apply otherwise)
- [x] 01 phone typing
- [x] 02 key store and approvals
- [x] 02b API and MCP tools
- [x] 03 panel UI
- [x] 03b desktop bridge and user docs
- [ ] Integration: `serve --replay` started by the desktop app
- [x] Blind review with security.md (high risk)
- [x] Live check in plan.md (real iPhone, owner present)
- [ ] Windows and macOS compile in the release workflow

## Log

- 2026-12-24: plan written. On d05e65f: panel tests, check and build, rust fmt, clippy and tests, desktop fmt and tests pass.
- 2026-12-24: live check on Linux with a real iPhone over USB. Passed: digits on the lock screen,
  text pasted whole and pasteboard empty after, input not blocked after a text secret on the lock
  screen, deny types nothing, bypass survives a restart. Not tested: cable pulled during a paste,
  locked keyring, no Secret Service, Windows, macOS.
