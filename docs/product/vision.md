# Vision

People who run models locally juggle long command lines, several backends and one limited GPU. The Forge gives them a single command-line tool to bring a model up, take it down, see what is running and look back at what ran.

## Principles

- **Local first.** Core operation needs no cloud service.
- **Narrow scope.** Lifecycle, history and monitoring only.
- **Backend neutral.** Different inference engines sit behind the same commands.
- **Explicit.** What will run is visible before it runs.

## Non-goals

Editing code, chat interfaces, voice control, asset generation pipelines, model training and benchmarking.
