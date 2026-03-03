pub mod openai;
pub mod anthropic;
pub mod kubernetes;
pub mod custom;

use async_trait::async_trait;
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageMetadata {
    pub url: String,
    pub title: Option<String>,
    pub category: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PageContent {
    pub url: String,
    pub title: String,
    pub content: String,
    pub content_type: ContentType,
    pub metadata: PageMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ContentType {
    Html,
    Markdown,
}

#[async_trait]
pub trait DocumentationSource: Send + Sync {
    /// List all pages that should be indexed
    async fn list_pages(&self) -> Result<Vec<PageMetadata>>;

    /// Fetch content for a specific page
    async fn fetch_page(&self, url: &str) -> Result<PageContent>;

    /// Check if a URL should be indexed
    fn should_index(&self, url: &str) -> bool;

    /// Get the source name
    fn name(&self) -> &str;
}
