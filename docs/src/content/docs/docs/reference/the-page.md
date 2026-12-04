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
- If you drag a lane to a different position, the lanes keep your sequence. **Reset order** gives the automatic sequence again.
- With a filter, a lane that has no events that match goes to the bottom of the list. A pinned lane stays at the top.

The text below a channel name gives the broker, the event rate, and the number of events in the view.

If two channels have the same name, each lane also shows the topic, the subject, or the queue. For example: `order.created · orders.dlq`.

If the view contains no events, the timeline shows **No events in this range**, or **No events match these filters**.
The button **Zoom out to all events** does the same as **All** in the menu of the time range button.

**All** goes from the first event to the current time. If the events are old, as from an archive, **All** ends at the last event.
Events are old when two conditions are true. The last event is more than 1 hour before now. The time from the last event to now is longer than the time from the first event to the last.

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
| The name next to `streamview` | The address of the server. To show a different name, start streamview with [`--title`](/docs/reference/command-line/#options-for-all-commands-that-show-a-page). |
| Search box | The filters. |
| **Events** | The number of events in the view, and the number of all events. |
| GitHub icon | A link to the streamview repository. |
| Tabs | **All channels**, and one tab for each set. |

Below these parts, at the right, are four controls:

| Control | What it does |
|---|---|
| The time range button | Shows the time range of the view, with a clock icon. Its menu has the preset ranges. |
| **Live** | Follows new events. |
| **Share** | Shows the link of the view, with a **Copy link** button, and the code that embeds the view, with a **Copy code** button. |
| The button with three dots | Opens a menu: **Add note**, **Export events**, **Dashboard mode**, **Compact rows**, and **Light theme**. |

## Mouse actions

| To do this | Do this |
|---|---|
| Zoom in to a time range | Drag across the timeline. |
| Zoom in or out | Turn the mouse wheel. |
| Move left or right | Hold Shift and drag. |
| Go back to the view before | Click the arrow button. The button shows only when there is a view to go back to. |
| Go to a preset range | Click the time range button. Then click **All**, **Last hour**, **Last 5 min**, or **Last 30 s**. |
| Follow new events | Click **Live**. |
| Open an event | Click a thin mark. |
| Go to a different event of the order | Click a step in the trace. |
| Go to the next event or the previous event of the order | Click an arrow above the trace. |
| Copy all events of the order | Click **Copy** above the trace. The clipboard gets one JSON array, with the events in time sequence. |
| Copy a link to the order | Click **Share** above the trace. The link opens the page with the full trace in view and the same event open. The link has no set and no filters. |
| Add a filter from an event | Click an underlined value in the JSON. Each text, number, and `true` or `false` value is underlined, at each depth. |
| Copy the event | Click **Copy JSON**. |
| Change the width of the panel | Drag the left edge of the panel. |
| Add a note | Right-click the timeline. Then click **Add note here**. |
| Open a note | Click its flag or its ring. |
| Move a note | Drag its flag or its ring. |
| Give a channel a color | Click the icon at the left of the channel name. |
| Keep a lane at the top | Move the pointer over the lane. Then click the pin. |
| Move a lane | Drag the name of the channel up or down. Press Escape to cancel. |
| Go back to the automatic sequence of the lanes | Click **Reset order** above the list of channels. |
| Go back to the start | Click **streamview** at the top left. This shows all channels and all events, and removes the filters. |
| Make all lanes small | Click the button with three dots. Then click **Compact rows**. |
| Change to the light theme | Click the button with three dots. Then click **Light theme**. The page is dark by default, and each browser keeps its selection. |
| Copy the link of the view | Click **Share**. Then click **Copy link**. |
| Save the events in view to a file | Click the button with three dots. Then click **Export events**, select a time range, and click **Export**. The maximum is 100,000 events. |

When **Live** is on, the right edge of the timeline is the current time.
**Live** stops when you drag, select an event, or open a note.

While the pointer is on the timeline, the view does not move, and the button shows **Live · paused**.
You can then click an event. New events continue to come in, and the numbers continue to change.
When you move the pointer off the timeline, the view follows the current time again.

After you click **Add note** in the menu or in the **Notes** list, the timeline shows the text **Click the timeline to place the note**. Press Escape to stop.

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

For a flagged event, the panel lists each difference from the usual shape, one on each line.
The JSON shows a mark at each field that is different, with a warning icon at the end of the line.
Move the pointer over the icon to read the difference. A missing field is only in the list.

With the mock day (`streamview day`), the labels are **Conforms to schema** and **Schema violation**.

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
| A path, for example `data.customer.id` | A value at that path. Type or paste the full value. You can also paste a value with no name: the list shows each field that has it. See [Limits](/docs/reference/limits/#filters-on-each-value). |

streamview shows only the events that agree with all the filters.
If you add a filter that hides the selected event, the event panel closes.

## What the link contains

The address of the page always describes the current view.

| Parameter | Content |
|---|---|
| `set` | The open set. |
| `live` | The time range in milliseconds, if **Live** is on. |
| `from` and `to` | The start and the end of the view in milliseconds, if **Live** is off. |
| `filter` | One filter, as `name:value`. There is one parameter for each filter. |
| `match` | One filter on a path, as a JSON list of the path and the value: `[["data","customer","id"],"c_17"]`. There is one parameter for each filter. |
| `event` | The number of the selected event. |
| `note` | The open note. |
| `dashboard` | `1` for dashboard mode. |
| `embed` | `1` for the embedded view. The page does not add this parameter to a link. |
| `theme` | `light` or `dark`. The page uses this theme, not the theme that the browser keeps. Only the embed code has this parameter. |

## Dashboard mode

Dashboard mode shows only the timeline. It is for a screen that a team looks at.
**Dashboard mode** in the menu of the button with three dots starts it, and makes the page full screen.
An address that has `dashboard=1` also starts it, without the full screen.

| Part | In dashboard mode |
|---|---|
| Timeline, lanes, notes, and the event panel | The same as on the full page. |
| The name of the server | Shows at the left, before the tabs. `--title` changes it. |
| Tabs | **All channels**, and one tab for each set. There is no **New set** and no **Edit set**. |
| Search box | Shows only when the view has a filter. |
| The time range button, and **Live** | The same as on the full page. |
| **Exit dashboard** | Goes back to the full page. <kbd>Esc</kbd> does the same. |
| **Share**, the button with three dots, **Events**, the GitHub icon, and the bottom line of the page | Not there. |

## The embedded view

With `embed=1` in the address, the page shows the embedded view. It is for an `iframe` in a different page.

| Part | In the embedded view |
|---|---|
| Timeline, lanes, and the event panel | The same as on the full page. |
| Tabs | **All channels**, and one tab for each set. There is no **New set** and no **Edit set**. |
| Search box | Shows only when the view has a filter. |
| The time range button, and **Live** | The same as on the full page. |
| **Open in streamview** | Opens the same view on the full page, in a new tab. |
| **Share**, and the button with three dots | Not there. |
| **Events**, the GitHub icon, and the bottom line of the page | Not there. |
| Notes | A click opens a note. The note cannot change. There is no **Add note**. |
| Lanes | A lane cannot move, and it has no pin and no color menu. |

The embedded view sends no changes to the server.
Without `set` in the address, it shows **All channels**.

## Times

With `demo`, `kafka`, `nats`, and `serve`, the timeline shows your local time.
With the mock day, it shows UTC.
