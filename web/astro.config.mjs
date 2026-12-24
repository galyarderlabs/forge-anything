// @ts-check
import { defineConfig } from 'astro/config';

// Static output for GitHub Pages (project site under /forge-anything/).
// If a custom domain is attached later, set `site` to that domain and
// remove `base`. No server, no adapter: the site must stay up while
// every laptop is off.
export default defineConfig({
  site: 'https://galyarderlabs.github.io',
  base: '/forge-anything',
  output: 'static',
  trailingSlash: 'always',
  build: {
    format: 'directory',
  },
});
