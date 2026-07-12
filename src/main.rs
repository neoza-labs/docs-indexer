mod config;
mod db;
mod parser;
mod crawler;
mod sources;
mod embedding;

use anyhow::Result;
use clap::{Parser as ClapParser, Subcommand};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use chrono::Utc;
use uuid::Uuid;

use config::Config;
use db::{DatabaseClient, DocumentationPage};
use sources::{DocumentationSource, web::WebDocSource, custom::CustomDocumentationSource};
use parser::{html::HtmlParser, markdown::MarkdownParser, chunker::ContentChunker};
use crawler::rate_limiter::RateLimiter;
use embedding::{EmbeddingClient, EmbedDocument};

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
        Commands::AddCustom { name, location, source_type } => {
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
            rate_limiter.set_rate("anthropic".to_string(), anthropic_config.rate_limit_per_second)?;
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
                sync_documentation_source(&source, db, &rate_limiter, &embed_client, config).await?;
            }
        }
        "anthropic" => {
            if let Some(anthropic_config) = &config.sources.anthropic {
                rate_limiter.set_rate("anthropic".to_string(), anthropic_config.rate_limit_per_second)?;
                let source = WebDocSource::anthropic(anthropic_config.clone())?;
                sync_documentation_source(&source, db, &rate_limiter, &embed_client, config).await?;
            }
        }
        "kubernetes" => {
            if let Some(k8s_config) = &config.sources.kubernetes {
                rate_limiter.set_rate("kubernetes".to_string(), k8s_config.rate_limit_per_second)?;
                let source = WebDocSource::kubernetes(k8s_config.clone())?;
                sync_documentation_source(&source, db, &rate_limiter, &embed_client, config).await?;
            }
        }
        _ => {
            // Try custom sources
            if let Some(custom_sources) = &config.sources.custom_sources {
                if let Some(custom_config) = custom_sources.iter().find(|s| s.name == name) {
                    let source = CustomDocumentationSource::new(custom_config.clone())?;
                    sync_documentation_source(&source, db, &rate_limiter, &embed_client, config).await?;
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
    let mut skipped = 0;

    for page_meta in pages {
        rate_limiter.wait(source_name).await?;

        // Check if page already exists
        if let Some(_existing) = db.get_page_by_url(source_name, &page_meta.url).await? {
            tracing::debug!("Page already indexed: {}", page_meta.url);
            skipped += 1;
            continue;
        }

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
                use sha2::{Sha256, Digest};
                let mut hasher = Sha256::new();
                hasher.update(parsed.text.as_bytes());
                let content_hash = hex::encode(hasher.finalize());

                // Store in database
                let page = DocumentationPage {
                    id: Uuid::new_v4(),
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
                indexed += 1;

                tracing::info!("Indexed: {} - {}", content.title, content.url);

                // Hand the page off to embedding-service so it lands in the
                // vector store. Chunk the parsed text and buffer chunks,
                // flushing whenever the batch fills up.
                let chunks = chunker.chunk(&parsed);
                for chunk in chunks.into_iter().take(MAX_CHUNKS_PER_PAGE) {
                    let metadata = serde_json::json!({
                        "source": source_name,
                        "url": content.url,
                        "title": content.title,
                        "content_hash": page.content_hash,
                        "chunk_index": chunk.metadata.chunk_index,
                        "total_chunks": chunk.metadata.total_chunks,
                        "header_path": chunk.metadata.header_path,
                        "has_code": chunk.metadata.has_code,
                    });
                    embed_buffer.push(EmbedDocument {
                        text: chunk.content,
                        metadata,
                    });

                    if embed_buffer.len() >= batch_size {
                        flush_embeddings(embed_client, &mut embed_buffer, &collection).await;
                    }
                }
            }
            Err(e) => {
                tracing::warn!("Failed to fetch page {}: {}", page_meta.url, e);
            }
        }
    }

    // Flush any remaining buffered chunks.
    flush_embeddings(embed_client, &mut embed_buffer, &collection).await;

    tracing::info!(
        "Source {} sync complete: {} indexed, {} skipped",
        source_name,
        indexed,
        skipped
    );

    Ok(())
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

async fn incremental_sync(_config: &Config, db: &DatabaseClient) -> Result<()> {
    tracing::info!("Starting incremental sync");

    let rate_limiter = RateLimiter::new();

    // For each source, check existing pages for updates
    let sources_to_check = vec!["openai", "anthropic", "kubernetes"];

    for source_name in sources_to_check {
        tracing::info!("Checking {} for updates", source_name);

        let pages = db.get_all_pages(source_name).await?;
        tracing::info!("Found {} existing pages", pages.len());

        let mut updated = 0;

        for page in pages {
            rate_limiter.wait(source_name).await?;

            // Try to fetch with ETag
            let fetcher = crawler::PageFetcher::new()?;
            match fetcher.fetch_with_etag(&page.url, page.etag.as_deref()).await {
                Ok(Some(fetched)) => {
                    if fetched.content_hash != page.content_hash {
                        tracing::info!("Page updated: {}", page.url);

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

        tracing::info!("Source {} incremental sync: {} updated", source_name, updated);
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
