---
title: Share a view
description: Send a link that opens the same set, time range, filters, event, and note for a different person.
sidebar:
  order: 13
agent: false
---

The address of the page always describes the current view.
It contains the set, the time range, the filters, the selected event, and the open note.

## Send a link

1. Make the view that you want to show. For example, zoom in and open an event.
2. Click **Share**. The panel shows the link.
3. Click **Copy link**.
4. Send the link to a different person.

That person sees the same view, if they can connect to your server.

To send only one order, open an event of the order and click **Share** above the trace.
See [Follow one order](/docs/how-to/follow-one-order/#send-the-order-to-a-different-person).

## Let other computers connect

By default, the server accepts connections only from the same computer.
To accept connections from other computers, start streamview with `--host 0.0.0.0`.

```
streamview kafka --brokers localhost:9092 --host 0.0.0.0
```

:::caution
There is no login. Each person who can open the page can read all events.
Without `--read-only`, each person can also change sets and notes, and can send events.
:::

## Related

- [Embed a view](/docs/how-to/embed-a-view/)
- [The page: what the link contains](/docs/reference/the-page/#what-the-link-contains)
- [Host a public demo](/docs/how-to/host-a-public-demo/)
