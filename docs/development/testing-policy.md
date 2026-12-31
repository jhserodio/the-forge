# Testing policy

Behaviour changes come with tests. Tests must not require a GPU or real model files by default; backends and system tools are simulated. Checks against real hardware are run separately and reported in the pull request. Commands and thresholds will be set when the code base exists.

## Continuous integration

| Job | What it checks | Blocks |
| --- | --- | --- |
| `test` | `make check` and `make test` with the stable toolchain | Yes |
| `minimum-rust` | `make test` with the `rust-version` of `Cargo.toml` | Yes |
| `contribution` | `make signoff`: every commit has the sign-off of its author | Yes |
| `contribution` | `make language`: added text that may not be in English | No, it gives hints |

The jobs only read the repository, with no secret, and never run on a contributor's or maintainer's machine.

Actions are pinned by the full commit, with the version beside it. To update one, read its release notes and the difference between the two commits, get the new commit with `gh api repos/OWNER/NAME/commits/TAG --jq .sha`, and change the commit and the version together.

When `make language` is wrong about a line that has to stay as it is, end the line with a comment that has `language-data:` and the reason. When it misses something or complains without cause, correct its lists and add the case to `tests/ci.rs`.
