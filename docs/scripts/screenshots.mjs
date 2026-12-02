// Makes the screenshots of the real streamview page, for the landing page and the documentation.
//
//   streamview demo --port 4750 --no-open      (in a different terminal; wait 20 minutes for a full history)
//   npm run screenshots
//
// It uses the Chrome that is installed on this computer.
import { chromium } from 'playwright-core';
import { mkdirSync } from 'node:fs';

const url = process.env.STREAMVIEW_URL || 'http://localhost:4750/';
const out = new URL('../src/assets/screens/', import.meta.url).pathname;
mkdirSync(out, { recursive: true });

const browser = await chromium.launch({ channel: 'chrome', headless: true });
const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 });
const page = await context.newPage();
const shot = async (name) => { await page.waitForTimeout(700); await page.screenshot({ path: out + name + '.png' }); console.log('wrote', name + '.png'); };
const blur = async () => { await page.evaluate(() => document.activeElement && document.activeElement.blur()); await page.waitForTimeout(200); };
const panelOpen = () => page.evaluate(() => document.getElementById('modal').classList.contains('open'));

// The preset ranges are in the menu of the time range button.
const preset = async (number) => { await page.click('#range'); await page.click('#p' + number); };

await page.goto(url);
await page.waitForTimeout(4000);

// 1. All of the history: the payment outage (red) and the bad release (amber) show.
await preset(0);
await shot('overview');

// 2. One event, with its trace.
await preset(3);
await page.waitForTimeout(600);
const box = await page.locator('#canvas').boundingBox();
const laneY = box.y + 28 + 30;
await page.mouse.move(box.x + box.width * 0.30, laneY);
await page.mouse.down();
await page.mouse.move(box.x + box.width * 0.44, laneY, { steps: 8 });
await page.mouse.up();
await page.waitForTimeout(900);
for (let x = box.x + 120; x < box.x + 500 && !(await panelOpen()); x += 3) await page.mouse.click(x, laneY);
await page.mouse.move(box.x + 300, box.y + 400);
await shot('event');

// 3. A filter from a value of the event.
await page.click('#modal .val[data-key="country"]');
await page.keyboard.press('Escape');
await preset(2);
await shot('filter');
await page.focus('#q');
await page.keyboard.press('Backspace');
await blur();
if (await panelOpen()) await page.click('#m-close');

// 4. Only the flagged events.
await preset(0);
await page.fill('#q', 'is');
await page.waitForTimeout(400);
await shot('suggest');
await page.keyboard.press('Enter');
await page.waitForTimeout(300);
await page.keyboard.press('Enter');
await blur();
await shot('flagged');
await page.focus('#q');
await page.keyboard.press('Backspace');
await blur();

// 5. A note.
await preset(0);
await page.waitForTimeout(500);
await page.mouse.click(box.x + box.width * 0.72, box.y + 28 + 3 * 60 + 30, { button: 'right' });
await page.waitForTimeout(300);
await page.click('#context-menu >> text=Add note here');
await page.fill('#note-text', 'Release 2.4.1 of the payments service finished here.');
await page.fill('#note-author', 'Dana');
await shot('note-edit');
await page.click('#note-pop button[type="submit"]');
await page.waitForTimeout(400);
await page.mouse.move(box.x + box.width * 0.72, box.y + 14);
await shot('notes');

// 6. The set editor.
await page.mouse.move(box.x + 300, box.y + 500);
await page.click('#sets >> text=New set');
await page.fill('#se-name', 'Payments');
for (const name of ['payments.authorized', 'payments.failed', 'payments.captured']) await page.click('#se-list >> text=' + name);
await shot('sets');
await page.click('#se-form button[type="submit"]');
await shot('set-open');

await browser.close();
