# DESIGN.md — Forge Anything Design

## Status

This is the product-specific design guide for **Forge Anything**.

Two surfaces, two references, never mixed. Imagery (banner, logo, generated
figures) comes from the README banner, `docs/assets/social-preview.png`
(1280x640). Web and app UI comes from the GalyarderLabs design system as
shipped on galyarderlabs.com and in `web/src/styles/`; the tokens below are
copied from that live system, not invented. A rule from one surface does not
override the other: the banner's serif and amber do not enter the web UI, and
the web UI's teal does not recolor the banner. The logo mark is three stone figures leaning inward around a glowing four-pointed gold spark, in the banner's warm cream and stone style. It comes from Galih's example lockup (the figures + spark), which comes from the banner's stone figures. Files: `docs/assets/logo.webp` (1600x1600), `docs/assets/favicon.webp` (256x256). The old purple "G" logo is deleted and must not be reintroduced.

This file is the canonical guide for Forge Anything itself. It is
not the scaffold seed: `forge-anything scaffold` seeds new projects
with the generic template in `docs/templates/Design Guide
Template.md`, so a new project gets a design guide of its own
instead of Forge Anything's brand.

## Design Role

Forge Anything is the tool that lets an AI agent forge anything: the agent gets the tools that do the work, the skills to use them right, and a scaffold to start clean, so even a regular chatbot can add the MCP and forge anything.

It should feel:

- warm,
- crafted,
- calm,
- human,
- clear,
- made, not generated.

## Surface Rules

Forge Anything surfaces must show:

- agents,
- skills,
- commands,
- workflows,
- the five stages (Ideas, Goal, Ship, Earn, Give back),
- tests and evidence,
- distribution, then give back (where the flow closes and starts again at Ideas).

Do not make Forge Anything look like:

- a prompt pack,
- generic docs template,
- neon hacker console,
- vague splash page,
- AI mascot gallery,
- decorative bento grid without execution proof,
- the old violet-on-black Forge Anything look.

## Visual System

The banner sets the system:

- Background: warm cream, soft and light, not white and not dark.
- Figures: matte stone/clay figures, rounded, off-white, small in the frame.
- Motif: a forge (small stone furnace with fire) and an anvil. The forge is the making: heat, hammer, craft.
- Composition: a long table, figures working (magnifying glass, laptop, anvil, glowing case), warm natural light, calm and uncluttered. One scene, not a collage.
- No violet, no purple, no neon. No mascot. No logo mark on the banner.

## Color Rules

Sampled from `docs/assets/social-preview.png`:

```text
Background cream:  #f0e2c9 (dominant), #eddfc6, #eadac0
Text charcoal:     #1b1b19 (near-black, for titles and body text)
Stone taupe:       #c1af9e (figures), #a79279 (shadowed stone)
Forge tan:         #daa770 (table and furnace stone)
Fire amber:        #e99e41 (the forge flame, the only hot accent)
Shadow brown:      #95856d (vignette and deep shadow)
```

Rules:

- Cream is the surface. Charcoal is the text. Taupe is the material.
- Fire amber is the accent and it is used sparingly: the forge flame, a launch moment, a single highlight. It is never a background and never a gradient wash.
- Do not reintroduce violet or purple. The old logo color is gone with the logo.

## Typography

From the banner:

- Hero/title: serif, bold, dark charcoal. The banner title "Forge Anything" is a classic serif.
- Subtitle/body: sans-serif, regular, dark charcoal. The banner subtitle "A whole system for AI agents, in your company, and in your life." is sans-serif.
- Mono only for: commands, code, paths, hashes, logs, config snippets.

Do not turn the whole product into a monospace wall. Do not set body text in serif.

## Diagram Rules

Good Forge Anything diagrams show:

- the five stages (Ideas, Goal, Ship, Earn, Give back),
- agent delegation,
- test gates and evidence checks,
- distribution, then give back (where the flow closes and starts again at Ideas),
- source-of-truth files.

Reject diagrams that are only decorative node webs.

## Web and App Surface

Tokens (from `web/src/styles/global.css`, copied from galyarderlabs.com):

```text
--bg #f7f5f1   --ink #15161a   --body #2b2c31   --muted #625f59
--rule #ddd6ca --accent #0f766e --accent-ink #0b5a54 --plate #0b0b0b
Type: IBM Plex Sans (UI), IBM Plex Mono (marks, commands, labels)
Marks: mono, uppercase, letterspaced. Hairline rules, not shadows.
```

Structure rules, each paid for in the 24 Dec 2026 landing iteration:

- Navbar is normal: one row, brand left, links center, one action right,
  opaque full-width bar. Mobile: brand left, action and hamburger right,
  links drop below at 48px rows. No floating pill slicing headings, no
  two-row pill, no transparent bar over content. The navbar action can be a
  live proof (Star button with the real count from the GitHub API, static
  fallback) instead of a generic Install.
- One command, once. The install command appears one time on the page, in
  the CTA; hero buttons lead to it. A second, different path (skills-only)
  is labelled as different, never a duplicate.
- Commands are one line, horizontally scrollable inside the box, copy
  button inside and tappable. Never wrap a command mid-token, never let it
  push the page sideways.
- Stats carry value, not inventory. Departments over commands: a command
  count makes the system look like a skill pack. Every number is derived
  from the repo at build time or it does not ship.
- A flow is one connected rail with nodes, not five numbered cards.
  Numbered stage cards are AI slop.
- Proof sections beat decoration: FAQ with honest answers, an open-source
  card with real recent commits, a CTA trust strip of verifiable facts, a
  footer inset card. Borrow the structure from a reference product that
  ships it; keep this system's skin.
- Generated figures are card backgrounds, full-bleed inside the card,
  never a small band or thumbnail beside the text.
- One species: a change to a kind of element applies to every
  element of that kind, everywhere, in the same round. The accent
  is one family: forge-fire amber across heading turns, kickers,
  chips, rules, links, hovers, and tints; light amber on dark
  surfaces. Teal survives only inside figures and generated
  images, where it is the machine's fire. Changing the hero and
  leaving its species unchanged is a defect.
- Typography contrast is whole-sentence: the first statement plain
  sans ink, the turn ("Forge makes it ship.") serif italic in
  forge-fire amber #9a4a12, warm on the cream ground and visibly
  different from both ink and the teal labels. A shade-step of the
  same teal does not count as a color change.
  Accenting one word does not read as a difference. Section headings
  follow the same rule on their emphasized phrase.
- Animation must be visible at card size: multi-part movement with real
  travel. A part moving 2-4px and dashed lines flowing reads as static.
  If the motion cannot be seen in a screenshot sequence, it is not motion.

## Iteration Protocol (finding the right design is the work)

A good design is not found in one pass. It is calibrated: build, look,
operator grades, adjust, look again. Budget for the loop instead of
pretending the first render is the answer, and never self-grade a render
good; the operator is the sole grader, side by side with the reference.

1. Open the reference live before designing (the shipped site, not a
   memory of it). Compare structure, then skin. If a pattern library is
   unreachable or paywalled, say so and use the product's own live site
   as the reference; never dress memory up as a reference.
2. Build the smallest complete version, deploy it, and look at it
   yourself: desktop and mobile (390px) screenshots of the actual page,
   not the builder's report, not the CSS, not an audit. A report claiming
   a fix is not evidence; pixels are.
3. Report measured numbers with every iteration (card 366x617, inset
   12px, heading 2rem) so the operator can calibrate in numbers
   ("footer only 700") instead of adjectives.
4. Small changes go direct: commit, deploy, verify live, cache-bust the
   URL you hand over. No PR ceremony for a size nudge. Check the live
   asset hash before claiming a change is live; a phone cache showing
   the old CSS is not the operator being wrong.
5. When the operator lands ("yah udah oke"), write the landed values
   into this file the same session. Unrecorded calibration is repeated
   calibration.

### Size language

- "Too big" / "too small" (kegedean / kekecilan) means everything at
  once: width, height, padding, font, buttons, radius, inset from the
  screen edge. Scale the whole component proportionally. Shrinking only
  the height, or only the width, is the same mistake again.
- "Only X" means only X: "footer only" touches the footer, not the CTA;
  "longer only" touches height, not width or font. Scope is literal.
- Relative nudges are steps, not destinations: "a little" (dikit) is a
  small step from the current measured value, "a quarter more"
  (seperempat lagi) is roughly a quarter of the remaining distance the
  operator is pointing at. Apply, measure, report the new number, and
  let the next nudge correct it. Overshooting then coming back is
  normal calibration, not failure; refusing to move is.
- An exact number from the operator is the target: hit it within a
  couple of px and report the measured value.

### Image-to-container fit

- Generate or crop every background image at the exact aspect ratio of
  its container, per breakpoint. A landscape image forced into a
  portrait mobile card crops the subject out; `object-position` cannot
  fix an aspect mismatch.
- Compose for the overlay: empty pale space where heading, command,
  buttons, and fact panels sit; the figure where it stays visible
  between and below them. Judge the image inside the finished card
  screenshot, never alone: a figure hidden behind a frosted panel is a
  failed image however good it looks standalone.
- Mobile and desktop get separate crops when their ratios differ
  (CTA card 366x617 mobile; footer card 366x698 mobile, 24 Dec 2026).
- Compress to the display size; a background over ~15KB on a metered
  connection needs a reason.

### Mobile verification

- Desktop-only verification is not verification. Screenshot at 390px
  with a real mobile viewport before reporting any web change.
- Recurring mobile defects to check every time: gutter collapsing to
  zero, grid blowout from fixed-width figures or nowrap code, navbar
  action pushed off-screen, copy button overlapping command text,
  cards covering the stats above them, carousel tab text clipped,
  tap targets under 44px, watermark or decoration cut under the navbar.
- `color-scheme: light` on a light design, or dark-mode phones render
  it dark.

## Landed Values

24 Dec 2026, Forge web mobile (390px), operator-graded:

- CTA card: inset 12px, 366 wide, 617 tall, radius 28px, heading 2rem,
  buttons one row 48px, facts 2x2. Background portrait 732x1234.
- Footer card: inset 12px, 366 wide, 698 tall (target 700), radius 28px,
  three link columns, flow caption above the base. Background portrait
  732x1400.
- Navbar: one row 60px mobile / 64px desktop, Star button with live
  count (38 at landing) replacing Install.

## Quality Gate

Before shipping Forge Anything UI/docs visuals, verify:

- the palette matches the banner (warm cream, charcoal, taupe, amber fire only),
- no violet, no purple, no neon,
- execution proof is visible,
- agent/skill/command structure is inspectable,
- tests and evidence are not hidden,
- public-facing visuals do not imply artificial general intelligence,
- the banner is the reference, not a mood board.
