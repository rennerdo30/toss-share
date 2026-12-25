# Build from the repository root:
#   docker build --file relay_server/Dockerfile --tag toss-relay .
FROM rust:1.100-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY relay_protocol relay_protocol
COPY relay_server relay_server
# The relay needs neither the core nor the app, so leave them out.
RUN sed -i 's/^members = .*/members = ["relay_protocol", "relay_server"]/' Cargo.toml \
    && cargo build --release --package toss_relay

FROM scratch
COPY --from=builder /build/target/release/toss-relay /toss-relay
USER 65534:65534
EXPOSE 8080
ENTRYPOINT ["/toss-relay"]
