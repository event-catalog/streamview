// The text for /llms.txt and /llms-full.txt: the documentation as plain text, for AI assistants.
// The pages come from the documentation itself, so the two files are always current.
import { getCollection } from 'astro:content';
import { SITE } from './site';

const KINDS = [
  { dir: 'tutorials', title: 'Tutorials', about: 'Lessons for a new user.' },
  { dir: 'how-to', title: 'How-to guides', about: 'The steps for one task.' },
  { dir: 'reference', title: 'Reference', about: 'Exact descriptions of the commands, the formats, and the page.' },
  { dir: 'explanation', title: 'Explanation', about: 'The reasons, the design, and the limits.' },
];

export const SUMMARY = [
  `# ${SITE.name}`,
  '',
  '> streamview shows the events of a system on a live timeline in the browser: the messages of Kafka topics, NATS subjects, and RabbitMQ exchanges, webhooks, and the JSON output of each command. The data does not need a special format. It is open source (Apache-2.0), and it is made by EventCatalog.',
  '',
  '- streamview is one program for macOS and Linux. There is also a container image. The Kafka, NATS, and RabbitMQ commands need Node.js.',
  `- Install: \`${SITE.install}\``,
  '- The documentation is in the program also, for the version that is installed: `streamview docs` gives the list of pages, `streamview docs NAME` gives one page, and `streamview docs --search TEXT` finds a word. Read it before this website, which has the documentation of the latest version.',
  '- Start with made-up events: `streamview demo`',
  '- Kafka: `streamview kafka --brokers localhost:9092`',
  '- NATS: `streamview nats --servers localhost:4222`',
  '- RabbitMQ: `streamview rabbitmq --url amqp://localhost`',
  '- Webhooks: `streamview webhooks`. Give each service the address `/webhooks/NAME`. streamview makes one event from each webhook.',
  '- A file or a different program: `my-program | streamview serve -`, with one CloudEvent or one plain JSON record on each line.',
  '- The output of a command that prints JSON objects, for example a log file: `tail -n +1 -f app.log | streamview serve - --type-field event --time-field ts`',
  '- An archive in an S3 bucket: `aws s3 cp s3://my-bucket/events.json.gz - | streamview serve - --type-field eventType --time-field occurredAt --sort`',
  '- A lane can have an icon of your own. Put an `icon` attribute in the event: an emoji, the address of an image, or a `data:image/` address. For plain JSON records, use `--icon VALUE` for all lanes, or `--icon-field NAME` for a field of the record. `--icon` also takes an image file.',
  '- streamview does not change the offsets of Kafka consumers, and it does not take messages from the queues of other services.',
  `- Source code: ${SITE.github}`,
].join('\n');

export async function pages() {
  const all = (await getCollection('docs')).filter((entry) => !entry.data.draft);
  const order = (entry: (typeof all)[number]) => entry.data.sidebar?.order ?? 99;
  const url = (id: string) => SITE.url + '/' + id.replace(/\/index$/, '') + '/';
  return KINDS.map((kind) => ({
    ...kind,
    entries: all
      .filter((entry) => entry.id.startsWith('docs/' + kind.dir + '/'))
      .sort((a, b) => order(a) - order(b) || a.data.title.localeCompare(b.data.title))
      .map((entry) => ({ title: entry.data.title, description: entry.data.description ?? '', url: url(entry.id), body: (entry.body ?? '').replace(/^import .*$|^<[A-Z].*\/>$/gm, '').trim() })),
  }));
}

// The guides: one page for one search. /llms.txt lists them after the documentation.
export async function guides() {
  return (await getCollection('guides')).map((entry) => ({ title: entry.data.heading, description: entry.data.answer.replace(/`/g, ''), url: `${SITE.url}/guides/${entry.id}/` }));
}
