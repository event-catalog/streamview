---
title: Limits
description: What streamview does not do, and the limits of the current version.
sidebar:
  order: 6
---

## Access

- There is no login. Each person who can open the page can read all events.
- Without `--read-only`, each person who can open the page can send events and change sets and notes.
- The server does not give HTTPS.
- The server accepts connections only from the same computer, unless you add `--host`.

## Connections to brokers

- The Kafka adapter has TLS and a login with a user name and a password (`plain`, `scram-sha-256`, `scram-sha-512`). We tested them with a Redpanda broker, not with a hosted Kafka service.
- The Kafka adapter does not have the IAM login of Amazon MSK, OAuth, or Kerberos.
- The NATS adapter does not have TLS options.
- We did not test the `--user`, `--token`, and `--creds` options of the NATS adapter against a server that has authentication.
- streamview does not read a NATS work-queue stream or an interest stream. It shows only the new messages of their subjects.
- The RabbitMQ adapter has no history. It shows only the messages that come after it starts.
- The RabbitMQ adapter does not see a message that goes directly to a queue, unless you use `--trace`.
- We did not test the RabbitMQ adapter with TLS (`amqps://`).
- There are no adapters for SNS, SQS, or EventBridge. streamview shows their icons if an event has that `broker` value.

## Size

- Without `--keep`, the server never deletes events. The memory and the SQLite file become larger with time.
- The browser keeps all events in memory.
- **Export events** saves a maximum of 100,000 events to one file.
- **Export events** does not show in the mock day, which is `streamview` without a command.
- With many stored Kafka messages, the first read takes some minutes.
- The adapters hold a maximum of 2 million old messages while they sort them by time.

## The page

- Open a maximum of five pages for one server address in one browser. With more pages, the page cannot save or load data.
- When streamview deletes old events, each open page loads the events again. The selected event closes.
- If two persons save notes at the same time, one note can be lost.
- With real events, the timeline shows your local time. With the mock day, it shows UTC.

## Flagged events

- With real events, a flagged event shows a change in shape. It does not show a schema error.
- streamview does not load schemas.

## Tests

- We did not test the file `fly.toml` on Fly.io.
- We tested the adapters with Node.js version 24.
