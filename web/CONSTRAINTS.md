# Constraints: Forge Anything web

The quality bar for `web/`, per the `constraint-driven-development`
skill. Every line: rule, number, check.

## Design system

- Colors come only from the GalyarderLabs tokens (galyarderlabs.com):
  `#f7f5f1`, `#15161a`, `#2b2c31`, `#6d6b66`, `#e3ded5`, `#0f766e`,
  plus the anatomy kit light-plate tones inside figures (light ships;
  dark plate on a light page sank at 390px, operator screenshot
  24 Dec 2026). Page declares `color-scheme: light` so phone
  browsers do not force-dark the light design. Check: grep the
  built CSS for hex values outside the token set; the old cream
  `#f0e2c9` and amber `#e99e41` must return zero hits.
- Fonts: IBM Plex Sans (variable) + IBM Plex Mono only. Check:
  package.json dependencies and built font files.

## Figures

- Every feature figure passes the anatomy kit audit at 0 failures.
  Check: `npm run figures` exits 0 and prints failures 0 per figure;
  `npm run figure:audit` for the flow figure.
- Figures below the fold lazy-load (`loading="lazy"`). Check: built HTML.

## Performance (metered quota)

- Home page HTML under 60 KB uncompressed, each feature SVG under
  160 KB uncompressed, fonts latin subsets only. Check: `du`/`wc -c` on
  `web/dist` after build; sizes reported in the PR.
- No client framework JS. Check: built pages reference no JS bundle
  beyond the small inline reveal/copy script.

## Accessibility

- Body text contrast at least 4.5:1, large text 3:1, visible focus ring,
  24x24 minimum targets, reduced-motion respected. Check: token math
  plus CSS review (design-engineering accessibility reference).

## Copy

- No tool/skill counts as the pitch, no Niyatna promotion, flow as one
  expression. Check: grep built HTML.
- Anti-slop detect pass on landing copy before ship. Check: audit notes
  in the PR description.

## Ship

- Build in the VM, never the operator laptop. Deploy via the existing
  GitHub Pages workflow; every live page and figure returns 200.
  Check: workflow run status plus status codes in the PR/report.
