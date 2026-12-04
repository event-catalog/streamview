// Makes the screenshots of one guide, from a streamview that reads a real system.
//
//   node scripts/guide-screenshots.mjs kafka|nats|mqtt
//
// Before you run it, start the system and a streamview on port 4750, and wait until the faults occurred.
// The setup for each guide is in GUIDES below. It uses the Chrome that is installed on this computer.
import { chromium } from 'playwright-core';
import { mkdirSync } from 'node:fs';

const GUIDES = {
  // cd ../examples/kafka && docker compose up -d --build
  // streamview kafka --brokers localhost:19092 --correlation-field orderId --type-prefix com.acme. --latest --port 4750 --no-open --db /tmp/guide.db
  // After two minutes:   curl -X POST 'localhost:18081/chaos/outage?seconds=60'
  // Three minutes later: curl -X POST 'localhost:18080/chaos/bad-deploy?seconds=45'
  kafka: { dir: 'kafka-topics', incident: { lane: 'payments.captured', kind: 'gap' }, drift: 'orders.placed', trace: { lane: 'orders.placed', steps: 5 } },
  // cd ../examples/nats && docker compose up -d --build
  // streamview nats --servers localhost:14222 --correlation-field orderId --depth 2 --port 4750 --no-open --db /tmp/guide.db
  // The example makes its faults on the clock. Wait ten minutes.
  nats: { dir: 'nats-subjects', incident: { lane: 'kitchen.rejected', kind: 'cluster' }, drift: 'delivery.completed', trace: { lane: 'orders.created', steps: 5 } },
  // A Mosquitto broker on port 1883, with the publisher in ../examples/mqtt/factory.sh, then:
  // mosquitto_sub -h localhost -t '#' -F '%J' -R | streamview serve - --type-field topic --correlation-field payload.batchId --port 4750 --no-open --db /tmp/guide.db
  // drift.png needs the fields of the payload at the top level: put the jq command of the guide between the two, and run with ONLY=drift.
  // The publisher makes its faults on the clock. Wait six minutes.
  mqtt: { dir: 'mqtt-topics', incident: { lane: 'factory/line-2/temperature', kind: 'gap' }, drift: 'factory/line-1/temperature', trace: { lane: 'factory/batch/started', steps: 3 } },
  // Made-up logs of a small shop, in the shape of `vercel logs --json`. The faults are on the clock of the script.
  // node ../examples/vercel/mock-logs.mjs | jq -c -f ../examples/vercel/vercel.jq | streamview serve - --sort --port 4750 --no-open --db /tmp/guide.db
  vercel: { dir: 'vercel-logs', incident: { lane: '/api/checkout error', kind: 'cluster' }, drift: '/api/checkout', trace: { lane: '/api/checkout', steps: 4 } },
};

const guide = GUIDES[process.argv[2]];
if (!guide) { console.error('usage: node scripts/guide-screenshots.mjs ' + Object.keys(GUIDES).join('|')); process.exit(1); }
const url = process.env.STREAMVIEW_URL || 'http://localhost:4750/';
const out = new URL(`../src/assets/guides/${guide.dir}/`, import.meta.url).pathname;
mkdirSync(out, { recursive: true });

const browser = await chromium.launch({ channel: 'chrome', headless: true });
const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 });
const page = await context.newPage();
// The header of the page shows its address. Show the default port, which is what a reader gets.
const ready = async () => { await page.waitForTimeout(2500); await page.evaluate(() => { document.getElementById('crumb').textContent = 'localhost:4747'; }); await page.mouse.move(700, 880); await page.waitForTimeout(400); };
// ONLY=drift (for example) makes one screenshot, from a different streamview.
const only = process.env.ONLY;
const shot = async (name) => { if (only && only !== name) return; await ready(); await page.screenshot({ path: out + name + '.png' }); console.log('wrote', name + '.png'); };
// The page opens the event of a link only after it loaded the events. With many events, that takes some seconds.
const open = async (query) => {
  await page.goto(url + (query ? '?' + query : ''));
  await page.waitForFunction(() => typeof restored !== 'undefined' && restored, null, { timeout: 20000 }).catch(() => {});
  await page.waitForTimeout(1500);
};

await open('');
const found = await page.evaluate((guide) => {
  const lane = (name) => { const index = channels.findIndex((channel) => [channel.address, channel.name, channel.type].includes(name)); if (index < 0) throw new Error('no lane ' + name); return index; };
  const read = (index) => { const list = []; for (let i = 0; wasm.sv_event(index, i); i++) list.push(readEvent()); return list; };
  // Use only the last run of the system: a stream can keep messages from an earlier run, before a gap.
  const times = channels.flatMap((_, index) => read(index).map((event) => event.time)).sort((a, b) => a - b);
  let first = times[0];
  for (let i = times.length - 1; i > 0; i--) if (times[i] - times[i - 1] > 60000) { first = times[i]; break; }
  const last = times[times.length - 1];
  const events = (index) => read(index).filter((event) => event.time >= first);
  // The incident: the longest gap in a lane, or the largest group of events in a lane.
  const marks = events(lane(guide.incident.lane));
  let incident = { length: 0 };
  if (guide.incident.kind === 'gap') {
    for (let i = 1; i < marks.length; i++) if (marks[i].time - marks[i - 1].time > incident.length) incident = { length: marks[i].time - marks[i - 1].time, from: marks[i - 1].time, to: marks[i].time };
  } else {
    let start = 0;
    for (let i = 1; i <= marks.length; i++) if (i === marks.length || marks[i].time - marks[i - 1].time > 20000) {
      // The last group with five or more events.
      if (i - start >= 5) incident = { count: i - start, from: marks[start].time, to: marks[i - 1].time };
      start = i;
    }
  }
  const flagged = events(lane(guide.drift)).filter((event) => event.violation);
  const middle = flagged[Math.floor(flagged.length / 2)];
  // An order with enough steps, away from the incident.
  let order = null;
  for (const event of events(lane(guide.trace.lane))) {
    if (event.violation || event.correlation < 0) continue;
    select(event, false);
    if (event.chain.length >= guide.trace.steps && (event.time < incident.from - 30000 || event.time > incident.to + 30000)) { order = traceLink(event).split('?')[1]; break; }
  }
  select(null);
  return { first, last, incident, flagged: middle ? { seq: middle.seq, time: middle.time } : null, order };
}, guide);
console.log(JSON.stringify(found));

// 1. All lanes.
const span = Math.min(found.last - found.first, 12 * 60000);
await open(`from=${Math.round(found.last - span - 3000)}&to=${Math.round(found.last + 2000)}`);
await shot('overview');
// 2. The incident, with some time before and after it.
const room = Math.max(50000, (found.incident.to - found.incident.from) * 0.8);
await open(`from=${Math.round(found.incident.from - room)}&to=${Math.round(found.incident.to + room)}`);
await shot('incident');
// 3. A flagged event, open.
if (found.flagged) { await open(`from=${Math.round(found.flagged.time - 20000)}&to=${Math.round(found.flagged.time + 20000)}&event=${found.flagged.seq}`); await shot('drift'); }
else console.log('no flagged event: no drift.png');
// 4. The trace of one order.
if (found.order) { await open(found.order); await shot('trace'); } else console.log('no order with enough steps: no trace.png');

await browser.close();
