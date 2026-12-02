// Shared by every service: the Kafka client, CloudEvents, and small helpers.
import { Kafka, logLevel, Partitioners } from 'kafkajs';
import { randomBytes, randomUUID } from 'node:crypto';

export const SERVICE = process.env.SERVICE || 'service';
const kafka = new Kafka({
  clientId: SERVICE,
  brokers: (process.env.KAFKA_BROKERS || 'redpanda:9092').split(','),
  logLevel: logLevel.WARN,
  retry: { retries: 30, initialRetryTime: 500 },
});

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
export const between = (low, high) => low + Math.random() * (high - low);
export const pick = (options) => options[Math.floor(Math.random() * options.length)];
export const log = (...parts) => console.log(new Date().toISOString(), SERVICE, ...parts);

export async function ensureTopics(topics) {
  const admin = kafka.admin();
  await admin.connect();
  // Six partitions, so a consumer can work on six messages at once.
  const existing = new Set(await admin.listTopics());
  const missing = topics.filter((topic) => !existing.has(topic));
  // Another service may create the same topic at the same moment; that is fine.
  if (missing.length) await admin.createTopics({ topics: missing.map((topic) => ({ topic, numPartitions: 6 })), waitForLeaders: true }).catch(() => {});
  await admin.disconnect();
}

// A CloudEvent in structured JSON form. The trace id is carried from event to event, so
// everything caused by one order shares it.
export function cloudEvent(type, data, { orderId, traceparent } = {}) {
  const traceId = traceparent ? traceparent.split('-')[1] : randomBytes(16).toString('hex');
  return {
    specversion: '1.0',
    id: randomUUID(),
    source: '/services/' + SERVICE,
    type: 'com.acme.' + type,
    time: new Date().toISOString(),
    datacontenttype: 'application/json',
    ...(orderId ? { subject: orderId, correlationid: orderId } : {}),
    traceparent: '00-' + traceId + '-' + randomBytes(8).toString('hex') + '-01',
    data,
  };
}

export async function connectProducer() {
  const producer = kafka.producer({ createPartitioner: Partitioners.DefaultPartitioner });
  await producer.connect();
  return (topic, value, key) => producer.send({ topic, messages: [{ key, value: JSON.stringify(value) }] });
}

// Runs `handler` for each message. Messages on one partition are handled in order, one at
// a time, so a slow handler holds up its partition: that is where consumer lag comes from.
export async function consume(group, topics, handler) {
  const consumer = kafka.consumer({ groupId: group });
  await consumer.connect();
  // A new group starts from the oldest message, so nothing sent before this service was
  // ready is skipped. After that it carries on from where it left off.
  for (const topic of topics) await consumer.subscribe({ topic, fromBeginning: true });
  await consumer.run({
    partitionsConsumedConcurrently: 6,
    eachMessage: async ({ topic, message }) => {
      try {
        await handler(JSON.parse(message.value.toString()), topic);
      } catch (error) {
        log('failed to handle a message on', topic, error.message);
      }
    },
  });
}

// Something that goes wrong for a while: on request, or by itself every few minutes.
export function fault(name, { everyMinutes, forSeconds }) {
  let until = 0;
  const start = (seconds) => { until = Date.now() + seconds * 1000; log('FAULT', name, 'for', seconds, 's'); };
  if (process.env.CHAOS === 'auto') {
    setTimeout(function again() { start(forSeconds); setTimeout(again, everyMinutes * 60_000); }, everyMinutes * 60_000 * between(0.4, 0.9));
  }
  return { active: () => Date.now() < until, start };
}
