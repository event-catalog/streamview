---
title: Changelog
description: The changes in each version of streamview, with the newest version first.
sidebar:
  order: 8
agent: false
---

This page lists the changes in each version of streamview. The newest version is first.

To get the newest version, run `streamview update`.
`streamview --version` prints the version that you have.
The programs of each version are on the [releases page](https://github.com/event-catalog/streamview/releases).

## Not released

These changes are in the source code. The next version has them.

There are no changes after the newest version.

## 0.1.12

December 4, 2026

- **Embed a view.** **Share** has the code that embeds the view in a page of your own, with a **Copy code** button. The embedded view shows the timeline and sends no changes to the server. See [Embed a view](/docs/how-to/embed-a-view/).
- **`--title`.** The option gives the name that the page shows at the top, in place of the address of the server. See [Command line](/docs/reference/command-line/#options-for-all-commands-that-show-a-page).
- **Dashboard mode.** **Dashboard mode** in the menu of the button with three dots shows only the timeline, on the full screen. An address that has `dashboard=1` also starts it. See [The page](/docs/reference/the-page/#dashboard-mode).
- `GET /api/mode` has the field `title`.

## 0.1.11

December 4, 2026

- The live view is smoother. The bars move in whole pixels of the screen and stay sharp.
- The scale of a lane changes smoothly.
- The numbers of the lanes change twice each second.
- The website has a [live demo](https://streamview-demo.eventcatalog.dev) that runs in the browser, without a server.

## 0.1.10

December 4, 2026

- The container image has `curl`. Thus the container sends telemetry and checks for a new version.
- In a container, a command that stops waits until the telemetry is sent.

## 0.1.9

December 4, 2026

- streamview sends anonymous telemetry: which commands, sources, and features persons use, and where streamview fails. It never sends events, names, addresses, or paths.
- `streamview telemetry off` or `DO_NOT_TRACK=1` stops the telemetry. See [Telemetry](/docs/reference/telemetry/).

## 0.1.8

December 3, 2026

- Each command has its own help: `streamview COMMAND --help`. The help of an adapter lists all its options.
- An unknown command gives an error and the exit code 2.
- **Add note** is at the top of the **Notes** list.
- At the start, the server prints the path of the SQLite file.
- If no browser opens, the server prints the address to open.
- The website moved to `eventcatalog.dev/tools/streamview`. The documentation in the program has the new address.

## 0.1.7

December 3, 2026

- You can filter on each value of an event, from the JSON of an event or from the search box. The server keeps an index of all values in memory. `--no-index` stops the index.
- A lane can have an icon of your own: the `icon` attribute, `--icon`, `--icon-field`, and `?icon=` for a webhook.
- The documentation is in the program: `streamview docs`, and `/llms.txt` on a server.

## 0.1.6

December 3, 2026

- Webhooks: `streamview webhooks`, and `POST /webhooks/NAME`.
- `streamview serve` accepts plain JSON records, with `--type-field`, `--time-field`, `--correlation-field`, and `--sort`. It also reads gzip files.
- **Copy** and **Share** are above the trace.
- `streamview day` shows the mock day.
- `streamview` with no command prints the help.

## 0.1.5

December 2, 2026

- Kafka: TLS, and a login with a user name and a password (SASL `plain`, `scram-sha-256`, and `scram-sha-512`).
- **Export events** saves the events in the view to an NDJSON file. A dialog selects the time range.
- **Share** shows the link of the view, with a **Copy link** button.
- The page has a light theme. Dark stays the default.
- You can drag a lane to a different position. With a filter, a lane that has no events that match goes to the bottom.
- The toolbar is simpler. The time ranges are in the menu of one button. Notes, the export, and compact rows are in a second menu.
- Two arrows above the trace go to the previous event and the next event of the order.
- The live view draws only when the picture changes, and the page loads faster.

## 0.1.4

December 2, 2026

- RabbitMQ: `streamview rabbitmq`, with an example system.

## 0.1.3

December 2, 2026

- Kafka and NATS: streamview reads CloudEvents in binary mode.
- Kafka: `--correlation-key`.
- Eleven corrections in the server, the adapters, and the page.

## 0.1.2

December 2, 2026

- The release makes the programs for macOS on Linux. The program did not change.

## 0.1.1

December 2, 2026

- `streamview update` gets the newest version.
- streamview tells you when there is a newer version.

## 0.1.0

December 2, 2026

- The first version: a live timeline for the events of Kafka topics and NATS subjects.
