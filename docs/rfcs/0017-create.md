# RFC-0017: Create from the command line, and types of model

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: RFC-0002, RFC-0012, RFC-0014

## Summary

Some models hold a conversation; others take one request and return a file. `forge -C` asks the second kind for that file. The configuration says which kind each model is, and gains a third: the orchestrator, which talks to the user and operates the others.

## Motivation

An image, 3D or music model does not ask what is missing, remember the last answer or look at what it made. A conversational model can do that for it, if it has a complete and predictable command to call. Until now The Forge could bring such a model up but not ask it for anything.

## Decisions

Requested by the founder:

- Everything is an argument of `forge`: `-C`/`--create`, `-M`/`--model`, `-A`/`--attachment`.
- `-A` takes one file or a list, `-A [ hero.png, armor.svg ]`. SVG is accepted.
- Three types of model:

| `type` | What it does | Uses the GPU |
| --- | --- | --- |
| `chat` | Holds a conversation | Yes, one at a time |
| `generator` | Takes one request and returns files | Yes, one at a time |
| `orchestrator` | Talks to the user and operates the others | No |

- The configuration points to skills, instructions the orchestrator reads before using a model: `skills` in `[types.TYPE]` for every model of a type, and in a model for that one. The skills themselves are personal and stay out of the repository.
- An orchestrator never takes the place of the active model. It stays open while it starts, stops and switches the one model that is on the GPU.

Design:

- An orchestrator is an online model behind another program, given in `run`. `forge -M NAME` opens it. A local one would need the GPU it is meant to leave free, so it is not supported.
- `type` is optional for the others: a model with `[models.NAME.create]` is a generator, the rest are chats.
- What a generator accepts is configuration, not code: a workflow exported from ComfyUI and the inputs in it that receive the prompt, the attachments, the count, the seed and any option. A new model needs no new version of The Forge.
- `forge -M NAME` describes a generator, and with `--json` an orchestrator can read it. `forge -C … --json` answers one document with the absolute paths of the files.
- A skill is a directory with a `SKILL.md`. The Forge only says where they are, in `forge -M NAME`; it does not read them. `doctor` checks that they exist. `/skills/` is in `.gitignore`, for who keeps them beside the code.
- `-n` is how many, `-o` the folder, `--name` the name of the files and `--set option=value` everything else. A prompt of `-` is read from the standard input.
- Existing files are never replaced: the next one gets a number.
- `Ctrl+C` cancels the job in the server, not only the command.
- `sprite=64` cuts the figure out and reduces it to real pixels, each with the most common colour of its place, and at most 24 colours.
- SVG is drawn by `resvg`, in Rust, on white. Files and addresses named inside an SVG are not opened.

## Non-goals

- A chat inside The Forge. The orchestrator is another program.
- Downloading attachments from the internet. Whoever calls can do it.

## Tasks

- [x] Types of model and orchestrators in the configuration, `models list` and `doctor`.
- [x] Skills by type and by model.
- [x] `forge -C` with attachments, options, JSON and cancelling.
- [x] SVG and sprites.
- [x] Tests with a simulated server, and on the GPU.
