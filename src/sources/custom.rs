use super::{ContentType, DocumentationSource, PageContent, PageMetadata};
use crate::config::CustomSource;
use crate::crawler::PageFetcher;
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use glob::glob;

pub struct CustomDocumentationSource {
    config: CustomSource,
    fetcher: Option<PageFetcher>,
}

impl CustomDocumentationSource {
    pub fn new(config: CustomSource) -> Result<Self> {
        let fetcher = if config.source_type == "url" {
            Some(PageFetcher::new()?)
        } else {
            None
        };

        Ok(Self { config, fetcher })
    }
}

#[async_trait]
impl DocumentationSource for CustomDocumentationSource {
    async fn list_pages(&self) -> Result<Vec<PageMetadata>> {
        match self.config.source_type.as_str() {
            "markdown" => self.list_markdown_files(),
            "url" => self.list_url_pages().await,
            _ => Err(anyhow!(
                "Unsupported source type: {}",
                self.config.source_type
            )),
        }
    }

    async fn fetch_page(&self, url: &str) -> Result<PageContent> {
        match self.config.source_type.as_str() {
            "markdown" => self.fetch_markdown_file(url).await,
            "url" => self.fetch_url_page(url).await,
            _ => Err(anyhow!(
                "Unsupported source type: {}",
                self.config.source_type
            )),
        }
    }

    fn should_index(&self, _url: &str) -> bool {
        // Custom sources control their own filtering in list_pages
        true
    }

    fn name(&self) -> &str {
        &self.config.name
    }
}

impl CustomDocumentationSource {
    fn list_markdown_files(&self) -> Result<Vec<PageMetadata>> {
        let location = self
            .config
            .location
            .as_ref()
            .ok_or_else(|| anyhow!("Location not specified for markdown source"))?;

        let pattern = self
            .config
            .pattern
            .as_ref()
            .ok_or_else(|| anyhow!("Pattern not specified for markdown source"))?;

        let full_pattern = format!("{}/{}", location, pattern);

        let mut pages = Vec::new();

        for entry in glob(&full_pattern)? {
            match entry {
                Ok(path) => {
                    pages.push(PageMetadata {
                        url: format!("file://{}", path.display()),
                        title: path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .map(|s| s.to_string()),
                        category: None,
                        version: None,
                    });
                }
                Err(e) => {
                    tracing::warn!("Failed to read glob entry: {}", e);
                }
            }
        }

        Ok(pages)
    }

    async fn list_url_pages(&self) -> Result<Vec<PageMetadata>> {
        let base_url = self
            .config
            .base_url
            .as_ref()
            .ok_or_else(|| anyhow!("Base URL not specified for URL source"))?;

        // For URL sources, we'd need to crawl or use a sitemap
        // For simplicity, just return the base URL
        Ok(vec![PageMetadata {
            url: base_url.clone(),
            title: None,
            category: None,
            version: None,
        }])
    }

    async fn fetch_markdown_file(&self, url: &str) -> Result<PageContent> {
        let path = url
            .strip_prefix("file://")
            .ok_or_else(|| anyhow!("Invalid file URL: {}", url))?;

        let content = tokio::fs::read_to_string(path).await?;

        // Parse markdown
        let parser = crate::parser::markdown::MarkdownParser::new(true, true);
        let parsed = parser.parse(&content)?;

        let title = parsed.title.clone();

        Ok(PageContent {
            url: url.to_string(),
            title: title.clone(),
            content,
            content_type: ContentType::Markdown,
            metadata: PageMetadata {
                url: url.to_string(),
                title: Some(title),
                category: None,
                version: None,
            },
        })
    }

    async fn fetch_url_page(&self, url: &str) -> Result<PageContent> {
        let fetcher = self
            .fetcher
            .as_ref()
            .ok_or_else(|| anyhow!("No fetcher available"))?;

        let fetched = fetcher.fetch(url).await?;

        // Determine content type and parse accordingly
        let content_type = if fetched.content_type.contains("text/markdown") {
            ContentType::Markdown
        } else {
            ContentType::Html
        };

        let title = match content_type {
            ContentType::Html => {
                let parser = crate::parser::html::HtmlParser::new(true, true);
                let parsed = parser.parse(&fetched.content, url)?;
                parsed.title
            }
            ContentType::Markdown => {
                let parser = crate::parser::markdown::MarkdownParser::new(true, true);
                let parsed = parser.parse(&fetched.content)?;
                parsed.title
            }
        };

        Ok(PageContent {
            url: url.to_string(),
            title: title.clone(),
            content: fetched.content,
            content_type,
            metadata: PageMetadata {
                url: url.to_string(),
                title: Some(title),
                category: None,
                version: None,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_markdown_source() {
        let config = CustomSource {
            name: "test-docs".to_string(),
            source_type: "markdown".to_string(),
            location: Some("/tmp/docs".to_string()),
            base_url: None,
            pattern: Some("**/*.md".to_string()),
        };

        let source = CustomDocumentationSource::new(config).unwrap();
        assert_eq!(source.name(), "test-docs");
    }
}
