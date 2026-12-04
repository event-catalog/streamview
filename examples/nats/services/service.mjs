// A small food-delivery system on NATS. One file, four roles (ROLE=storefront, kitchen,
// courier or notifier). The services only talk through NATS, with plain JSON messages:
//
//   orders.created       JetStream stream ORDERS       storefront
//   kitchen.accepted     JetStream stream KITCHEN      kitchen, for each order
//   kitchen.ready        JetStream stream KITCHEN      kitchen, when the food is cooked
//   kitchen.rejected     JetStream stream KITCHEN      kitchen, when it is too busy
//   delivery.assigned    JetStream stream DELIVERY     courier
//   delivery.completed   JetStream stream DELIVERY     courier
//   notify.sms           JetStream work queue NOTIFY   courier -> notifier
//   notify.sent          plain NATS, not stored        notifier
//   telemetry.courier.N  plain NATS, not stored        courier positions
//   search.performed     plain NATS, not stored        storefront
//
// Two things go wrong on their own: a dinner rush that the kitchen cannot keep up with,
// and a bad release of the courier service that sends a distance as text.
import { connect, AckPolicy, RetentionPolicy, nanos } from 'nats';

const ROLE = process.env.ROLE || 'storefront';
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const between = (low, high) => low + Math.random() * (high - low);
const pick = (options) => options[Math.floor(Math.random() * options.length)];
const log = (...parts) => console.log(new Date().toISOString(), ROLE, ...parts);

const connection = await connect({ servers: process.env.NATS_URL || 'nats:4222', name: ROLE, maxReconnectAttempts: -1, waitOnFirstConnect: true });
const manager = await connection.jetstreamManager();
const jetstream = connection.jetstream();
const encode = (value) => new TextEncoder().encode(JSON.stringify(value));

// Every service makes sure the streams exist; whoever is first creates them.
const TWO_HOURS = nanos(2 * 60 * 60 * 1000);
for (const [name, subjects, retention] of [
  ['ORDERS', ['orders.>'], RetentionPolicy.Limits],
  ['KITCHEN', ['kitchen.>'], RetentionPolicy.Limits],
  ['DELIVERY', ['delivery.>'], RetentionPolicy.Limits],
  ['NOTIFY', ['notify.sms'], RetentionPolicy.Workqueue],
]) {
  await manager.streams.add({ name, subjects, retention, max_age: TWO_HOURS }).catch(() => {});
}

const store = (subject, value) => jetstream.publish(subject, encode(value)).catch((error) => log('publish failed', subject, error.message));
const say = (subject, value) => connection.publish(subject, encode(value));

// Runs `handler` for each stored message, many at a time, and acknowledges when it is done.
async function consume(stream, durable, subject, handler, atOnce) {
  await manager.consumers.add(stream, { durable_name: durable, ack_policy: AckPolicy.Explicit, filter_subject: subject, max_ack_pending: atOnce }).catch(() => {});
  const consumer = await jetstream.consumers.get(stream, durable);
  const messages = await consumer.consume({ max_messages: atOnce });
  for await (const message of messages) {
    let value;
    try { value = JSON.parse(new TextDecoder().decode(message.data)); } catch { message.term(); continue; }
    handler(value).then(() => message.ack(), (error) => { log('failed', error.message); message.nak(2000); });
  }
}

// A fault that comes round on its own: `length` seconds in every `period`, starting at `offset`.
const during = (period, offset, length) => () => (Date.now() / 1000 + period - offset) % period < length;

if (ROLE === 'storefront') {
  const rate = Number(process.env.ORDERS_PER_SECOND || 3);
  let next = Math.floor(Date.now() / 1000) % 1_000_000 * 10;
  log('placing about', rate, 'orders a second');
  (async () => { for (;;) { await sleep(between(0, 2000 / (rate * 3))); say('search.performed', { query: pick(['pizza', 'sushi', 'burger', 'curry', 'tacos']), results: Math.floor(between(0, 40)), device: pick(['ios', 'android', 'web']) }); } })();
  for (;;) {
    await sleep(between(0, 2000 / rate));
    const orderId = 'ord_' + String(++next).padStart(8, '0');
    store('orders.created', { orderId, restaurant: pick(['Napoli', 'Sakura', 'Smash', 'Spice Route', 'El Camino']), city: pick(['London', 'Leeds', 'Bristol']), items: 1 + Math.floor(between(0, 5)), total: Math.round(between(8, 60) * 100) / 100 });
  }
}

if (ROLE === 'kitchen') {
  const rush = during(420, 120, 70);     // seventy seconds in every seven minutes
  await consume('ORDERS', 'kitchen', 'orders.created', async (order) => {
    if (rush() && Math.random() < 0.15) return store('kitchen.rejected', { orderId: order.orderId, restaurant: order.restaurant, reason: 'too_busy' });
    await sleep(between(200, 800));
    await store('kitchen.accepted', { orderId: order.orderId, restaurant: order.restaurant, station: pick(['grill', 'oven', 'cold', 'fryer']) });
    // In a rush every dish takes much longer, and the kitchen can only cook so many at once.
    await sleep(rush() ? between(9000, 16000) : between(2000, 6000));
    await store('kitchen.ready', { orderId: order.orderId, restaurant: order.restaurant, city: order.city });
  }, 24);
}

if (ROLE === 'courier') {
  const badRelease = during(540, 300, 45);   // forty-five seconds in every nine minutes
  (async () => { for (;;) { await sleep(120); const courier = 1 + Math.floor(between(0, 12)); say('telemetry.courier.' + courier, { courier, lat: 51.5 + between(-0.1, 0.1), lon: -0.12 + between(-0.1, 0.1), speedKmh: Math.round(between(0, 40)) }); } })();
  await consume('KITCHEN', 'courier', 'kitchen.ready', async (order) => {
    await sleep(between(500, 3000));
    const courier = 1 + Math.floor(between(0, 12));
    await store('delivery.assigned', { orderId: order.orderId, courier, vehicle: pick(['bike', 'scooter', 'car']) });
    await sleep(between(5000, 18000));
    const distanceKm = Math.round(between(0.5, 9) * 10) / 10;
    await store('delivery.completed', { orderId: order.orderId, courier, distanceKm: badRelease() ? distanceKm + ' km' : distanceKm, city: order.city });
    await store('notify.sms', { orderId: order.orderId, template: 'delivered' });
  }, 200);
}

if (ROLE === 'notifier') {
  await consume('NOTIFY', 'notifier', 'notify.sms', async (request) => {
    await sleep(between(100, 600));
    say('notify.sent', { orderId: request.orderId, medium: 'sms', template: request.template });
  }, 50);
}
