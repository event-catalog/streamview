# Roadmap

This file lists the work that we plan for streamview. It is a plan, not a promise. The order can change.

If you need one of these items, or an item that is not here, open an issue:
https://github.com/event-catalog/streamview/issues

## Now: connect to real brokers

Most real brokers need an encrypted connection (TLS) and a login. streamview must connect to them.

- [x] **Kafka: TLS.** `--tls`, a private certificate authority (`--ca`), and a client certificate (`--cert`, `--key`).
- [x] **Kafka: login with a user name and a password (SASL).** The mechanisms `plain`, `scram-sha-256`, and `scram-sha-512`.
- [ ] **Kafka: test with hosted services.** Confluent Cloud, Amazon MSK, and Redpanda Cloud. Until now, we tested with a Redpanda broker in Docker.
- [ ] **RabbitMQ: test TLS.** The adapter accepts `amqps://` and a user name and a password in the address. We did not test `amqps://` with a real server.
- [ ] **NATS: TLS options.** The adapter has a login (`--user`, `--token`, `--creds`), but no TLS options.
- [ ] **NATS: test the login options** with a server that has authentication.

## Next: after the launch

- [ ] **Kafka: decode messages with a schema registry.** Many teams send Avro or Protobuf messages, not JSON. Without the schema, streamview cannot show their fields.
- [ ] **Kafka: the IAM login of Amazon MSK, and OAuth.**

## Later

- [ ] **A command that reads an S3 bucket itself** (`streamview s3`): the objects below a prefix, in sequence, and new objects when they arrive.
- [ ] **Archives: test with Amazon S3**, and with the files of Amazon Data Firehose and a Kafka Connect S3 sink.
- [ ] **Webhooks: check signatures.** Give streamview the secret of a service, and it refuses a webhook that has a bad signature.
- [ ] **Webhooks: test with real deliveries** from Stripe, GitHub, GitLab, Shopify, and Slack.
- [ ] **RabbitMQ: history from streams.** A RabbitMQ stream keeps its messages. streamview can read them from the start, as it does for Kafka.
- [ ] **A program for Windows.** Today there are programs for macOS and Linux, and a container image.
- [ ] **Installation with Homebrew.**
- [ ] **NATS: `--correlation-key`**, and the hint for messages that have no correlation ID, as the Kafka adapter has.

## Done

- 0.1.12: the code that embeds a view in a page of your own (**Share**, then **Copy code**), `--title` for the name at the top of the page, and **Dashboard mode**, which shows only the timeline on the full screen. The website has a changelog page.
- 0.1.11: a smoother live view. The bars move in whole pixels of the screen and stay sharp, the scale of a lane changes smoothly, and the numbers of the lanes change twice each second.
- 0.1.10: the container image has `curl`, so it sends telemetry and checks for a new version. In a container, a command that stops waits for the telemetry to be sent.
- 0.1.9: anonymous telemetry, to see which commands, sources and features persons use, and where streamview fails. It never sends events, names, addresses or paths. `streamview telemetry off` or `DO_NOT_TRACK=1` turns it off. See the Telemetry page of the documentation. The container image has `curl`.
- 0.1.8: help for each command (`streamview COMMAND --help`, with all options of an adapter), an error with exit code 2 for an unknown command, **Add note** at the top of the **Notes** list, the path of the SQLite file at the start, and the address to open when no browser opens. The documentation in the program has the new address of the website.
- 0.1.7: a filter on each value of an event, from the JSON of an event or from the search box (an index of all values in memory, `--no-index` turns it off), an icon of your own for a lane (the `icon` attribute, `--icon`, `--icon-field`, and `?icon=` for a webhook), and the documentation in the program (`streamview docs`, and `/llms.txt` on a server).
- 0.1.6: webhooks (`streamview webhooks`, and `POST /webhooks/NAME`), plain JSON records for `streamview serve` (`--type-field`, `--time-field`, `--correlation-field`, `--sort`, and gzip files), **Copy** and **Share** above the trace, and `streamview day` for the mock day. `streamview` with no command now prints the help.
- 0.1.5: TLS and a login for Kafka, the export of events to a file, a light theme, lanes that you can move, and a simpler toolbar.
- 0.1.4: RabbitMQ (`streamview rabbitmq`).
- 0.1.3: CloudEvents in binary mode for Kafka and NATS, and `--correlation-key` for Kafka.
- 0.1.2: `streamview update`, and the notice of a new version.
