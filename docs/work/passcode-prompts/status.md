# Status: passcode prompts

- [ ] 01 spike, code (no iPhone)
- [ ] 01 spike, live (owner present and OK) → `spike.md`
- [ ] Gate: verdict A / B / C, owner's answers to the questions in `plan.md`
- [x] 02 agent
- [x] 03 panel and docs
- [x] Blind review, round 1: CHANGES_REQUESTED (`review.md`)
- [x] 04 review fixes (doubt 2 left open: a queued PIN is still typed after a takeover)
- [ ] Live check below
- [ ] Merge

## Live check: only after the review, owner present, their OK first, no other session using that iPhone
1. Option off: open the WhatsApp link prompt, ask for `complete_passcode`: refused, nothing typed.
2. Option on, no prompt on screen: `no_prompt`, nothing typed, a line in the log.
3. Fake page of the spike open: `no_prompt`, its field stays empty.
4. Real prompt while Face ID is still trying: nothing typed. Then with the number pad: typed once, the prompt closes, WhatsApp goes on. Cancel the linking if it is not wanted.
5. The same over the network.
6. "Tomar control" during the call: the PIN is not typed.
7. Wrong PIN saved on purpose, once: one attempt, `prompt_failed`. Ask again and restart the app: no second one. Close the prompt, save the right PIN.
8. Search logs, `agent.json`, its folder and the AI transcript for the PIN: absent.
