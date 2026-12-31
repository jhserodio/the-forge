# RFC-0014: Focus: install, control and monitor

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: RFC-0008; withdraws RFC-0010, RFC-0011 and the Herdr part of RFC-0009

## Summary

The Forge installs, controls and monitors local AI models. What does not serve that leaves the project.

## Decisions

- Requested by the founder: remove voice control, everything about Herdr, and the coding agent.
- **Voice** worked in the tests, but the founder tried it and did not like using it.
- **Herdr** arranges terminals; what runs in them talks to the models. It can run any `forge` command like every other terminal, so it needs nothing special here.
- **The coding agent** was a third of the code. Tools such as OpenCode do the same with the active model, and the original agent is still in the benchmark repository.
- `forge` without a command opens the dashboard. Models run as a system service, so it can be opened and closed from any terminal at any time. Outside a terminal it prints the help and fails, so that a script does not hang.

## Tasks

- [x] Remove `forge voice`, `forge herdr`, the `[voice]` configuration and the dashboard's reports to Herdr.
- [x] Remove `forge agent` and its crate; the project is a single package again.
- [x] `forge` alone opens the dashboard, with a test in a real pseudo-terminal.

## Implementation record

- The removed code is in the git history: the agent in "add the coding agent on the active model", voice in "control The Forge by voice", Herdr in "open Herdr panes and configure OpenCode".
- A configuration that still has a `[voice]` section is refused with the name of the section; remove it.
