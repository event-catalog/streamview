// The website is a part of eventcatalog.dev (see astro.config.mjs). eventcatalog.dev sends each
// request below the base path to this Vercel project, and it keeps the base path in the address.
// The build puts the files at the root of the project, so this script adds routes:
// - An address below the base path gets the file without the base path.
// - All other addresses are the old addresses of the website. They go to eventcatalog.dev.
// `npm run build` runs it after `astro build`.
import { readFileSync, writeFileSync } from 'node:fs';

const root = new URL('..', import.meta.url);
const base = /const base = '([^']+)'/.exec(readFileSync(new URL('astro.config.mjs', root), 'utf8'))?.[1];
if (!base) throw new Error('astro.config.mjs has no line `const base = ...`.');

const file = new URL('.vercel/output/config.json', root);
const config = JSON.parse(readFileSync(file, 'utf8'));
const origin = /const origin = '([^']+)'/.exec(readFileSync(new URL('astro.config.mjs', root), 'utf8'))?.[1];
if (!origin) throw new Error('astro.config.mjs has no line `const origin = ...`.');
const escaped = base.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const inside = `^${escaped}(?:/(.*))?$`;
const routes = [
  { src: '^/$', status: 308, headers: { Location: origin + base } },
  { src: `^/(?!${escaped.slice(1)}(?:/|$))(.*?)/?$`, status: 308, headers: { Location: `${origin}${base}/$1` } },
  { src: inside, dest: '/$1', continue: true },
];
if (!config.routes.some((item) => item.src === inside)) {
  // Before all other routes, so that an old address with a `/` at the end has one redirect only.
  config.routes.unshift(...routes);
  writeFileSync(file, JSON.stringify(config, null, '\t'));
}
// The sitemap gives the first page with a `/` at the end. eventcatalog.dev has no such address.
const sitemap = new URL('.vercel/output/static/sitemap-0.xml', root);
writeFileSync(sitemap, readFileSync(sitemap, 'utf8').replace(`${base}/</loc>`, `${base}</loc>`));

console.log(`vercel-routes: ${base}/* gives the files, and other addresses go to ${origin}${base}.`);
