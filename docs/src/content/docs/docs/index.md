---
title: What streamview is
description: streamview shows the events of your system on a live timeline in the browser. It reads brokers, webhooks, and each command that prints JSON.
---

streamview shows your events on a live timeline in your browser.
It reads messages from Kafka, NATS, and RabbitMQ, accepts webhooks, and reads anything that prints JSON.
Your data does not need a special format.
Each event type is one row, and the timeline updates while events arrive.

streamview only reads. It does not take messages from your services.

## What you can do with it

- See which channels are active, and which channels stopped.
- Open one event and read its full JSON.
- Follow one order through all the channels that it uses.
- Find the events that have a different shape from the usual events of their channel.
- Write a note at one time on the timeline, and send a link to a different person.

## Where to start

The documentation has four parts. Each part has a different purpose.

| Part | Use it when |
|---|---|
| [Tutorials](/docs/tutorials/see-your-first-events/) | You are new. A tutorial is a lesson that you do step by step. |
| [How-to guides](/docs/how-to/install-streamview/) | You have a task, for example to connect to your Kafka cluster. |
| [Reference](/docs/reference/command-line/) | You need a fact, for example the default of an option. |
| [Explanation](/docs/explanation/how-streamview-reads/) | You want to know why streamview works as it does. |

If you did not use streamview before, start with [See your first events](/docs/tutorials/see-your-first-events/).
You need approximately ten minutes.

To see streamview before you install it, open the [live demo](https://streamview-demo.eventcatalog.dev).
The demo runs in your browser. It shows an order system with made-up events.

## License

streamview is open source. It has the Apache License, Version 2.0.

## Words in this documentation

- **Event**: one message, in the CloudEvents JSON format.
- **Channel**: all events that have the same `type` and come from the same topic, subject, or queue.
- **Lane**: the row on the timeline that shows one channel.
- **Set**: a group of channels that you give a name.
- **Flagged event**: an event that is different from the usual events of its channel.
- **Order**: a group of events that have the same correlation ID.
- **Trace**: the list of the events of one order, in the event panel.
- **Note**: a text that you put at one time on the timeline.
