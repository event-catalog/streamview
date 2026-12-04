// The shop front: people searching, filling carts, and placing orders with the orders
// service over HTTP. Traffic rises and falls, and now and then there is a rush.
import { between, cloudEvent, connectProducer, ensureTopics, log, pick, sleep } from './lib.mjs';

await ensureTopics(['cart.updated', 'search.performed']);
const publish = await connectProducer();
const ORDERS_URL = process.env.ORDERS_URL || 'http://orders:8080';
const BASE_RATE = Number(process.env.ORDERS_PER_SECOND) || 3;
const started = Date.now();

// Orders per second right now: a slow wave, with a twenty-second rush every four minutes.
function rate() {
  const seconds = (Date.now() - started) / 1000;
  const wave = 1 + 0.4 * Math.sin(seconds / 90);
  const rush = seconds % 240 > 200 ? 3 : 1;
  return BASE_RATE * wave * rush;
}
const sku = () => 'SKU-' + Math.floor(between(1000, 1100));

async function placeOrder() {
  const order = {
    customerId: 'cus_' + Math.floor(between(10_000, 99_999)),
    country: pick(['GB', 'GB', 'GB', 'IE', 'FR', 'DE']),
    currency: 'GBP',
    items: Array.from({ length: Math.ceil(between(0, 4)) }, () => ({ sku: sku(), quantity: Math.ceil(between(0, 3)), price: Math.round(between(4, 90) * 100) / 100 })),
  };
  const response = await fetch(ORDERS_URL + '/orders', { method: 'POST', body: JSON.stringify(order) });
  if (!response.ok) log('order rejected', response.status);
}

// Each loop is a stream of independent arrivals at its own rate.
async function every(perSecond, action) {
  for (;;) {
    await sleep((-Math.log(1 - Math.random()) * 1000) / perSecond());
    action().catch((error) => log(error.message));
  }
}
log('shopping at', ORDERS_URL);
every(rate, placeOrder);
every(() => rate() * 4, () => publish('cart.updated', cloudEvent('cart.updated', { cartId: 'crt_' + Math.floor(between(1, 400)), action: pick(['add', 'add', 'remove', 'quantity']), sku: sku() })));
every(() => rate() * 2.5, () => publish('search.performed', cloudEvent('search.performed', { sessionId: 'ses_' + Math.floor(between(1, 900)), device: pick(['mobile', 'mobile', 'desktop', 'tablet']), results: Math.floor(between(0, 200)), latencyMs: Math.floor(between(20, 200)) })));
