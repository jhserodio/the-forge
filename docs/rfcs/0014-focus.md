# RFC-0014: Focus: install, control and monitor

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: RFC-0008; withdraws RFC-0011 and the Herdr part of RFC-0009

## Summary

The Forge installs, controls and monitors local AI models. What does not serve that leaves the project.

## Decisions

- Requested by the founder: remove voice control and everything about Herdr.
- **Voice** worked in the tests, but the founder tried it and did not like using it.
- **Herdr** arranges terminals; what runs in them talks to the models. It can run any `forge` command like every other terminal, so it needs nothing special here.
- `forge` without a command opens the dashboard. Models run as a system service, so it can be opened and closed from any terminal at any time. Outside a terminal it prints the help and fails, so that a script does not hang.

## Tasks

- [x] Remove `forge voice`, `forge herdr`, the `[voice]` configuration and the dashboard's reports to Herdr.
- [x] `forge` alone opens the dashboard, with a test in a real pseudo-terminal.

## Implementation record

- The removed code is in the git history: voice in `29ca423`, Herdr in `c710364`.
- A configuration that still has a `[voice]` section is refused with the name of the section; remove it.
