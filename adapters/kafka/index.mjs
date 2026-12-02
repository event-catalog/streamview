#!/usr/bin/env node
// streamview-source-kafka: reads Kafka topics and prints every message as a CloudEvent,
// one JSON object per line, for `streamview serve -`.
//
//   node index.mjs --brokers localhost:19092 | streamview serve -
//
// A message that already is a CloudEvent is passed through, with the topic added as its
// channel. That is so in both modes of the CloudEvents Kafka binding: structured (the
// value is the whole event as JSON) and binary (the attributes are in ce_ headers, and the
// value is the data). Anything else is wrapped: the topic becomes its type, and the Kafka
// timestamp its time. Use --correlation-field or --correlation-key to say what ties such
// messages together.
import { Kafka, logLevel } from 'kafkajs';
import { randomBytes } from 'node:crypto';

const args = process.argv.slice(2);
const flag = (name, fallback) => { const at = args.indexOf(name); return at >= 0 && args[at + 1] ? args[at + 1] : fallback; };
if (args.includes('--help')) {
  console.error(`streamview-source-kafka

  --brokers HOST:PORT[,...]     default localhost:9092
  --topics REGEX                which topics to read; default: all that do not start with _
  --include-internal            also read internal topics (names that start with __, and
                                _schemas); without it they are never read, also not when
                                --topics matches them
  --group NAME                  consumer group; default: a new one each run. A name that
                                was used before continues from where that group stopped
  --latest                      start from new messages, not from the beginning
  --correlation-field NAME      for messages that are not CloudEvents: the field that
                                identifies what they belong to, such as orderId
  --correlation-key             for messages that are not CloudEvents and have no other
                                correlation ID: use the message key as the correlation ID
  --type-prefix TEXT            put before the topic to make the type of wrapped messages`);
  process.exit(0);
}

// Internal topics hold the broker's own records, such as the offsets of every consumer
// group. A --topics pattern that is a little too wide would bring in thousands of them,
// so they are only read when asked for by name of the flag.
const includeInternal = args.includes('--include-internal');
const isInternal = (topic) => topic.startsWith('__') || topic === '_schemas';
const topicsGiven = flag('--topics', null);
const topicPattern = new RegExp(topicsGiven || (includeInternal ? '' : '^[^_]'));   // topics starting with _ are the broker's own
const correlationField = flag('--correlation-field', null);
// The key is only used on request: many topics have a few keys for millions of messages,
// and one correlation ID for all of them would make one giant trace.
const correlationKey = args.includes('--correlation-key');
const typePrefix = flag('--type-prefix', '');
const fromBeginning = !args.includes('--latest');
const namedGroup = flag('--group', null);
const groupId = namedGroup || 'streamview-' + randomBytes(4).toString('hex');
const note = (...parts) => console.error('[kafka]', ...parts);   // stdout is for events only

let consumer = null;
// On the way out, leave the group. If not, the broker waits for this member until its
// session times out, and the next run with the same --group starts half a minute late.
let stopping = false;
async function stop() {
  if (stopping) return;
  stopping = true;
  if (consumer) await Promise.race([consumer.disconnect().catch(() => {}), new Promise((resolve) => setTimeout(resolve, 2000))]);
  process.exit(0);
}
process.on('SIGINT', stop);
process.on('SIGTERM', stop);
// When streamview starts this program it holds our standard input open, and never writes
// to it. Its end means that streamview is gone, however that happened.
if (process.env.STREAMVIEW_CHILD) { process.stdin.on('end', stop).on('error', stop).resume(); }

const kafka = new Kafka({ clientId: 'streamview', brokers: flag('--brokers', 'localhost:9092').split(','), logLevel: logLevel.ERROR, retry: { retries: 20 } });

// A message can have the same header more than once; then kafkajs gives a list.
const headerText = (value) => (Array.isArray(value) ? value[0] : value)?.toString();
const isJson = (contentType) => /^(application|text)\/([^;]+\+)?json\b/i.test(contentType.trim());

// One hint, for the most common reason that the page shows no orders.
let wrapped = 0, correlated = false;
const HINT_AFTER = 200;
function countWrapped(hasCorrelation) {
  if (hasCorrelation) correlated = true;
  if (++wrapped !== HINT_AFTER || correlated) return;
  note('none of the first ' + HINT_AFTER + ' messages has a correlation ID, so the page cannot group them into orders.'
    + (correlationField ? ' --correlation-field ' + correlationField + ' is set, but that field is in none of them.' : '')
    + (correlationKey ? ' --correlation-key is set, but none of them has a key.' : '')
    + ' Use --correlation-field NAME to name the field that related messages share (such as orderId), or --correlation-key to use the message key.');
}

function toCloudEvent(topic, partition, message) {
  const text = message.value ? message.value.toString() : '';
  let value;
  try { value = JSON.parse(text); } catch { value = undefined; }
  const key = message.key ? message.key.toString() : undefined;

  // Structured mode: the value is the whole CloudEvent.
  const isCloudEvent = value && typeof value === 'object' && value.specversion && value.id && value.source && value.type;
  if (isCloudEvent) {
    return { broker: 'kafka', channel: topic, ...(key ? { partitionkey: key } : {}), ...value };
  }

  const headers = {};           // header names in lower case -> text
  for (const [name, raw] of Object.entries(message.headers || {})) {
    const lower = name.toLowerCase();
    if (!(lower in headers)) headers[lower] = headerText(raw);
  }

  // Binary mode: each attribute is a header ce_<name>, the content type is its own header,
  // and the value is the data. Other headers belong to the sender's own plumbing.
  if (headers.ce_specversion && headers.ce_id && headers.ce_source && headers.ce_type) {
    const event = { broker: 'kafka', channel: topic, ...(key ? { partitionkey: key } : {}) };
    for (const [name, content] of Object.entries(headers)) {
      if (name.startsWith('ce_') && name.length > 3 && content !== undefined) event[name.slice(3)] = content;
    }
    // The time is optional in a CloudEvent. Without one the page would put the event at
    // the moment it arrives, so a backlog would all be at "now".
    if (!event.time) event.time = new Date(Number(message.timestamp)).toISOString();
    const contentType = headers['content-type'];
    if (contentType) event.datacontenttype = contentType;
    if (message.value) {
      // With no content type, CloudEvents says nothing about the data, so JSON is used when it is JSON.
      const asJson = contentType ? isJson(contentType) : true;
      event.data = asJson && value !== undefined ? value : text;
    }
    return event;
  }

  const fromField = correlationField && value && typeof value === 'object' ? value[correlationField] : undefined;
  const given = fromField !== undefined && fromField !== null ? fromField : headers.correlationid || headers['correlation-id'];
  const traceparent = headers.traceparent;
  // The page also groups by traceparent, so a message that has one needs no key.
  const correlation = given !== undefined ? given : correlationKey && !traceparent && key ? key : undefined;
  countWrapped(correlation !== undefined || !!traceparent);
  return {
    specversion: '1.0',
    id: topic + '-' + partition + '-' + message.offset,
    source: 'kafka://' + topic,
    type: typePrefix + topic,
    time: new Date(Number(message.timestamp)).toISOString(),
    broker: 'kafka',
    channel: topic,
    ...(key ? { partitionkey: key } : {}),
    ...(correlation !== undefined ? { correlationid: String(correlation) } : {}),
    ...(traceparent ? { traceparent } : {}),
    ...(value !== undefined ? { datacontenttype: 'application/json', data: value } : { datacontenttype: 'text/plain', data: text }),
  };
}

const admin = kafka.admin();
await admin.connect();
let skippedInternal = '';
async function matching() {
  const found = (await admin.listTopics()).filter((topic) => topicPattern.test(topic)).sort();
  if (includeInternal) return found;
  // Only a pattern from the user can match internal topics; say so once, or they would
  // look for messages that never come.
  const skipped = found.filter(isInternal);
  if (topicsGiven && skipped.length && skipped.join() !== skippedInternal) {
    skippedInternal = skipped.join();
    note('not reading', skipped.length, skipped.length === 1 ? 'internal topic' : 'internal topics', 'that --topics matches:', skipped.join(', ') + '. Add --include-internal to read them');
  }
  return found.filter((topic) => !isInternal(topic));
}

// Catching up on a topic's history delivers one partition's backlog, then another's, so
// messages arrive far out of time order. While catching up, messages are held; once every
// partition has reached where it ended when reading began, they are sorted by time and
// printed. After that, messages are printed as they arrive.
let catchUp = null;             // { waiting: Map<'topic/partition', end offset>, held: [[time, line]], progressAt, joined }
const MAX_HELD = 2_000_000;

async function write(text) {
  // If the reader is slow, wait for it rather than buffering without limit.
  if (text && !process.stdout.write(text)) await new Promise((resolve) => process.stdout.once('drain', resolve));
}
// Prints the held backlog in time order. It goes out in pieces: a backlog of millions of
// messages is too long for one string.
async function release() {
  if (!catchUp) return;
  const held = catchUp.held.sort((a, b) => a[0] - b[0]);
  note('caught up:', held.length, 'messages from the backlog, sorted by time');
  catchUp = null;
  for (let start = 0; start < held.length; start += 5000) {
    let piece = '';
    for (let at = start; at < Math.min(start + 5000, held.length); at++) piece += held[at][1];
    await write(piece);
  }
}

let reading = [];
let toldAboutGroup = false;
async function read(topics) {
  if (consumer) await consumer.disconnect();
  const added = topics.filter((topic) => !reading.includes(topic));
  reading = topics;

  // A group with a name keeps its place in the broker. If the name was used before, the
  // broker continues after the last message that group read, whatever --latest says, and
  // the page can stay empty. That is useful, but only when the user knows that it happens.
  const committed = new Map();  // 'topic/partition' -> the next offset of the group
  if (namedGroup && added.length) {
    for (const { topic, partitions } of await admin.fetchOffsets({ groupId, topics: added })) {
      for (const { partition, offset } of partitions) if (Number(offset) >= 0) committed.set(topic + '/' + partition, Number(offset));
    }
  }

  // Only topics not read before have a backlog to catch up on. For a group that continues,
  // the backlog of a partition is only what came after its place; often that is nothing,
  // and then there is nothing to wait for.
  let remaining = 0;
  if ((fromBeginning || committed.size) && added.length) {
    const waiting = new Map();
    for (const topic of added) {
      for (const { partition, high, low } of await admin.fetchTopicOffsets(topic)) {
        const key = topic + '/' + partition;
        let from = Number(low);
        if (committed.has(key)) {
          // A place outside of what the topic holds is not usable: the broker starts again.
          const place = committed.get(key);
          if (place >= Number(low) && place <= Number(high)) from = place;
          else if (!fromBeginning) from = Number(high);
          remaining += Number(high) - from;
        } else if (!fromBeginning) continue;
        if (Number(high) > from) waiting.set(key, Number(high));
      }
    }
    if (waiting.size) catchUp = { waiting, held: catchUp ? catchUp.held : [], progressAt: Date.now(), joined: false };
  }
  if (committed.size && !toldAboutGroup) {
    toldAboutGroup = true;
    note('group "' + groupId + '" was used before: reading continues from where that group stopped ('
      + remaining + ' stored ' + (remaining === 1 ? 'message is' : 'messages are') + ' newer). '
      + (fromBeginning ? 'To read all stored messages' : 'To start from new messages only') + ', use a different name or no --group');
  }

  // A fetch waits at the broker for new messages, and leaving the group waits for the
  // fetch. One second, not the usual five, lets stop() leave in time.
  consumer = kafka.consumer({ groupId, maxWaitTimeInMs: 1000 });
  // A group can take half a minute to let a member in, when an earlier member did not say
  // goodbye. The backlog cannot make progress before that, so the wait below starts here.
  consumer.on(consumer.events.GROUP_JOIN, () => { if (catchUp) { catchUp.joined = true; catchUp.progressAt = Date.now(); } });
  await consumer.connect();
  for (const topic of topics) await consumer.subscribe({ topic, fromBeginning });
  await consumer.run({
    eachBatch: async ({ batch, resolveOffset, heartbeat }) => {
      let out = '';
      for (const message of batch.messages) {
        const line = JSON.stringify(toCloudEvent(batch.topic, batch.partition, message)) + '\n';
        if (catchUp) {
          catchUp.held.push([Number(message.timestamp), line]);
          const key = batch.topic + '/' + batch.partition;
          if (Number(message.offset) >= catchUp.waiting.get(key) - 1) catchUp.waiting.delete(key);
          catchUp.progressAt = Date.now();
          if (!catchUp.waiting.size || catchUp.held.length >= MAX_HELD) await release();
        } else {
          out += line;
        }
        resolveOffset(message.offset);
      }
      await write(out);
      await heartbeat();
    },
  });
  note('reading', topics.length, 'topics:', topics.join(', '));
}
// A partition whose last offsets hold no readable message would never finish catching up.
setInterval(() => { if (catchUp && catchUp.joined && Date.now() - catchUp.progressAt > 5000) release(); }, 1000);

// Topics can appear after this starts, so look for new ones every few seconds.
for (;;) {
  const topics = await matching();
  if (topics.length && topics.join() !== reading.join()) await read(topics);
  else if (!topics.length && !reading.length) note('no matching topics yet');
  await new Promise((resolve) => setTimeout(resolve, 5000));
}
