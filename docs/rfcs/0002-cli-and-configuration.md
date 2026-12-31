# RFC-0002: Command-line tool and TOML configuration

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: [ADR-0002](../adrs/0002-rust-and-toml.md); requirements R1, R2

## Summary

`forge` is a single Rust binary. One TOML file says which inference engines (*backends*) exist and which *models* they can run.

## Motivation

A prototype proved the idea but mixed one machine's paths into the program and had one hard-coded engine. The project needs a base that other people can configure and that other programs can call.

## Solution

- `forge init` writes a commented example to `~/.config/the-forge/forge.toml` and never replaces an existing file. `--config` or `FORGE_CONFIG` select another one.
- `[backends.<id>]` holds the program, port and startup timeout. `[models.<id>]` names its backend, API alias and engine arguments; `[models.<id>.source]` pins repository, commit, file, size and SHA-256.
- Unknown keys are errors, so a typo is reported instead of ignored. Flags The Forge sets itself (`--host`, `--port`, `--alias`, `--health-loading`) are refused in `args`.
- `forge config check` validates without side effects. `forge doctor` checks programs, model files, GPU and the systemd user session, one line each.
- `--json` works on every command that prints a result. Failures print `{"error": ...}` and exit with status 1, so scripts and terminal orchestrators can rely on it.
- Files follow the XDG directories: data in `~/.local/share/the-forge`, state in `~/.local/state/the-forge`.

## Security considerations

Model ids, aliases, repositories and file names are restricted to safe characters because they become paths, URLs and arguments. No shell is involved.

## Alternatives considered

- *One file per model:* more files to keep in step for little gain at this size.
- *Keeping the prototype's code:* its checks were reused; its layout was not.

## Testing strategy

`tests/support` creates an isolated machine for each test: its own home, XDG directories and simulated programs in `PATH`. No test needs a GPU, a network or a model file. CI runs format, lint and tests on every push.

## Implementation record

`src/config.rs`, `src/paths.rs`, `src/doctor.rs`, `src/main.rs`, `tests/cli.rs`, `.github/workflows/ci.yml`. The workflow has not run yet because the repository has no remote.
