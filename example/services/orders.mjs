// Takes orders over HTTP and announces each one on `orders.placed`.
import { createServer } from 'node:http';
import { cloudEvent, connectProducer, ensureTopics, fault, log } from './lib.mjs';

await ensureTopics(['orders.placed']);
const publish = await connectProducer();
// The bad deploy: a release whose serialiser writes the total as text.
const badDeploy = fault('bad-deploy', { everyMinutes: 6, forSeconds: 45 });
let sequence = Date.now() % 100_000_000;

createServer(async (request, response) => {
  const url = new URL(request.url, 'http://orders');
  const reply = (status, body) => { response.writeHead(status, { 'content-type': 'application/json' }); response.end(JSON.stringify(body)); };

  if (request.method === 'POST' && url.pathname === '/chaos/bad-deploy') {
    badDeploy.start(Number(url.searchParams.get('seconds')) || 45);
    return reply(202, { fault: 'bad-deploy' });
  }
  if (request.method !== 'POST' || url.pathname !== '/orders') return reply(404, { error: 'not found' });

  let body = '';
  for await (const chunk of request) body += chunk;
  let order;
  try { order = JSON.parse(body); } catch { return reply(400, { error: 'not JSON' }); }
  if (!Array.isArray(order.items) || !order.items.length) return reply(400, { error: 'an order needs items' });

  const orderId = 'ord_' + (sequence++).toString(36);
  const total = Math.round(order.items.reduce((sum, item) => sum + item.price * item.quantity, 0) * 100) / 100;
  const data = {
    orderId,
    customerId: order.customerId,
    total: badDeploy.active() ? total.toFixed(2) : total,
    currency: order.currency || 'GBP',
    country: order.country,
    items: order.items.length,
  };
  await publish('orders.placed', cloudEvent('orders.placed', data, { orderId }), orderId);
  reply(201, { orderId });
}).listen(8080, () => log('listening on 8080'));
