#!/usr/bin/env node
// streamview-source-kafka: reads Kafka topics and prints every message as a CloudEvent,
// one JSON object per line, for `streamview serve -`.
//
//   node index.mjs --brokers localhost:19092 | streamview serve -
//
// A message that already is a CloudEvent is passed through, with the topic added as its
// channel. Anything else is wrapped: the topic becomes its type, and the Kafka timestamp
// its time. Use --correlation-field to say which field of such messages ties them together.
import { Kafka, logLevel } from 'kafkajs';
import { randomBytes } from 'node:crypto';

const args = process.argv.slice(2);
const flag = (name, fallback) => { const at = args.indexOf(name); return at >= 0 && args[at + 1] ? args[at + 1] : fallback; };
if (args.includes('--help')) {
  console.error(`streamview-source-kafka

  --brokers HOST:PORT[,...]     default localhost:9092
  --topics REGEX                which topics to read; default: all but internal ones
  --group NAME                  consumer group; default: a new one each run
  --latest                      start from new messages, not from the beginning
  --correlation-field NAME      for messages that are not CloudEvents: the field that
                                identifies what they belong to, such as orderId
  --type-prefix TEXT            put before the topic to make the type of wrapped messages`);
  process.exit(0);
}

const topicPattern = new RegExp(flag('--topics', '^[^_]'));   // topics starting with _ are the broker's own
const correlationField = flag('--correlation-field', null);
const typePrefix = flag('--type-prefix', '');
const fromBeginning = !args.includes('--latest');
const groupId = flag('--group', 'streamview-' + randomBytes(4).toString('hex'));
const note = (...parts) => console.error('[kafka]', ...parts);   // stdout is for events only

// When streamview starts this program it holds our standard input open, and never writes
// to it. Its end means that streamview is gone, however that happened.
if (process.env.STREAMVIEW_CHILD) { process.stdin.on('end', () => process.exit(0)).on('error', () => process.exit(0)).resume(); }

const kafka = new Kafka({ clientId: 'streamview', brokers: flag('--brokers', 'localhost:9092').split(','), logLevel: logLevel.ERROR, retry: { retries: 20 } });

function toCloudEvent(topic, partition, message) {
  const text = message.value ? message.value.toString() : '';
  let value;
  try { value = JSON.parse(text); } catch { value = undefined; }
  const key = message.key ? message.key.toString() : undefined;

  const isCloudEvent = value && typeof value === 'object' && value.specversion && value.id && value.source && value.type;
  if (isCloudEvent) {
    return { broker: 'kafka', channel: topic, ...(key ? { partitionkey: key } : {}), ...value };
  }
  const correlation = correlationField && value && typeof value === 'object' ? value[correlationField] : undefined;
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
    ...(value !== undefined ? { datacontenttype: 'application/json', data: value } : { datacontenttype: 'text/plain', data: text }),
  };
}

const admin = kafka.admin();
await admin.connect();
const matching = async () => (await admin.listTopics()).filter((topic) => topicPattern.test(topic)).sort();

// Catching up on a topic's history delivers one partition's backlog, then another's, so
// messages arrive far out of time order. While catching up, messages are held; once every
// partition has reached where it ended when reading began, they are sorted by time and
// printed. After that, messages are printed as they arrive.
let catchUp = null;             // { waiting: Map<'topic/partition', end offset>, held: [[time, line]], progressAt }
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

let consumer = null, reading = [];
async function read(topics) {
  if (consumer) await consumer.disconnect();
  const added = topics.filter((topic) => !reading.includes(topic));
  reading = topics;

  // Only topics not read before have a backlog to catch up on.
  if (fromBeginning && added.length) {
    const waiting = new Map();
    for (const topic of added) {
      for (const { partition, high, low } of await admin.fetchTopicOffsets(topic)) {
        if (Number(high) > Number(low)) waiting.set(topic + '/' + partition, Number(high));
      }
    }
    if (waiting.size) catchUp = { waiting, held: catchUp ? catchUp.held : [], progressAt: Date.now() };
  }

  consumer = kafka.consumer({ groupId });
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
setInterval(() => { if (catchUp && Date.now() - catchUp.progressAt > 5000) release(); }, 1000);

// Topics can appear after this starts, so look for new ones every few seconds.
for (;;) {
  const topics = await matching();
  if (topics.length && topics.join() !== reading.join()) await read(topics);
  else if (!topics.length && !reading.length) note('no matching topics yet');
  await new Promise((resolve) => setTimeout(resolve, 5000));
}
