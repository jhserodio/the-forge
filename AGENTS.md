# Guide for agents

The Forge is a Rust command-line tool for Linux that installs, controls and monitors local AI models, one at a time on one GPU, and asks for files from the models that only make files. It is not a chat, a coding agent or a terminal manager ([vision](docs/product/vision.md)).

## English

**Write all project-owned content in English, regardless of the language of the request.** This includes identifiers, test names, comments, documentation, examples, fixture descriptions, CLI help, errors, logs, dashboard labels, configuration comments, scripts, workflow names, automation output, agent instructions, generated text, branch descriptions, commits, issues, reviews, pull requests and release notes. Translate intent before writing. Preserve exact user data, proper names, external protocol values and legally required text. Never translate a machine-readable contract silently. Review all changed output for mixed languages before handing it off.

Talk to the person in their own language.

## Before changing

- Read [CONTRIBUTING.md](CONTRIBUTING.md) and the [RFC index](docs/rfcs/README.md). The newest accepted decision wins over older examples and documents.
- A new core concept, a significant architectural change, a foundational dependency, an incompatible command or configuration, licensing and governance need an accepted RFC first, however small the patch. Without one, write the proposal and stop.
- Anything beyond what was asked or approved, and any download, needs approval first.

## While changing

- Make the smallest change that solves the problem, in the style of the code around it.
- Rust 1.89 and edition 2024. Unsafe code is forbidden: keep the lint as it is.
- The license of a new dependency must be compatible with AGPL-3.0-or-later.
- Behaviour comes with tests. They use the simulated machine in `tests/support`, with its own home and services, and never a GPU, a real model or the network.
- Never stop the person's running model, change their configuration in `~/.config/the-forge` or download weights to validate a change.
- Keep secrets and private data out of prompts, tests, logs and history. Vulnerabilities follow [SECURITY.md](SECURITY.md).

## Before handing over

- Run `make check`, `make test` and `make language`. The last one gives hints about mixed languages: look at each. Say what failed, what was skipped and what could not be checked here. `make build` makes the release build.
- Update the documents that the change makes wrong, and `CHANGELOG.md` when users will notice it.
- Branches are `<type>/<issue-id>-<description>`, or `feat/rfc-NNNN-<description>` for an RFC. Commits follow [Conventional Commits](docs/development/commit-conventions.md).
- **Never add a `Signed-off-by` line for a person.** Each contributor signs their own commits. Disclose substantial AI assistance with a `Co-Authored-By:` trailer or in the pull request.
- Never push, merge or approve without being told to. An agent does not approve its own work.

## Skills

Procedures in [.agents/skills](.agents/skills), to read when the task calls for one:

| Skill | When |
| --- | --- |
| [forge-spec-plan](.agents/skills/forge-spec-plan/SKILL.md) | Before a change to lifecycle, storage, monitoring, public behaviour or architecture |
| [forge-performance](.agents/skills/forge-performance/SKILL.md) | A measurable bottleneck, a regression or a claim of speed |
| [forge-review](.agents/skills/forge-review/SKILL.md) | Before handing over a change, or to review one |

A typo or a simple internal fix needs none of them.
