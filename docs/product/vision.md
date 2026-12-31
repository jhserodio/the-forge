# Vision

People who run models locally juggle long command lines, several backends and one limited GPU. The Forge gives them a single command-line tool to bring a model up, take it down, see what is running and look back at what ran.

## Principles

- **Local first.** Core operation needs no cloud service.
- **Focus.** Install, control and monitor. Everything else is optional, and the core never depends on it.
- **One at a time.** One GPU, one active model. The Forge switches when told to and never decides a switch.
- **A person decides.** The agent only proposes changes to code.
- **Backend neutral.** Different inference engines sit behind the same commands.
- **Explicit.** What will run is visible before it runs.

## Non-goals

Chat interfaces, voice control, arranging terminals, model training and benchmarking.

## Around the core

The coding agent ([RFC-0010](../rfcs/0010-coding-agent.md)) and servers for art and audio ([RFC-0012](../rfcs/0012-art-and-audio.md)). Voice control and the Herdr integration were built and removed; [RFC-0014](../rfcs/0014-focus.md) says why.
