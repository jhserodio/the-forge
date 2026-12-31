# RFC-0012: Art and audio services

## Metadata
- Status: Planned
- Created: 2026-12-31
- Related: requirement R7; RFC-0003, RFC-0006

## Summary

The Forge operates any local server that uses the GPU, starting with ComfyUI for images, 3D and audio, under the same rule: one enters, the other leaves.

## Decisions

- Approved by the founder: manage and install.
- A new backend kind, `command`, takes a program, arguments, working directory and a health path. It has no drain, sleep or token metrics; those commands say so.
- A model entry may list several files instead of one, each pinned by revision and SHA-256, with a destination inside the service's directory.
- First pack: FLUX.2 klein 4B (images), TripoSR (3D) and Kokoro (voice), about 14 GB.

## Tasks

- [ ] `command` backend and multi-file models, with tests.
- [ ] Install ComfyUI in its own Python environment. **Download: needs the founder's confirmation.**
- [ ] Install the first pack. **Download: needs the founder's confirmation.**
- [ ] Switch between a language model and ComfyUI on real hardware.
