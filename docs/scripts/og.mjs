// Make public/og.png (1200 by 630), the image that a link to the website shows.
// It also makes the banner of README.md, the same picture at two times the size.
// It is a picture of scripts/og.template.html. Run: npm run og
import { chromium } from 'playwright-core';
import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';
import { readFileSync } from 'node:fs';

const here = path.dirname(fileURLToPath(import.meta.url));
// The icons of the sources that streamview reads: the brokers, webhooks, and the icon for other channels. The row repeats them.
const brokers = JSON.parse(readFileSync(path.join(here, '..', 'src', 'data', 'brokers.json'), 'utf8'));
const row = ['kafka', 'nats', 'rabbitmq', 'webhook', 'generic', 'kafka', 'nats', 'rabbitmq', 'webhook'].map((kind) => brokers[kind]);
const icons = (target) => target.evaluate((list) => {
  document.getElementById('icons').innerHTML = list.map((icon) => `<span><svg width="${Math.round(40 * icon.scale)}" height="${Math.round(40 * icon.scale)}" viewBox="${icon.viewBox}" fill="currentColor" fill-rule="evenodd"><path d="${icon.path}"/></svg></span>`).join('');
}, row);

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1200, height: 630 }, deviceScaleFactor: 1 });
await page.goto(pathToFileURL(path.join(here, 'og.template.html')).href);
await icons(page);
await page.evaluate(() => document.fonts.ready);
const out = path.join(here, '..', 'public', 'og.png');
await page.screenshot({ path: out });
// The banner at the top of README.md.
const large = await browser.newPage({ viewport: { width: 1200, height: 630 }, deviceScaleFactor: 2 });
await large.goto(page.url());
await icons(large);
await large.evaluate(() => document.fonts.ready);
await large.screenshot({ path: path.join(here, '..', '..', '.github', 'assets', 'banner.png') });
await browser.close();
console.log('og: wrote ' + out);
