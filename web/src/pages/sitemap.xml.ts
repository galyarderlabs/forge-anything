import type { APIRoute } from 'astro';

// Generated from site+base and the route list, English and Indonesian.
const routes = ['', 'how-it-works/', 'install/', 'chatbot/', 'comparison/'];

export const GET: APIRoute = ({ site }) => {
  const base = import.meta.env.BASE_URL;
  const lastmod = new Date().toISOString().slice(0, 10);
  const urls = routes.flatMap((route) => {
    const en = new URL(`${base}${route}`, site).href;
    const id = new URL(`${base}id/${route}`, site).href;
    const alternates =
      `<xhtml:link rel="alternate" hreflang="en" href="${en}"/>` +
      `<xhtml:link rel="alternate" hreflang="id" href="${id}"/>`;
    return [
      `  <url><loc>${en}</loc><lastmod>${lastmod}</lastmod>${alternates}</url>`,
      `  <url><loc>${id}</loc><lastmod>${lastmod}</lastmod>${alternates}</url>`,
    ];
  });
  const body =
    `<?xml version="1.0" encoding="UTF-8"?>\n` +
    `<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" ` +
    `xmlns:xhtml="http://www.w3.org/1999/xhtml">\n${urls.join('\n')}\n</urlset>\n`;
  return new Response(body, {
    headers: { 'Content-Type': 'application/xml; charset=utf-8' },
  });
};
