# ADR-0001: License under AGPL-3.0-or-later

- Status: Accepted
- Date: 2026-12-31
- Decision-makers: founder

## Context

The Forge is meant to be an open source project, and the founder may apply to support programs for open source maintainers that require an OSI-approved license.

## Decision

`AGPL-3.0-or-later`.

## Rationale

It is OSI-approved and keeps modified versions open, including those offered to users over a network.

## Alternatives considered

MIT and Apache-2.0: simpler adoption, no copyleft. They would satisfy the same "OSI-approved" condition, so that condition alone does not require AGPL.

## Consequences

- Some organisations avoid AGPL software.
- Dependencies and copied code must have compatible licenses.
- Relicensing after external contributions needs the contributors' agreement unless a CLA is adopted.

## References

- <https://www.gnu.org/licenses/agpl-3.0.html>
- <https://www.anthropic.com/claude-for-oss-terms>
