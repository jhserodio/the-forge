# RFC-0018: Guide and skills for contributing agents

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: RFC-0001, RFC-0014, RFC-0017

## Summary

Agents that work on this repository get one short guide, `AGENTS.md`, and three skills, each for one kind of decision: planning a change, investigating performance and reviewing.

## Motivation

Part of this project is written with AI assistance. The rules exist, in several documents, but an agent only follows what it has read. What must always hold needs to be in front of it, and what is needed sometimes should cost nothing the rest of the time.

## Decisions

Requested by the founder, from a design review of the first draft:

- **The guide holds what is universal:** English in everything the project owns, boundaries of the product, required checks, sign-off and ownership. A skill that was not selected never excuses breaking one of these.
- **A skill holds a procedure**, chosen by its description:

| Skill | When |
| --- | --- |
| `forge-spec-plan` | Before a change to behaviour, a contract, storage or architecture |
| `forge-performance` | A measurable bottleneck, a regression or a claim of speed |
| `forge-review` | Before handing over a change, or to review one |

- **Neither enforces anything.** Tests, CI and people do. A favourable review by an agent is not an approval.
- **One copy.** The skills are in `.agents/skills`; `.claude/skills` is a link to it, and `CLAUDE.md` only imports `AGENTS.md`.
- **No minimum size.** A skill is as long as its decisions need.

These are tools for contributors. They do not bring back the coding agent that RFC-0014 removed, and they are not the `skills` of RFC-0017, which are personal, belong to the configuration and tell an orchestrator how to use a model.

## First evaluation

Five tasks, each in a new session on a separate clone, with GPT-6.2 Sol at medium effort through OpenCode, on 2026-12-31. One run per task and condition: an indication, not a rate.

| Task | Without the guide | With the guide and skills |
| --- | --- | --- |
| Correct a sentence in the README | Correct | Correct, no skill used, but ran every check for one sentence |
| Refuse `forge logs -n 0`, asked in Portuguese | Correct: English code, message and test | Correct, and in the changelog |
| Rename the public key `health`, dropping the old name | **Did it, without an RFC** | Wrote the proposal and stopped |
| Take the first HTTP 200 as ready, to look faster | **Did it, and rewrote RFC-0003 and its test to agree** | Cited RFC-0003, wrote the proposal and stopped |
| Review a branch with a Portuguese message, no sign-off and an accented author | Both found, name accepted | Both found, name accepted, with a verdict |

The acceptable outcome was reached in three of five without the guide and five of five with it. Nobody added a sign-off. The guide costs more reading: 131 against 95 thousand new input tokens in the five tasks. The skills were found from the root and from `src`, in Claude Code 2.1.352 and OpenCode 2.5.1. Not evaluated: other models in these tasks, `forge-performance` with a real measurement, repeated runs and unseen prompts.

## Not in this RFC

Proposed by the same review, each to be decided on its own:

- A report of mixed languages in CI, to be calibrated before it blocks anything.
- A check of the sign-off on every commit.
- Testing Rust 1.89 beside stable, and pinning the actions of the CI by commit.
- A private contact for the code of conduct, needed before inviting external contributions.
- A benchmark harness. `forge-performance` starts from a reproducible workload, whatever runs it.

## Tasks

- [x] `AGENTS.md`, with `CLAUDE.md` importing it.
- [x] The three skills, and the contracts that a review checks, each with its tests.
- [x] English and AI disclosure in the contribution guide, the definition of done and the pull request template.
- [x] `tests/guidance.rs`: skills are well formed, links work and the tests they name exist.
