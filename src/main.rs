mod config;
mod crawler;
mod db;
mod embedding;
mod parser;
mod sources;

use anyhow::Result;
use chrono::Utc;
use clap::{Parser as ClapParser, Subcommand};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use uuid::Uuid;

use config::Config;
use crawler::rate_limiter::RateLimiter;
use db::{DatabaseClient, DocumentationPage};
use embedding::{EmbedDocument, EmbeddingClient};
use parser::{chunker::ContentChunker, html::HtmlParser, markdown::MarkdownParser};
use sources::{custom::CustomDocumentationSource, web::WebDocSource, DocumentationSource};

/// Safety cap on chunks embedded per page, keeping the embedding buffer bounded
/// even for pathologically large documents (loop-prevention convention).
const MAX_CHUNKS_PER_PAGE: usize = 500;

#[derive(ClapParser)]
#[command(name = "docs-indexer")]
#[command(about = "Documentation indexing service for AI and ops knowledge sources")]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    #[arg(short, long, default_value = "config.yaml")]
    config: String,
}

#[derive(Subcommand)]
enum Commands {
    /// Run full sync of all enabled sources
    FullSync,

    /// Sync a specific source
    SyncSource {
        /// Source name (openai, anthropic, kubernetes, or custom source name)
        name: String,
    },

    /// Run incremental sync (only changed documents)
    IncrementalSync,

    /// Add a custom documentation source
    AddCustom {
        /// Source name
        name: String,

        /// Base URL or file location
        location: String,

        /// Source type (url or markdown)
        #[arg(short, long, default_value = "url")]
        source_type: String,
    },

    /// Show indexing statistics
    Stats,

    /// Initialize database schema
    InitDb,

    /// Delete a source and all its documents
    DeleteSource {
        /// Source name
        name: String,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "docs_indexer=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cli = Cli::parse();
    let config = Config::load(&cli.config)?;

    // Initialize database
    let db = DatabaseClient::new(&config.database.url).await?;

    match cli.command {
        Commands::FullSync => {
            full_sync(&config, &db).await?;
        }
        Commands::SyncSource { name } => {
            sync_source(&config, &db, &name).await?;
        }
        Commands::IncrementalSync => {
            incremental_sync(&config, &db).await?;
        }
        Commands::AddCustom {
            name,
            location,
            source_type,
        } => {
            tracing::info!("Adding custom source: {}", name);
            tracing::info!("Location: {}", location);
            tracing::info!("Type: {}", source_type);
            tracing::info!("Please update your config.yaml to persist this configuration");
        }
        Commands::Stats => {
            show_stats(&db).await?;
        }
        Commands::InitDb => {
            tracing::info!("Initializing database schema...");
            db.init_schema().await?;
            tracing::info!("Database schema initialized successfully");
        }
        Commands::DeleteSource { name } => {
            tracing::info!("Deleting source: {}", name);
            let deleted = db.delete_source(&name).await?;
            tracing::info!("Deleted {} documents", deleted);
        }
    }

    Ok(())
}

async fn full_sync(config: &Config, db: &DatabaseClient) -> Result<()> {
    tracing::info!("Starting full sync of all sources");

    let rate_limiter = RateLimiter::new();
    let embed_client = EmbeddingClient::new(&config.embedding.service_url)?;

    // Sync OpenAI
    if let Some(openai_config) = &config.sources.openai {
        if openai_config.enabled {
            tracing::info!("Syncing OpenAI documentation");
            rate_limiter.set_rate("openai".to_string(), openai_config.rate_limit_per_second)?;
            let source = WebDocSource::openai(openai_config.clone())?;
            sync_documentation_source(&source, db, &rate_limiter, &embed_client, config).await?;
        }
    }

    // Sync Anthropic
    if let Some(anthropic_config) = &config.sources.anthropic {
        if anthropic_config.enabled {
            tracing::info!("Syncing Anthropic documentation");
            rate_limiter.set_rate(
                "anthropic".to_string(),
                anthropic_config.rate_limit_per_second,
            )?;
            let source = WebDocSource::anthropic(anthropic_config.clone())?;
            sync_documentation_source(&source, db, &rate_limiter, &embed_client, config).await?;
        }
    }

    // Sync Kubernetes
    if let Some(k8s_config) = &config.sources.kubernetes {
        if k8s_config.enabled {
            tracing::info!("Syncing Kubernetes documentation");
            rate_limiter.set_rate("kubernetes".to_string(), k8s_config.rate_limit_per_second)?;
            let source = WebDocSource::kubernetes(k8s_config.clone())?;
            sync_documentation_source(&source, db, &rate_limiter, &embed_client, config).await?;
        }
    }

    // Sync custom sources
    if let Some(custom_sources) = &config.sources.custom_sources {
        for custom_config in custom_sources {
            tracing::info!("Syncing custom source: {}", custom_config.name);
            let source = CustomDocumentationSource::new(custom_config.clone())?;
            sync_documentation_source(&source, db, &rate_limiter, &embed_client, config).await?;
        }
    }

    tracing::info!("Full sync completed");
    Ok(())
}

async fn sync_source(config: &Config, db: &DatabaseClient, name: &str) -> Result<()> {
    tracing::info!("Syncing source: {}", name);

    let rate_limiter = RateLimiter::new();
    let embed_client = EmbeddingClient::new(&config.embedding.service_url)?;

    match name {
        "openai" => {
            if let Some(openai_config) = &config.sources.openai {
                rate_limiter.set_rate("openai".to_string(), openai_config.rate_limit_per_second)?;
                let source = WebDocSource::openai(openai_config.clone())?;
                sync_documentation_source(&source, db, &rate_limiter, &embed_client, config)
                    .await?;
            }
        }
        "anthropic" => {
            if let Some(anthropic_config) = &config.sources.anthropic {
                rate_limiter.set_rate(
                    "anthropic".to_string(),
                    anthropic_config.rate_limit_per_second,
                )?;
                let source = WebDocSource::anthropic(anthropic_config.clone())?;
                sync_documentation_source(&source, db, &rate_limiter, &embed_client, config)
                    .await?;
            }
        }
        "kubernetes" => {
            if let Some(k8s_config) = &config.sources.kubernetes {
                rate_limiter
                    .set_rate("kubernetes".to_string(), k8s_config.rate_limit_per_second)?;
                let source = WebDocSource::kubernetes(k8s_config.clone())?;
                sync_documentation_source(&source, db, &rate_limiter, &embed_client, config)
                    .await?;
            }
        }
        _ => {
            // Try custom sources
            if let Some(custom_sources) = &config.sources.custom_sources {
                if let Some(custom_config) = custom_sources.iter().find(|s| s.name == name) {
                    let source = CustomDocumentationSource::new(custom_config.clone())?;
                    sync_documentation_source(&source, db, &rate_limiter, &embed_client, config)
                        .await?;
                } else {
                    tracing::error!("Source not found: {}", name);
                }
            } else {
                tracing::error!("Source not found: {}", name);
            }
        }
    }

    Ok(())
}

async fn sync_documentation_source(
    source: &dyn DocumentationSource,
    db: &DatabaseClient,
    rate_limiter: &RateLimiter,
    embed_client: &EmbeddingClient,
    config: &Config,
) -> Result<()> {
    let source_name = source.name();

    // Route this source to its configured vector-store collection and prepare
    // the chunker so page content is embedded as retrieval-sized chunks.
    let collection = embedding::collection_for_source(source_name, &config.embedding.collections);
    let batch_size = config.embedding.batch_size.max(1);
    let chunker = ContentChunker::new(config.parsing.chunk_size, config.parsing.overlap);
    let mut embed_buffer: Vec<EmbedDocument> = Vec::new();

    tracing::info!("Listing pages for source: {}", source_name);
    let pages = source.list_pages().await?;
    tracing::info!("Found {} pages", pages.len());

    let mut indexed = 0;
    let mut updated = 0;
    let mut skipped = 0;

    for page_meta in pages {
        rate_limiter.wait(source_name).await?;

        // Look up any previously indexed copy so we can tell new pages from
        // changed ones. We fetch either way: content changes are only visible
        // by re-hashing the live page, so we can no longer skip on existence
        // alone (that left changed pages permanently stale in the vector store).
        let existing = db.get_page_by_url(source_name, &page_meta.url).await?;

        match source.fetch_page(&page_meta.url).await {
            Ok(content) => {
                // Parse content
                let parsed = match content.content_type {
                    sources::ContentType::Html => {
                        let parser = HtmlParser::new(true, true);
                        parser.parse(&content.content, &content.url)?
                    }
                    sources::ContentType::Markdown => {
                        let parser = MarkdownParser::new(true, true);
                        parser.parse(&content.content)?
                    }
                };

                // Calculate content hash
                use sha2::{Digest, Sha256};
                let mut hasher = Sha256::new();
                hasher.update(parsed.text.as_bytes());
                let content_hash = hex::encode(hasher.finalize());

                // Unchanged pages need no re-embedding; skip them.
                if let Some(existing) = &existing {
                    if existing.content_hash == content_hash {
                        tracing::debug!("Page unchanged: {}", content.url);
                        skipped += 1;
                        continue;
                    }
                    tracing::info!("Page content changed, re-embedding: {}", content.url);
                }

                // Store in database, preserving the existing row id on updates.
                let page = DocumentationPage {
                    id: existing.as_ref().map(|e| e.id).unwrap_or_else(Uuid::new_v4),
                    source: source_name.to_string(),
                    url: content.url.clone(),
                    title: content.title.clone(),
                    content_hash,
                    last_modified: None,
                    etag: None,
                    last_indexed_at: Utc::now(),
                    metadata: Some(serde_json::to_value(&content.metadata)?),
                };

                db.upsert_page(&page).await?;

                if existing.is_some() {
                    updated += 1;
                } else {
                    indexed += 1;
                }

                tracing::info!("Indexed: {} - {}", content.title, content.url);

                // Hand the page off to embedding-service so it lands in the
                // vector store (new and changed pages alike).
                buffer_page_chunks(
                    embed_client,
                    &chunker,
                    &mut embed_buffer,
                    &collection,
                    batch_size,
                    source_name,
                    &content.url,
                    &content.title,
                    &page.content_hash,
                    &parsed,
                )
                .await;
            }
            Err(e) => {
                tracing::warn!("Failed to fetch page {}: {}", page_meta.url, e);
            }
        }
    }

    // Flush any remaining buffered chunks.
    flush_embeddings(embed_client, &mut embed_buffer, &collection).await;

    tracing::info!(
        "Source {} sync complete: {} new, {} updated, {} unchanged",
        source_name,
        indexed,
        updated,
        skipped
    );

    Ok(())
}

/// Chunk a parsed page and buffer the resulting embed documents, flushing
/// whenever the batch fills. Shared by full and incremental sync so both paths
/// embed identically.
///
/// Each chunk carries a stable `source_type`/`source_id` pair, where `source_id`
/// is the page URL plus chunk index. embedding-service derives its vector
/// `document_id` from that pair, so re-embedding a changed page upserts its
/// chunks in place instead of colliding by content hash across pages.
#[allow(clippy::too_many_arguments)]
async fn buffer_page_chunks(
    embed_client: &EmbeddingClient,
    chunker: &ContentChunker,
    buffer: &mut Vec<EmbedDocument>,
    collection: &str,
    batch_size: usize,
    source_name: &str,
    url: &str,
    title: &str,
    content_hash: &str,
    parsed: &parser::ParsedContent,
) {
    let chunks = chunker.chunk(parsed);
    for chunk in chunks.into_iter().take(MAX_CHUNKS_PER_PAGE) {
        let metadata = serde_json::json!({
            "source": source_name,
            "source_type": source_name,
            "source_id": format!("{}#chunk-{}", url, chunk.metadata.chunk_index),
            "url": url,
            "title": title,
            "content_hash": content_hash,
            "chunk_index": chunk.metadata.chunk_index,
            "total_chunks": chunk.metadata.total_chunks,
            "header_path": chunk.metadata.header_path,
            "has_code": chunk.metadata.has_code,
        });
        buffer.push(EmbedDocument {
            text: chunk.content,
            metadata,
        });

        if buffer.len() >= batch_size {
            flush_embeddings(embed_client, buffer, collection).await;
        }
    }
}

/// Send the buffered chunks to embedding-service and clear the buffer.
///
/// Embedding failures must never abort the sync: they are logged and the crawl
/// continues (the page is already safely persisted in Postgres). The buffer is
/// bounded by `batch_size`, so there is no unbounded growth or retry loop.
async fn flush_embeddings(
    embed_client: &EmbeddingClient,
    buffer: &mut Vec<EmbedDocument>,
    collection: &str,
) {
    if buffer.is_empty() {
        return;
    }

    let batch = std::mem::take(buffer);
    let count = batch.len();

    match embed_client.embed_batch(batch, collection).await {
        Ok(resp) => tracing::info!(
            "Embedded {} chunk(s) into collection '{}' (service reported {} documents, success={})",
            count,
            collection,
            resp.documents,
            resp.success
        ),
        Err(e) => tracing::warn!(
            "Failed to embed batch of {} chunk(s) into collection '{}': {} (continuing)",
            count,
            collection,
            e
        ),
    }
}

async fn incremental_sync(config: &Config, db: &DatabaseClient) -> Result<()> {
    tracing::info!("Starting incremental sync");

    let rate_limiter = RateLimiter::new();
    let embed_client = EmbeddingClient::new(&config.embedding.service_url)?;
    let chunker = ContentChunker::new(config.parsing.chunk_size, config.parsing.overlap);
    let batch_size = config.embedding.batch_size.max(1);

    // One fetcher for the whole run rather than rebuilding it for every page.
    let fetcher = crawler::PageFetcher::new()?;

    // For each source, check existing pages for updates
    let sources_to_check = vec!["openai", "anthropic", "kubernetes"];

    for source_name in sources_to_check {
        tracing::info!("Checking {} for updates", source_name);

        let collection =
            embedding::collection_for_source(source_name, &config.embedding.collections);
        let mut embed_buffer: Vec<EmbedDocument> = Vec::new();

        let pages = db.get_all_pages(source_name).await?;
        tracing::info!("Found {} existing pages", pages.len());

        let mut updated = 0;

        for page in pages {
            rate_limiter.wait(source_name).await?;

            // Try to fetch with ETag
            match fetcher
                .fetch_with_etag(&page.url, page.etag.as_deref())
                .await
            {
                Ok(Some(fetched)) => {
                    if fetched.content_hash != page.content_hash {
                        tracing::info!("Page updated: {}", page.url);

                        // Parse the freshly fetched content so the changed page
                        // can be re-embedded, not just re-hashed in Postgres.
                        let parsed = if fetched.content_type.contains("markdown") {
                            MarkdownParser::new(true, true).parse(&fetched.content)?
                        } else {
                            HtmlParser::new(true, true).parse(&fetched.content, &page.url)?
                        };

                        // Update in database
                        let updated_page = DocumentationPage {
                            id: page.id,
                            source: page.source.clone(),
                            url: page.url.clone(),
                            title: page.title.clone(),
                            content_hash: fetched.content_hash,
                            last_modified: fetched.last_modified.and_then(|s| {
                                chrono::DateTime::parse_from_rfc2822(&s)
                                    .ok()
                                    .map(|dt| dt.with_timezone(&Utc))
                            }),
                            etag: fetched.etag,
                            last_indexed_at: Utc::now(),
                            metadata: page.metadata,
                        };

                        db.upsert_page(&updated_page).await?;

                        // Re-embed the changed page. Stable per-chunk source_id
                        // means these upsert over the stale vectors instead of
                        // leaving the old content in the vector store forever.
                        buffer_page_chunks(
                            &embed_client,
                            &chunker,
                            &mut embed_buffer,
                            &collection,
                            batch_size,
                            source_name,
                            &updated_page.url,
                            &updated_page.title,
                            &updated_page.content_hash,
                            &parsed,
                        )
                        .await;

                        updated += 1;
                    }
                }
                Ok(None) => {
                    tracing::debug!("Page not modified: {}", page.url);
                }
                Err(e) => {
                    tracing::warn!("Failed to check page {}: {}", page.url, e);
                }
            }
        }

        // Flush any remaining buffered chunks for this source.
        flush_embeddings(&embed_client, &mut embed_buffer, &collection).await;

        tracing::info!(
            "Source {} incremental sync: {} updated",
            source_name,
            updated
        );
    }

    tracing::info!("Incremental sync completed");
    Ok(())
}

async fn show_stats(db: &DatabaseClient) -> Result<()> {
    let stats = db.get_stats().await?;

    println!("\n=== Documentation Indexing Statistics ===\n");

    for stat in stats {
        println!("Source: {}", stat.source);
        println!("  Documents: {}", stat.count);
        if let Some(last_sync) = stat.last_sync {
            println!("  Last Sync: {}", last_sync.format("%Y-%m-%d %H:%M:%S UTC"));
        } else {
            println!("  Last Sync: Never");
        }
        println!();
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_parsed(text: &str) -> parser::ParsedContent {
        parser::ParsedContent {
            title: "Sample Page".to_string(),
            text: text.to_string(),
            headers: vec![],
            code_blocks: vec![],
            links: vec![],
        }
    }

    // A huge batch size keeps `buffer_page_chunks` from flushing to the
    // (unreachable) embedding-service, so we can inspect the buffered docs.
    const NO_FLUSH: usize = usize::MAX;

    #[tokio::test]
    async fn test_buffer_page_chunks_sets_stable_per_page_source_id() {
        let embed_client = EmbeddingClient::new("http://localhost:0").unwrap();
        let chunker = ContentChunker::new(1000, 100);
        let parsed = sample_parsed("some documentation body text");
        let mut buffer: Vec<EmbedDocument> = Vec::new();

        buffer_page_chunks(
            &embed_client,
            &chunker,
            &mut buffer,
            "ai_docs",
            NO_FLUSH,
            "openai",
            "https://platform.openai.com/docs/guides/x",
            "Guides",
            "hash-v1",
            &parsed,
        )
        .await;

        assert!(!buffer.is_empty());
        let meta = &buffer[0].metadata;
        // source_type/source_id are populated so embedding-service namespaces
        // chunks per page instead of falling back to hashing the chunk text.
        assert_eq!(meta["source_type"], "openai");
        assert_eq!(
            meta["source_id"],
            "https://platform.openai.com/docs/guides/x#chunk-0"
        );
        assert_eq!(meta["content_hash"], "hash-v1");
    }

    #[tokio::test]
    async fn test_changed_page_reembeds_with_same_source_id_new_hash() {
        let embed_client = EmbeddingClient::new("http://localhost:0").unwrap();
        let chunker = ContentChunker::new(1000, 100);
        let url = "https://kubernetes.io/docs/concepts/x";

        // Initial index of the page.
        let mut v1: Vec<EmbedDocument> = Vec::new();
        buffer_page_chunks(
            &embed_client,
            &chunker,
            &mut v1,
            "ops_docs",
            NO_FLUSH,
            "kubernetes",
            url,
            "Concepts",
            "hash-v1",
            &sample_parsed("original body"),
        )
        .await;

        // The page's content changes and gets re-embedded.
        let mut v2: Vec<EmbedDocument> = Vec::new();
        buffer_page_chunks(
            &embed_client,
            &chunker,
            &mut v2,
            "ops_docs",
            NO_FLUSH,
            "kubernetes",
            url,
            "Concepts",
            "hash-v2",
            &sample_parsed("rewritten body"),
        )
        .await;

        assert!(!v1.is_empty() && !v2.is_empty());
        // Same page URL + chunk index => same source_id, so embedding-service
        // upserts the vector rather than leaving the stale one behind.
        assert_eq!(v1[0].metadata["source_id"], v2[0].metadata["source_id"]);
        // The content hash and text reflect the new content.
        assert_eq!(v1[0].metadata["content_hash"], "hash-v1");
        assert_eq!(v2[0].metadata["content_hash"], "hash-v2");
        assert_ne!(v1[0].text, v2[0].text);
    }
}
