# RFC-0009: Herdr and OpenCode integration

## Metadata
- Status: Partly withdrawn. The Herdr part was removed by [RFC-0014](0014-focus.md); OpenCode stays.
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

- [x] `forge herdr open` and state reports, tested against a simulated `herdr`.
- [x] `forge opencode config`, checked with the installed OpenCode.
- [x] Install Herdr. **Download: needs the founder's confirmation.**

## Implementation record

`src/herdr.rs`, `src/opencode.rs`, `forge herdr open`, `forge opencode config [--write]`, `tests/integrations.rs`.

- OpenCode merges `opencode.json` with `opencode.jsonc`. The Forge writes only its own entries in the plain file, so a file with comments is never rewritten. It does not change OpenCode's default model.
- OpenCode lists every configured model, but only the active one answers. Switching is Herdr's or the user's decision.
- The dashboard sends a report only when the state changes, and frees the pane on exit.
- Verified on 2026-12-31 with OpenCode 2.5.1 in an isolated home and model 04 on the GPU: it listed both models, read a file with its tool and answered correctly.
- The founder installed Herdr 0.9.5 (SHA-256 `14d9e8bc8b4a9e0118d77c32266f76d461f09b40342eb23752960bd89f59929d`, same as the release). Verified on 2026-12-31 in a separate session: `forge herdr open` made both panes; starting model 04 from one pane showed the dashboard's pane as `idle`, `working` and `done`; leaving the dashboard freed the pane.
