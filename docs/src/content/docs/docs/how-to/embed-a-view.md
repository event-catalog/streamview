---
title: Embed a view
description: Show a streamview view in a web page, a wiki, or a dashboard of your own, with one line of HTML.
sidebar:
  order: 13.5
agent: false
---

An embedded view shows the timeline of your server in a different page.
It has the set, the time range, the filters, and the selected event of the view that you made.

You need a server that the readers of your page can connect to.
See [Let other computers connect](/docs/how-to/share-a-view/#let-other-computers-connect).

## Copy the code

1. Make the view that you want to show. For example, open a set and click **Live**.
2. Click **Share**.
3. Below **Embed this view**, click **Copy code**.
4. Put the code in the HTML of your page.

The code is one `iframe` element:

```html
<iframe src="http://streamview.example.com:4747/?live=60000&amp;embed=1&amp;theme=dark" title="streamview" width="100%" height="520" style="border:0" allow="clipboard-write" loading="lazy"></iframe>
```

If your tool has an embed block that asks for an address, give it only the address in `src`.
In the address, write `&` and not `&amp;`.

## What a reader can do

A reader can zoom, pan, change the set, click **Live**, open an event, and read a note.
A reader cannot change sets, notes, colors, pins, or the sequence of the lanes.

**Open in streamview** opens the same view on the full page, in a new tab.

:::caution
There is no login. Each person who can open your page can read all events of the server.
The embedded view does not protect the server. To stop all changes to the server, start streamview with `--read-only`.
:::

## Change the size and the theme

- To change the size, change `width` and `height` in the code. A height of 400 pixels or more shows 6 lanes or more.
- To change the theme, set `theme=light` or `theme=dark` in the address. The code has the theme that you use when you copy it.
- To follow new events, click **Live** before you copy the code. If **Live** is off, the embedded view shows a fixed time range.

## If the embedded view stays empty

- **Your page has HTTPS, and the server has HTTP.** A browser does not show an HTTP page in an HTTPS page. [Put HTTPS before the server](/docs/how-to/host-a-public-demo/#put-https-before-the-server).
- **The address has `localhost` or `127.0.0.1`.** That address works only on your computer. Start streamview with `--host 0.0.0.0`, open the page with the name of the computer, and copy the code again.
- **Your tool permits only some addresses in an `iframe`.** Add the address of the server to the list of the tool.

## Related

- [Share a view](/docs/how-to/share-a-view/)
- [The page: the embedded view](/docs/reference/the-page/#the-embedded-view)
- [Host a public demo](/docs/how-to/host-a-public-demo/)
