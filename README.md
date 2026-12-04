<p align="center">
  <a href="https://www.eventcatalog.dev/tools/streamview">
    <img src=".github/assets/banner.png" alt="streamview by EventCatalog. See every event as it happens. Anything that emits JSON, on one live timeline." width="100%">
  </a>
</p>

<p align="center">
  <a href="https://www.eventcatalog.dev/tools/streamview"><strong>Website</strong></a> ·
  <a href="https://streamview-demo.eventcatalog.dev"><strong>Live demo</strong></a> ·
  <a href="https://www.eventcatalog.dev/tools/streamview/docs"><strong>Documentation</strong></a> ·
  <a href="https://www.eventcatalog.dev/tools/streamview/docs/tutorials/see-your-first-events"><strong>Tutorial</strong></a> ·
  <a href="https://www.eventcatalog.dev/tools/streamview/docs/reference/command-line"><strong>Command line</strong></a> ·
  <a href="https://www.eventcatalog.dev"><strong>EventCatalog</strong></a>
</p>

<p align="center">
  <a href="https://github.com/event-catalog/streamview/actions/workflows/ci.yml"><img src="https://github.com/event-catalog/streamview/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-171717" alt="License: Apache-2.0"></a>
</p>

## See every event as it happens

streamview puts anything that emits JSON on one live timeline in your browser.
Debug and visualize events, logs, and streams. It is one program, built in Rust, and it is open source.

It reads Kafka, NATS, and RabbitMQ, accepts webhooks, and reads each command that prints JSON: a log file, a container, a database table, or an API.
Each channel is one lane on the same clock. No schemas are necessary.

streamview only reads. It takes nothing from your services.

- **Find the gap before you read the logs.** A gap, a burst, or a slow consumer shows as a shape on the timeline.
- **Trace one request across your whole system.** Click an event. streamview joins the events that have the same correlation ID, on all channels, and shows the time between each step.
- **See a fault at the moment it starts.** Failures are red. An event with a changed payload is amber. You do not need a query to find them.
- **Find it, mark it, and send it.** Make a set for each flow, write notes on the timeline, and send a link to the view. Embed the view in a page of your own.

## Get started

On macOS or Linux, run these two commands:

```sh
curl -fsSL https://github.com/event-catalog/streamview/releases/latest/download/install.sh | sh
streamview demo
```

The browser opens and shows a mock order system that makes events continuously.

On Windows, or if you do not want to install a program, use Docker:

```sh
docker run --rm -p 127.0.0.1:4747:4747 ghcr.io/event-catalog/streamview
```

Then open `http://localhost:4747`.

### Set up with your AI agent

The documentation is in the program, so an AI coding agent such as Claude Code, Codex, or Cursor can set up streamview with no website.
Tell your agent to install streamview and to run `streamview docs`.
On the [website](https://www.eventcatalog.dev/tools/streamview), **Set up with your agent** copies a full prompt.

### Updates

To get a newer version later, run `streamview update`.
streamview tells you when there is one. To stop that check, set `STREAMVIEW_NO_UPDATE_CHECK=1`.

## Connect your system

```sh
streamview kafka --brokers localhost:9092    # each topic is one lane
streamview nats --servers localhost:4222     # each subject is one lane
streamview rabbitmq --url amqp://localhost   # each routing key is one lane
streamview webhooks                          # webhooks, at /webhooks/NAME
my-program | streamview serve -              # one JSON object on each line
```

The `kafka`, `nats`, and `rabbitmq` commands need Node.js.
Your data does not need a special format. streamview makes an event from each message, webhook, or JSON record.
A topic, a webhook header, or a field that you name gives the event type.

<p align="center">
  <img src=".github/assets/trace.png" alt="The streamview page with one event open. A blue line joins the four events of one request across four lanes. A panel shows the trace, with the time of each step, and the JSON of the event." width="100%">
</p>

## See a real system

The repository has three example systems. Each one starts a real broker, some services, and streamview.

```sh
git clone https://github.com/event-catalog/streamview
cd streamview/examples/kafka   # For NATS: examples/nats. For RabbitMQ: examples/rabbitmq
docker compose up -d --build
```

Then open `http://localhost:4747`. For the NATS example, open `http://localhost:4748`. For the RabbitMQ example, open `http://localhost:4749`.

## Documentation

| Part | Start here |
| --- | --- |
| Tutorials | [See your first events](https://www.eventcatalog.dev/tools/streamview/docs/tutorials/see-your-first-events), [Send JSON records](https://www.eventcatalog.dev/tools/streamview/docs/tutorials/send-json-records), [Watch a Kafka system](https://www.eventcatalog.dev/tools/streamview/docs/tutorials/watch-a-kafka-system), [Watch a NATS system](https://www.eventcatalog.dev/tools/streamview/docs/tutorials/watch-a-nats-system), [Watch a RabbitMQ system](https://www.eventcatalog.dev/tools/streamview/docs/tutorials/watch-a-rabbitmq-system) |
| How-to guides | [Install](https://www.eventcatalog.dev/tools/streamview/docs/how-to/install-streamview), [Connect to Kafka](https://www.eventcatalog.dev/tools/streamview/docs/how-to/connect-to-kafka), [Connect to NATS](https://www.eventcatalog.dev/tools/streamview/docs/how-to/connect-to-nats), [Connect to RabbitMQ](https://www.eventcatalog.dev/tools/streamview/docs/how-to/connect-to-rabbitmq), [Show webhooks](https://www.eventcatalog.dev/tools/streamview/docs/how-to/show-webhooks), [Show events from any command](https://www.eventcatalog.dev/tools/streamview/docs/how-to/show-events-from-any-command), [Follow one order](https://www.eventcatalog.dev/tools/streamview/docs/how-to/follow-one-order), [Run in Docker](https://www.eventcatalog.dev/tools/streamview/docs/how-to/run-in-docker), [Host a public demo](https://www.eventcatalog.dev/tools/streamview/docs/how-to/host-a-public-demo) |
| Reference | [Command line](https://www.eventcatalog.dev/tools/streamview/docs/reference/command-line), [Event format](https://www.eventcatalog.dev/tools/streamview/docs/reference/event-format), [The page](https://www.eventcatalog.dev/tools/streamview/docs/reference/the-page), [HTTP endpoints](https://www.eventcatalog.dev/tools/streamview/docs/reference/http-endpoints), [Storage](https://www.eventcatalog.dev/tools/streamview/docs/reference/storage), [Limits](https://www.eventcatalog.dev/tools/streamview/docs/reference/limits), [Telemetry](https://www.eventcatalog.dev/tools/streamview/docs/reference/telemetry) |
| Explanation | [How streamview reads without taking messages](https://www.eventcatalog.dev/tools/streamview/docs/explanation/how-streamview-reads), [How streamview works](https://www.eventcatalog.dev/tools/streamview/docs/explanation/how-streamview-works), [Flagged events](https://www.eventcatalog.dev/tools/streamview/docs/explanation/flagged-events) |

The documentation is at [eventcatalog.dev/tools/streamview/docs](https://www.eventcatalog.dev/tools/streamview/docs). Its source is in the `docs` directory.
To run the website on your computer:

```sh
cd docs
npm install
npm run dev
```

Then open `http://localhost:4321`.

## Limits

streamview is new. These are the most important limits:

- The Kafka adapter has TLS and a login with a user name and a password. It does not have the IAM login of Amazon MSK or OAuth. The NATS adapter does not use TLS options.
- There is no login. Use `--read-only` if other persons can open the page.
- There is no program for Windows. Use Docker.
- The browser keeps all events in memory. Use `--keep` to delete old events.

The page [Limits](https://www.eventcatalog.dev/tools/streamview/docs/reference/limits) gives the full list.

## Telemetry

streamview sends anonymous usage data: the command, the names of the options, counts of events and lanes, and the features of the page that you use.
It never sends your events, their types, or names, addresses, or paths.
To turn it off, run `streamview telemetry off`, or set `DO_NOT_TRACK=1`.
For each event and property, see [Telemetry](https://www.eventcatalog.dev/tools/streamview/docs/reference/telemetry).

## Build from the source code

You need Rust.

```sh
cargo install --path server    # builds the program and puts it on your path
cargo test --workspace         # runs the tests
```

The build adds the `wasm32-unknown-unknown` Rust target if it is not there.
If you do not want to install the program, run `./build.sh`. The program is then at `target/release/streamview`.

To make a release, change the version in `server/Cargo.toml`, and push a tag with the same version, for example `v0.1.0`.
GitHub then builds the program for macOS and Linux, makes a release with `install.sh`, and publishes the container image.

## Roadmap

See [ROADMAP.md](ROADMAP.md) for the work that we plan.

## License

streamview has the [Apache License, Version 2.0](LICENSE). See also [NOTICE](NOTICE).
The license applies to the code. It does not apply to the names and logos of other products.

<p align="center">
  <sub>A project by <a href="https://www.eventcatalog.dev">EventCatalog</a></sub>
</p>
