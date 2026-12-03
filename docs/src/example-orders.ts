// The example file of the tutorial "Send JSON records to streamview": the records of a
// made-up order system, as plain JSON, one on each line.
//
// The records are a function of the clock. Each second of real time has its own orders,
// which are always the same for that second. So a request gives the records of the last
// minutes up to now, and a later request gives the same records again, with newer ones
// after them. A person who asks again and again sees a system that runs continuously.

const SECOND = 1000;
/// How long an order can take from its first record to its last, at most.
const LONGEST_ORDER = 120 * SECOND;
/// The payment service stops for a time, at regular intervals. Its records wait until it
/// starts again, and then come all together.
const OUTAGE_EVERY = 600 * SECOND, OUTAGE_START = 240 * SECOND, OUTAGE_LENGTH = 80 * SECOND;

// A number from 0 to 1 that is always the same for the same two inputs.
function chance(seed: number, salt: number): number {
  let x = (Math.imul(seed | 0, 0x9e3779b1) ^ Math.imul(salt + 1, 0x85ebca6b) ^ Math.floor(seed / 0x100000000)) >>> 0;
  x = Math.imul(x ^ (x >>> 16), 0x7feb352d) >>> 0;
  x = Math.imul(x ^ (x >>> 15), 0x846ca68b) >>> 0;
  return ((x ^ (x >>> 16)) >>> 0) / 0x100000000;
}
const pick = <T>(list: T[], at: number): T => list[Math.floor(at * list.length) % list.length];

type Row = { at: number; text: string };

// The records of the orders that start in one second.
function ordersOf(slot: number, rows: Row[]) {
  const orders = chance(slot, 0) < 0.3 ? 1 : chance(slot, 0) < 0.36 ? 2 : 0;
  for (let k = 0; k < orders; k++) {
    const seed = slot * 2 + k, r = (salt: number) => chance(seed, salt);
    const orderId = 'ord_' + seed.toString(36);
    const amount = Math.round((8 + r(1) * 180) * 100) / 100;
    const add = (at: number, name: string, fields: Record<string, unknown>) =>
      rows.push({ at, text: JSON.stringify({ name, at: new Date(at).toISOString(), orderId, ...fields }) });

    let at = slot * SECOND + Math.floor(r(2) * SECOND);
    // A small number of orders give the total as text. streamview flags them.
    add(at, 'order.placed', { total: r(3) < 0.015 ? amount.toFixed(2) : amount, currency: 'GBP', country: pick(['GB', 'IE', 'FR', 'DE'], r(4)), items: 1 + Math.floor(r(5) * 4) });
    at += 80 + Math.floor(r(6) * 170);
    add(at, 'stock.reserved', { warehouse: pick(['LHR-1', 'MAN-2', 'EDI-1'], r(7)) });

    at += 300 + Math.floor(r(8) * 600);
    const into = ((at % OUTAGE_EVERY) + OUTAGE_EVERY) % OUTAGE_EVERY;
    if (into >= OUTAGE_START && into < OUTAGE_START + OUTAGE_LENGTH) at += OUTAGE_START + OUTAGE_LENGTH - into + Math.floor(r(9) * 3 * SECOND);
    if (r(10) < 0.06) {
      add(at, 'payment.failed', { amount, reason: pick(['card_declined', 'insufficient_funds', 'expired_card'], r(11)) });
      continue;
    }
    add(at, 'payment.authorized', { amount, method: pick(['card', 'card', 'paypal', 'apple_pay'], r(12)) });
    at += 4 * SECOND + Math.floor(r(13) * 5 * SECOND);
    add(at, 'order.shipped', { carrier: pick(['royal-mail', 'dpd', 'evri'], r(14)) });
    at += 50 + Math.floor(r(15) * 250);
    add(at, 'email.sent', { template: 'order-shipped' });
  }
}

/// The records from `minutes` before `now` to `now`, in time sequence, one on each line.
export function exampleOrders(now: number, minutes: number): string {
  const start = now - minutes * 60 * SECOND, rows: Row[] = [];
  for (let slot = Math.floor((start - LONGEST_ORDER) / SECOND); slot <= Math.floor(now / SECOND); slot++) ordersOf(slot, rows);
  return rows.filter((row) => row.at >= start && row.at <= now).sort((a, b) => a.at - b.at).map((row) => row.text + '\n').join('');
}
