# Forge Anything web

The Forge Anything website: landing and docs front door. Astro, static
output, built for GitHub Pages. No server and no adapter, so the site stays
up while every laptop is off; a Cloudflare tunnel from a personal machine
would die with that machine, and Next.js is overkill for static content
that needs a static-export workaround on GitHub Pages anyway.

Design follows `../DESIGN.md`: warm cream surface, charcoal text, taupe
material, fire amber as the only hot accent, serif titles, sans body, mono
only for commands. The home page carries Fig 1, the Forge flow as a bench
forge line, built with the `anatomy` skill. Its source is
`src/figures/forge-flow/build.mjs`; the built figure is
`public/figures/forge-flow.html`, embedded as a lazy iframe so its
interaction stays isolated from the page.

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
