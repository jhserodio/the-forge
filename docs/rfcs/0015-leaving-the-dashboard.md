# RFC-0015: Leaving the dashboard, and the front page

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: RFC-0008, RFC-0014

## Summary

`Ctrl+C` in the dashboard asks what to do with the model. The project gets an icon and a README that shows what it is.

## Decisions

- Requested by the founder: `Ctrl+C` opens a question with three answers: close the dashboard and keep the model running, stop the model, or cancel.
- The first answer is the selected one, because it changes nothing. Arrows and `Enter` choose, `1`, `2` and `3` answer directly, and `Esc` cancels.
- Stopping also closes the dashboard, but only after the model has stopped. If it could not be stopped, the dashboard stays open with the reason.
- `Ctrl+C` twice closes the dashboard and keeps the model, for who presses it out of habit.
- `q` still closes at once and `x` still stops without closing.
- With no model running, the second answer only closes.
- The icon was made by the founder. The picture of the dashboard is drawn by the dashboard's own code with made-up data (`make screenshot`), so it can be redone when the screen changes and shows nobody's machine.
- The README follows the order of well-known terminal projects such as Atuin and Zellij: icon, one sentence, badges, picture, and only then the text.

## Tasks

- [x] The question, with tests of each answer and of small terminals.
- [x] A test in a real pseudo-terminal: with the first answer the model is still there, with the second it is not.
- [x] Icon, picture, badges and the new README.

## Implementation record

- `src/dashboard.rs`, `examples/screenshot.rs`, `docs/assets/`.
- The picture showed that the clock painted the title of the dashboard grey. Fixed, with a test.
