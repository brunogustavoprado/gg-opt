FROM rust:1.83-alpine AS builder
WORKDIR /app
RUN apk add --no-cache musl-dev
COPY Cargo.toml Cargo.lock ./
COPY crates/gg-opt-speake-server ./crates/gg-opt-speake-server
RUN cargo build --release --manifest-path crates/gg-opt-speake-server/Cargo.toml

FROM alpine:3.20
COPY --from=builder /app/target/release/gg-opt-speake-server /usr/local/bin/gg-opt-speake-server
ENV SPEAKE_PORT=47891
EXPOSE 47891/udp
ENTRYPOINT ["/usr/local/bin/gg-opt-speake-server"]
