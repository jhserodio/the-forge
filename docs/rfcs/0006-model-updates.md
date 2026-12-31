# RFC-0006: Model updates and rollback

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: requirement R9; RFC-0005

## Summary

Install a pinned model, see whether its repository has a newer file, move to it, and go back.

## Decisions

- `forge models install ID` downloads the pinned file with resume, checks size and SHA-256, and only then makes it available.
- `forge models check [ID]` compares the pin with the newest commit through the Hugging Face API. It changes nothing.
- `forge models update ID` installs the newer file next to the old one, then rewrites the pin in the TOML, keeping comments. It checks free disk space first and asks before downloading unless `--yes` is given.
- `forge models rollback ID` restores the previous pin. Old files are kept.
- The running model is never changed; the new file is used at the next start.

## Tasks

- [x] `install`, `check`, `update`, `rollback`.
- [x] Tests with a simulated download program: resume, corrupt file, no update, update and rollback, little disk space.

## Implementation record

`src/update.rs`, `forge models install`, `check`, `update` and `rollback`, `tests/update.rs`.

- A new commit in the repository only counts as an update when the file's SHA-256 changes.
- The previous pins are kept in `<state>/pins/<id>.json`. The TOML is checked before it is saved, so an update cannot leave a configuration The Forge would refuse.
- A finished download with a wrong digest is discarded, because resuming it would never fix it.
- `forge models check` was run on 2026-12-31 against the real API: both models are up to date. A real `update` has therefore not been exercised; it is covered by simulated downloads.
- Old files are never removed. There is no command to free that space yet.
- When the server cuts a long transfer, the download resumes by itself, up to 20 times and only while each attempt gets further. Added on 2026-12-31 after a real 5.6 GB download was cut at 95%.
