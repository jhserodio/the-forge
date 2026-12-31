# RFC-0004: Session history

## Metadata
- Status: Planned
- Created: 2026-12-31
- Related: requirements R5, R10; RFC-0003

## Summary

Record each session: model, file digest, arguments, start, ready and end times, outcome, and token totals. `forge history` shows them.

## Decisions

- Append-only JSON lines in `<state>/history.jsonl`. No database.
- A session is one systemd invocation. Its end is written by the service's `ExecStopPost` hook, so crashes are recorded even when no `forge` command is running.
- Outcomes: `running`, `stopped`, `replaced`, `failed-to-start`, `crashed`, `interrupted` (no end was recorded).
- Never store prompts or answers. Hide the value of arguments that look like credentials.

## Tasks

- [ ] Record events from start, stop, switch, sleep and wake.
- [ ] End-of-service hook.
- [ ] `forge history [-n N] [--model ID] [--json]`.
- [ ] Tests: normal stop, switch, crash, failed start, cut file.
