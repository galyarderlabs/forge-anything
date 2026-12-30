// @ts-check
import { defineConfig } from 'astro/config';

// Static output for GitHub Pages on the custom subdomain
// forge.galyarderlabs.com (no base path; the apex galyarderlabs.com
// stays the Galyarder Labs studio site). DNS: CNAME forge to
// galyarderlabs.github.io; public/CNAME carries the domain into dist/.
// No server, no adapter: the site must stay up while every laptop is off.
export default defineConfig({
  site: 'https://forge.galyarderlabs.com',
  output: 'static',
  trailingSlash: 'always',
  build: {
    format: 'directory',
  },
});
