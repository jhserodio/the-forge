# RFC-0013: Model names

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: RFC-0002, RFC-0004, RFC-0006

## Summary

Models have clear names instead of the numbers they had in the benchmark. Each name lives in one place, the configuration.

## Decisions

- Chosen by the founder: `coder` is Qwen4 35B, the main one, and `master` is Qwen3.8 Flash Next. Earlier RFCs call them 04 and 05.
- The name in the API is the same, so commands, the dashboard, the history and OpenCode agree. `alias` is now optional, for an engine that needs a different one.
- `forge models rename MODEL NAME` changes the name in the TOML, keeping comments, and in `default_model`, the pins for `rollback` and the history. Files are stored by SHA-256, so nothing is downloaded or moved.
- A running model has to be stopped first.

## Tasks

- [x] `forge models rename`, with tests.
- [x] New names in the example configuration and the documentation.

## Implementation record

`src/update.rs`, `src/history.rs`, `src/config.rs`, `tests/rename.rs`.

- The history stays append-only: a `renamed` line says that every earlier session of the old name belongs to the new one.
- OpenCode's file is not touched; the command says how to update it.
