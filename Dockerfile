# streamview in a container: the binary, plus Node.js for the Kafka and NATS adapters.
#
#   docker build -t streamview .
#   docker run --rm -p 127.0.0.1:4747:4747 streamview                      the live demo
#   docker run --rm -p 127.0.0.1:4747:4747 streamview kafka --brokers HOST:9092
#   docker run --rm -p 127.0.0.1:4747:4747 streamview nats --servers HOST:4222
#   docker run --rm -p 127.0.0.1:4747:4747 streamview rabbitmq --url amqp://USER:PASSWORD@HOST:5672

FROM rust:1-slim-bookworm AS build
RUN rustup target add wasm32-unknown-unknown
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY engine engine
COPY server server
# The documentation goes into the program, for `streamview docs`.
COPY docs/src/content/docs/docs docs/src/content/docs/docs
COPY adapters/kafka/index.mjs adapters/kafka/package.json adapters/kafka/package-lock.json adapters/kafka/
COPY adapters/nats/index.mjs adapters/nats/package.json adapters/nats/package-lock.json adapters/nats/
COPY adapters/rabbitmq/index.mjs adapters/rabbitmq/package.json adapters/rabbitmq/package-lock.json adapters/rabbitmq/
RUN cargo build --release -p streamview

FROM node:22-bookworm-slim
# curl: for the check for a new version and for telemetry, as on other computers.
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/streamview /usr/local/bin/streamview
# Install the adapters now, so the container needs no network when it starts.
RUN streamview kafka --prepare && streamview nats --prepare && streamview rabbitmq --prepare
# Inside a container, "this computer only" would mean nobody can reach the page.
ENV STREAMVIEW_HOST=0.0.0.0
EXPOSE 4747
ENTRYPOINT ["streamview"]
CMD ["demo"]
