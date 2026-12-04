// A small bike-rental system on RabbitMQ. One file, four roles (ROLE=web, bookings,
// payments or mailer). The services only talk through RabbitMQ, with plain JSON messages:
//
//   exchange `events` (topic)       booking.requested    web
//                                   booking.confirmed    bookings
//                                   booking.rejected     bookings
//                                   payment.charged      payments
//                                   payment.declined     payments
//                                   email.sent           mailer
//   exchange `payments` (direct)    charge               bookings -> payments
//   exchange `audit` (fanout)       (no routing key)     web, to two queues
//   queue `email.send`              straight to the queue, through the default exchange
//                                                        bookings -> mailer
//
// Two things go wrong on their own: the payment provider has an outage, and a bad release
// of the web service sends the amount as text.
import amqp from 'amqplib';

const ROLE = process.env.ROLE || 'web';
const URL = process.env.RABBITMQ_URL || 'amqp://streamview:streamview@rabbitmq:5672';
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const between = (low, high) => low + Math.random() * (high - low);
const pick = (options) => options[Math.floor(Math.random() * options.length)];
const log = (...parts) => console.log(new Date().toISOString(), ROLE, ...parts);

let connection;
for (;;) {
  try { connection = await amqp.connect(URL, { clientProperties: { connection_name: ROLE } }); break; } catch { await sleep(2000); }
}
connection.on('close', () => process.exit(1));   // the container starts again
const channel = await connection.createChannel();
await channel.prefetch(200);

// Every service makes sure the exchanges exist; whoever is first creates them.
await channel.assertExchange('events', 'topic', { durable: true });
await channel.assertExchange('payments', 'direct', { durable: true });
await channel.assertExchange('audit', 'fanout', { durable: true });

const body = (value) => Buffer.from(JSON.stringify(value));
const options = () => ({ contentType: 'application/json', timestamp: Math.floor(Date.now() / 1000), appId: ROLE });
const publish = (exchange, key, value) => channel.publish(exchange, key, body(value), options());

// Makes a queue of this service's own, binds it, and runs `handler` for each message.
async function consume(queue, exchange, keys, handler) {
  await channel.assertQueue(queue, { durable: true });
  for (const key of keys) if (exchange) await channel.bindQueue(queue, exchange, key);
  await channel.consume(queue, (message) => {
    if (!message) return;
    let value;
    try { value = JSON.parse(message.content.toString()); } catch { channel.ack(message); return; }
    handler(value, message.fields.routingKey).then(() => channel.ack(message), (error) => { log('failed', error.message); channel.nack(message, false, false); });
  });
}

// A fault that comes round on its own: `length` seconds in every `period`, starting at `offset`.
const during = (period, offset, length) => () => (Date.now() / 1000 + period - offset) % period < length;

if (ROLE === 'web') {
  const rate = Number(process.env.BOOKINGS_PER_SECOND || 3);
  const badRelease = during(480, 200, 45);
  let number = Math.floor(Date.now() / 1000) % 1000000 * 10;
  log('sending', rate, 'bookings each second');
  for (;;) {
    const bookingId = 'bk_' + ++number;
    const amount = Math.round(between(2, 28) * 100) / 100;
    publish('events', 'booking.requested', {
      bookingId, bikeId: 'bike_' + Math.floor(between(100, 999)), city: pick(['Leeds', 'Leeds', 'York', 'Bristol', 'Bath']),
      minutes: Math.floor(between(10, 180)), amount: badRelease() ? String(amount) : amount, currency: 'GBP',
    });
    publish('audit', '', { bookingId, action: 'booking.requested', by: 'web' });
    await sleep(-Math.log(1 - Math.random()) * 1000 / rate);
  }
}

if (ROLE === 'bookings') {
  const amounts = new Map();
  await consume('bookings.requests', 'events', ['booking.requested'], async (booking) => {
    amounts.set(booking.bookingId, booking.amount);
    if (amounts.size > 5000) amounts.delete(amounts.keys().next().value);
    await sleep(between(60, 220));
    publish('payments', 'charge', { bookingId: booking.bookingId, amount: Number(booking.amount), currency: 'GBP' });
  });
  await consume('bookings.payments', 'events', ['payment.*'], async (payment, key) => {
    await sleep(between(40, 160));
    if (key === 'payment.charged') {
      publish('events', 'booking.confirmed', { bookingId: payment.bookingId, unlockCode: String(Math.floor(between(1000, 9999))) });
      // Straight to the mailer's queue: no exchange of ours is in between.
      channel.sendToQueue('email.send', body({ bookingId: payment.bookingId, template: 'booking-confirmed' }), options());
    } else {
      publish('events', 'booking.rejected', { bookingId: payment.bookingId, reason: payment.reason });
    }
  });
  // Two readers of the audit messages, as two teams would have.
  await consume('audit.store', 'audit', [''], async () => {});
  await consume('audit.alerts', 'audit', [''], async () => {});
  await channel.assertQueue('email.send', { durable: true });
  log('ready');
}

if (ROLE === 'payments') {
  const outage = during(360, 60, 60);
  await consume('payments.charges', 'payments', ['charge'], async (charge) => {
    const down = outage();
    await sleep(down ? between(900, 2600) : between(180, 600));
    if (Math.random() < (down ? 0.6 : 0.03)) publish('events', 'payment.declined', { bookingId: charge.bookingId, reason: down ? 'provider_unavailable' : 'card_declined' });
    else publish('events', 'payment.charged', { bookingId: charge.bookingId, amount: charge.amount, currency: charge.currency });
  });
  log('ready');
}

if (ROLE === 'mailer') {
  await consume('email.send', null, [], async (email) => {
    await sleep(between(150, 700));
    publish('events', 'email.sent', { bookingId: email.bookingId, template: email.template });
  });
  log('ready');
}
