// Makes the image that a link to a guide shows (1200 by 630), from scripts/og-guide.template.html.
//
//   node scripts/og-guide.mjs              all guides
//   node scripts/og-guide.mjs vercel-logs  one guide
//
// It writes src/assets/guides/NAME/og.png. Put `og: ../../assets/guides/NAME/og.png` in the frontmatter of the guide.
// A guide without `og` uses its first screenshot. The background is the overview screenshot of the guide:
// run it again after `node scripts/guide-screenshots.mjs`.
import { chromium } from 'playwright-core';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';

const here = path.dirname(fileURLToPath(import.meta.url));
const brokers = JSON.parse(readFileSync(path.join(here, '..', 'src', 'data', 'brokers.json'), 'utf8'));
// The icon of a broker, as in the list of channels on the page.
const broker = (kind) => { const icon = brokers[kind], size = Math.round(66 * icon.scale); return `<svg width="${size}" height="${size}" viewBox="${icon.viewBox}" fill="currentColor" fill-rule="evenodd"><path d="${icon.path}"/></svg>`; };

// One entry for each guide: the name of its directory in src/assets/guides/.
// `fault` puts a colored light behind the fault that the overview screenshot shows. A lane is red or amber only if it is red or amber on the page.
const GUIDES = {
  'kafka-topics': {
    mark: broker('kafka'), title: ['Visualize', 'Kafka topics'], text: ['Each topic is one lane', 'on a live timeline.'],
    lanes: [['orders.placed', 'amber'], ['payments.failed', 'red'], ['payments.captured']],
    fault: { left: 700, top: 120, color: '229, 72, 77' },
  },
  'nats-subjects': {
    mark: broker('nats'), title: ['Visualize', 'NATS subjects'], text: ['Each subject is one lane', 'on a live timeline.'],
    lanes: [['orders.created'], ['kitchen.rejected', 'red'], ['delivery.completed', 'amber']],
    fault: { left: 760, top: 170, color: '229, 72, 77' },
  },
  'mqtt-topics': {
    mark: '<span class="word">MQTT</span>', title: ['Visualize', 'MQTT topics'], text: ['Each topic is one lane', 'on a live timeline.'],
    lanes: [['factory/line-2/temperature'], ['factory/batch/started']],
    // The overview of this guide shows no fault: a blue light, as in the image of the website.
    fault: { left: 760, top: 170, color: '50, 145, 255' },
  },
  'vercel-logs': {
    // The mark of Vercel.
    mark: '<svg width="40" height="35" viewBox="0 0 76 65" fill="currentColor"><path d="M37.5274 0L75.0548 65H0L37.5274 0Z"/></svg>',
    title: ['Visualize', 'Vercel logs'], text: ['Requests, functions, and runtime logs', 'on one live timeline.'],
    lanes: [['/api/checkout'], ['/api/checkout error', 'red'], ['info']],
    fault: { left: 760, top: 170, color: '229, 72, 77' },
  },
};

const names = process.argv[2] ? [process.argv[2]] : Object.keys(GUIDES);
for (const name of names) if (!GUIDES[name]) { console.error('usage: node scripts/og-guide.mjs [' + Object.keys(GUIDES).join('|') + ']'); process.exit(1); }

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1200, height: 630 }, deviceScaleFactor: 1 });
for (const name of names) {
  const guide = GUIDES[name];
  await page.goto(pathToFileURL(path.join(here, 'og-guide.template.html')).href);
  await page.evaluate(({ name, guide }) => {
    const escape = (text) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;');
    document.getElementById('shot').src = `../src/assets/guides/${name}/overview.png`;
    document.getElementById('mark').innerHTML = guide.mark;
    document.getElementById('title').innerHTML = guide.title.map(escape).join('<br />');
    document.getElementById('text').innerHTML = guide.text.map(escape).join('<br />');
    document.getElementById('lanes').innerHTML = guide.lanes.map(([lane, color]) => `<span class="${color ?? ''}">${escape(lane)}</span>`).join('');
    const fault = document.getElementById('fault');
    Object.assign(fault.style, { left: guide.fault.left + 'px', top: guide.fault.top + 'px', background: `radial-gradient(closest-side, rgba(${guide.fault.color}, 0.16), transparent)` });
  }, { name, guide });
  await page.evaluate(() => Promise.all([document.fonts.ready, new Promise((done) => { const image = document.getElementById('shot'); if (image.complete) done(); else image.onload = done; })]));
  await page.waitForTimeout(200);
  const out = path.join(here, '..', 'src', 'assets', 'guides', name, 'og.png');
  await page.screenshot({ path: out });
  console.log('og: wrote ' + out);
}
await browser.close();
