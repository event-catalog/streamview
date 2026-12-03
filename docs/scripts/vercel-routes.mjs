// The website is a part of eventcatalog.dev (see astro.config.mjs). eventcatalog.dev sends each
// request below the base path to this Vercel project, and it keeps the base path in the address.
// The build puts the files at the root of the project, so this script changes the result:
// - It puts the files and the routes of the build below the base path.
// - All other addresses are the old addresses of the website. They go to eventcatalog.dev.
// `npm run build` runs it after `astro build`.
import { copyFileSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';

const root = new URL('..', import.meta.url);
const base = /const base = '([^']+)'/.exec(readFileSync(new URL('astro.config.mjs', root), 'utf8'))?.[1];
if (!base) throw new Error('astro.config.mjs has no line `const base = ...`.');

const file = new URL('.vercel/output/config.json', root);
const config = JSON.parse(readFileSync(file, 'utf8'));
const origin = /const origin = '([^']+)'/.exec(readFileSync(new URL('astro.config.mjs', root), 'utf8'))?.[1];
if (!origin) throw new Error('astro.config.mjs has no line `const origin = ...`.');
const escaped = base.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const done = config.routes.some((item) => item.src === '^/$');
if (!done) {
  // Put the files below the base path. A route that changes the address is not sufficient:
  // Vercel then applies the redirect for old addresses to the changed address also.
  const files = new URL('.vercel/output/static/', root);
  const moved = new URL('.vercel/output/static-moved/', root);
  renameSync(files, moved);
  mkdirSync(new URL('.' + base.slice(0, base.lastIndexOf('/') + 1), files), { recursive: true });
  renameSync(moved, new URL('.' + base, files));

  // The routes of the build are for the root. Put them below the base path also.
  for (const route of config.routes) {
    if (route.handle || route.status === 308) continue;
    if (route.dest === '/404.html') route.dest = base + '/404.html';
    else if (route.src?.startsWith('^/')) route.src = '^' + escaped + route.src.slice(1);
  }
  // All other addresses are the old addresses of the website.
  config.routes.unshift(
    { src: '^/$', status: 308, headers: { Location: origin + base } },
    { src: `^/(?!${escaped.slice(1)}(?:/|$))(.*?)/?$`, status: 308, headers: { Location: `${origin}${base}/$1` } },
  );
  writeFileSync(file, JSON.stringify(config, null, '\t'));
}
// eventcatalog.dev removes `.html` from an address. Give the demo of the first page an address without it.
const demo = new URL(`.vercel/output/static${base}/hero-demo/`, root);
mkdirSync(demo, { recursive: true });
copyFileSync(new URL(`.vercel/output/static${base}/hero-demo.html`, root), new URL('index.html', demo));

// The sitemap gives the first page with a `/` at the end. eventcatalog.dev has no such address.
const sitemap = new URL(`.vercel/output/static${base}/sitemap-0.xml`, root);
writeFileSync(sitemap, readFileSync(sitemap, 'utf8').replace(`${base}/</loc>`, `${base}</loc>`));

console.log(`vercel-routes: ${base}/* gives the files, and other addresses go to ${origin}${base}.`);
