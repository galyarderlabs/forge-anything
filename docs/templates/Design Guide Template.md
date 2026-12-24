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

## Web and app surface

- Navbar is normal: one row, brand left, links center, one action
  right, opaque bar. Mobile: brand, action, hamburger; links drop
  below at full tap height. No floating pill, no transparent bar.
- One primary command or action, once per page. A second path is
  labelled as different, never a duplicate.
- Code and commands: one line, scrollable inside the box, copy button
  inside. Never wrap mid-token, never push the page sideways.
- Stats carry value, not inventory. Every number is derived from the
  source at build time or it does not ship.
- Proof sections beat decoration: honest FAQ, real history or commits,
  a trust strip of verifiable facts. Borrow structure from a reference
  product that ships it; keep this project's skin.
- Typography contrast is whole-sentence: first statement plain,
  the turn in a different family, style, and color. One accented
  word does not read as a difference.
- Images are card backgrounds, full-bleed, never a small band beside
  the text. Animation must be visible at card size or it is not motion.

## Iteration protocol

A good design is calibrated, not found in one pass: build, look,
the person who picked the reference grades, adjust, look again.
Budget for the loop. Never call your own render good.

1. Open the reference live before designing. If a pattern library is
   unreachable or paywalled, say so and use the product's own live
   site; never dress memory up as a reference.
2. Look at the actual page yourself, desktop and mobile (390px)
   screenshots. A builder report, CSS, or audit is not evidence;
   pixels are.
3. Report measured numbers every iteration (card W x H, inset,
   heading size) so feedback can come back in numbers.
4. Small changes go direct: commit, deploy, verify live, cache-bust
   the URL. Check the live asset hash before claiming it is live.
5. When it lands, write the landed values below the same session.

### Size language

- "Too big" / "too small" means everything: width, height, padding,
  font, buttons, radius, inset. Scale the whole component.
- "Only X" means only X. Scope is literal.
- "A little" is a small step from the current measured value; "a
  quarter more" is roughly a quarter of the remaining distance.
  Apply, measure, report, let the next nudge correct it.
- An exact number is the target: hit it within a couple of px.

### Image-to-container fit

- Generate or crop at the exact aspect ratio of the container, per
  breakpoint. `object-position` cannot fix an aspect mismatch; a
  landscape image in a portrait card crops the subject out.
- Compose for the overlay: empty space where text and panels sit,
  subject where it stays visible. Judge inside the finished card
  screenshot, never alone.
- Separate mobile and desktop crops when ratios differ. Compress to
  display size.

### Mobile verification

- Screenshot at 390px before reporting any web change; desktop-only
  is not verification.
- Check: gutter collapsing, grid blowout from fixed figures or
  nowrap code, navbar action off-screen, copy button overlapping
  text, cards covering content above, clipped tab text, tap targets
  under 44px, decoration cut under the navbar, `color-scheme`
  matching the design.

## Landed values

Record operator-graded sizes here as they land, with the date:
component, breakpoint, inset, width, height, radius, key font sizes,
image dimensions. Example format:

- CTA card, mobile 390px: inset 12px, 366x617, radius 28px,
  heading 2rem, background 732x1234. (date)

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
