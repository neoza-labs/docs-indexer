# Quick Start Guide

Get up and running with docs-indexer in 5 minutes.

## Prerequisites

- Rust 1.70+ installed
- PostgreSQL 14+ running
- Basic familiarity with command line

## Step 1: Clone and Build

```bash
# Clone the repository
git clone <repository-url>
cd docs-indexer

# Build the project
cargo build --release
```

## Step 2: Configure Database

```bash
# Create database
createdb docs_indexer

# Set environment variable
export DATABASE_URL="postgresql://localhost/docs_indexer"

# Initialize schema
cargo run --release -- init-db
```

## Step 3: Configure Sources

Edit `config.yaml` to enable sources you want to index:

```yaml
sources:
  openai:
    enabled: true
    base_url: "https://platform.openai.com/docs"
    rate_limit_per_second: 2
    max_pages: 500

  anthropic:
    enabled: true
    base_url: "https://docs.anthropic.com"
    rate_limit_per_second: 2
    max_pages: 200

  kubernetes:
    enabled: false  # Disable if not needed
```

## Step 4: Run Initial Sync

```bash
# Sync all enabled sources
cargo run --release -- full-sync
```

This will:
- Discover pages from each source
- Fetch and parse content
- Store in PostgreSQL
- Respect rate limits

Expect this to take 10-30 minutes depending on sources enabled.

## Step 5: View Statistics

```bash
cargo run --release -- stats
```

Output:
```
=== Documentation Indexing Statistics ===

Source: openai
  Documents: 487
  Last Sync: 2026-02-27 10:30:00 UTC

Source: anthropic
  Documents: 156
  Last Sync: 2026-02-27 10:45:00 UTC
```

## Common Use Cases

### Index Only OpenAI Docs

```bash
cargo run --release -- sync-source openai
```

### Incremental Sync (Only Changed Docs)

```bash
cargo run --release -- incremental-sync
```

### Add Custom Documentation

1. Edit `config.yaml`:
   ```yaml
   custom_sources:
     - name: "my-docs"
       type: "markdown"
       location: "/path/to/docs"
       pattern: "**/*.md"
   ```

2. Sync:
   ```bash
   cargo run --release -- sync-source my-docs
   ```

### Delete a Source

```bash
cargo run --release -- delete-source openai
```

## Using with Docker

```bash
# Build image
docker build -t docs-indexer:latest .

# Run
docker run --rm \
  -e DATABASE_URL="postgresql://host.docker.internal/docs_indexer" \
  docs-indexer:latest full-sync
```

## Scheduling Regular Syncs

### Using cron

Add to crontab:
```cron
# Full sync every Sunday at 3 AM
0 3 * * 0 cd /path/to/docs-indexer && cargo run --release -- full-sync

# Incremental sync daily at 6 AM
0 6 * * * cd /path/to/docs-indexer && cargo run --release -- incremental-sync
```

### Using systemd timer

Create `/etc/systemd/system/docs-indexer.service`:
```ini
[Unit]
Description=Documentation Indexer Full Sync
After=postgresql.service

[Service]
Type=oneshot
User=indexer
Environment="DATABASE_URL=postgresql://localhost/docs_indexer"
WorkingDirectory=/opt/docs-indexer
ExecStart=/opt/docs-indexer/target/release/docs-indexer full-sync
```

Create `/etc/systemd/system/docs-indexer.timer`:
```ini
[Unit]
Description=Run documentation indexer weekly

[Timer]
OnCalendar=Sun *-*-* 03:00:00
Persistent=true

[Install]
WantedBy=timers.target
```

Enable:
```bash
systemctl enable --now docs-indexer.timer
```

## Troubleshooting

### Database Connection Error

```
Error: Failed to connect to database
```

**Solution**: Check DATABASE_URL is set correctly:
```bash
echo $DATABASE_URL
psql $DATABASE_URL -c "SELECT 1"
```

### Rate Limit Hit

```
Warning: Rate limited by server
```

**Solution**: Reduce `rate_limit_per_second` in config.yaml:
```yaml
rate_limit_per_second: 1  # Slower but safer
```

### Out of Memory

```
Error: Killed (signal 9)
```

**Solution**: Reduce `max_pages` per source:
```yaml
max_pages: 100  # Index fewer pages at once
```

### SSL Certificate Error

```
Error: SSL error
```

**Solution**: Update certificates:
```bash
# Ubuntu/Debian
sudo apt-get update && sudo apt-get install ca-certificates

# macOS
brew upgrade openssl
```

## Next Steps

- Read [README.md](README.md) for full documentation
- Check [SOURCES.md](SOURCES.md) for source details
- See [CONTRIBUTING.md](CONTRIBUTING.md) for development guide
- Add custom sources for your internal docs

## Support

For issues or questions:
- Check existing documentation
- Review logs: `RUST_LOG=debug cargo run -- full-sync`
- Open an issue with details
