---
title: Connect to Kafka
description: Show the messages of your Kafka topics on the timeline, and select the topics that streamview reads.
sidebar:
  order: 2
---

You need the `streamview` program, Node.js, and the address of a broker.

:::caution
The Kafka adapter does not use TLS or passwords. It can connect only to a broker that accepts plain connections.
:::

## Show all topics

Run this command with the address of your broker:

```
streamview kafka --brokers localhost:9092
```

The first time, the command installs the Kafka adapter. This takes some seconds.
The browser then opens, and each topic is one lane.

streamview reads all stored messages first, and sorts them by time.
With many messages, this takes some minutes. The page stays empty during this time.

## Show only new messages

Add `--latest`. streamview then does not read the stored messages.

```
streamview kafka --brokers localhost:9092 --latest
```

## Show only some topics

Add `--topics` with a regular expression. streamview reads only the topics that match.

```
streamview kafka --brokers localhost:9092 --topics '^(orders|payments)\.'
```

## Connect the messages of one order

If your messages are CloudEvents, streamview uses their `correlationid` field.

If your messages are plain JSON, add `--correlation-field` with the name of the field that all messages of one order contain.

```
streamview kafka --brokers localhost:9092 --correlation-field orderId
```

## Keep the events in a different file

streamview stores the events in `streamview.db` in the current directory.
To use a different file, add `--db` and a path.

```
streamview kafka --brokers localhost:9092 --db /var/lib/streamview/kafka.db
```

When you start streamview again with the same file, it loads the stored events and ignores messages that it already has.

## Use more than one broker

Put a comma between the addresses:

```
streamview kafka --brokers broker-1:9092,broker-2:9092
```

## Related

- [Command line: `streamview kafka`](/docs/reference/command-line/#streamview-kafka)
- [How streamview reads without taking messages](/docs/explanation/how-streamview-reads/)
- [Limit how long streamview keeps events](/docs/how-to/limit-kept-events/)
