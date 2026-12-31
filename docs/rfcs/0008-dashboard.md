# RFC-0008: Terminal dashboard

## Metadata
- Status: Planned
- Created: 2026-12-31
- Related: requirement R6; RFC-0007

## Summary

`forge dashboard`: a full-screen terminal view of the active model and the machine, with keys to operate it. Inspired by the Monitor page of Project Maya; no code is copied from it.

## Decisions

- Panels: active model and state; decode and prefill speed with a one-minute chart; context use; GPU, VRAM by part, RAM, swap, CPU and disk; recent requests; model list; warnings.
- Keys: arrows choose a model, `Enter` starts it, `x` stops, `z` sleeps, `w` wakes, `l` shows the log, `q` quits. Quitting never stops the model.
- Operations run as separate `forge` commands, so the screen stays live during a load.
- Built with `ratatui`, whose test backend allows checking the drawn screen.

## Tasks

- [ ] Drawing, input and background operations.
- [ ] Tests of the drawn screen: idle, active, loading, small terminal; key handling.
