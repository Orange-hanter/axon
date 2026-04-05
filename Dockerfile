# ── Build stage ─────────────────────────────────────────────────────────────
FROM rust:1.78-slim AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libssl-dev protobuf-compiler \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build

# Cache dependencies
COPY Cargo.toml Cargo.lock ./
COPY crates/axon-core/Cargo.toml      crates/axon-core/Cargo.toml
COPY crates/axon-storage/Cargo.toml   crates/axon-storage/Cargo.toml
COPY crates/axon-server/Cargo.toml    crates/axon-server/Cargo.toml
COPY crates/axon-cli/Cargo.toml       crates/axon-cli/Cargo.toml

# Placeholder source to compile dependencies
RUN mkdir -p crates/axon-core/src \
             crates/axon-storage/src \
             crates/axon-server/src \
             crates/axon-cli/src && \
    echo "fn main(){}" > crates/axon-server/src/main.rs && \
    echo "fn main(){}" > crates/axon-cli/src/main.rs && \
    echo "" > crates/axon-core/src/lib.rs && \
    echo "" > crates/axon-storage/src/lib.rs

RUN cargo build --release -p axon-server 2>/dev/null || true

# Full build
COPY . .
RUN cargo build --release -p axon-server

# ── Runtime stage ────────────────────────────────────────────────────────────
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /build/target/release/axon-server /usr/local/bin/axon-server

RUN useradd -ms /bin/sh axon
USER axon

WORKDIR /data

ENV AXON_DB_PATH=/data/axon.db \
    AXON_GRPC_ADDR=0.0.0.0:50051 \
    AXON_REST_ADDR=0.0.0.0:8080 \
    AXON_LOG_LEVEL=info

EXPOSE 50051 8080

ENTRYPOINT ["/usr/local/bin/axon-server"]
