# RFC-0009: Herdr and OpenCode integration

## Metadata
- Status: Planned
- Created: 2026-12-31
- Related: RFC-0003, RFC-0007, RFC-0008

## Summary

Herdr organises the terminals and decides which model runs. OpenCode uses the active model through its local endpoint.

## Decisions

- Herdr calls ordinary `forge` commands and reads `--json`. It is the orchestrator; The Forge never decides a switch.
- `forge herdr open` creates a workspace with the dashboard and OpenCode panes, using `herdr workspace create`, `herdr pane split` and `herdr pane run`.
- Inside a Herdr pane (`HERDR_ENV=1`) the dashboard reports its state with `herdr pane report-agent "$HERDR_PANE_ID" --source the-forge --agent the-forge --state idle|working|blocked --seq N` and `release-agent` on exit.
- `forge opencode config` prints a provider entry built from the configured models; `--write` saves it without touching other settings. OpenCode 2 format: `providers.<id>` with `package: "@opencode/ai/providers/openai-compatible"`, `settings.baseURL` and `models.<alias>.limit`.

## Tasks

- [ ] `forge herdr open` and state reports, tested against a simulated `herdr`.
- [ ] `forge opencode config`, checked with the installed OpenCode.
- [ ] Install Herdr. **Download: needs the founder's confirmation.**
