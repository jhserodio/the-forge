# RFC-0006: Model updates and rollback

## Metadata
- Status: Planned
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

- [ ] `install`, `check`, `update`, `rollback`.
- [ ] Tests with a simulated download program: resume, corrupt file, no update, update and rollback, little disk space.
