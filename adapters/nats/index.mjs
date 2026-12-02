#!/usr/bin/env node
// streamview-source-nats: reads NATS and prints every message as a CloudEvent, one JSON
// object per line, for `streamview serve -`.
//
//   node index.mjs --servers localhost:4222 | streamview serve -
//
// It only listens. A plain subscription gets a copy of every message, also of those that
// go to a queue group, and takes nothing away from the services that use them.
//
// Subjects that a JetStream stream stores are read from the stream instead, with an
// ordered consumer: that gives their history and their real times. Such a consumer is
// temporary; it is deleted when this program stops, or by the server a few minutes later. Everything else comes from the plain subscription, from now on.
//
// A message that already is a CloudEvent is passed through. That is so in both modes of
// the CloudEvents NATS binding: structured (the payload is the whole event as JSON) and
// binary (the attributes are in ce- headers, and the payload is the data). Anything else
// is wrapped: the subject becomes its type.
import { connect, DeliverPolicy } from 'nats';
import { randomBytes } from 'node:crypto';

const args = process.argv.slice(2);
const flag = (name, fallback) => { const at = args.indexOf(name); return at >= 0 && args[at + 1] ? args[at + 1] : fallback; };
if (args.includes('--help')) {
  console.error(`streamview-source-nats

  --servers HOST:PORT[,...]     default localhost:4222
  --subjects SUBJECT[,...]      which subjects to read; default: > (all)
  --depth N                     use only the first N parts of the subject as the type, so
                                that orders.created.eu and orders.created.us are one row
  --latest                      for JetStream streams: start from new messages, not from
                                the beginning
  --no-jetstream                do not read streams; use the plain subscription only
  --correlation-field NAME      for messages that are not CloudEvents: the field that
                                identifies what they belong to, such as orderId
  --type-prefix TEXT            put before the subject to make the type of wrapped messages
  --user NAME --password TEXT   or --token TEXT, or --creds FILE`);
  process.exit(0);
}

const subjects = flag('--subjects', '>').split(',');
const depth = Number(flag('--depth', 0));
const correlationField = flag('--correlation-field', null);
const typePrefix = flag('--type-prefix', '');
const fromBeginning = !args.includes('--latest');
const useJetStream = !args.includes('--no-jetstream');
const session = randomBytes(4).toString('hex');
const note = (...parts) => console.error('[nats]', ...parts);   // stdout is for events only

// Does `subject` match `pattern`, where * stands for one part and > for the rest?
function matches(pattern, subject) {
  const want = pattern.split('.'), have = subject.split('.');
  for (let at = 0; at < want.length; at++) {
    if (want[at] === '>') return have.length > at;
    if (at >= have.length || (want[at] !== '*' && want[at] !== have[at])) return false;
  }
  return want.length === have.length;
}
// Can the two patterns match the same subject? Used to pick the streams worth reading.
function overlap(one, other) {
  const a = one.split('.'), b = other.split('.');
  for (let at = 0; at < Math.max(a.length, b.length); at++) {
    if (a[at] === '>' || b[at] === '>') return at < a.length && at < b.length;
    if (at >= a.length || at >= b.length) return false;
    if (a[at] !== '*' && b[at] !== '*' && a[at] !== b[at]) return false;
  }
  return true;
}
// The server's own traffic: JetStream's API, replies to requests, system accounts.
const internal = (subject) => subject.startsWith('$') || subject.startsWith('_INBOX.') || subject.startsWith('_R_.');

const decoder = new TextDecoder();
let serial = 0;

const isJson = (contentType) => /^(application|text)\/([^;]+\+)?json\b/i.test(contentType.trim());

function toCloudEvent(message, stored) {
  const subject = message.subject;
  const text = decoder.decode(message.data);
  let value;
  try { value = JSON.parse(text); } catch { value = undefined; }
  const group = depth > 0 ? subject.split('.').slice(0, depth).join('.') : subject;

  // Structured mode: the payload is the whole CloudEvent.
  const isCloudEvent = value && typeof value === 'object' && value.specversion && value.id && value.source && value.type;
  if (isCloudEvent) {
    return { broker: 'nats', channel: group, ...(stored ? { stream: stored.stream } : {}), ...value };
  }

  const headers = {};           // header names in lower case -> text
  if (message.headers) {
    for (const [name, values] of message.headers) {
      const lower = name.toLowerCase();
      if (!(lower in headers) && values.length) headers[lower] = values[0];
    }
  }

  // Binary mode: each attribute is a header ce-<name>, the content type is its own header,
  // and the payload is the data. Other headers belong to the sender's own plumbing.
  if (headers['ce-specversion'] && headers['ce-id'] && headers['ce-source'] && headers['ce-type']) {
    const event = { broker: 'nats', channel: group, ...(stored ? { stream: stored.stream } : {}) };
    for (const [name, content] of Object.entries(headers)) {
      if (name.startsWith('ce-') && name.length > 3) event[name.slice(3)] = content;
    }
    // The time is optional in a CloudEvent. Without one the page would put the event at
    // the moment it arrives, so the history of a stream would all be at "now".
    if (!event.time && stored) event.time = new Date(stored.time).toISOString();
    const contentType = headers['content-type'];
    if (contentType) event.datacontenttype = contentType;
    if (message.data.length) {
      // With no content type, CloudEvents says nothing about the data, so JSON is used when it is JSON.
      const asJson = contentType ? isJson(contentType) : true;
      event.data = asJson && value !== undefined ? value : text;
    }
    return event;
  }

  const fromField = correlationField && value && typeof value === 'object' ? value[correlationField] : undefined;
  const correlation = fromField !== undefined ? fromField : headers.correlationid || headers['correlation-id'];
  const traceparent = headers.traceparent;
  return {
    specversion: '1.0',
    // A stored message has a place in its stream, which is the same on every run. A plain
    // message has no identity of its own.
    id: stored ? stored.stream + '-' + stored.seq : session + '-' + ++serial,
    source: stored ? 'nats://stream/' + stored.stream : 'nats://' + group,
    type: typePrefix + group,
    subject,
    ...(stored ? { time: new Date(stored.time).toISOString(), stream: stored.stream } : { time: new Date().toISOString() }),
    broker: 'nats',
    channel: group,
    ...(correlation !== undefined ? { correlationid: String(correlation) } : {}),
    ...(traceparent ? { traceparent } : {}),
    ...(value !== undefined ? { datacontenttype: 'application/json', data: value } : { datacontenttype: 'text/plain', data: text }),
  };
}

async function write(text) {
  // If the reader is slow, wait for it rather than buffering without limit.
  if (text && !process.stdout.write(text)) await new Promise((resolve) => process.stdout.once('drain', resolve));
}
process.stdout.on('error', () => stop());   // the reader went away

// Reading the history of several streams delivers them side by side, each in its own
// order, so messages arrive far out of time order. While catching up, messages are held;
// once every stream has reached where it ended when reading began, they are sorted by time
// and printed. After that, messages are printed as they arrive.
let catchUp = null;             // { waiting: Map<stream, last sequence>, held: [[time, line]], progressAt }
const MAX_HELD = 2_000_000;

async function release() {
  if (!catchUp) return;
  const held = catchUp.held.sort((a, b) => a[0] - b[0]);
  note('caught up:', held.length, 'messages from the streams, sorted by time');
  catchUp = null;
  // In pieces: a history of millions of messages is too long for one string.
  for (let start = 0; start < held.length; start += 5000) {
    let piece = '';
    for (let at = start; at < Math.min(start + 5000, held.length); at++) piece += held[at][1];
    await write(piece);
  }
}
async function emit(time, line, stream, seq) {
  if (!catchUp) return write(line);
  catchUp.held.push([time, line]);
  catchUp.progressAt = Date.now();
  if (stream && seq >= catchUp.waiting.get(stream)) catchUp.waiting.delete(stream);
  if (!catchUp.waiting.size || catchUp.held.length >= MAX_HELD) await release();
}
// A stream that was purged after we looked would never reach its last sequence.
setInterval(() => { if (catchUp && Date.now() - catchUp.progressAt > 5000) release(); }, 1000);

const authentication = {
  ...(flag('--user') ? { user: flag('--user'), pass: flag('--password', '') } : {}),
  ...(flag('--token') ? { token: flag('--token') } : {}),
};
if (flag('--creds')) {
  const { credsAuthenticator } = await import('nats');
  const { readFileSync } = await import('node:fs');
  authentication.authenticator = credsAuthenticator(readFileSync(flag('--creds')));
}

const connection = await connect({
  servers: flag('--servers', 'localhost:4222').split(','),
  name: 'streamview',
  maxReconnectAttempts: -1,     // keep trying: the server may start after we do
  waitOnFirstConnect: true,
  ...authentication,
});
note('connected to', connection.getServer());

// ---- JetStream streams ------------------------------------------------------------
const reading = new Map();      // stream name -> the subjects it stores
const open = [];                // the consumers of the streams being read

// On the way out, remove the temporary consumers rather than leave them to time out.
let stopping = false;
async function stop() {
  if (stopping) return;
  stopping = true;
  await Promise.race([Promise.allSettled(open.map((consumer) => consumer.delete())).then(() => connection.close()), new Promise((resolve) => setTimeout(resolve, 2000))]);
  process.exit(0);
}
process.on('SIGINT', stop);
process.on('SIGTERM', stop);
// When streamview starts this program it holds our standard input open, and never writes
// to it. Its end means that streamview is gone, however that happened.
if (process.env.STREAMVIEW_CHILD) { process.stdin.on('end', stop).on('error', stop).resume(); }

async function readStream(jetstream, info) {
  const name = info.config.name;
  const stored = (info.config.subjects || []).filter((subject) => subjects.some((wanted) => overlap(wanted, subject)));
  if (!stored.length) return;
  // A work-queue stream deletes a message when any consumer gets it, so reading it would
  // take messages away from the service that owns the queue. An interest stream counts
  // its consumers. Leave both alone: the plain subscription still sees their messages as
  // they are published, it just has no history for them.
  if (info.config.retention !== 'limits') {
    note('stream', name, 'is a', info.config.retention, 'stream: not reading it, so that nothing is taken from its consumers. Its subjects come from the plain subscription');
    reading.set(name, []);
    return;
  }
  let consumer;
  try {
    // With no options an ordered consumer starts at the first message. (Asking for that
    // by name, DeliverPolicy.All, makes this client wait forever.)
    consumer = fromBeginning ? await jetstream.consumers.get(name) : await jetstream.consumers.get(name, { deliver_policy: DeliverPolicy.New });
  } catch (error) {
    note('cannot read stream', name + ':', error.message, '· its subjects come from the plain subscription instead');
    reading.set(name, []);
    return;
  }
  reading.set(name, stored);
  if (fromBeginning && info.state.messages > 0) {
    if (!catchUp) catchUp = { waiting: new Map(), held: [], progressAt: Date.now() };
    catchUp.waiting.set(name, info.state.last_seq);
  }
  note('reading stream', name, '(' + stored.join(', ') + ')', fromBeginning ? 'from the beginning: ' + info.state.messages + ' messages' : 'from now');
  (async () => {
    const messages = await consumer.consume();
    open.push(consumer);
    for await (const message of messages) {
      if (!subjects.some((wanted) => matches(wanted, message.subject))) continue;
      const time = Math.round(message.info.timestampNanos / 1e6);
      const line = JSON.stringify(toCloudEvent(message, { stream: name, seq: message.seq, time })) + '\n';
      await emit(time, line, name, message.seq);
    }
  })().catch((error) => {
    note('stream', name, 'stopped:', error.message, '· its subjects come from the plain subscription now');
    reading.set(name, []);
    if (catchUp) catchUp.waiting.delete(name);
  });
}

async function findStreams() {
  let manager;
  try { manager = await connection.jetstreamManager(); } catch { return false; }   // JetStream is not enabled
  const jetstream = connection.jetstream();
  for await (const info of manager.streams.list()) {
    if (!reading.has(info.config.name)) await readStream(jetstream, info);
  }
  return true;
}

let hasJetStream = false;
if (useJetStream) {
  hasJetStream = await findStreams();
  if (!hasJetStream) note('JetStream is not enabled on this server: reading new messages only');
}

// ---- plain subscription -------------------------------------------------------------
const inAStream = (subject) => { for (const stored of reading.values()) if (stored.some((pattern) => matches(pattern, subject))) return true; return false; };
for (const wanted of subjects) {
  const subscription = connection.subscribe(wanted);
  (async () => {
    for await (const message of subscription) {
      if (internal(message.subject) || inAStream(message.subject)) continue;
      // When JetStream hands a stored message to a consumer, that delivery also matches a
      // wide subscription such as ">", and it carries the original subject. It is a second
      // copy of a message we already have from when it was published. Its reply subject,
      // where the consumer acknowledges it, gives it away.
      if (message.reply && message.reply.startsWith('$JS.ACK.')) continue;
      await emit(Date.now(), JSON.stringify(toCloudEvent(message, null)) + '\n');
    }
  })();
}
note('listening on', subjects.join(', '));

// Streams can be created after this starts, so look for new ones every few seconds.
if (hasJetStream) setInterval(() => { findStreams().catch(() => {}); }, 5000);

await connection.closed();
note('the connection closed');
process.exit(0);
