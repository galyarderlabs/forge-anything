// @ts-check
import { defineConfig } from 'astro/config';

// Static output for GitHub Pages on the custom domain galyarderlabs.com
// (apex, no base path). DNS: apex A/AAAA to GitHub Pages, www CNAME to
// galyarderlabs.github.io; public/CNAME carries the domain into dist/.
// No server, no adapter: the site must stay up while every laptop is off.
export default defineConfig({
  site: 'https://galyarderlabs.com',
  output: 'static',
  trailingSlash: 'always',
  build: {
    format: 'directory',
  },
});
