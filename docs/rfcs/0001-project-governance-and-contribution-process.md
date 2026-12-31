# RFC-0001: Project governance and contribution process

## Metadata
- Authors: founder, drafted with AI assistance
- Status: Accepted (founding bootstrap, no issue)
- Created: 2026-12-31

## Summary

The Forge adopts founder-led governance, issue-driven development, RFCs for substantial changes, ADRs for architectural decisions, trunk-based development, Conventional Commits, reviewed pull requests with squash merge, Semantic Versioning and English as the official language.

## Motivation

Set the rules before writing application code, in proportion to a project with one maintainer.

## Solution

The adopted rules live in [GOVERNANCE.md](../../GOVERNANCE.md), [docs/governance](../governance/) and [docs/development](../development/).

## Contribution rights

Contributions are certified with the Developer Certificate of Origin 1.1 (`git commit -s`); no CLA is used. A DCO grants no relicensing rights, so changing the license later needs the contributors' agreement. Decided by the founder on 2026-12-31.

## Bootstrap exception

As the founding process, this RFC was approved directly by the founder without a prior issue or review period. The initial commit goes straight to `main`.

## Open questions

- Private channel for security and conduct reports.
- RFC review periods and maintainer delegation procedures.
- CI tooling, test thresholds and release tooling.
