# RFC-0010: Coding agent on the active model

## Metadata
- Status: Planned
- Created: 2026-12-31
- Related: RFC-0003, RFC-0005

## Summary

The local coding agent moves from the benchmark repository to The Forge and talks to the active model instead of Ollama.

## Decisions

- Approved by the founder: the agent becomes part of The Forge. This widens the original scope, and the vision is updated with this RFC.
- It is a separate crate, `crates/forge-agent`, with commands under `forge agent`. The model manager does not depend on it.
- Chat uses the active model through `/v1/chat/completions`. Ollama stays selectable.
- Embeddings still come from Ollama, on the CPU, so they never compete for the GPU. Basalt has no embeddings route.
- Proposals are still applied only after a person confirms them.

## Tasks

- [ ] Move `agent-core` and the operator commands with their tests.
- [ ] Engine client for chat completions, with tests.
- [ ] Update vision, README and requirements.
- [ ] Prepare the removal from the benchmark repository on a branch there.
