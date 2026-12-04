FROM rust:alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /src

COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --target x86_64-unknown-linux-musl

FROM scratch

COPY --from=builder /src/target/x86_64-unknown-linux-musl/release/rprox /rprox

ENTRYPOINT ["/rprox"]