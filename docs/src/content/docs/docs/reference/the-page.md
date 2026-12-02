---
title: The page
description: The parts of the streamview page, its colors, its mouse and keyboard actions, its filter names, and its link.
sidebar:
  order: 4
---

## The timeline

Time goes from left to right. Each lane shows one channel.

- When the view contains few events, each event is one thin mark.
- When the view contains many events, the lane shows bars. The height of a bar shows the event rate.
- The height of a bar uses a square-root scale, and each lane has its own scale.
- The text `max` at the right of a lane gives the rate of a full bar.
- The lanes are in the sequence of the order flow. A cause is above its effect.

The text below a channel name gives the broker, the event rate, and the number of events in the view.

## Colors

| Color | Meaning |
|---|---|
| Gray | Usual events. |
| Red | A channel that has a name such as "failed", "rejected", "error", "declined", "timeout", or "dead letter". |
| Amber | Flagged events. |
| Blue | The event or note that you selected, and the line that connects the events of its order. |

You can give a channel a different color. Flagged events stay amber.

## Top of the page

| Part | What it shows |
|---|---|
| Search box | The filters. |
| **Window** | The time range of the view. |
| **Events** | The number of events in the view, and the number of all events. |
| Tabs | **All channels**, and one tab for each set. |

## Mouse actions

| To do this | Do this |
|---|---|
| Zoom in to a time range | Drag across the timeline. |
| Zoom in or out | Turn the mouse wheel. |
| Move left or right | Hold Shift and drag. |
| Go back to the view before | Click the arrow button. |
| Go to a preset range | Click **All**, **Last hour**, **Last 5 min**, or **Last 30 s**. |
| Follow new events | Click **Live**. |
| Open an event | Click a thin mark. |
| Go to a different event of the order | Click a step in the trace. |
| Add a filter from an event | Click an underlined value in the JSON. |
| Copy the event | Click **Copy JSON**. |
| Change the width of the panel | Drag the left edge of the panel. |
| Add a note | Right-click the timeline. Then click **Add note here**. |
| Open a note | Click its flag or its ring. |
| Move a note | Drag its flag or its ring. |
| Give a channel a color | Click the icon at the left of the channel name. |
| Keep a lane at the top | Move the pointer over the lane. Then click the pin. |
| Make all lanes small | Click the button with four lines. |
| Copy the link of the view | Click **Copy link**. |

When **Live** is on, the right edge of the timeline is the current time.
**Live** stops when you drag, select an event, or open a note.

## Keyboard actions

| Key | What it does |
|---|---|
| `/` | Puts the cursor in the search box. |
| Arrow Down, Arrow Up | Move in the list of the search box. |
| Enter | Selects the item in the list. |
| Backspace | In the empty search box, removes the last filter. |
| Escape | Closes the open item: the list, the note, the color menu, or the event panel. |

## The event panel

The panel shows these parts:

- The channel, the broker, and a label: **Usual shape** or **Shape drift**.
- The type, the source, the time, the ID, the correlation ID, and the size of the event.
- The trace: all events of the same order, with the time after the first event.
- The full event as JSON.

With the mock day (`streamview` with no command), the labels are **Conforms to schema** and **Schema violation**.

## Filter names

| Name | Values |
|---|---|
| `broker` | The `broker` field of the events. |
| `channel` | The `channel` field of the events. |
| `type` | The `type` field of the events. |
| `source` | The `source` field of the events. |
| `is` | `violation`: shows only flagged events. |
| `correlationid` | One correlation ID: shows only one order. |
| A field in `data` | A value of that field. See [Event format](/docs/reference/event-format/#fields-in-data). |

streamview shows only the events that agree with all the filters.

## What the link contains

The address of the page always describes the current view.

| Parameter | Content |
|---|---|
| `set` | The open set. |
| `live` | The time range in milliseconds, if **Live** is on. |
| `from` and `to` | The start and the end of the view in milliseconds, if **Live** is off. |
| `filter` | One filter, as `name:value`. There is one parameter for each filter. |
| `event` | The number of the selected event. |
| `note` | The open note. |

## Times

With `demo`, `kafka`, `nats`, and `serve`, the timeline shows your local time.
With the mock day, it shows UTC.
