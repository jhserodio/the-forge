# The Forge

A local command-line tool to manage AI models running on your own machine: start them, stop them, keep a history of what ran, and monitor them.

> **Status:** Phase 0, project foundation. There is no application code yet.

## Scope

The Forge does four things:

1. **Start** a model on a local inference backend.
2. **Stop** it and free the hardware.
3. **Record** what ran, when, with which configuration, and how it ended.
4. **Monitor** the active model and the machine it runs on.

It is not a coding agent, a chat interface, a voice assistant or a content pipeline. See [the vision](docs/product/vision.md).

## Documentation

- [Requirements](docs/product/requirements.md) and [glossary](docs/product/glossary.md)
- [Contributing](CONTRIBUTING.md), [governance](GOVERNANCE.md) and [roadmap](ROADMAP.md)
- [RFCs](docs/rfcs/README.md) and [architecture decisions](docs/adrs/README.md)

## License

Copyright (C) 2026 The Forge contributors.

The Forge is free software under the [GNU Affero General Public License](LICENSE), version 3 or (at your option) any later version (`AGPL-3.0-or-later`). It comes with no warranty.
