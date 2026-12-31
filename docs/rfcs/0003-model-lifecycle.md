# RFC-0003: Model lifecycle

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: requirements R3, R4, R8

## Summary

`forge start`, `stop`, `sleep`, `wake`, `status` and `logs` operate one active model. When a model enters, the one that was running leaves.

## Motivation

One consumer GPU holds one large model. Running two at once ends in memory errors or a machine that swaps, and doing the switch by hand is slow and easy to get wrong.

## Goals

- At most one active model, by construction.
- Safe to call from a person, a script or a terminal orchestrator.

## Non-goals

Deciding *when* to switch, running models in parallel, and unloading on idle. An orchestrator such as Herdr decides; The Forge executes.

## Solution

- The engine runs as one transient systemd user service, `the-forge.service`. It survives the terminal. The single name is what prevents two models.
- `forge start B` while A runs: check B's program and file, stop accepting requests on A, wait for the running ones, stop A, start B, wait until B answers under its own alias. If B fails, A is started again and the command exits with an error.
- `stop` and a switch wait up to `drain_timeout_seconds`. If A is still answering, it is left running and the command fails. `--force` interrupts it.
- `forge sleep` frees the GPU and keeps the model and its conversations in RAM, for programs outside The Forge. `forge wake` or `forge start` bring it back.
- The engine holds a lock on `paths.gpu_lock` for its whole life. Other programs that use the same file wait or fail instead of competing for memory.
- `active.json` describes the running model and is only trusted when its systemd invocation id matches. A service The Forge did not record is reported, never claimed.
- `start --dry-run` prints the exact command.

## Security considerations

Engines listen on `127.0.0.1` only. Programs are started with an argument list, never through a shell.

## Alternatives considered

- *One service per model:* needs a separate mechanism to keep them apart.
- *A daemon:* systemd already supervises, logs and cleans up.
- *Stopping A only after B is ready:* both would have to fit in memory.

## Drawbacks

Linux with systemd only. A sleeping model still holds the lock and its RAM.

## Testing strategy

`tests/lifecycle.rs` runs the real binary against a simulated systemd and a simulated engine (`tests/support`): start, switch, drain, forced stop, failed start with recovery, sleep, lock, busy port and unrecorded service.

## Implementation record

Code: `src/unit.rs` (systemd), `src/engine.rs` (HTTP), `src/lifecycle.rs`, `tests/lifecycle.rs`.

Run on 2026-12-31 on an RTX 5070 Ti (16 GB) with Basalt 0.11.0. One run each, so these are indications, not benchmarks:

| Step | Time | GPU memory after |
| --- | ---: | ---: |
| `start 04` (34 GB file) | 21.5 s | 14.3 GB |
| `sleep` | 1.3 s | 2.2 GB (desktop only) |
| `wake` | 0.9 s | 14.3 GB |
| `start 05` from stopped (88 GB file) | 49.7 s | 14.2 GB |
| `stop` | 0.6 s | 2.2 GB |

The real run found a fault the simulation had missed: Basalt answers `200` on `/health` for a moment before it begins to load, so 05 was reported ready after 1.6 s. Readiness now also requires `loaded`, and the simulated engine behaves the same way.

Not exercised on real hardware: a switch during a running request, and recovery after a failed start. Both are covered by simulated tests.
