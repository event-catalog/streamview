---
title: Follow one order
description: See all events that have the same correlation ID, from an event on the timeline or from the ID.
sidebar:
  order: 7
---

An order is a group of events that have the same correlation ID.
streamview needs a `correlationid` field or a `traceparent` field in each event.
For plain Kafka, NATS, or RabbitMQ messages, start streamview with `--correlation-field`.

## Start from an event

1. Zoom in until you see thin marks.
2. Click a mark.

The panel shows the trace: all events of the same order, with the time between them.
A blue line on the timeline connects these events.

3. Click a step in the trace to go to that event.

## Start from a correlation ID

1. Press `/`, or click the search box.
2. Type or paste the correlation ID.
3. Press Enter.

If streamview has events with this ID, the first item in the list is **Go to correlation ID**. Enter selects it.
streamview zooms to the events of the order, and opens the panel.

The second item in the list is a `correlationid` filter. It shows only the events of this order.

## Show only the events of one order

1. Open an event of the order.
2. Click the underlined value of `correlationid` in the JSON.

The timeline now shows only this order. Click the value again to remove the filter.

## Related

- [Find events with filters](/docs/how-to/find-events-with-filters/)
- [Share a view](/docs/how-to/share-a-view/)
