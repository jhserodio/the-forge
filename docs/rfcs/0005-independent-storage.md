# RFC-0005: Storage and GPU lock independent of the benchmark repository

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: requirements R4, R8, R9; RFC-0003

## Summary

Model files, the GPU lock and the auxiliary services stop depending on the benchmark repository where they were born.

## Problem

The weights (about 122 GB) and the lock live in that repository's `.cache`. Cleaning it would delete the models. Its Ollama and Qdrant containers listen on every network interface.

## Decisions

- `forge models adopt ID FILE` checks size and SHA-256, then hard-links the file into The Forge's store. On the same filesystem this takes no extra space, and removing either copy keeps the other. A different filesystem needs `--copy`.
- The shared lock is `~/.local/state/the-forge/gpu.lock`. The benchmark runner uses the same file, so a benchmark and a model never compete for the GPU.
- Ollama and Qdrant are published on `127.0.0.1` only. Approved by the founder.

## Tasks

- [x] `forge models adopt`, with tests for a wrong file, repetition and another filesystem.
- [x] Benchmark repository: use the shared lock; publish both services on loopback.
- [x] Adopt both installed models and verify them.

## Implementation record

`src/store.rs`, `forge models adopt` and `forge models verify`, `tests/store.rs`.

- Both installed models were adopted on 2026-12-31 after a complete SHA-256 check (122 GB in about one minute, both at once). Free disk space did not change.
- Benchmark repository, commit `8322ff8` on its branch `feature/update-config-basalt` (local, not pushed): the runner locks `~/.local/state/the-forge/gpu.lock`, and Ollama and Qdrant are published on loopback. The containers were recreated with the same images and volumes; models and collections were checked afterwards.
- The files are shared by both places through hard links. Neither project may edit a model file in place; both only replace whole files.
