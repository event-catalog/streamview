// Makes public/hero-demo.html from the template, with the styles and the broker icons of the real page.
// Run it again when server/ui/index.html changes its look:  npm run hero
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';

const here = (path) => new URL(path, import.meta.url);
const page = readFileSync(here('../../server/ui/index.html'), 'utf8');
const template = readFileSync(here('./hero-demo.template.html'), 'utf8');

const css = page.slice(page.indexOf('<style>') + '<style>'.length, page.indexOf('</style>'));
const start = page.indexOf('const BROKERS = {'), end = page.indexOf('\nlet view', start);
if (start < 0 || end < 0) throw new Error('cannot find the broker icons in server/ui/index.html');

// The demo is in a directory below the root of eventcatalog.dev, so the fonts have relative addresses.
const result = template.replace('/*__CSS__*/', () => css.trim().replaceAll('url("/fonts/', 'url("fonts/')).replace('/*__BROKERS__*/', () => page.slice(start, end).trim());
writeFileSync(here('../public/hero-demo.html'), result);
console.log('wrote public/hero-demo.html', (result.length / 1024).toFixed(0) + ' KB');

// The landing page shows the same icons.
const brokers = new Function(page.slice(start, end) + '; return BROKERS;')();
mkdirSync(here('../src/data/'), { recursive: true });
writeFileSync(here('../src/data/brokers.json'), JSON.stringify(brokers, null, 1) + '\n');
console.log('wrote src/data/brokers.json');
