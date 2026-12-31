# RFC-0003: Model lifecycle

## Metadata
- Status: In progress
- Created: 2026-12-31
- Related: requirements R3, R4, R8

## Summary

`forge start`, `stop`, `sleep`, `wake`, `status` and `logs` operate one active model. When a model enters, the one that was running leaves.

## Decisions

- One model at a time. An orchestrator (Herdr) or a person decides when to switch; The Forge executes. No unload on idle.
- The engine runs as one transient systemd user service, `the-forge.service`, holding a lock on the GPU lock file for its whole life.
- A switch waits for running requests, then stops the old model. If the new one fails, the old one is started again.

## Tasks

- [ ] Commands, drain, recovery, GPU lock, sleep and wake.
- [ ] Tests against a simulated systemd and engine.
- [ ] Run on real hardware with both configured models.
