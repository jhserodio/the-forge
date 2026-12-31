# Contributing

The Forge is in early development. The process is described in full in [the contribution process](docs/governance/contribution-process.md); this page is the short path.

1. Open an issue describing the problem, the expected outcome and the acceptance criteria.
2. Substantial changes need an accepted [RFC](docs/rfcs/README.md) first.
3. Fork or create a short-lived branch: `<type>/<issue-id>-<description>`.
4. Write [Conventional Commits](docs/development/commit-conventions.md) and add your sign-off with `git commit -s`.
5. Run `make check`, `make test`, `make signoff` and `make language`, which the CI runs too. The last one only gives hints.
6. Open a pull request. It is squash merged after [review](docs/development/code-review.md) and passing checks.

Everything the project owns is in English: code, tests, messages, documentation, commits and pull requests. [AGENTS.md](AGENTS.md#english) has the complete rule, for people and agents. AI assistance is allowed under the [AI contribution policy](docs/governance/ai-contribution-policy.md); agents follow [AGENTS.md](AGENTS.md). Report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).

## Contribution rights

Contributions are accepted under `AGPL-3.0-or-later`, certified with the [Developer Certificate of Origin 1.1](https://developercertificate.org/). Every commit must carry a `Signed-off-by` line (`git commit -s`). No Contributor License Agreement is required.
