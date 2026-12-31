# RFC-0007: Health and hardware monitoring

## Metadata
- Status: Planned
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

- [ ] Snapshot module and `forge status [--json]`.
- [ ] Tests with recorded real metrics and with missing sources.
