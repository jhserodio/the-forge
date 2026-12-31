# RFC-0007: Health and hardware monitoring

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: requirement R6; RFC-0003

## Summary

One snapshot of what is running and what it uses. `forge status` prints it; the dashboard and other programs read the same data as JSON.

## Decisions

- Only the active model is monitored.
- Sources: systemd for the service, the engine's `/metrics` for its state, `nvidia-smi` for the GPU, `/proc` for CPU, memory and swap, the filesystem for free space.
- Basalt's `/metrics` gives `live.state` (`generating`, `reading`, `loading`, `idle`, `asleep`, `unloaded`), `live.tok_s`, `live.slots`, `live.kv`, `requests[]` (counts and speeds, no text), `totals`, `best`, `hardware.gpus[].vram_parts` and `hardware.ram_parts`.
- A missing source leaves its fields empty; it never fails the snapshot.
- Warnings: high GPU temperature, swap in use, little memory or disk left.

## Tasks

- [x] Snapshot module and `forge status [--json]`.
- [x] Tests with recorded real metrics and with missing sources.

## Implementation record

`src/monitor.rs`, `forge status`, `tests/monitor.rs`, and `tests/support/basalt-metrics.json`, recorded from a real Basalt 0.11.0.

- `forge status --json` changed shape: the model's own fields are under `active` and the hardware under `machine`.
- Each source fails alone. Without `nvidia-smi` or `/metrics`, the rest is still shown.
- Verified on 2026-12-31 with model 04 on the GPU: loading progress, writing speed and context during a request, totals after it, and the idle machine after `forge stop`.
- Request text is never read. Only counts and speeds are kept.
