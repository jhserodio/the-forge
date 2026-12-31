# Coding agent

Reads chosen files, asks the active model, and proposes changes. Nothing is written until a person confirms it in the terminal. The model gets no tools and runs no commands.

```sh
forge start coder
forge agent ask "Where is the hash checked? Cite lines." --file src/store.rs
forge agent review changes.diff
forge agent edit src/store.rs "Explain the retry in a comment."
forge agent apply PROPOSAL
```

Paths are relative to the project: the current directory, or `--workspace DIR`.

## Search index

Optional. Needs Qdrant on port 6333, and Ollama on port 11434 with `nomic-embed-text`. Embeddings run on the CPU, because the GPU belongs to the active model.

```sh
forge agent ingest --dry-run
forge agent ingest
forge agent ask "What happens before a file is replaced?" --context
```

Every excerpt is compared with the file on disk before it is used; outdated ones are ignored.

## Editors

`forge agent serve` offers the same operations on `127.0.0.1:8765`. Clients send the token in `~/.config/qwen-codeagent/token`. With `--cli-only`, proposals can only be applied in the terminal.

## Limits

| What | Limit |
| --- | --- |
| Files in one question | 4, up to 24 KiB with excerpts |
| File to edit | 16 KiB |
| Files never read | keys, credentials, `.env`, links, binary files, dependencies and build output |

The list of private files is based on names. It cannot find a secret inside ordinary code.
