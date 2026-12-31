# The Forge

A local command-line tool to manage AI models running on your own machine: start them, stop them, keep a history of what ran, and monitor them.

> **Status:** early development, used daily on one Linux machine. No release yet. See [what is done](docs/rfcs/README.md).

## Scope

The Forge does four things:

1. **Start** a model on a local inference backend.
2. **Stop** it and free the hardware.
3. **Record** what ran, when, with which configuration, and how it ended.
4. **Monitor** the active model and the machine it runs on.

One model runs at a time: when one enters, the other leaves. There is also a [coding agent](crates/forge-agent/README.md) that uses the active model. See [the vision](docs/product/vision.md).

## Quick start

Needs Linux with systemd, an NVIDIA GPU, Rust 1.89 or later and [Basalt](docs/rfcs/0003-model-lifecycle.md).

```sh
make install
forge init                  # creates ~/.config/the-forge/forge.toml
forge doctor                # says what is missing
forge models install coder  # or: forge models adopt coder FILE
forge start coder
forge status
forge                       # the dashboard, from any terminal
```

`coder` is Qwen4 35B and `master` is Qwen3.8 Flash Next; `forge models rename` changes a name. `forge --help` lists every command. Add `--json` to use them from other programs.

## Documentation

- [Requirements](docs/product/requirements.md) and [glossary](docs/product/glossary.md)
- [Contributing](CONTRIBUTING.md), [governance](GOVERNANCE.md) and [roadmap](ROADMAP.md)
- [RFCs](docs/rfcs/README.md) and [architecture decisions](docs/adrs/README.md)

## License

Copyright (C) 2026 The Forge contributors.

The Forge is free software under the [GNU Affero General Public License](LICENSE), version 3 or (at your option) any later version (`AGPL-3.0-or-later`). It comes with no warranty.
