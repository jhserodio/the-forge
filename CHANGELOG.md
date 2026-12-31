# Changelog

This project will follow [Semantic Versioning 2.0.0](https://semver.org/).

## Unreleased

- Project foundation: license, governance and contribution documentation.
- `forge init`, `config`, `doctor` and `models list`, with JSON output (RFC-0002).
- `forge start`, `stop`, `sleep`, `wake`, `status` and `logs`; one active model at a time (RFC-0003).
- `forge history`: past sessions with duration, outcome and token totals (RFC-0004).
- `forge models adopt` and `verify`: a store that does not depend on another repository (RFC-0005).
- `forge models install`, `check`, `update` and `rollback` (RFC-0006).
- `forge status` shows what the engine is doing, GPU, memory, swap, CPU, disk and warnings (RFC-0007).
- `forge dashboard`: live terminal screen with keys to operate the models (RFC-0008).
- `forge opencode config` (RFC-0009).
- `kind = "command"`: servers such as ComfyUI take their turn on the GPU, with several pinned files per profile (RFC-0012).
- `forge models install` resumes by itself when the connection is cut.
- `forge models rename`, and the names `coder` and `master` instead of 04 and 05 (RFC-0013).
- `forge` without a command opens the dashboard (RFC-0014).
- `Ctrl+C` in the dashboard asks: close and keep the model running, stop it and close, or cancel (RFC-0015).
- The dashboard has the colours of the icon, and its bars go from blue to red as something runs out (RFC-0016).
- The dashboard shows the version (RFC-0016).
- `forge -C PROMPT -M MODEL`: ask a generator for files, with `-A` for pictures and SVG, options, sprites and JSON (RFC-0017).
- Models have a type: `chat`, `generator` or `orchestrator`. `forge -M MODEL` describes one, or opens an orchestrator (RFC-0017).
- `skills`: where the instructions for each type and each model are (RFC-0017).
- `AGENTS.md` and the skills `forge-spec-plan`, `forge-performance` and `forge-review`, for agents that contribute (RFC-0018).
- The CI checks the sign-off of each commit and the oldest supported Rust, and points out text that may not be in English (RFC-0019).
