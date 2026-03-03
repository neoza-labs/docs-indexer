.PHONY: help build test run clean docker-build docker-run init-db sync stats

help:
	@echo "Available targets:"
	@echo "  build        - Build the project"
	@echo "  test         - Run tests"
	@echo "  run          - Run full sync"
	@echo "  clean        - Clean build artifacts"
	@echo "  docker-build - Build Docker image"
	@echo "  docker-run   - Run in Docker"
	@echo "  init-db      - Initialize database schema"
	@echo "  sync         - Run full sync"
	@echo "  stats        - Show indexing statistics"

build:
	cargo build --release

test:
	cargo test

run:
	cargo run --release -- full-sync

clean:
	cargo clean

docker-build:
	docker build -t docs-indexer:latest .

docker-run:
	docker run --rm \
		-e DATABASE_URL=${DATABASE_URL} \
		docs-indexer:latest

init-db:
	cargo run --release -- init-db

sync:
	cargo run --release -- full-sync

sync-source:
	@if [ -z "$(SOURCE)" ]; then \
		echo "Usage: make sync-source SOURCE=<source-name>"; \
		exit 1; \
	fi
	cargo run --release -- sync-source $(SOURCE)

incremental:
	cargo run --release -- incremental-sync

stats:
	cargo run --release -- stats

fmt:
	cargo fmt

clippy:
	cargo clippy -- -D warnings

check: fmt clippy test
	@echo "All checks passed!"
