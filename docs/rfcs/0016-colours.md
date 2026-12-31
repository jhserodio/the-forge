# RFC-0016: The colours of the icon

## Metadata
- Status: Implemented
- Created: 2026-12-31
- Related: RFC-0008, RFC-0015

## Summary

The dashboard uses the colours of the icon, and the bars show how close something is to running out.

## Decisions

- Requested by the founder: the colours of the icon in the dashboard, and bars that go from blue, for little use, to red.
- Each block of a bar has the colour of its place: blue up to 40%, purple at 70%, red from 90%. A short bar is all blue; a long one ends in red. From 95% on, the whole bar is red.
- This applies to what can run out: VRAM, GPU, CPU, memory, swap, disk and context. The progress of a load and the parts inside the VRAM are blue, because a long bar there is not a problem.
- Titles are tomato, borders and the speed chart purple, and the selected line blue. The name of the program is lit from red to blue.
- The state of the model keeps green, yellow and red, which people already know.
- Terminals that do not announce 24-bit colour in `COLORTERM` get the nearest of the 256 standard colours.
- The version is in the bottom right corner. The icon was tried above it, in coloured half blocks, and removed at the founder's request: it looked rough and took too much room.
- The README has four badges in one row, in the style of React's.

## Tasks

- [x] Colours, bars and their tests.
- [x] New picture and badges in the README.

## Implementation record

`src/dashboard.rs`; the picture is made by `make screenshot`.
