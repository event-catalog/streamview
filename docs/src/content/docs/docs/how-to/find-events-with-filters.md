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

The timeline now shows only the events that have this value in this field, in all lanes.
To remove that filter, click the value again.

Almost all values are underlined: text, numbers, and `true` or `false`, at each depth of the JSON.
For example, click the value of `data.customer.id` to see all events of one customer.
While the filter is on, new events that agree with it show when they arrive.

A value in a list finds the events that have this value at each position of the list.

## Find a value that you have, for example an ID

You have an ID from a support ticket or from a log, and no event is open.

1. Press `/`, or click the search box.
2. Paste the ID.

The list shows each field that has this exact value, with the number of events. For example, `data.customerId:cus_42873` and `5 events`.

3. Press Enter, or click the item.

The timeline shows only these events. If they are not in view, the view moves to them.

If the ID is a correlation ID, the first item is **Go to correlation ID**. See [Follow one order](/docs/how-to/follow-one-order/).

You can also type the name of the field first:

1. Type a part of the name, for example `cust`. The list shows `data.customerId:`.
2. Select it, then type or paste the value.
3. Press Enter.

The value must be the full value. The search box does not find a part of a value for a field that has many different values.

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
