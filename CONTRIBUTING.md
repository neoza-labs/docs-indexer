# Contributing to docs-indexer

## Development Setup

### Prerequisites

- Rust 1.70 or later
- PostgreSQL 14 or later
- Git

### Setup Steps

1. Clone the repository:
   ```bash
   git clone <repository-url>
   cd docs-indexer
   ```

2. Set up PostgreSQL:
   ```bash
   createdb docs_indexer
   export DATABASE_URL="postgresql://localhost/docs_indexer"
   ```

3. Initialize the database:
   ```bash
   cargo run -- init-db
   ```

4. Build the project:
   ```bash
   cargo build
   ```

5. Run tests:
   ```bash
   cargo test
   ```

## Code Style

This project follows standard Rust conventions:

- Run `cargo fmt` before committing
- Run `cargo clippy` to catch common issues
- Write tests for new functionality

```bash
make check  # Runs fmt, clippy, and tests
```

## Project Structure

```
docs-indexer/
├── src/
│   ├── config/         # Configuration management
│   ├── db/             # Database access layer
│   ├── parser/         # Content parsers (HTML, Markdown)
│   ├── crawler/        # Web crawling utilities
│   ├── sources/        # Documentation source implementations
│   └── main.rs         # CLI and main application logic
├── migrations/         # SQL migration files
├── config.yaml         # Configuration file
└── Dockerfile          # Container image definition
```

## Adding a New Documentation Source

### 1. Create Source Implementation

Create a new file in `src/sources/` (e.g., `src/sources/my_source.rs`):

```rust
use super::{DocumentationSource, PageMetadata, PageContent, ContentType};
use crate::config::SourceConfig;
use async_trait::async_trait;
use anyhow::Result;

pub struct MySource {
    config: SourceConfig,
    // Add other fields as needed
}

impl MySource {
    pub fn new(config: SourceConfig) -> Result<Self> {
        Ok(Self { config })
    }
}

#[async_trait]
impl DocumentationSource for MySource {
    async fn list_pages(&self) -> Result<Vec<PageMetadata>> {
        // Implement page discovery
        todo!()
    }

    async fn fetch_page(&self, url: &str) -> Result<PageContent> {
        // Implement page fetching
        todo!()
    }

    fn should_index(&self, url: &str) -> bool {
        // Implement filtering logic
        todo!()
    }

    fn name(&self) -> &str {
        "my_source"
    }
}
```

### 2. Register in Module

Add to `src/sources/mod.rs`:

```rust
pub mod my_source;
```

### 3. Add Configuration

Update `src/config/mod.rs` to include your source configuration.

### 4. Wire Up in Main

Add your source to the sync logic in `src/main.rs`:

```rust
// In full_sync function
if let Some(my_config) = &config.sources.my_source {
    if my_config.enabled {
        tracing::info!("Syncing My Source documentation");
        rate_limiter.set_rate("my_source".to_string(), my_config.rate_limit_per_second)?;
        let source = MySource::new(my_config.clone())?;
        sync_documentation_source(&source, db, &rate_limiter).await?;
    }
}
```

### 5. Add Tests

Write tests for your source:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_index() {
        // Test URL filtering
    }

    #[tokio::test]
    async fn test_list_pages() {
        // Test page discovery
    }
}
```

## Testing

### Unit Tests

Run unit tests:
```bash
cargo test
```

### Integration Tests

Set up a test database:
```bash
export DATABASE_URL="postgresql://localhost/docs_indexer_test"
cargo test --test integration_tests
```

### Manual Testing

Test a specific source:
```bash
cargo run -- sync-source openai
cargo run -- stats
```

## Submitting Changes

### Commit Guidelines

- Use clear, descriptive commit messages
- Follow conventional commits format:
  - `feat:` for new features
  - `fix:` for bug fixes
  - `docs:` for documentation
  - `refactor:` for refactoring
  - `test:` for tests

Example:
```
feat(sources): add support for LangChain documentation

- Implement LangChain source with sitemap parsing
- Add filtering for API reference pages
- Include tests for URL validation
```

### Pull Request Process

1. Create a feature branch:
   ```bash
   git checkout -b feat/add-langchain-source
   ```

2. Make your changes and commit:
   ```bash
   git add .
   git commit -m "feat(sources): add LangChain documentation source"
   ```

3. Run checks:
   ```bash
   make check
   ```

4. Push and create PR:
   ```bash
   git push origin feat/add-langchain-source
   ```

5. In your PR description:
   - Describe what you changed and why
   - Link to any related issues
   - Include example output or screenshots if relevant
   - Mention any breaking changes

## Code Review Guidelines

When reviewing code:

- Check for proper error handling
- Verify rate limiting is respected
- Ensure tests are included
- Look for security issues (especially in URL handling)
- Check for proper logging

## Performance Considerations

- Use appropriate rate limits (2-5 req/s for public APIs)
- Implement efficient change detection (ETags, hashes)
- Batch database operations when possible
- Use streaming for large responses
- Implement circuit breakers for unreliable sources

## Security Best Practices

1. **Never hardcode credentials**
   - Use environment variables
   - Support secret management systems

2. **Validate all external input**
   - Sanitize URLs before fetching
   - Validate HTML/Markdown content
   - Check content size limits

3. **Respect robots.txt**
   - Always check robots.txt
   - Honor crawl delays
   - Use appropriate User-Agent

4. **Rate limiting**
   - Implement per-domain rate limits
   - Add jitter to avoid thundering herd
   - Respect retry-after headers

## Documentation

When adding features:

- Update README.md if user-facing
- Update SOURCES.md for new sources
- Add inline documentation for complex logic
- Include examples in docstrings

## Getting Help

- Check existing issues
- Review documentation
- Ask in team chat
- Open a discussion issue

## License

All contributions will be licensed under the same license as the project (Proprietary - Neoza Labs).
