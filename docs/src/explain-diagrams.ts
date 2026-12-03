// The diagrams of the page "How streamview reads without taking messages".
// Each label must be true for the current code. The text of the page gives the details:
// src/content/docs/docs/explanation/how-streamview-reads.mdx
// Gray is what your system does. Blue is what streamview adds. Amber is what streamview cannot do.

export type ExplainKind = 'problem' | 'kafka' | 'nats' | 'jetstream' | 'rabbitmq' | 'sqs' | 'writes';

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
// Approximate widths of the two text sizes, to find a label that is too long for its box at build time.
const NAME = 7.9, SUB = 6.4;

function node(x: number, y: number, w: number, name: string, sub: string, cls = '') {
  const need = Math.max(name.length * NAME, sub.length * SUB) + 32;
  if (need > w) throw new Error(`explain-diagrams: "${name} / ${sub}" needs ${Math.ceil(need)}px, the box has ${w}px`);
  return `<g class="node ${cls}"><rect x="${x}" y="${y}" width="${w}" height="64" rx="10"/><text x="${x + 16}" y="${y + 27}" class="name">${esc(name)}</text><text x="${x + 16}" y="${y + 47}" class="sub">${esc(sub)}</text></g>`;
}
const text = (x: number, y: number, s: string, cls: string, anchor = 'start') => `<text x="${x}" y="${y}" class="${cls}" text-anchor="${anchor}">${esc(s)}</text>`;
const note = (x: number, y: number, s: string) => `<g class="notes"><rect x="${x}" y="${y - 5}" width="8" height="1.5"/><text x="${x + 16}" y="${y}">${esc(s)}</text></g>`;
function pill(cx: number, cy: number, s: string, cls = '') {
  const w = Math.ceil(s.length * 6.5) + 28;
  return `<g class="pill ${cls}"><rect x="${cx - w / 2}" y="${cy - 14}" width="${w}" height="28" rx="14"/><text x="${cx}" y="${cy + 4.5}" text-anchor="middle">${esc(s)}</text></g>`;
}
const cell = (x: number, y: number, w: number, s: string, cls = '') => `<g class="cell ${cls}"><rect x="${x}" y="${y}" width="${w}" height="38" rx="6"/><text x="${x + w / 2}" y="${y + 24}" text-anchor="middle">${esc(s)}</text></g>`;
const cross = (x: number, y: number) => `<path class="cross" d="M${x - 5} ${y - 5}l10 10M${x + 5} ${y - 5}l-10 10"/>`;

function build(kind: ExplainKind, height: number, alt: string, body: (h: { wire: (d: string, tone?: string, moving?: number) => string }) => string) {
  let count = 0;
  const dots: string[] = [];
  const wire = (d: string, tone = '', moving = -1) => {
    const id = `xd-${kind}-${count++}`;
    if (moving >= 0) dots.push(`<circle r="2.6" class="dot ${tone}"><animateMotion dur="2.4s" begin="${moving}s" repeatCount="indefinite"><mpath href="#${id}"/></animateMotion></circle>`);
    return `<path id="${id}" class="wire ${tone}" d="${d}" marker-end="url(#xd-${kind}-head${tone ? '-' + tone : ''})"/>`;
  };
  const head = (tone: string) => `<marker id="xd-${kind}-head${tone ? '-' + tone : ''}" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto"><path d="M1 1 7 4 1 7" class="head ${tone}"/></marker>`;
  const inner = body({ wire });
  return { alt, viewBox: `0 0 800 ${height}`, svg: `<defs>${head('')}${head('own')}${head('warn')}</defs>${inner}<g class="dots" aria-hidden="true">${dots.join('')}</g>` };
}

export function diagram(kind: ExplainKind) {
  switch (kind) {
    case 'problem':
      return build(kind, 236, 'Two drawings. A log has six messages and two readers. Each reader has its own position, and no message is removed. A queue has six messages. Reader A gets the first message, which is then gone from the queue, and reader B does not get it.', ({ wire }) => {
        const cells = (x0: number, gone = -1) => [1, 2, 3, 4, 5, 6].map((n, i) => cell(x0 + i * 58, 58, 52, String(n), i === gone ? 'gone' : '')).join('');
        return [
          text(20, 30, 'A log', 'name'), text(20, 48, 'Readers do not remove messages.', 'sub'), cells(20),
          wire('M278 134V100'), text(278, 150, 'Reader A is here', 'label', 'middle'),
          wire('M104 134V100'), text(104, 150, 'Reader B is here', 'label', 'middle'),
          note(20, 190, 'Each reader has its own position.'), note(20, 214, 'All readers get all messages.'),
          '<path class="rule" d="M400 20V220"/>',
          text(432, 30, 'A queue', 'name'), text(432, 48, 'A read removes the message.', 'sub'), cells(432, 5),
          wire('M748 100V134', '', 0), text(748, 150, 'Reader A gets it', 'label', 'end'),
          text(432, 150, 'Reader B does not get it', 'label warn'),
          note(432, 190, 'One reader gets each message.'), note(432, 214, 'Then the message is gone from the queue.'),
        ].join('');
      });

    case 'kafka':
      return build(kind, 226, 'A Kafka topic with ten messages, at the offsets 0 to 9. Your consumer group is at offset 8. streamview reads with a consumer group of its own, from offset 0. The offset of your group does not change.', ({ wire }) => [
        text(20, 30, 'One Kafka topic', 'name'), text(20, 48, 'A log. Each message has an offset.', 'sub'),
        ...Array.from({ length: 10 }, (_, i) => cell(20 + i * 77, 60, 67, String(i))),
        `<path id="xd-kafka-run" class="wire own" d="M53 108H740"/>`,
        '<circle r="3" class="dot own"><animateMotion dur="5s" repeatCount="indefinite"><mpath href="#xd-kafka-run"/></animateMotion></circle>',
        wire('M53 150V116', 'own'), pill(128, 166, "streamview's own group", 'own'),
        wire('M669 150V116'), pill(669, 166, 'Your consumer group'),
        note(20, 206, 'streamview reads from the first stored message.'), note(432, 206, 'The offset of your group does not change.'),
      ].join(''));

    case 'nats':
      return build(kind, 270, 'Your service publishes a message to a NATS subject. NATS sends it to a subscriber, to one member of a queue group, and also to streamview. streamview gets a copy through a subscription of its own.', ({ wire }) => [
        wire('M190 135H298', '', 0), wire('M480 125C540 125 540 52 598 52', '', 0.6), wire('M480 135H598', '', 0.6), wire('M480 145C540 145 540 218 598 218', 'own', 0.6),
        node(20, 103, 170, 'Your service', 'publishes a message'),
        node(300, 103, 180, 'NATS subject', 'such as orders.placed', 'strong'),
        node(600, 20, 180, 'A subscriber', 'gets the message'),
        node(600, 103, 180, 'A queue group', 'one member gets it'),
        node(600, 186, 180, 'streamview', 'gets a copy', 'own'),
        note(20, 216, 'A usual subscription has no history.'), note(20, 240, 'streamview sees new messages only.'),
      ].join(''));

    case 'jetstream':
      return build(kind, 262, 'Three kinds of JetStream stream. For a stream with limits retention, streamview uses an ordered consumer and shows the history and new messages. For a work-queue stream and for an interest stream, streamview makes no consumer. It uses the usual subscription and shows new messages only.', ({ wire }) => {
        const row = (y: number, name: string, sub: string, how: string, why: string, result: string, history: boolean) => [
          wire(`M246 ${y + 32}H288`, history ? 'own' : 'warn', history ? 0 : -1), history ? '' : cross(266, y + 32),
          wire(`M540 ${y + 32}H598`, 'own', history ? 0.5 : 0),
          node(20, y, 226, name, sub), node(290, y, 250, how, why, history ? 'own' : 'dashed'), node(600, y, 180, result, history ? 'from the first message' : 'no history', 'own'),
        ].join('');
        return [
          row(18, 'Limits retention', 'keeps a message until a limit', 'An ordered consumer', 'temporary, and it removes nothing', 'History and new', true),
          row(99, 'Work-queue stream', 'deletes a message after a read', 'No consumer on the stream', 'a read takes the message', 'New messages only', false),
          row(180, 'Interest stream', 'keeps what consumers need', 'No consumer on the stream', 'a consumer changes what it keeps', 'New messages only', false),
        ].join('');
      });

    case 'rabbitmq':
      return build(kind, 284, 'Your service publishes a message to a RabbitMQ exchange. The exchange puts a copy in the queue of your service, and your service consumes it. The exchange also puts a copy in a temporary queue that streamview makes, and streamview reads that queue. A message that goes directly to a queue does not go through the exchange, and streamview does not see it without the tracer.', ({ wire }) => [
        wire('M100 68V34H557V66', 'warn'), text(328, 24, 'directly to a queue: not visible without --trace', 'label warn', 'middle'),
        wire('M180 100H238', '', 0), wire('M410 100H468', '', 0.5), wire('M610 100H648', '', 1),
        wire('M325 132V186', 'own', 0.5), wire('M410 220H468', 'own', 1),
        node(20, 68, 160, 'Your service', 'publishes'),
        node(240, 68, 170, 'Exchange', 'copies to each queue', 'strong'),
        node(470, 68, 140, 'A queue', 'of your service'),
        node(650, 68, 130, 'Your service', 'consumes'),
        node(240, 188, 170, 'A temporary queue', 'made by streamview', 'own'),
        node(470, 188, 140, 'streamview', 'only reads', 'own'),
        note(20, 206, 'There is no history.'), note(20, 230, 'New messages only.'),
        note(640, 206, 'The queue is gone'), text(656, 224, 'when streamview stops.', 'notePlain'),
      ].join(''));

    case 'sqs':
      return build(kind, 250, 'Your service sends a message to an SQS queue. Your consumer gets the message, and the queue hides it and then deletes it. streamview cannot read the queue and not change it, thus it has no adapter. If your system sends a copy of each message with HTTP to the address /events, streamview shows the copy.', ({ wire }) => [
        wire('M200 52H298', '', 0), wire('M490 52H598', '', 0.6),
        wire('M395 84V128', 'warn'), cross(395, 142), text(412, 146, 'no read is possible without a change', 'label warn'),
        wire('M200 202H598', 'own', 0.3), pill(400, 202, 'HTTP: POST /events', 'own'),
        node(20, 20, 180, 'Your service', 'sends a message'),
        node(300, 20, 190, 'SQS queue', 'hides, then deletes', 'strong'),
        node(600, 20, 180, 'Your consumer', 'gets the message'),
        node(20, 170, 180, 'Your system', 'sends a copy'),
        node(600, 170, 180, 'streamview', 'shows the copy', 'own'),
      ].join(''));

    case 'writes':
      return build(kind, 314, 'streamview writes to its own SQLite file and to its adapter directory. On RabbitMQ, it makes one temporary queue. It does not publish messages to Kafka, to NATS, or to RabbitMQ.', ({ wire }) => [
        wire('M200 157C262 157 256 46 318 46', 'own', 0), wire('M200 157C262 157 256 120 318 120', 'own', 0.4), wire('M200 157C262 157 256 194 318 194', 'own', 0.8),
        wire('M200 157C262 157 256 268 318 268', 'warn'), cross(259, 222),
        node(20, 125, 180, 'streamview', 'only reads', 'own'),
        node(320, 14, 300, 'Its own SQLite file', 'the events that it keeps'),
        node(320, 88, 300, '~/.cache/streamview/', 'the Kafka, NATS, and RabbitMQ adapters'),
        node(320, 162, 300, 'One temporary queue', 'on RabbitMQ, with its connections'),
        node(320, 236, 300, 'Messages on your brokers', 'streamview does not publish', 'dashed'),
      ].join(''));
  }
}
