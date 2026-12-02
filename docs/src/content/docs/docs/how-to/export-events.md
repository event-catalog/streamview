---
title: Export events to a file
description: Save the events that the page shows to a file, and send them to a different streamview or to your service.
sidebar:
  order: 11
---

You need a streamview page that shows events from a broker, a file, HTTP, or `streamview demo`.

The file has one CloudEvent on each line. This format has the name NDJSON.

## Save the events in view

1. Make the view that you want to save. Zoom in to a time range, select a set, or add filters.
2. Click the button with three dots at the top right.
3. Click **Export events**.

The browser saves a file. Its name contains the time of the first event and the time of the last event, for example
`streamview-2026-12-02T16-37-18Z-to-2026-12-02T16-38-17Z.ndjson`.

The file contains only the events that the timeline shows:

- Events in the time range of the view.
- Events of the channels in the selected set.
- Events that match the filters.

The events are in the sequence of their time. The page then shows the number of events that it saved.

If the view has more than 100,000 events, the page shows **Too many events to export: zoom in or add a filter**.

## Show the file in a different streamview

Start streamview with the file. For example, do this to look at the events of a bug report.

```
streamview serve streamview-export.ndjson --port 4800
```

The events keep their original times. To see them, click the time range button, and then click **All**.

## Send the file to a server that runs

Send the file to `POST /events` of a streamview server, or to an endpoint of your service that reads NDJSON.

```
curl -X POST --data-binary @streamview-export.ndjson http://localhost:4747/events
```

streamview ignores an event that it has already, because the `source` and the `id` are the same.

## Related

- [Event format](/docs/reference/event-format/)
- [HTTP endpoints: POST /api/export](/docs/reference/http-endpoints/#post-apiexport)
- [Show events from a file, a program, or HTTP](/docs/how-to/show-your-own-events/)
