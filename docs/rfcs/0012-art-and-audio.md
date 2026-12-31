# RFC-0012: Art and audio services

## Metadata
- Status: Partial
- Created: 2026-12-31
- Related: requirement R7; RFC-0003, RFC-0006

## Summary

The Forge operates any local server that uses the GPU, starting with ComfyUI for images, 3D and audio, under the same rule: one enters, the other leaves.

## Decisions

- Approved by the founder: manage and install.
- A new backend kind, `command`, takes a program, arguments, working directory and a health path. It has no sleep or token metrics; those commands say so. It may tell The Forge how to see that a job is running.
- A model entry may list several files instead of one, each pinned by revision and SHA-256, with a destination inside the service's directory.
- First pack: FLUX.2 klein 4B (images), TripoSR (3D) and Kokoro (voice), about 14 GB.

## Tasks

- [x] `command` backend and multi-file models, with tests.
- [x] Install ComfyUI in its own Python environment. Done by the founder.
- [x] Install the image model. Done by the founder.
- [ ] Choose and install the 3D and voice models. **Needs the founder's decision, see below.**
- [x] Switch between a language model and ComfyUI on real hardware.

## Implementation record

`src/config.rs`, `src/engine.rs`, `src/lifecycle.rs`, `config/comfyui.example.toml`, `tests/server.rs`.

- `kind = "command"` with `args` (`{port}` is replaced), `directory`, `health` and an optional `busy`: a path and a JSON pointer that exists while a job runs. Without `--force`, a stop or a switch waits for the job, as it does for language models. This was added to the original decision, because a voice command could otherwise throw a long job away.
- `[[models.ID.files]]` lists any number of files, each with its place inside the server's directory. `forge models install`, `adopt`, `check`, `verify` and `list` handle all of them. `update` and `rollback` refuse, because a new file would replace the old one instead of standing beside it.
- The history records the SHA-256 of every file. The JSON output of `forge models list` and `install` now has a list of files.
- A server that is not a language model is left out of the OpenCode configuration, and `forge agent` refuses to ask it.
- Tested with ComfyUI 0.50.0, PyTorch 2.16.0 (CUDA 13.2) and FLUX.2 klein 4B, whose three files match their published SHA-256.
- Verified on 2026-12-31 on the GPU: model 04 to ComfyUI in 10 s; first 1024 x 1024 image in 12.2 s and the next in 2 s; a switch back to 04 requested during a 17 s job waited for it, the job succeeded, and 04 was ready 22 s later.

## Open: 3D and voice

ComfyUI 0.50.0 has no nodes for TripoSR or Kokoro. Using them there means installing extensions from third parties, which run with the user's permissions.

- **3D:** proposal, TRELLIS.2 instead of TripoSR. ComfyUI supports it directly, and it makes a mesh with textures. `Comfy-Org/TRELLIS.2` is marked MIT; the files needed are about 8.5 GB.
- **Voice:** Kokoro is small enough to run on the CPU, so it does not have to take a turn on the GPU or go through ComfyUI. How it should be used is still to be decided.
