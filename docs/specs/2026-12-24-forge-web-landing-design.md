# Forge Anything web landing: design

Date: 2026-12-24. Status: operator-directed rebuild. The first Astro site
(cream `#f0e2c9`, Georgia, one figure in a half-width hero) was rejected
by the operator in full: hero, figure, typography, layout. This spec is
the replacement, written inside the Forge workflow
(intention > goal > shipped > earned > hopeback) with the Forge skills
named per stage.

## Intention (Ideas)

The operator's words, 24 Dec 2026: build the Forge web as a fully Astro
project, with visual output from the `anatomy` skill and the other
design skills followed in the result; then, after rejecting v1: read all
Forge docs, generate anatomy figures per feature, build a landing page
worthy of the name in the GalyarderLabs design system, not yellow trash;
and use Forge's own skills and workflow to build it, because building
Forge without them is pointless.

## Goal (checkable)

- Fully Astro static project in `web/`, deployed to GitHub Pages at
  https://galyarderlabs.github.io/forge-anything/, every page and figure
  verified live with status 200.
- One anatomy figure per main feature, each explaining the feature as a
  physical object, each passing the anatomy kit audit at zero failures.
- GalyarderLabs design system tokens, sourced from galyarderlabs.com:
  background `#f7f5f1`, ink `#15161a`, body `#2b2c31`, muted `#6d6b66`,
  rule `#e3ded5`, accent teal `#0f766e`, IBM Plex Sans + IBM Plex Mono.
  The cream/yellow palette is removed everywhere.
- Copy grounded in the repo docs (README, DESIGN, WORKFLOW, docs/*).
  Position: the whole system, the foundation; not an MCP layer, not a
  skill collection, no tool counts as the pitch, no Niyatna promotion.
  Flow as one expression: intention > goal > shipped > earned > hopeback.
- Metered quota: page and figure sizes measured and reported; figures
  lazy-loaded; no framework JS shipped to the browser.

## Approaches considered (brainstorming skill)

1. Polish v1 in place. Rejected: the operator rejected all of it, and
   the palette itself was named trash.
2. Dark glass landing copied from the Notchfolk site. Rejected: that is
   Notchfolk's product identity, not the GalyarderLabs design system the
   operator named.
3. GalyarderLabs system (off-white, ink, teal, Plex) with dark anatomy
   plates per feature, editorial landing structure. Chosen: it follows
   the named design system, gives the anatomy figures the dark plate
   the skill's kit is built around, and separates Forge from Notchfolk.

## Skills per workflow stage

- Ideas/Goal: `brainstorming` (context first, approaches with
  trade-offs), `using-forge-anything` (position), docs inventory.
- Plan: `constraint-driven-development` (`web/CONSTRAINTS.md` with
  numbers and checks), `marketing-core`, `seo-audit` (structure, meta).
- Build: `anatomy` + references (figures), `design-engineering` +
  accessibility reference (motion, focus, contrast), `design-tools`
  (no unopened references cited), `diagram-design` (only where a visual
  beats prose: the anatomy objects), `theme-factory` (one theme, from
  the GalyarderLabs spec, applied everywhere), `anti-slop-constraint`
  (copy), `coding-discipline` (surgical, verifiable criteria),
  `performance-optimization` (size budget, lazy figures).
- Verify: anatomy audit per figure, `anti-slop-audit` detect pass on
  copy, `adversarial-review` five axes on the diff,
  `verification-before-completion` (build, live status codes, sizes),
  `browser-testing-with-devtools` limits stated honestly (no browser in
  the VM; the operator is the visual grader).
- Ship: `frontend-deploy` (GitHub Pages, workflow status, live URL),
  `product-demo` (the flow figure is the demo: drag to run the line).
- Earn/Hopeback: free GPL-3.0, sponsor link, star/issues; the landing
  itself gives back the figures and the method as open source.

## Open questions

- Custom domain (for example forge.galyarderlabs.com) is the operator's
  call; the site stays on the GitHub Pages project URL until then.
- DESIGN.md still describes the cream banner system. The operator's
  latest order overrides it for the web; updating DESIGN.md is a
  separate decision, flagged, not silently rewritten here.
