# Contribution process

Established by [RFC-0001](../rfcs/0001-project-governance-and-contribution-process.md).

## Workflow

Idea → issue → triage → (RFC and ADR if substantial) → branch → implementation and tests → pull request → checks and review → squash merge → release.

## Issue types

`feature`, `bug`, `enhancement`, `architecture`, `refactor`, `performance`, `documentation`, `security`, `testing`, `infrastructure`, `research`.

## Issue states

`Submitted` → `Triage` → `Discussion` → `Approved` → `Ready` → `In Progress` → `In Review` → `Done`. Also `Rejected`, `Deferred`, `Blocked` and `Duplicate`.

## Area labels

| Label | Area |
| --- | --- |
| `area:lifecycle` | Starting, stopping and switching models. |
| `area:history` | Session records. |
| `area:monitoring` | Health and hardware monitoring. |
| `area:backends` | Inference engine adapters. |
| `area:cli` | Commands and terminal interface. |
| `area:config` | Configuration files. |
| `area:security` | Security. |
| `area:documentation` | Documentation. |

## When an RFC is required

Not for routine fixes, documentation corrections or small internal refactors. Required for a new core concept, a significant architectural change, a foundational technology or structural dependency, an incompatible change to commands or configuration, or a change to licensing or governance.
