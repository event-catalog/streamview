---
title: How streamview reads without taking messages
description: Why streamview does not take messages from your services when it reads Kafka, NATS, and RabbitMQ, and where this is not possible.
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

## RabbitMQ

In RabbitMQ, a program publishes a message to an exchange. The exchange puts a copy in each queue that is connected to it.
When a consumer takes a message from a queue, the message is gone from that queue.

Thus streamview must not read a queue of your services. It makes a queue of its own, and connects it to your exchanges.
Each exchange then puts a copy of each message in the queue of streamview. Your queues get their copies as before.

The queue of streamview is temporary. RabbitMQ deletes it when streamview stops, and no messages stay on the server.
The queue also has a maximum length. If streamview is too slow, RabbitMQ deletes the oldest copies in this queue, and the memory of the server does not fill.

This method has two limits:

- **There is no history.** RabbitMQ does not keep messages for a queue that did not exist. streamview sees only the messages that come after it starts.
- **A message that goes directly to a queue is not visible.** Such a message goes through the default exchange, and no program can connect a queue to that exchange.

For the second limit, RabbitMQ has a tracer. When the tracer is on, the server gives a copy of each published message.
streamview reads these copies when you start it with `--trace`. The tracer makes the server slower, thus it is off by default.

A direct exchange gives a queue only the routing keys that the queue asks for, by their exact name.
The adapter asks the management API which routing keys your queues use. It then asks for the same keys.

## Queues such as SQS

In SQS, a reader that gets a message hides it from the other readers, and then deletes it.
There is no method to read such a queue and not change it.

streamview has no adapter for SQS, SNS, or EventBridge.
If your system sends a copy of each message to a different destination, you can send that copy to streamview with HTTP.
See [Show events from a file, a program, or HTTP](/docs/how-to/show-your-own-events/).

## What streamview writes

streamview does not publish messages to Kafka, to NATS, or to RabbitMQ.
On RabbitMQ, it makes one temporary queue and the connections of that queue to your exchanges.
It writes only to its own SQLite file, and to its adapter directory in `~/.cache/streamview/`.
