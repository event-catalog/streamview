# streamview

streamview shows events on a timeline in your browser.
It reads events from a file, from HTTP, from Kafka, or from NATS.
It shows each event type as one row, and it updates while events arrive.

## Quick start

Use one of these three ways. Each way needs one or two commands.

**With Docker, see a real system.** You need only Docker and Git.

```
git clone https://github.com/event-catalog/streamview
cd streamview/example
docker compose up -d --build
```

Then open `http://localhost:4747`.
You see six services that send messages through Kafka topics.
The first build takes some minutes.

**On macOS or Linux, see a live demo.** You need nothing else.

```
curl -fsSL https://github.com/event-catalog/streamview/releases/latest/download/install.sh | sh
streamview demo
```

The browser opens and shows a mock order system that makes events continuously.

**See your own Kafka topics.** You need Node.js.

```
streamview kafka --brokers localhost:9092
```

The browser opens and shows each topic as one row.

For NATS, use `streamview nats --servers localhost:4222`.

The remaining sections give the details.

## Documentation

The `docs` directory contains the website: a landing page, tutorials, how-to guides, reference, and explanation.
To read it on your computer, run these commands:

```
cd docs
npm install
npm run dev
```

Then open `http://localhost:4321`.

## Words in this README

- **Event**: one message, in the CloudEvents JSON format.
- **Channel**: all events that have the same `type`.
- **Lane**: the row on the timeline that shows one channel.
- **Set**: a group of channels that you give a name.
- **Flagged event**: an event that is different from the usual events of its channel.
- **Order**: a group of events that have the same correlation ID.

## Install streamview

On macOS or Linux, run this command:

```
curl -fsSL https://github.com/event-catalog/streamview/releases/latest/download/install.sh | sh
```

The command downloads one program, `streamview`, and puts it in `~/.local/bin`.
The program contains the server, the page, the fonts, and the adapters for Kafka and NATS.

On Windows, or if you do not want to install a program, use the container. You then need only Docker.

```
docker run --rm -p 127.0.0.1:4747:4747 ghcr.io/event-catalog/streamview
```

## Build streamview from the source code

You need Rust. Run this command in this directory:

```
cargo install --path server
```

The command builds the program and puts it on your path.
The build adds the `wasm32-unknown-unknown` Rust target if it is not there.

If you do not want to install the program, run `./build.sh`.
The program is then at `target/release/streamview`.

To build the container image, run `docker build -t streamview .`.

## Make a release

1. Change the version in `server/Cargo.toml`.
2. Make a commit.
3. Make a tag with the same version, for example `git tag v0.1.0`.
4. Push the tag.

GitHub then builds the program for macOS and Linux, makes a release with `install.sh`, and publishes the container image.

## Commands

| Command | What it shows |
|---|---|
| `streamview demo` | A mock order system that makes events continuously. |
| `streamview kafka` | Your Kafka topics. |
| `streamview nats` | Your NATS subjects and JetStream streams. |
| `streamview serve` | Events from a file, from a different program, or from HTTP. |
| `streamview` | One full day of mock data, approximately 5 million events. This view is not live. |

These options work with all five commands:

| Option | What it does |
|---|---|
| `--port` | Gives the port of the page. The default is 4747. |
| `--host` | Gives the address that the server listens on. The default is `127.0.0.1`. |
| `--open` | Opens the browser. |
| `--no-open` | Does not open the browser. |

`demo`, `kafka`, and `nats` open the browser automatically.

The demo makes two faults in each interval of ten minutes: a bad release and a payment outage.
The demo does not keep its events when you stop it.

## Host a demo for other persons

Use `--public` to put the demo on a server that other persons can open.

```
streamview demo --public
```

With `--public`, the demo is different in three ways:

- Visitors cannot send events, and they cannot change data on the server.
- The server keeps only the last hour of events. Its memory does not become larger with time.
- The server accepts connections from other computers.

Each visitor can make sets, colors, pins, and notes. The page keeps them in the browser of that visitor.
Other visitors do not see them.

The container starts the demo by default. To host it, run the container with these arguments:

```
docker run -p 4747:4747 ghcr.io/event-catalog/streamview demo --public
```

The file `fly.toml` is a configuration for Fly.io. We did not test it on Fly.io.

Put the server behind a proxy that gives HTTPS. streamview does not give HTTPS.

You can use the two options separately, with `demo`, `kafka`, `nats`, and `serve`:

| Option | What it does |
|---|---|
| `--read-only` | Refuses new events and changes to sets, colors, pins, and notes. |
| `--keep` | Gives a number of seconds. streamview deletes events that are older, by event time. |

When streamview deletes old events, each open page loads the events again. The selected event closes.

## Show your own events

Run `streamview serve` to show real events.
The server stores each event in a SQLite file.
The default file is `streamview.db` in the current directory.
To use a different file, add `--db` and a path.

### What an event must contain

Each event must be a JSON object with these three fields:

- `id`
- `source`
- `type`

These fields are optional:

| Field | What streamview does with it |
|---|---|
| `time` | Puts the event at this time. If there is no `time`, streamview uses the arrival time. |
| `broker` | Shows the icon for `kafka`, `nats`, `sns`, `sqs`, or `eventbridge`. |
| `channel` | Shows the name of the topic, queue, or bus. |
| `correlationid` | Connects the event to the other events of the same order. |
| `traceparent` | Connects events by trace ID, if there is no `correlationid`. |
| `data` | Gives the fields that you can filter by. |

streamview ignores an event if it already has an event with the same `source` and `id`.

### Send events from a file

Put one event on each line of the file. Then run this command:

```
streamview serve events.jsonl --open
```

### Send events from a different program

Use `-` as the file name. streamview then reads from standard input.

```
my-program | streamview serve - --open
```

### Send events with HTTP

1. Run `streamview serve --open`.
2. Send a `POST` request to `http://localhost:4747/events`.

The body of the request can be one event, a JSON array of events, or one event on each line.

```
curl -X POST http://localhost:4747/events \
  -d '{"specversion":"1.0","id":"1","source":"/shop","type":"order.placed","data":{"country":"GB"}}'
```

### Make test events

The `mock` command prints events for a mock order system. Use it to test your own programs.
`streamview demo` uses the same events.

```
streamview mock --backfill 900 | streamview serve - --open
```

- `--backfill` gives the number of seconds of old events to print first.
- `--rate` gives the number of orders for each second.
- `--once` stops the command after it prints the old events.

### Start the server again

When you start the server again with the same SQLite file, it loads the stored events.
Open pages connect again automatically.

## Show Kafka topics

You need Node.js. We tested version 24.

```
streamview kafka --brokers localhost:9092
```

The first time, the command installs the Kafka adapter. This takes some seconds.
streamview stores the events in `streamview.db`. To use a different file, add `--db` and a path.

streamview reads as a new consumer group. It does not change the offsets of other consumers.
It reads all stored messages first, and sorts them by time. With many messages, this takes some minutes.

| Option | What it does |
|---|---|
| `--brokers` | Gives the broker addresses, with a comma between them. |
| `--topics` | Gives a regular expression. streamview reads only the topics that match. |
| `--latest` | Reads only new messages. Without this option, streamview reads all stored messages first. |
| `--correlation-field` | Gives the field that connects messages that are not CloudEvents, for example `orderId`. |
| `--type-prefix` | Gives the text to put before the topic name, to make the event type. |
| `--group` | Gives the name of the consumer group. |

If a message is not a CloudEvent, streamview puts it in one. The topic name becomes the event type.

## Run the Kafka example

The example is a small order system with a real broker.
It has six services that send messages only through Kafka topics.
It also starts streamview, which reads all the topics.

1. Go to the `example` directory.
2. Run `docker compose up -d --build`.
3. Open `http://localhost:4747`.

The example makes two faults automatically, at intervals of some minutes.
You can also start each fault with a command:

- A bad release, where the orders service sends `total` as text: `curl -X POST 'localhost:18080/chaos/bad-deploy?seconds=45'`
- A payment outage: `curl -X POST 'localhost:18081/chaos/outage?seconds=60'`

To stop the example and delete its data, run `docker compose down -v` in the `example` directory.

## Show NATS subjects

You need Node.js. We tested version 24.

```
streamview nats --servers localhost:4222
```

The first time, the command installs the NATS adapter. This takes some seconds.
streamview stores the events in `streamview.db`. To use a different file, add `--db` and a path.

streamview only listens. It does not take messages from your services.
It reads in two ways:

- **Subjects that a JetStream stream stores.** streamview reads the stream from its first message.
  You see the history, with the time of each message.
- **All other subjects.** streamview subscribes to them. You see only the messages that come after it starts.
  These messages have no time of their own, thus streamview uses the arrival time.

streamview does not read a work-queue stream or an interest stream.
A reader of these streams can take messages from the service that owns them.
streamview subscribes to their subjects instead. You see the new messages, but not the history.

Each subject becomes one row. If your subjects contain IDs, there are too many rows.
Use `--depth` to make a row from only the first parts of the subject.
For example, with `--depth 2`, `telemetry.courier.7` and `telemetry.courier.8` are one row.

| Option | What it does |
|---|---|
| `--servers` | Gives the server addresses, with a comma between them. |
| `--subjects` | Gives the subjects to read, with a comma between them. The default is `>`, which is all subjects. |
| `--depth` | Gives the number of subject parts that make the event type. |
| `--latest` | Reads only new messages from streams. |
| `--no-jetstream` | Does not read streams. streamview subscribes to all subjects instead. |
| `--correlation-field` | Gives the field that connects messages that are not CloudEvents, for example `orderId`. |
| `--type-prefix` | Gives the text to put before the subject, to make the event type. |
| `--user` and `--password` | Give the name and the password for the server. |
| `--token` | Gives the token for the server. |
| `--creds` | Gives the path of a credentials file. |

If a message is not a CloudEvent, streamview puts it in one.
The full subject is in the `subject` field of the event.
streamview also reads the `correlationid` and `traceparent` headers of a message.

## Run the NATS example

The example is a small food-delivery system on a real NATS server with JetStream.
It has four services that send plain JSON messages.
It uses three streams, one work queue, and three subjects that NATS does not store.
It also starts streamview.

1. Go to the `example-nats` directory.
2. Run `docker compose up -d --build`.
3. Open `http://localhost:4748`.

The example makes two faults automatically:

- A busy period in the kitchen. Orders wait, and the kitchen rejects some orders.
- A bad release, where the courier service sends `distanceKm` as text.

To stop the example and delete its data, run `docker compose down -v` in the `example-nats` directory.

## Read the timeline

Time goes from left to right. Each lane shows one channel.

- When the view contains few events, each event is one thin mark.
- When the view contains many events, streamview shows bars. The height of a bar shows the event rate.
- Each lane has its own scale. The text `max` at the right of a lane gives the rate of a full bar.
- The lanes are in the sequence of the order flow. A cause is above its effect.

### What the colors mean

| Color | Meaning |
|---|---|
| Gray | Usual events. |
| Red | A channel that has a name such as "failed", "rejected", or "error". |
| Amber | Flagged events. |
| Blue | The event or note that you selected. |

With mock data, a flagged event does not agree with its schema.
With real events, streamview has no schemas. It learns the usual fields from the first 20 events of each channel.
A flagged event then has a missing field, a new field, or a field of a different type.

## Move in time

| To do this | Do this |
|---|---|
| Zoom in to a time range | Drag across the timeline. |
| Zoom in or out | Turn the mouse wheel. |
| Move left or right | Hold Shift and drag. |
| Go back to the view before | Click the arrow button. |
| Go to a preset range | Click a button such as **Last 5 min**. |
| Follow new events | Click **Live**. |

When **Live** is on, the right edge of the timeline is the current time.
**Live** stops when you drag, select an event, or open a note.

## Look at one event

1. Zoom in until you see thin marks.
2. Click a mark.

A panel opens on the right side. The panel shows:

- The channel, the time, and the ID of the event.
- The trace: all events of the same order, with the time between them.
- The full event as JSON.

Click a step in the trace to go to that event.
Drag the left edge of the panel to change its width.
Press Escape to close the panel.

## Filter the events

You can filter in two ways.

**From the search box:**

1. Press `/`, or click the search box.
2. Select a filter name from the list, for example `broker`.
3. Select a value.

The filter shows as a small label in the search box. You can add more filters.
streamview shows only the events that agree with all the filters.
To remove the last filter, press Backspace in the empty search box.

**From an event:**

1. Open an event.
2. Click an underlined value in the JSON.

To remove that filter, click the value again.

You can filter by these names:

- `broker`, `channel`, `type`, and `source`.
- `is`, with the value `violation`, to see only flagged events.
- `correlationid`, to see only one order.
- A field in `data` that has 24 different values or fewer.

To find one order, type its correlation ID in the search box. Then select **Go to**.

## Make sets

A set shows only the channels that you select. Each set is a tab above the timeline.

1. Click **New set**.
2. Type a name.
3. Select the channels.
4. Click **Save set**.

To change or delete a set, click its tab. Then click **Edit set**.

## Change how lanes look

| To do this | Do this |
|---|---|
| Give a channel a color | Click the icon at the left of the channel name. Then click a color. |
| Keep a lane at the top | Move the pointer over the lane. Then click the pin. |
| Make all lanes small | Click the button with four lines. |

If there are more lanes than the page can show, scroll the channel list.

## Write notes for your team

A note marks one time on the timeline. It shows as a small flag at the top, and a ring on its lane.

**To add a note:**

1. Right-click the timeline at the correct time and lane.
2. Click **Add note here**.
3. Type the note and your name.
4. Click **Save note**.

You can also click **Add note**, and then click the timeline.

**To use a note:**

| To do this | Do this |
|---|---|
| Read a note | Move the pointer over its flag or its ring. |
| Change or delete a note | Click its flag or its ring. |
| Move a note to a different time | Drag its flag or its ring. |
| See all notes | Click **Notes** above the channel list. |
| Go to a note | Click the note in the list. |

## Share a view

The address of the page always describes the current view.
It contains the set, the time range, the filters, the selected event, and the open note.

1. Click **Copy link**.
2. Send the link to a different person.

That person sees the same view, if they can connect to your server.

## Where streamview keeps your settings

| Data | With real events | With mock data |
|---|---|---|
| Events | In the SQLite file | Not stored |
| Sets, colors, pins, and notes | In the SQLite file. All users of the server see them. | In your browser only |

## License

streamview has the Apache License, Version 2.0. See the files `LICENSE` and `NOTICE`.
The license applies to the code. It does not apply to the names and logos of other products.

## Limits

- The server accepts connections only from the same computer, unless you add `--host`.
- There is no login. Without `--read-only`, each person who can open the page can change sets and notes.
- Without `--keep`, the server never deletes events. The memory and the SQLite file become larger with time.
- The browser keeps all events in memory.
- Open a maximum of five pages for one server address in one browser. With more pages, the page cannot save or load data.
- The Kafka adapter does not use TLS or passwords. The NATS adapter does not use TLS options.
- With real events, a flagged event shows a change in shape. It does not show a schema error.
- If two persons save notes at the same time, one note can be lost.
- With real events, the timeline shows your local time. With mock data, it shows UTC.
