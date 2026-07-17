use anyhow::Result;
use chrono::{DateTime, Utc};
use serde_json::Value as JsonValue;
use sqlx::{postgres::PgPoolOptions, PgPool};
use uuid::Uuid;

pub mod schema;

#[derive(Debug, Clone)]
pub struct DatabaseClient {
    pool: PgPool,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct DocumentationPage {
    pub id: Uuid,
    pub source: String,
    pub url: String,
    pub title: String,
    pub content_hash: String,
    pub last_modified: Option<DateTime<Utc>>,
    pub etag: Option<String>,
    pub last_indexed_at: DateTime<Utc>,
    pub metadata: Option<JsonValue>,
}

impl DatabaseClient {
    pub async fn new(database_url: &str) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(database_url)
            .await?;

        Ok(Self { pool })
    }

    pub async fn init_schema(&self) -> Result<()> {
        sqlx::query(schema::CREATE_TABLE)
            .execute(&self.pool)
            .await?;

        sqlx::query(schema::CREATE_INDEXES)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    pub async fn upsert_page(&self, page: &DocumentationPage) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO documentation_pages
                (id, source, url, title, content_hash, last_modified, etag, last_indexed_at, metadata)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            ON CONFLICT (source, url)
            DO UPDATE SET
                title = EXCLUDED.title,
                content_hash = EXCLUDED.content_hash,
                last_modified = EXCLUDED.last_modified,
                etag = EXCLUDED.etag,
                last_indexed_at = EXCLUDED.last_indexed_at,
                metadata = EXCLUDED.metadata
            "#,
        )
        .bind(page.id)
        .bind(&page.source)
        .bind(&page.url)
        .bind(&page.title)
        .bind(&page.content_hash)
        .bind(page.last_modified)
        .bind(&page.etag)
        .bind(page.last_indexed_at)
        .bind(&page.metadata)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn get_page_by_url(
        &self,
        source: &str,
        url: &str,
    ) -> Result<Option<DocumentationPage>> {
        let page = sqlx::query_as::<_, DocumentationPage>(
            r#"
            SELECT id, source, url, title, content_hash, last_modified, etag, last_indexed_at, metadata
            FROM documentation_pages
            WHERE source = $1 AND url = $2
            "#
        )
        .bind(source)
        .bind(url)
        .fetch_optional(&self.pool)
        .await?;

        Ok(page)
    }

    pub async fn get_all_pages(&self, source: &str) -> Result<Vec<DocumentationPage>> {
        let pages = sqlx::query_as::<_, DocumentationPage>(
            r#"
            SELECT id, source, url, title, content_hash, last_modified, etag, last_indexed_at, metadata
            FROM documentation_pages
            WHERE source = $1
            ORDER BY last_indexed_at DESC
            "#
        )
        .bind(source)
        .fetch_all(&self.pool)
        .await?;

        Ok(pages)
    }

    pub async fn get_stats(&self) -> Result<Vec<SourceStats>> {
        let stats = sqlx::query_as::<_, SourceStats>(
            r#"
            SELECT
                source,
                COUNT(*) as count,
                MAX(last_indexed_at) as last_sync
            FROM documentation_pages
            GROUP BY source
            ORDER BY source
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(stats)
    }

    // TODO: needed for the pending "prune stale chunks on shrink" delete endpoint
    // (indexer has no delete path wired yet).
    #[allow(dead_code)]
    pub async fn delete_page(&self, id: Uuid) -> Result<()> {
        sqlx::query("DELETE FROM documentation_pages WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    pub async fn delete_source(&self, source: &str) -> Result<u64> {
        let result = sqlx::query("DELETE FROM documentation_pages WHERE source = $1")
            .bind(source)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected())
    }
}

#[derive(Debug, sqlx::FromRow)]
pub struct SourceStats {
    pub source: String,
    pub count: i64,
    pub last_sync: Option<DateTime<Utc>>,
}
