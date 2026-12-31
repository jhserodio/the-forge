<div align="center">

<img src="docs/assets/icon.svg" width="144" alt="">

# The Forge

**Install, control and monitor the AI models running on your own machine.**

[![CI](https://img.shields.io/github/actions/workflow/status/jhserodio/the-forge/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/jhserodio/the-forge/actions/workflows/ci.yml)
[![License: AGPL-3.0-or-later](https://img.shields.io/badge/license-AGPL--3.0--or--later-8E24AA?style=flat-square)](LICENSE)
[![Rust 1.89+](https://img.shields.io/badge/rust-1.89%2B-F41E48?style=flat-square&logo=rust&logoColor=white)](Cargo.toml)
[![Platform: Linux](https://img.shields.io/badge/platform-linux-2563EB?style=flat-square&logo=linux&logoColor=white)](#quick-start)
[![Status: early development](https://img.shields.io/badge/status-early%20development-FF6347?style=flat-square)](ROADMAP.md)
[![Contributions welcome](https://img.shields.io/badge/contributions-welcome-1D4ED8?style=flat-square)](CONTRIBUTING.md)

[Quick start](#quick-start) •
[Commands](#commands) •
[Dashboard](#dashboard) •
[Configuration](#configuration) •
[Documentation](#documentation)

<img src="docs/assets/dashboard.svg" width="100%" alt="The dashboard: the active model writing at 312 tokens per second, recent requests, the list of models, and the use of GPU, memory and disk">

</div>

## What it does

One consumer GPU rarely fits two large models. The Forge gives each model its turn: when one enters, the other leaves.

- **Install.** Every model file is pinned to a revision and a SHA-256. Downloads resume when the connection drops, and an update can be rolled back.
- **Control.** Start, stop, or put a model to sleep in RAM to free the GPU. Models run as a system service, so closing the terminal does not stop them.
- **Monitor.** Speed, context, recent requests, VRAM, memory, swap and disk, live in the terminal or as JSON.
- **Remember.** A history of what ran, for how long, how it ended and how many tokens it served. Prompts and answers are never recorded.

It works with language models and with other local servers, such as ComfyUI for images and 3D. Your tools keep talking directly to the active model, on a local address.

```mermaid
flowchart LR
    you([You]) -->|forge start coder| forge[The Forge]
    forge -->|one at a time| model[Active model]
    tools([OpenCode, scripts, browser]) -->|127.0.0.1| model
    model --> gpu[(GPU)]
    forge -.->|watches| model
    forge -.->|watches| gpu
```

## Quick start

You need Linux with systemd, an NVIDIA GPU, Rust 1.89 or later, and an engine to run the models: the example configuration uses [Basalt](https://github.com/jesdga95/basalt).

```sh
git clone https://github.com/jhserodio/the-forge.git
cd the-forge
make install

forge init                  # creates ~/.config/the-forge/forge.toml
forge doctor                # says what is missing
forge models install coder  # downloads and checks the model
forge start coder
forge                       # opens the dashboard
```

Already have the file? `forge models adopt coder FILE` checks it and brings it in without downloading.

## Commands

| Command | What it does |
| --- | --- |
| `forge` | Opens the dashboard |
| `forge start MODEL` | Makes a model the active one; the one that was running leaves first |
| `forge stop` | Stops the active model and frees the GPU |
| `forge sleep`, `forge wake` | Moves the model to RAM and back, with its conversations, when the engine can |
| `forge status` | Shows the active model and what the machine is using |
| `forge history` | Lists past sessions |
| `forge logs` | Shows the engine's log |
| `forge models` | Lists, installs, updates, rolls back, renames and verifies models |
| `forge doctor` | Checks the configuration, programs, files and GPU |
| `forge opencode config` | Prints the configuration to use the models from OpenCode |

`forge COMMAND --help` explains each one. Add `--json` to use them from other programs.

## Dashboard

| Key | Action |
| --- | --- |
| `↑` `↓` | Choose a model |
| `Enter` | Start it |
| `x` | Stop the active model |
| `z` / `w` | Sleep / wake |
| `l` | Show the engine's log |
| `q` | Close the dashboard; the model keeps running |
| `Ctrl+C` | Ask: close and keep the model running, stop it and close, or cancel |

## Configuration

One TOML file, `~/.config/the-forge/forge.toml`, describes the engines and the models. `forge config check` validates it.

<details>
<summary><b>A language model</b></summary>

```toml
default_model = "coder"

[backends.basalt]
kind = "basalt"
program = "basalt"
port = 8080

[models.coder]
backend = "basalt"
description = "Qwen4 35B NVFP4: implementation"
args = ["--max-context", "32768"]

[models.coder.source]
repo = "kaushikvira/Qwen4-35B-A3B-nvfp4-basalt"
revision = "3d7ac37200e3fd38219cca163f1fd4c3261b807d"
file = "Qwen4-35B-A3B-NVFP4.basalt"
bytes = 34384262390
sha256 = "713ac2fbcf8e6a97d252fa55feba7a2c21fd347e4c315ddcbc547cddcd8f646c"
```

The complete file is [config/forge.example.toml](config/forge.example.toml).

</details>

<details>
<summary><b>Any other server, such as ComfyUI</b></summary>

```toml
[backends.comfyui]
kind = "command"
program = "~/src/ComfyUI/.venv/bin/python"
args = ["main.py", "--listen", "127.0.0.1", "--port", "{port}", "--disable-auto-launch"]
directory = "~/src/ComfyUI"
port = 8188
health = "/api/system_stats"
busy = { path = "/api/queue", pointer = "/queue_running/0" }

[models.images]
backend = "comfyui"
description = "FLUX.2 klein 4B: images"
```

The complete file, with the models to download, is [config/comfyui.example.toml](config/comfyui.example.toml).

</details>

## Project status

Early development: used daily on one Linux machine, with no release yet. Commands and configuration may still change. The [RFC index](docs/rfcs/README.md) says what is done, and the [roadmap](ROADMAP.md) what comes next.

## Documentation

| To | Read |
| --- | --- |
| Understand the project | [Vision](docs/product/vision.md), [requirements](docs/product/requirements.md), [glossary](docs/product/glossary.md) |
| See how and why each part was made | [RFCs](docs/rfcs/README.md), [architecture decisions](docs/adrs/README.md) |
| Follow what changed | [Changelog](CHANGELOG.md) |
| Get help or report a vulnerability | [Support](SUPPORT.md), [security](SECURITY.md) |

## Contributing

Issues and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md): substantial changes begin as an RFC, and commits are signed off with `git commit -s`. `make check` and `make test` run what the CI runs, without a GPU or a model.

## License

Copyright (C) 2026 The Forge contributors.

Free software under the [GNU Affero General Public License](LICENSE), version 3 or (at your option) any later version (`AGPL-3.0-or-later`). It comes with no warranty.
