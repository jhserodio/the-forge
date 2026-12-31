# Vision

People who run models locally juggle long command lines, several backends and one limited GPU. The Forge gives them a single command-line tool to bring a model up, take it down, see what is running and look back at what ran.

## Principles

- **Local first.** Core operation needs no cloud service.
- **Small core.** Lifecycle, history and monitoring. Everything else is optional, and the core never depends on it.
- **One at a time.** One GPU, one active model. The Forge switches when told to and never decides a switch.
- **A person decides.** The agent only proposes changes to code.
- **Backend neutral.** Different inference engines sit behind the same commands.
- **Explicit.** What will run is visible before it runs.

## Non-goals

Chat interfaces, model training and benchmarking.

## Optional parts

The original scope excluded editing code, voice control and asset generation. The founder widened it on 2026-12-31: a coding agent ([RFC-0010](../rfcs/0010-coding-agent.md)), voice control ([RFC-0011](../rfcs/0011-voice-control.md)) and the operation of art and audio services ([RFC-0012](../rfcs/0012-art-and-audio.md)).
