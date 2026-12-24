# Forge Anything web

The Forge Anything website: landing and docs front door. Astro, static
output, built for GitHub Pages. No server and no adapter, so the site stays
up while every laptop is off; a Cloudflare tunnel from a personal machine
would die with that machine, and Next.js is overkill for static content
that needs a static-export workaround on GitHub Pages anyway.

Design uses the GalyarderLabs system from galyarderlabs.com: off-white
surface `#f7f5f1`, ink `#15161a`, teal accent `#0f766e`, IBM Plex Sans and
Mono. Note the conflict: repo `../DESIGN.md` still describes the older cream
and amber banner system. The operator ordered the GalyarderLabs system for
this site and banned the yellow palette; `../DESIGN.md` needs his decision
before anyone rewrites it. The home page carries 24 anatomy figures, Fig 1
the interactive Forge flow plus one object per feature and sub-feature,
built with the `anatomy` skill. Sources are `src/figures/`; built figures
land in `public/figures/` and every one must pass the anatomy audit
(`npm run figures`).

## Run it

```sh
cd web
npm install
npm run dev
```

One line, from the repo root:

```sh
cd web && npm install && npm run dev
```

Build the static site into `web/dist/`:

```sh
cd web && npm run build
```

Rebuild the anatomy figure, with the kit audit:

```sh
cd web && npm run figure:audit
```

## Pages

- `/` — what Forge Anything is, Fig 1, the pieces, the flow, the rules
- `/how-it-works/` — the pieces, the seventeen departments, the flow
- `/install/` — CLI, harness plugin, skills only
- `/chatbot/` — connect any chatbot that speaks MCP
- `/comparison/` — honest side-by-side with the three skill collections

Deep docs stay in `../docs/` and are linked, not duplicated, so there is
one source of truth.

## Deploy

GitHub Pages, project site at `https://galyarderlabs.github.io/forge-anything/`
(`site` and `base` in `astro.config.mjs`). The workflow is
`../.github/workflows/pages.yml`. Deploying is an external action and waits
for the operator's approval; merging that workflow to `main` is what turns
push-to-deploy on. If a custom domain is attached later, set `site` to that
domain in `astro.config.mjs` and remove `base`.

The plain page at `../landing/index.html` stays until this site is approved
and live; only then does the README link move here.
