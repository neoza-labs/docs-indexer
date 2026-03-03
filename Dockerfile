# Build stage
FROM rust:1.83-bookworm as builder

WORKDIR /app

# Copy manifests
COPY Cargo.toml Cargo.lock ./

# Copy source
COPY src ./src

# Build for release
RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim

# Install required runtime dependencies
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl3 \
    libpq5 \
    && rm -rf /var/lib/apt/lists/*

# Copy binary from builder
COPY --from=builder /app/target/release/docs-indexer /usr/local/bin/docs-indexer

# Copy config template
COPY config.yaml /etc/docs-indexer/config.yaml

# Create non-root user
RUN useradd -m -u 1000 indexer && \
    chown -R indexer:indexer /etc/docs-indexer

USER indexer

WORKDIR /home/indexer

ENTRYPOINT ["docs-indexer"]
CMD ["--config", "/etc/docs-indexer/config.yaml", "full-sync"]
