# Vision

People who run models locally juggle long command lines, several backends and one limited GPU. The Forge gives them a single command-line tool to bring a model up, take it down, see what is running and look back at what ran.

## Principles

- **Local first.** Core operation needs no cloud service.
- **Focus.** Install, control and monitor, and ask for a file from the models that only make files. Conversation is up to other tools.
- **One at a time.** One GPU, one active model. The Forge switches when told to and never decides a switch.
- **Backend neutral.** Different inference engines sit behind the same commands.
- **Explicit.** What will run is visible before it runs.

## Non-goals

Chat interfaces, coding agents, voice control, arranging terminals, model training and benchmarking.

## Tried and removed

A coding agent, voice control and a Herdr integration were built and removed on 2026-12-31; [RFC-0014](../rfcs/0014-focus.md) says why.
