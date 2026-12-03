---
title: Find events with filters
description: Show only the events that have a given broker, channel, type, source, or data value.
sidebar:
  order: 9
agent: false
---

A filter hides the events that do not agree with it. You can add filters in two ways.

## Add a filter from the search box

1. Press `/`, or click the search box.
2. Select a filter name from the list, for example `broker`.
3. Select a value.

The filter shows as a small label in the search box.
You can add more filters. streamview shows only the events that agree with all the filters.

![The search box with one filter label. The lanes show only the events that agree with the filter.](../../../../assets/screens/filter.png)

## Add a filter from an event

1. Open an event.
2. Click an underlined value in the JSON.

To remove that filter, click the value again.

## Show only flagged events

1. Press `/`.
2. Select `is`.
3. Select `violation`.

## Remove a filter

- Click the `x` on the filter label.
- Or press Backspace in the empty search box. This removes the last filter.

## Related

- [The page: filter names](/docs/reference/the-page/#filter-names)
- [Follow one order](/docs/how-to/follow-one-order/)
