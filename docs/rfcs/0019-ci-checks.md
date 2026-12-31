# RFC-0019: Checks of contributions in the CI

## Metadata
- Status: Implemented; first run with Rust 1.89 pending
- Created: 2026-12-31
- Related: RFC-0001, RFC-0018

## Summary

The CI also checks the sign-off of every commit and the oldest supported Rust, points out text that may not be in English, and uses actions pinned by commit.

## Motivation

These rules existed only on paper. A missing sign-off is easy to overlook in a review, `rust-version` was a promise that nothing tested, and the tag of an action can be moved to other code.

## Decisions

Requested by the founder, from the list that RFC-0018 left open:

- **Sign-off, blocking.** Every commit that is not a merge needs a `Signed-off-by` with the address of its author. A commit that GitHub itself made, such as a squash, may have any sign-off, since GitHub can replace the address. Only the commits of the push or pull request are read; if their base is gone, all of them are.
- **Language, hints only.** `ci/language.py` looks for common Portuguese and Spanish words in added lines, commit messages and the text of the pull request. It never fails the job. It uses only the Python standard library and sends nothing anywhere.
- **Oldest Rust, blocking.** A job runs the tests with the `rust-version` read from `Cargo.toml`, so that there is one place to change.
- **Pinned actions.** Each action has its full commit, with the version in a comment. A test refuses a tag.
- **The same commands work locally:** `make signoff` and `make language`, compared with `origin/main` or with `BASE`.

The jobs have read permission, keep no credential and use no secret, because they run the code of whoever opened the pull request.

## Calibration of the language hints

Measured on 2026-12-31. The words were chosen by looking at the translations of nine GNU programs, and measured on those of eleven others, such as Git and systemd:

| Text | Pointed out |
| --- | --- |
| Portuguese messages of 5 words or more | 87% (6906 of 7915) |
| Portuguese messages of 2 to 4 words | 58% (2255 of 3886) |
| Spanish messages of 5 words or more | 79% (6823 of 8637) |
| Spanish messages of 2 to 4 words | 42% (1596 of 3761) |
| The same messages in English | 0 of 24199 |
| English documents of Rust packages | 1 of 85202 lines |
| Source code of Rust packages, 3000 files | 2 of 1277584 lines |

It misses short messages, single words and every other language. That is why it gives hints, and a clean result does not replace reading. Before it blocks anything, it needs a period of use in real pull requests and a decision of its own.

## Not in this RFC

- Requiring these jobs before a merge. That is a setting of the repository on GitHub, for the founder.
- Automatic updates of the pinned actions.
- A private contact for the code of conduct.

## Tasks

- [x] `ci/signoff.sh` and `ci/language.py`, with tests in `tests/ci.rs`.
- [x] Jobs `minimum-rust` and `contribution`, and pinned actions.
- [ ] First run of `minimum-rust`: so far, only the lint `clippy::incompatible_msrv` and the versions that the dependencies declare say that 1.89 is enough.
- [x] Calibration.
- [x] Contribution guide, testing policy and `AGENTS.md`.
