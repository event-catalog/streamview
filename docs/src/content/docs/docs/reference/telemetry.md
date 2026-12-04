---
title: Telemetry
description: The anonymous usage data that streamview sends, each event and property, and how to turn it off.
sidebar:
  order: 7
---

streamview sends anonymous usage data to EventCatalog.
The data shows which commands and features persons use, and where streamview fails.
We use it to decide what to make better.

## Turn it off

Do one of these steps:

- Run `streamview telemetry off`. streamview keeps this setting for your user on this computer, and deletes the ID of the computer.
- Set the environment variable `DO_NOT_TRACK` to `1`.
- Set the environment variable `STREAMVIEW_TELEMETRY_DISABLED` to `1`.

`streamview telemetry` shows if telemetry is on, and why it is off.
`streamview telemetry on` removes the setting that `streamview telemetry off` made.

The page sends no usage data when the browser has Global Privacy Control or Do Not Track on.

## What streamview never sends

- The events, or a part of an event: no event types, sources, field names, or values.
- The names of lanes, topics, subjects, exchanges, sets, or notes.
- Addresses of brokers or servers, URLs, file names, or paths.
- Values of options. streamview sends the name `--url`, and not the address that follows it.
- Text that you type, and error messages. An error has a kind only, for example `cannot_listen`.

## The ID

The first time that streamview runs, it makes a random ID and keeps it in `~/.config/streamview/install-id`.
If `XDG_CONFIG_HOME` is set, the file is in that directory.
The ID connects the events of one computer, so that we can count computers and see if persons use streamview again.
The ID does not contain information about you or your computer.

- PostHog keeps no profile of a person.
- PostHog does not find a location from the IP address.
- Each start of streamview also has a random `run_id`. It connects the events of one start.

In a container, the ID is new for each container, unless the configuration directory is on a volume.

## How streamview sends the data

The server sends the data, also the data from the page. The page sends it to its own server, at `POST /api/usage`.
The server accepts only the events and the properties on this page.

- streamview sends the data with `curl` to `e.eventcatalog.dev`, which sends it to PostHog in the EU.
- A server sends the data each 10 seconds. A command that stops sends its data when it stops.
- In a container, a command that stops waits until the data is sent, for a maximum of 3 seconds. The container stops when the command stops, and `curl` then stops too.
- If `curl` is not installed, or there is no network, streamview sends nothing. It does not try again, and it does not wait.

At the first start, streamview prints two lines about telemetry, and how to turn it off.

## Telemetry is off in these conditions

- `DO_NOT_TRACK` or `STREAMVIEW_TELEMETRY_DISABLED` is `1` or `true`.
- You ran `streamview telemetry off`.
- The program runs inside streamview, for example the made-up order system of `streamview demo`.
- The command is `streamview mock`, `streamview telemetry`, or an adapter command with `--prepare`.
- The program is a test build or a debug build.

When the `CI` variable is set, streamview sends the data with `ci` set to `true`.

## Properties of each event

| Property | Example | What it is |
|---|---|---|
| `distinct_id` | `31e157ac-…` | The ID of the computer. |
| `run_id` | `2a1eb7fc-…` | The ID of this start of streamview. |
| `command` | `kafka` | The command. `none` if there is no command, `unknown` if the command does not exist. |
| `version` | `0.1.8` | The version of streamview. |
| `os` and `arch` | `macos`, `aarch64` | The operating system and the processor architecture. |
| `install` | `binary` | `docker` in a container, `cargo` for a build from the source, `binary` for all others. |
| `ci` | `false` | `true` when the `CI` variable is set. |
| `environment` | `production` | `development` for a debug build. |

## Events

| Event | When | Properties |
|---|---|---|
| `cli_command` | A command starts. | `flags`: the names of the options, for example `--brokers,--port`. `first_run`: `true` the first time on this computer. `help`: `true` for help. `help_topic`: the command of `streamview help COMMAND`. `input`: for `serve`, `file`, `stdin`, or `http`. |
| `cli_error` | A command stops with an error. | `kind`: for example `unknown_command`, `cannot_listen`, `needs_node`, `adapter_install_failed`, `not_a_number`, `file_not_found`, or `other`. `near`: the command that streamview suggests for a wrong command. |
| `source_first_event` | The server accepts its first event. | `via`: `stream` (an adapter, the demo, or a webhook), `http`, `file`, or `stdin`. `seconds`: the time from the start. |
| `input_ended` | The input stops: the end of a file, or an adapter that stops. | `via`, `seconds`, and the numbers of events `accepted` and `rejected`. |
| `server_alive` | 1, 5, 15, 30, and 60 minutes after the start, and then one time each hour. | `minutes`. The numbers `events_received`, `events_rejected`, `events_stored`, `lanes`, `event_types`, and `page_loads`. If these options are on: `read_only`, `index`, and `keep`. |
| `page_opened` | The page opens. | `mode`: `live` or `mock`. `theme`: `dark` or `light`. `width`: the width of the window, to 100 pixels. `read_only`. `shared_link`: `true` if the address has a shared view. `embedded`: `true` for an embedded view. |
| `page_feature_used` | A person uses a feature for the first time after the page opens. | `feature`: one name from the list below. `filter_key`: for a filter, the kind of filter. |

### Features of the page

`filter`, `event_opened`, `trace_step`, `trace_copied`, `trace_link`, `payload_copied`, `zoom`, `time_preset`, `live`, `correlation_search`, `set_saved`, `set_shown`, `lane_colour`, `lane_pinned`, `lane_moved`, `note_added`, `notes_tab`, `export`, `share_link`, `share_embed`, `dashboard`, `theme`, `compact`, and `panel_resized`.

The kinds of filter are `channel`, `type`, `source`, `broker`, `is`, `correlationid`, `dataschema`, and `field`.
`field` is a filter on a field of the payload. streamview does not send the name of the field.
