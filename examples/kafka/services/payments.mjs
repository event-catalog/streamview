// Charges each order through a payment gateway, which is sometimes slow and sometimes down.
import { createServer } from 'node:http';
import { between, cloudEvent, connectProducer, consume, ensureTopics, fault, log, pick, sleep } from './lib.mjs';

await ensureTopics(['orders.placed', 'payments.authorized', 'payments.captured', 'payments.failed']);
const publish = await connectProducer();
const outage = fault('gateway-outage', { everyMinutes: 9, forSeconds: 60 });
let paymentSequence = Date.now() % 100_000_000;

await consume('payments', ['orders.placed'], async (event) => {
  const { orderId, total } = event.data;
  const context = { orderId, traceparent: event.traceparent };
  const paymentId = 'pay_' + (paymentSequence++).toString(36);
  const method = pick(['card', 'card', 'card', 'paypal', 'apple_pay']);

  // While the gateway is down this handler keeps retrying, which holds up its partition.
  // Orders pile up in Kafka, and are worked through when the gateway comes back.
  let attempts = 0;
  while (outage.active()) {
    attempts++;
    if (attempts === 1 || Math.random() < 0.02) {
      await publish('payments.failed', cloudEvent('payments.failed', { orderId, paymentId, amount: total, method, reason: 'gateway_unavailable', willRetry: true }, context), orderId);
    }
    await sleep(500);
  }
  await sleep(between(100, 400)); // the gateway call

  if (Math.random() < 0.04) {
    const reason = pick(['card_declined', 'insufficient_funds', 'fraud_suspected']);
    await publish('payments.failed', cloudEvent('payments.failed', { orderId, paymentId, amount: total, method, reason, willRetry: false }, context), orderId);
    return;
  }
  // `amount` is passed through as received, so a bad total from orders spreads here too.
  await publish('payments.authorized', cloudEvent('payments.authorized', { orderId, paymentId, amount: total, method }, context), orderId);
  // Capture happens a little later and does not hold up the next order.
  setTimeout(() => {
    publish('payments.captured', cloudEvent('payments.captured', { orderId, paymentId, amount: total, method }, context), orderId).catch((error) => log('capture failed', error.message));
  }, between(500, 2000));
});
log('consuming orders.placed');

createServer((request, response) => {
  const url = new URL(request.url, 'http://payments');
  if (request.method === 'POST' && url.pathname === '/chaos/outage') {
    outage.start(Number(url.searchParams.get('seconds')) || 60);
    response.writeHead(202).end('{"fault":"gateway-outage"}');
  } else {
    response.writeHead(404).end();
  }
}).listen(8081);
