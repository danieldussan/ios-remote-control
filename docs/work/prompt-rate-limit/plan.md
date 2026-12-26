# Passcode prompts: rate limit and approval

Owner (2026-12-26): "implementa el límite por tiempo y el corte al primer fallo, en caso de necesitarlo en los mismos 5 minutos que pida aprobacion desde la App con un timeout de 30 segundos". The agent cannot see whether the PIN was taken, so the owner chose "Tope sin aprobar" instead of the cut.

Rules: 3 free confirmations per rolling 5 min; at most 5 unapproved between automatic unlocks; beyond either, the app asks (30 s), never remembered, never skipped by the secrets bypass.

- [x] rust/src/agent/{prompt,unlock}.rs: record in the `.ok` file, tests first
- [x] rust/src/agent/{approvals,state,prompt_api}.rs: one-off approval, new codes
- [x] rust/src/phone/app.rs: longer timeout
- [x] panel SecretRequest + i18n; docs/mcp.md
- [ ] `cargo test` (rust/), panel checks, blind review (ds-reviewer)
