#!/usr/bin/env node
// streamview-source-rabbitmq: reads RabbitMQ and prints every message as a CloudEvent, one
// JSON object per line, for `streamview serve -`.
//
//   node index.mjs --url amqp://guest:guest@localhost:5672 | streamview serve -
//
// It only listens. In RabbitMQ a message is gone once a consumer of its queue takes it, so
// this program never reads a queue that belongs to your services. It makes a queue of its
// own instead, and binds that queue to your exchanges. An exchange gives every bound queue
// its own copy, so your consumers still get all of theirs. The queue is exclusive and
// auto-delete: when this program stops, the broker deletes it, and nothing piles up.
//
// The price is that there is no history: RabbitMQ keeps no copy of a message for a queue
// that did not exist yet. You see messages from the moment this starts.
//
// A message that goes straight to a queue (through the default exchange) passes no
// exchange that a queue can be bound to. To see those too, turn on the broker's tracer
// (`rabbitmqctl trace_on`) and start this with --trace.
//
// A message that already is a CloudEvent is passed through, in both modes of the
// CloudEvents binding: structured (the body is the whole event as JSON) and binary (the
// attributes are in headers). Anything else is wrapped: the routing key becomes its type.
import amqp from 'amqplib';
import { randomBytes } from 'node:crypto';

const args = process.argv.slice(2);
const flag = (name, fallback) => { const at = args.indexOf(name); return at >= 0 && args[at + 1] ? args[at + 1] : fallback; };
if (args.includes('--help')) {
  console.error(`streamview-source-rabbitmq

  --url URL                     default amqp://localhost. The user, the password and the
                                virtual host go in it: amqp://user:password@host:5672/vhost
                                Use amqps:// for TLS
  --exchanges NAME[,...]        which exchanges to read; default: all that the management
                                API lists, without the broker's own (amq.*)
  --routing-keys KEY[,...]      more routing keys to bind on direct exchanges. With the
                                management API the keys in use are found without this
  --management URL              the management API; default http://HOST:15672, with the
                                user and password of --url
  --no-management               do not use the management API. Then --exchanges is needed
  --trace                       read the broker's tracer instead of the exchanges: every
                                published message, also those sent straight to a queue.
                                The tracer must be on:  rabbitmqctl trace_on
  --depth N                     use only the first N parts of the routing key as the type,
                                so that order.created.eu and order.created.us are one row
  --correlation-field NAME      for messages that are not CloudEvents: the field that
                                identifies what they belong to, such as orderId
  --type-prefix TEXT            put before the routing key to make the type of wrapped messages`);
  process.exit(0);
}

const list = (name) => (flag(name, '') || '').split(',').map((item) => item.trim()).filter(Boolean);
const url = new URL(flag('--url', 'amqp://localhost'));
const wanted = list('--exchanges');
const extraKeys = list('--routing-keys');
const trace = args.includes('--trace');
const depth = Number(flag('--depth', 0));
const correlationField = flag('--correlation-field', null);
const typePrefix = flag('--type-prefix', '');
const session = randomBytes(4).toString('hex');
const note = (...parts) => console.error('[rabbitmq]', ...parts);   // stdout is for events only
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const user = decodeURIComponent(url.username || 'guest'), password = decodeURIComponent(url.password || 'guest');
// In an AMQP address, no path and "/" both mean the default virtual host, which is named "/".
const vhost = url.pathname.length > 1 ? decodeURIComponent(url.pathname.slice(1)) : '/';
const TRACE_EXCHANGE = 'amq.rabbitmq.trace';

// ---- the management API: which exchanges there are, and of what kind ------------------
const useManagement = !args.includes('--no-management');
const management = (flag('--management', null) || (url.protocol === 'amqps:' ? 'https' : 'http') + '://' + url.hostname + ':15672').replace(/\/$/, '');
let managementWorks = null;     // null: not tried yet
async function ask(path) {
  if (!useManagement || managementWorks === false) return null;
  try {
    const response = await fetch(management + '/api/' + path, {
      headers: { authorization: 'Basic ' + Buffer.from(user + ':' + password).toString('base64') },
      signal: AbortSignal.timeout(5000),
    });
    if (!response.ok) throw new Error('status ' + response.status);
    const value = await response.json();
    managementWorks = true;
    return value;
  } catch (error) {
    if (managementWorks === null) {
      managementWorks = false;
      note('cannot use the management API at', management + ':', error.message);
    }
    return null;
  }
}

// ---- messages to CloudEvents ----------------------------------------------------------
const isJson = (contentType) => /^(application|text)\/([^;]+\+)?json\b/i.test(String(contentType).trim());
// The CloudEvents binding for AMQP names its headers cloudEvents:id (older: cloudEvents_id).
// Some producers use the Kafka or HTTP spelling instead.
const CE_PREFIXES = ['cloudevents:', 'cloudevents_', 'ce-', 'ce_'];
let serial = 0;

// One hint, for the most common reason that the page shows no orders.
let wrapped = 0, correlated = false;
const HINT_AFTER = 200;
function countWrapped(hasCorrelation) {
  if (hasCorrelation) correlated = true;
  if (++wrapped !== HINT_AFTER || correlated) return;
  note('none of the first ' + HINT_AFTER + ' messages has a correlation ID, so the page cannot group them into orders.'
    + (correlationField ? ' --correlation-field ' + correlationField + ' is set, but that field is in none of them.' : '')
    + ' Use --correlation-field NAME to name the field that related messages share (such as orderId), or set the correlation_id property when you publish.');
}

// `exchange`, `routingKey`, `properties` and `body` are those of the message as it was
// published, also when it comes to us through the tracer.
function toCloudEvent(exchange, routingKey, properties, body) {
  const text = body.toString('utf8');
  let value;
  try { value = JSON.parse(text); } catch { value = undefined; }
  const channel = exchange || '(default exchange)';
  const group = (depth > 0 ? routingKey.split('.').slice(0, depth).join('.') : routingKey) || channel;

  // Structured mode: the body is the whole CloudEvent.
  if (value && typeof value === 'object' && value.specversion && value.id && value.source && value.type) {
    return { broker: 'rabbitmq', channel, ...value };
  }

  const headers = {};           // header names in lower case -> value
  for (const [name, content] of Object.entries(properties.headers || {})) headers[name.toLowerCase()] = Buffer.isBuffer(content) ? content.toString() : content;
  const contentType = properties.contentType;

  // Binary mode: each attribute is a header, and the body is the data.
  const prefix = CE_PREFIXES.find((prefix) => ['specversion', 'id', 'source', 'type'].every((name) => headers[prefix + name] !== undefined));
  if (prefix) {
    const event = { broker: 'rabbitmq', channel };
    for (const [name, content] of Object.entries(headers)) {
      if (name.startsWith(prefix) && name.length > prefix.length && content !== undefined && typeof content !== 'object') event[name.slice(prefix.length)] = String(content);
    }
    if (contentType) event.datacontenttype = contentType;
    if (body.length) event.data = (contentType ? isJson(contentType) : true) && value !== undefined ? value : text;
    return event;
  }

  const fromField = correlationField && value && typeof value === 'object' ? value[correlationField] : undefined;
  const given = fromField !== undefined && fromField !== null ? fromField : properties.correlationId || headers.correlationid || headers['correlation-id'];
  const traceparent = typeof headers.traceparent === 'string' ? headers.traceparent : undefined;
  countWrapped(given !== undefined || !!traceparent);
  // The timestamp property is in whole seconds (some clients send milliseconds). We get a
  // message a moment after it is published, so "now" is the better time when the two agree:
  // with whole seconds, all messages of one second would be drawn on top of each other.
  const stamp = Number(properties.timestamp), now = Date.now();
  const stated = stamp > 1e11 ? stamp : stamp * 1000;
  const time = new Date(stamp > 0 && (stamp > 1e11 || Math.abs(now - stated) > 2000) ? stated : now);
  return {
    specversion: '1.0',
    // Few producers set a message ID, and a message has no place in a log to name it by.
    id: properties.messageId ? String(properties.messageId) : session + '-' + ++serial,
    source: 'rabbitmq://' + channel,
    type: typePrefix + group,
    ...(routingKey ? { subject: routingKey } : {}),
    time: time.toISOString(),
    broker: 'rabbitmq',
    channel,
    ...(given !== undefined ? { correlationid: String(given) } : {}),
    ...(traceparent ? { traceparent } : {}),
    ...(value !== undefined ? { datacontenttype: 'application/json', data: value } : { datacontenttype: contentType || 'text/plain', data: text }),
  };
}

// The tracer wraps each published message: the routing key is "publish.<exchange>", and
// the headers say where the message went and what its own properties were.
function fromTrace(message) {
  const about = message.properties.headers || {};
  const keys = Array.isArray(about.routing_keys) ? about.routing_keys : [];
  const own = about.properties || {};
  const properties = {
    contentType: own.content_type, messageId: own.message_id, timestamp: own.timestamp,
    correlationId: own.correlation_id, headers: own.headers,
  };
  return toCloudEvent(String(about.exchange_name ?? ''), String(keys[0] ?? ''), properties, message.content);
}

async function write(text) {
  // If the reader is slow, wait for it rather than buffering without limit.
  if (!process.stdout.write(text)) await new Promise((resolve) => process.stdout.once('drain', resolve));
}

// ---- one connection ---------------------------------------------------------------------
let connection = null, stopping = false;
async function stop() {
  if (stopping) return;
  stopping = true;
  // Closing the connection is what deletes our queue.
  if (connection) await Promise.race([connection.close().catch(() => {}), sleep(2000)]);
  process.exit(0);
}
process.on('SIGINT', stop);
process.on('SIGTERM', stop);
process.stdout.on('error', stop);   // the reader went away
// When streamview starts this program it holds our standard input open, and never writes
// to it. Its end means that streamview is gone, however that happened.
if (process.env.STREAMVIEW_CHILD) { process.stdin.on('end', stop).on('error', stop).resume(); }

// Binding to an exchange that does not exist closes the channel, so ask first, on a
// channel that may be lost.
async function exists(exchange) {
  const probe = await connection.createChannel();
  probe.on('error', () => {});
  try { await probe.checkExchange(exchange); await probe.close(); return true; } catch { return false; }
}

async function listen() {
  connection = await amqp.connect(url.href, { clientProperties: { connection_name: 'streamview' } });
  const closed = new Promise((resolve) => connection.once('close', resolve));
  connection.on('error', (error) => note('connection error:', error.message));
  note('connected to', url.host + (vhost === '/' ? '' : ', virtual host ' + vhost));

  const channel = await connection.createChannel();
  channel.on('error', (error) => note('channel error:', error.message));
  // Our own queue. Exclusive and auto-delete: the broker deletes it when we go. The length
  // limit is for the broker's sake: if we cannot keep up, it drops the oldest copies of ours
  // and does not fill its memory. It has no effect on the queues of your services.
  const { queue } = await channel.assertQueue('', { exclusive: true, autoDelete: true, arguments: { 'x-max-length': 100000, 'x-overflow': 'drop-head' } });
  await channel.prefetch(1000);

  const bound = new Set();      // 'exchange\nkey' -> bound already
  const told = new Set();       // things said once
  const once = (key, ...parts) => { if (!told.has(key)) { told.add(key); note(...parts); } };
  async function bind(exchange, key) {
    const id = exchange + '\n' + key;
    if (bound.has(id)) return false;
    await channel.bindQueue(queue, exchange, key);
    bound.add(id);
    return true;
  }

  async function bindTracer() {
    await bind(TRACE_EXCHANGE, 'publish.#');
    const about = await ask('vhosts/' + encodeURIComponent(vhost));
    if (about && about.tracing === false) once('trace-off', 'the tracer is off, so no messages will come. Turn it on with:  rabbitmqctl trace_on' + (vhost === '/' ? '' : ' -p ' + vhost));
    else once('trace', 'reading the tracer: every message that is published, also those sent straight to a queue');
  }

  // Finds the exchanges and binds our queue to each, so that every message gets a copy.
  async function bindExchanges() {
    const found = await ask('exchanges/' + encodeURIComponent(vhost));
    const bindings = found ? await ask('bindings/' + encodeURIComponent(vhost)) : null;
    let exchanges;
    if (found) {
      exchanges = found.filter((exchange) => exchange.name && (wanted.length ? wanted.includes(exchange.name) : !exchange.name.startsWith('amq.')));
      for (const name of wanted) if (!found.some((exchange) => exchange.name === name)) once('missing ' + name, 'there is no exchange', name, '(yet)');
    } else {
      if (!wanted.length) throw new Error('without the management API, name the exchanges to read with --exchanges NAME[,...]');
      exchanges = [];
      for (const name of wanted) {
        if (await exists(name)) exchanges.push({ name, type: 'unknown' });
        else once('missing ' + name, 'there is no exchange', name, '(yet)');
      }
    }
    for (const { name, type } of exchanges) {
      let added = false;
      if (type === 'direct' || type === 'unknown') {
        // A direct exchange only gives a queue the routing keys it asked for, by exact
        // name. So ask for every key that a queue of your services asked for.
        const inUse = (bindings || []).filter((binding) => binding.source === name && binding.destination !== queue).map((binding) => binding.routing_key);
        for (const key of new Set([...inUse, ...extraKeys])) added = (await bind(name, key)) || added;
        if (type === 'direct' && !inUse.length && !extraKeys.length) once('direct ' + name, 'exchange', name, 'is a direct exchange with no bindings: name its routing keys with --routing-keys');
      }
      if (type !== 'direct') {
        // "#" is every routing key on a topic exchange. Fanout and headers exchanges do not
        // look at the key, and a binding with no header arguments matches every message.
        added = (await bind(name, '#')) || added;
        if (type === 'unknown') once('unknown ' + name, 'exchange', name + ': its kind is not known without the management API. If it is a direct exchange, name its routing keys with --routing-keys');
        else if (!['topic', 'fanout', 'headers'].includes(type)) once('kind ' + name, 'exchange', name, 'is of the kind', type + ': this may not give a copy of every message');
      }
      if (added) note('reading exchange', name, type === 'unknown' ? '' : '(' + type + ')');
    }
    if (!bound.size) once('nothing', 'no exchanges to read yet');
  }

  const refresh = trace ? bindTracer : bindExchanges;
  await refresh();
  // Exchanges and bindings can be made after this starts, so look again every few seconds.
  const timer = setInterval(() => { refresh().catch((error) => note('cannot look for exchanges:', error.message)); }, 10000);

  // Messages are printed in the order they came, and acknowledged when printed: if the
  // reader is slow, the broker holds the rest in our queue.
  let chain = Promise.resolve();
  await channel.consume(queue, (message) => {
    if (!message) return;       // the broker cancelled us; the connection closes next
    chain = chain.then(async () => {
      const event = trace ? fromTrace(message) : toCloudEvent(message.fields.exchange, message.fields.routingKey, message.properties, message.content);
      await write(JSON.stringify(event) + '\n');
      channel.ack(message);
    }).catch(() => {});
  });
  note(trace ? 'listening to the tracer' : 'listening');

  await closed;
  clearInterval(timer);
  connection = null;
}

// Keep trying: the broker may start after we do, and may restart.
let failures = 0;
for (;;) {
  try {
    await listen();
    if (stopping) break;
    note('the connection closed: connecting again');
    failures = 0;
  } catch (error) {
    if (stopping) break;
    if (/--exchanges/.test(error.message)) { note(error.message); process.exit(2); }
    if (failures++ % 15 === 0) note('cannot connect to', url.host + ':', error.message, '· trying again');
    if (connection) { await connection.close().catch(() => {}); connection = null; }
  }
  await sleep(2000);
}
