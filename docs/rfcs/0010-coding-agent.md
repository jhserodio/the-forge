# RFC-0010: Coding agent on the active model

## Metadata
- Status: Withdrawn by [RFC-0014](0014-focus.md)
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

- [x] Move `agent-core` and the operator commands with their tests.
- [x] Engine client for chat completions, with tests.
- [x] Update vision, README and requirements.
- [x] Prepare the removal from the benchmark repository on a branch there.

## Implementation record

`crates/forge-agent` (moved from commit `ebb2c46` of the benchmark repository, same author), `src/agent.rs`, `tests/agent.rs`.

- Commands: `ask`, `review`, `edit`, `preview`, `apply`, `context`, `ingest`, `serve` and `health`, all under `forge agent`.
- The active model is looked up for every question, so a running `serve` follows a switch.
- `--ollama TAG` works only while no model is active, because Ollama would use the same GPU.
- Kept as they were, so existing editors, proposals and indexes keep working: HTTP API and port 8765, token in `~/.config/qwen-codeagent/token`, state in `~/.local/state/selfhosted-qwen-codeagent`, Qdrant collection `code_chunks_node_v1`, proposal format v1, and the `AGENT_*`, `OLLAMA_URL`, `QDRANT_*` and `EMBEDDING_MODEL` variables.
- `ring`, `chrono`, `libc` and `dotenvy` were replaced by libraries already in use or left out. The agent no longer reads a `.env` file.
- Verified on 2026-12-31 with model 04 on the GPU, embeddings on the CPU and a temporary collection: 89 chunks indexed in 6.5 s, an answer citing files and lines in 3.1 s, and a two-line rename proposed correctly in 3.5 s.
- The removal from the benchmark repository is on its branch `chore/move-agent-to-the-forge`, not merged: the founder has local changes in the same `Makefile`.
