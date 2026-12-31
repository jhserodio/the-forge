# RFC-0011: Voice control: "Forge on Fire"

## Metadata
- Status: Withdrawn by [RFC-0014](0014-focus.md)
- Created: 2026-12-31
- Related: RFC-0003, RFC-0007

## Summary

Say "Forge on Fire" and a command, in Portuguese or English, to operate The Forge. No language model is used, so it costs no tokens and works while the GPU is busy or empty.

## Decisions

- Approved by the founder: complete, with microphone.
- `forge voice listen` reads 16 kHz audio from a recorder program, cuts it into utterances by loudness, and passes each to a local transcriber on the CPU. The wake phrase is recognised in the transcript, tolerating small mistakes, so no custom detector has to be trained.
- `forge voice say TEXT` runs the same path from text, for tests and for other transcribers.
- Commands: status, start or switch to a model, stop, sleep, wake, history. Anything else is answered with "not understood" and does nothing.
- Audio stays in memory-backed temporary files and is deleted after transcription. Transcripts are not recorded.

## Tasks

- [x] Phrase and command recognition, with tests for both languages.
- [x] Audio segmentation and the recorder and transcriber pipeline, with simulated programs.
- [x] Install a transcriber and its model.
- [x] Try it with real sound, transcriber and model, through a virtual microphone.
- [ ] Try it with a person speaking: `forge voice listen --show`.

## Implementation record

`src/voice.rs`, `tests/voice.rs`, the `[voice]` section of the configuration and two checks in `forge doctor`.

- Transcriber: whisper.cpp 1.9.6 with `large-v3-turbo-q5_0` (574 MB, SHA-256 `394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2`), installed by the founder. Any program that prints the text of a WAV file works.
- **Fix the language.** Detecting it took each sentence from 1.9 s to between 7 and 11 s. With the language fixed to Portuguese, English commands are still transcribed correctly.
- The wake phrase is given to the transcriber as a hint. White noise, silence, clicks and unrelated sentences in both languages did not make it appear.
- A voice command runs the same code as the typed one, without `--force`, so running requests are waited for.
- When in doubt it does nothing: negations, unknown models, and "stop" followed by anything else are refused.
- The command may come after a pause: "Forge on Fire" is answered with "Yes?" and the next sentence is the command.
- Utterances longer than 10 seconds are dropped without being transcribed, and a constant noise is learned as the room.
- Verified on 2026-12-31 with synthetic speech in a virtual microphone and model 04 on the GPU: an unrelated sentence was ignored; "start model four" was ready 26.5 s after the sentence began, 22 s of them loading; status answered in 4 s and stop in 6 s. No sound file was left behind.
- The replies are text. Spoken replies are not part of this RFC.
