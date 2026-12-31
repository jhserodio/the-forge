# RFCs

Proposals for substantial changes, and the record of what was done. Copy [TEMPLATE.md](TEMPLATE.md) to `NNNN-title.md`.

## Status

| RFC | Title | Status |
| --- | --- | --- |
| [0001](0001-project-governance-and-contribution-process.md) | Project governance and contribution process | Accepted |
| [0002](0002-cli-and-configuration.md) | Command-line tool and TOML configuration | Implemented |
| [0003](0003-model-lifecycle.md) | Model lifecycle | Implemented |
| [0004](0004-session-history.md) | Session history | Implemented |
| [0005](0005-independent-storage.md) | Storage and GPU lock independent of the benchmark repository | Implemented |
| [0006](0006-model-updates.md) | Model updates and rollback | Implemented |
| [0007](0007-monitoring.md) | Health and hardware monitoring | Implemented |
| [0008](0008-dashboard.md) | Terminal dashboard | Implemented |
| [0009](0009-herdr-and-opencode.md) | OpenCode integration; the Herdr part was withdrawn | Implemented |
| [0010](0010-coding-agent.md) | Coding agent on the active model | Withdrawn |
| [0011](0011-voice-control.md) | Voice control: "Forge on Fire" | Withdrawn |
| [0012](0012-art-and-audio.md) | Art and audio services | Partial |
| [0013](0013-model-names.md) | Model names | Implemented |
| [0014](0014-focus.md) | Focus: install, control and monitor | Implemented |
| [0015](0015-leaving-the-dashboard.md) | Leaving the dashboard, and the front page | Implemented |
| [0016](0016-colours.md) | The colours of the icon | Implemented |
| [0017](0017-create.md) | Create from the command line, and types of model | Implemented |
| [0018](0018-agent-skills.md) | Guide and skills for contributing agents | Implemented |
| [0019](0019-ci-checks.md) | Checks of contributions in the CI | Implemented; first run with Rust 1.89 pending |

`Planned`: scope approved, no code. `In progress`: work on a branch. `Implemented`: code and tests are on `main`. `Partial`: on `main` with open tasks, listed in the RFC. `Withdrawn`: built and removed; the code is in the git history.

## Resuming the work

1. Take the first RFC that is `Planned`, `In progress` or `Partial`. Its *Decisions* are settled; its unchecked *Tasks* are what is left.
2. Look for its branch, `feat/rfc-NNNN-…`; otherwise create one from `main`.
3. Implement with automated tests. `make check` and `make test` must pass.
4. Update the RFC (tasks, *Implementation record*), this table and the changelog, then squash merge.

Suggestions outside an RFC, and any download, need the founder's approval first.

## Lifecycle of a proposal

`Draft` → `Discussion` → `Final Review` → `Accepted`, `Deferred` or `Rejected`. RFCs 0002 to 0019 were requested and accepted directly by the founder on 2026-12-31, during the solo-maintainer phase.
