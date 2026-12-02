# Design Guide

## Status

This is the design guide for this project. Fill it in once, then
follow it: every visual choice in the project comes from the
reference below, not from habit and not from the model.

## Reference

Put one reference here: a screenshot, a site, an image. Name it.

Every color, type choice, and layout rule below comes from that
reference. If a choice cannot be traced to the reference, it does
not ship.

## Palette

Sample the palette from the reference. Name each color once, give
it one job, and use it only for that job:

- Background: [hex] — surfaces only.
- Text: [hex] — text only.
- Material: [hex] — the material things are made of.
- Accent: [hex] — one hot accent, used sparingly, never as a
  background and never as a gradient wash.

Rules:

- One color, one meaning. Never reuse an accent as a background.
- No arbitrary values: no color, size, or radius that is not in
  this file.
- No purple or blue gradient washes. No neon.

## Typography

- Titles: [family, weight].
- Body: [family, weight].
- Mono only for: commands, code, paths, hashes, logs, config
  snippets.

Do not set body text in the title family. Do not turn the whole
product into a monospace wall.

## Layout

- One spacing scale, one grid. Write them here; do not invent
  spacing per screen.
- One scene, not a collage. Each screen shows one thing being done.
- Content first: structure, evidence, and the work itself are
  visible. Decoration never stands in for them.

## Quality gate

Before shipping any visual, verify it side by side against the
reference:

- the palette matches,
- the type matches,
- the layout matches,
- the work is inspectable, not decorated.

Reject: decorative grids without content, generic hero sections,
placeholder copy, mascots, anything the reference does not
justify. Never call your own render good: the reference, and the
person who picked it, is the grader.
