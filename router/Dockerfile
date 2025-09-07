# router/Dockerfile
FROM rust:1.78-slim AS builder

WORKDIR /app

COPY . .
RUN cd router && \
    cargo build --release --locked

FROM debian:bullseye-slim

RUN apt-get update && \
    apt-get install -y ca-certificates && \
    rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/router/target/release/router /usr/local/bin/router
COPY config/config.toml /etc/chat/config.toml

CMD ["router"]