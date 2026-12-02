---
title: How streamview reads without taking messages
description: Why streamview does not take messages from your services when it reads Kafka and NATS, and where this is not possible.
sidebar:
  order: 1
---

A tool that shows messages must not change what your services get.
streamview only reads. This page explains how that works for each broker, and where the limits are.

## The problem

Some brokers keep a log. A reader of a log does not remove a message, and many readers can read the same message.

Other brokers keep a queue. When one reader gets a message from a queue, the other readers do not get it.
A tool that reads from such a queue takes messages from the service that owns the queue.

Thus the answer is different for each broker.

## Kafka

A Kafka topic is a log. Kafka does not delete a message when a consumer reads it.
Kafka keeps one position, the offset, for each consumer group.

streamview reads as a new consumer group. Each start uses a new group name, unless you give `--group`.
The offsets of your consumer groups do not change, and your services get all their messages.

There are two effects that you can see on the broker:

- The broker shows one more consumer group for each start of streamview.
- The broker sends the data one more time. With many stored messages, this is a load on the broker.

To decrease the load, use `--topics` to read fewer topics, or `--latest` to read only new messages.

## NATS subjects

NATS sends each message to all subscriptions that match its subject.
streamview makes a usual subscription, by default to `>`, which is all subjects.

A usual subscription gets a copy. It does not take the message from other subscribers.
This is also true for a queue group. NATS sends the message to one member of the group, and also to streamview.

A usual subscription has no history. streamview sees only the messages that come after it starts.

## JetStream streams

A JetStream stream stores messages. How streamview reads a stream depends on the retention of the stream.

**Streams with limits retention.** The stream keeps a message until a limit removes it, for example an age limit.
Readers do not remove messages. streamview reads these streams with an ordered consumer, from the first message.
An ordered consumer is temporary. streamview deletes its consumers when it stops.
If streamview cannot delete them, the server removes them after some minutes.

**Work-queue streams.** The stream deletes a message when a consumer gets it.
If streamview reads such a stream, it takes messages from the service that owns the queue.
Thus streamview does not read work-queue streams.

**Interest streams.** The stream keeps a message while consumers need it. A new consumer changes what the stream keeps.
Thus streamview does not read interest streams.

For the last two kinds, streamview uses the usual subscription.
You see their messages when a service publishes them, but you do not see their history.

## Queues such as SQS

In SQS, a reader that gets a message hides it from the other readers, and then deletes it.
There is no method to read such a queue and not change it.

streamview has no adapter for SQS, SNS, or EventBridge.
If your system sends a copy of each message to a different destination, you can send that copy to streamview with HTTP.
See [Show events from a file, a program, or HTTP](/docs/how-to/show-your-own-events/).

## What streamview writes

streamview does not publish messages to Kafka or to NATS.
It writes only to its own SQLite file, and to its adapter directory in `~/.cache/streamview/`.
