# RFC-0011: Voice control: "Forge on Fire"

## Metadata
- Status: Planned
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

- [ ] Phrase and command recognition, with tests for both languages.
- [ ] Audio segmentation and the recorder and transcriber pipeline, with simulated programs.
- [ ] Install a transcriber and its model. **Download: needs the founder's confirmation.**
- [ ] Try it with a real microphone.
