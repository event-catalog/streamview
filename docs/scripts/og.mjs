// Make public/og.png (1200 by 630), the image that a link to the website shows.
// It is a picture of scripts/og.template.html. Run: npm run og
import { chromium } from 'playwright-core';
import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';

const here = path.dirname(fileURLToPath(import.meta.url));
const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1200, height: 630 }, deviceScaleFactor: 1 });
await page.goto(pathToFileURL(path.join(here, 'og.template.html')).href);
await page.evaluate(() => document.fonts.ready);
const out = path.join(here, '..', 'public', 'og.png');
await page.screenshot({ path: out });
await browser.close();
console.log('og: wrote ' + out);
