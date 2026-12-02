---
title: Show events from a file, a program, or HTTP
description: Send CloudEvents to streamview from a file, from the output of a different program, or with an HTTP request.
sidebar:
  order: 5
---

Use `streamview serve` when your events do not come from Kafka, NATS, or RabbitMQ.

Each event must be a JSON object that has the fields `id`, `source`, and `type`.
See [Event format](/docs/reference/event-format/) for all fields.

## Send events from a file

1. Put one event on each line of a file, for example `events.jsonl`.
2. Run this command:

```
streamview serve events.jsonl --open
```

## Send events from a different program

Use `-` as the file name. streamview then reads from standard input.

```
my-program | streamview serve - --open
```

The program must print one event on each line.

## Send events with HTTP

1. Run `streamview serve --open`.
2. Send a `POST` request to `http://localhost:4747/events`.

The body of the request can be one event, a JSON array of events, or one event on each line.

```
curl -X POST http://localhost:4747/events \
  -d '{"specversion":"1.0","id":"1","source":"/shop","type":"order.placed","data":{"country":"GB"}}'
```

The answer gives the number of events that streamview accepted and rejected:

```
{"accepted":1,"rejected":0}
```

## Keep the events in a different file

streamview stores each event in a SQLite file. The default file is `streamview.db` in the current directory.
To use a different file, add `--db` and a path.

When you start the server again with the same file, it loads the stored events.
Open pages connect again automatically.

## Related

- [Event format](/docs/reference/event-format/)
- [HTTP endpoints](/docs/reference/http-endpoints/)
- [Make test events](/docs/how-to/make-test-events/)
