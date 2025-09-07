# api/Dockerfile
FROM rust:1.78-slim AS builder

WORKDIR /app

COPY . .
RUN cd api && \
    cargo build --release --locked

FROM debian:bullseye-slim

RUN apt-get update && \
    apt-get install -y ca-certificates && \
    rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/api/target/release/api /usr/local/bin/api
COPY config/config.toml /etc/chat/config.toml

EXPOSE 8000

HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
    CMD wget -qO- http://localhost:8000/health || exit 1

CMD ["api"]