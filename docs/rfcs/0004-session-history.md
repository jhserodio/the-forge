# RFC-0004: Session history

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: requirements R5, R10; RFC-0003

## Summary

Record each session: model, file digest, arguments, start, ready and end times, outcome, and token totals. `forge history` shows them.

## Decisions

- Append-only JSON lines in `<state>/history.jsonl`. No database.
- A session is one run of the service. Its end is written by the service's `ExecStopPost` hook, so crashes are recorded even when no `forge` command is running.
- Outcomes: `running`, `stopped`, `replaced`, `failed-to-start`, `crashed`, `interrupted` (no end was recorded).
- Never store prompts or answers. Hide the value of arguments that look like credentials.

## Tasks

- [x] Record events from start, stop, switch, sleep and wake.
- [x] End-of-service hook.
- [x] `forge history [-n N] [--model ID] [--json]`.
- [x] Tests: normal stop, switch, crash, failed start, cut file.

## Implementation record

`src/history.rs`, the hidden command `forge record-end`, `tests/history.rs`.

- The Forge generates the session id instead of using systemd's invocation id, and writes the start before the service exists. An engine that fails at once would otherwise end before its start was recorded.
- A stop made directly through systemd counts as `stopped`.
- If the history cannot be written, the command warns and the model still runs.
- Verified on 2026-12-31 with the real systemd and a simulated engine: crash, normal stop, stop through `systemctl`, and a path with spaces and `%`. The first merge (049f25a) stated this before it was true: the hook wrote to a wrong directory when the path had a `%`. Fixed right after, with a test.
