---
title: Event format
description: The CloudEvents fields that streamview reads, and how the adapters make events from Kafka, NATS, and RabbitMQ messages.
sidebar:
  order: 2
---

streamview reads events in the CloudEvents JSON format. Each event is one JSON object.

## Necessary fields

| Field | Type | What streamview does with it |
|---|---|---|
| `id` | Text | Identifies the event, together with `source`. |
| `source` | Text | Identifies the event, together with `id`. |
| `type` | Text | Gives the channel, together with `broker` and `channel`. Events that have the same values for these three fields are in one lane. |

streamview rejects an event that does not have these three fields.
streamview does not examine the `specversion` field.

## Optional fields

| Field | What streamview does with it |
|---|---|
| `time` | Puts the event at this time. The format is RFC 3339. If there is no `time`, or streamview cannot read it, streamview uses the arrival time. If the time is more than 5 minutes after the current time, streamview also uses the arrival time. |
| `broker` | Shows the icon for `kafka`, `nats`, `rabbitmq`, `sns`, `sqs`, or `eventbridge`. Other values get a general icon. |
| `channel` | Shows the name of the topic, queue, or bus. The same `type` on two topics gives two lanes. |
| `correlationid` | Connects the event to the other events of the same order. |
| `traceparent` | Connects events by trace ID, if there is no `correlationid`. |
| `data` | Gives the fields that you can filter by, and the shape that streamview compares. |

streamview keeps all other fields. The event panel shows the full event.

## Duplicate events

streamview ignores an event if it already has an event with the same `source` and `id`.

## Fields in data

streamview makes a filter from a field in `data` if all these conditions are true:

- The value is text or a boolean.
- The text is 48 characters or shorter.
- The field has 24 different values or fewer in its channel.
- The channel has fewer than 16 such fields.

streamview learns the usual shape of `data` from the first 20 events of each channel.
See [Flagged events](/docs/explanation/flagged-events/).

## Events from Kafka messages

A Kafka message can contain a CloudEvent in two ways. The adapter reads the two ways.

- **Structured mode.** The value of the message is the full CloudEvent as JSON. The adapter keeps it.
- **Binary mode.** The headers of the message contain the fields, with the names `ce_specversion`, `ce_id`, `ce_source`, and `ce_type`. The adapter makes the event from all headers that start with `ce_`. The value of the message becomes `data`. The `content-type` header becomes `datacontenttype`.

The adapter adds `broker` and `channel`, if the event does not have them.
If the message has a key, the adapter adds it as `partitionkey`.
For a binary-mode event that has no `ce_time` header, the adapter uses the timestamp of the message.

If the value is not a CloudEvent, the adapter makes this event:

| Field | Value |
|---|---|
| `specversion` | `1.0` |
| `id` | The topic, the partition, and the offset, for example `orders.placed-0-1523`. |
| `source` | `kafka://` and the topic. |
| `type` | The `--type-prefix` text and the topic. |
| `time` | The timestamp of the message. |
| `broker` | `kafka` |
| `channel` | The topic. |
| `partitionkey` | The key of the message, if there is one. |
| `correlationid` | The first of these that the message has: the value of the `--correlation-field` field, the `correlationid` or `Correlation-Id` header, or the key (only with `--correlation-key`). |
| `traceparent` | The `traceparent` header, if the message has it. |
| `datacontenttype` | `application/json` if the value is JSON. If not, `text/plain`. |
| `data` | The value of the message. |

## Events from NATS messages

If the data of a message is a CloudEvent, the adapter keeps it. This is structured mode.
The adapter also reads binary mode: the headers `ce-specversion`, `ce-id`, `ce-source`, and `ce-type` contain the fields.
The adapter then makes the event from all headers that start with `ce-`, and the data of the message becomes `data`.

The adapter adds `broker` and `channel`, if the event does not have them.
For a message from a stream, it also adds `stream`.

If the data is not a CloudEvent, the adapter makes this event:

| Field | Message from a stream | Other message |
|---|---|---|
| `specversion` | `1.0` | `1.0` |
| `id` | The stream name and the sequence number, for example `ORDERS-1523`. | A random text for this start of the adapter, and a counter. |
| `source` | `nats://stream/` and the stream name. | `nats://` and the subject. |
| `type` | The `--type-prefix` text and the subject. | The same. |
| `subject` | The full subject. | The same. |
| `time` | The time when the stream stored the message. | The arrival time. |
| `stream` | The stream name. | Not there. |
| `broker` | `nats` | `nats` |
| `channel` | The subject. | The same. |
| `correlationid` | See below. | The same. |
| `traceparent` | The `traceparent` header, if there is one. | The same. |
| `datacontenttype` | `application/json` if the data is JSON. If not, `text/plain`. | The same. |
| `data` | The data of the message. | The same. |

With `--depth N`, the adapter uses only the first N parts of the subject in `source`, `type`, and `channel`.
The `subject` field always has the full subject.

The adapter gets `correlationid` from the first of these that has a value:

1. The `--correlation-field` field of the data.
2. The `correlationid` header.
3. The `Correlation-Id` header.

## Events from RabbitMQ messages

If the body of a message is a CloudEvent, the adapter keeps it. This is structured mode.
The adapter also reads binary mode: headers contain the fields `specversion`, `id`, `source`, and `type`.
The names of these headers start with `cloudEvents:`, `cloudEvents_`, `ce-`, or `ce_`.

The adapter adds `broker` and `channel`, if the event does not have them.

If the message is not a CloudEvent, the adapter makes this event:

| Field | Value |
|---|---|
| `specversion` | `1.0` |
| `id` | The `message_id` property. If there is none: a random text for this start of the adapter, and a counter. |
| `source` | `rabbitmq://` and the exchange. |
| `type` | The `--type-prefix` text and the routing key. With `--depth`, only the first parts of the routing key. If there is no routing key, the exchange. |
| `subject` | The full routing key. |
| `time` | The arrival time. If the `timestamp` property is more than 2 seconds different from the arrival time, the adapter uses that property. |
| `broker` | `rabbitmq` |
| `channel` | The exchange. For a message that went directly to a queue: `(default exchange)`. |
| `correlationid` | The first of these that the message has: the value of the `--correlation-field` field, the `correlation_id` property, or the `correlationid` or `Correlation-Id` header. |
| `traceparent` | The `traceparent` header, if the message has it. |
| `datacontenttype` | `application/json` if the body is JSON. If not, the `content_type` property, or `text/plain`. |
| `data` | The body of the message. |

The `timestamp` property of RabbitMQ has no parts of a second. The arrival time is more accurate for a message that came a moment before.

