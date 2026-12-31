# RFC-0008: Terminal dashboard

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: requirement R6; RFC-0007

## Summary

`forge dashboard`: a full-screen terminal view of the active model and the machine, with keys to operate it. Inspired by the Monitor page of Project Maya; no code is copied from it.

## Decisions

- Panels: active model and state; decode and prefill speed with a one-minute chart; context use; GPU, VRAM by part, RAM, swap, CPU and disk; recent requests; model list; warnings.
- Keys: arrows choose a model, `Enter` starts it, `x` stops, `z` sleeps, `w` wakes, `l` shows the log, `q` quits. Quitting never stops the model. `Ctrl+C` asks first (RFC-0015).
- Operations run as separate `forge` commands, so the screen stays live during a load.
- Built with `ratatui`, whose test backend allows checking the drawn screen.

## Tasks

- [x] Drawing, input and background operations.
- [x] Tests of the drawn screen: idle, active, loading, small terminal; key handling.

## Implementation record

`src/dashboard.rs`, `forge dashboard`, `tests/dashboard.rs`.

- Data is collected in the background about once a second; keys and drawing never wait for it.
- Closing the terminal does not interrupt an operation in progress. The dashboard accepts one at a time.
- Drawn-screen tests cover active, idle, loading, failure, the log and sizes from 1 × 1 up. One test runs the program in a real pseudo-terminal, starts a model with the keyboard, leaves, and checks that the model is still there.
- Verified on 2026-12-31 with model 04 on the GPU: start with progress, writing speed, log, sleep, stop, quit.
- On a machine with 60 GiB of RAM, putting model 04 to sleep moved about 2.4 GiB of memory to swap. The dashboard shows this as a warning.
