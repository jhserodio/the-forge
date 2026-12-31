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
- `forge herdr open`, dashboard reports to Herdr, and `forge opencode config` (RFC-0009).
- `forge agent`: ask, review and propose changes with the active model (RFC-0010).
- `forge voice`: operate The Forge by saying "Forge on Fire" and a command (RFC-0011).
- `kind = "command"`: servers such as ComfyUI take their turn on the GPU, with several pinned files per profile (RFC-0012).
- `forge models install` resumes by itself when the connection is cut.
- `forge models rename`, and the names `coder` and `master` instead of 04 and 05 (RFC-0013).
