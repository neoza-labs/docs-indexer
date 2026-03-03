use super::{DocumentationSource, PageMetadata, PageContent, ContentType};
use crate::crawler::{PageFetcher, sitemap::SitemapParser};
use crate::config::SourceConfig;
use async_trait::async_trait;
use anyhow::Result;
use url::Url;

pub struct OpenAISource {
    config: SourceConfig,
    fetcher: PageFetcher,
    sitemap_parser: SitemapParser,
}

impl OpenAISource {
    pub fn new(config: SourceConfig) -> Result<Self> {
        Ok(Self {
            config,
            fetcher: PageFetcher::new()?,
            sitemap_parser: SitemapParser::new(),
        })
    }
}

#[async_trait]
impl DocumentationSource for OpenAISource {
    async fn list_pages(&self) -> Result<Vec<PageMetadata>> {
        let mut pages = Vec::new();

        // Try sitemap first
        let sitemap_urls = self
            .sitemap_parser
            .parse_sitemap(&self.config.base_url)
            .await
            .unwrap_or_default();

        if !sitemap_urls.is_empty() {
            for url in sitemap_urls {
                if self.should_index(&url) {
                    pages.push(PageMetadata {
                        url: url.clone(),
                        title: None,
                        category: self.extract_category(&url),
                        version: None,
                    });

                    if pages.len() >= self.config.max_pages {
                        break;
                    }
                }
            }
        } else {
            // Fallback: discover pages by crawling
            let discovered = self
                .sitemap_parser
                .discover_pages(&self.config.base_url, 3)
                .await?;

            for url in discovered {
                if self.should_index(&url) {
                    pages.push(PageMetadata {
                        url: url.clone(),
                        title: None,
                        category: self.extract_category(&url),
                        version: None,
                    });

                    if pages.len() >= self.config.max_pages {
                        break;
                    }
                }
            }
        }

        Ok(pages)
    }

    async fn fetch_page(&self, url: &str) -> Result<PageContent> {
        let fetched = self.fetcher.fetch(url).await?;

        // Parse HTML to extract title
        let parser = crate::parser::html::HtmlParser::new(true, true);
        let parsed = parser.parse(&fetched.content, url)?;

        let title = parsed.title.clone();

        Ok(PageContent {
            url: url.to_string(),
            title: title.clone(),
            content: fetched.content,
            content_type: ContentType::Html,
            metadata: PageMetadata {
                url: url.to_string(),
                title: Some(title),
                category: self.extract_category(url),
                version: None,
            },
        })
    }

    fn should_index(&self, url: &str) -> bool {
        // Must be under base URL
        if !url.starts_with(&self.config.base_url) {
            return false;
        }

        // Skip non-documentation pages
        let skip_patterns = [
            "/changelog",
            "/pricing",
            "/login",
            "/signup",
            "/account",
            "/settings",
        ];

        for pattern in &skip_patterns {
            if url.contains(pattern) {
                return false;
            }
        }

        // Check categories if specified
        if let Some(categories) = &self.config.categories {
            return categories.iter().any(|cat| url.contains(cat));
        }

        true
    }

    fn name(&self) -> &str {
        "openai"
    }
}

impl OpenAISource {
    fn extract_category(&self, url: &str) -> Option<String> {
        let parsed = Url::parse(url).ok()?;
        let path = parsed.path();

        // Extract category from URL path
        // e.g., /docs/api-reference -> api-reference
        let parts: Vec<&str> = path.split('/').collect();
        if parts.len() > 2 {
            Some(parts[2].to_string())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_index() {
        let config = SourceConfig {
            enabled: true,
            base_url: "https://platform.openai.com/docs".to_string(),
            rate_limit_per_second: 2,
            max_pages: 500,
            categories: Some(vec!["api-reference".to_string(), "guides".to_string()]),
        };

        let source = OpenAISource::new(config).unwrap();

        assert!(source.should_index("https://platform.openai.com/docs/api-reference/chat"));
        assert!(source.should_index("https://platform.openai.com/docs/guides/text-generation"));
        assert!(!source.should_index("https://platform.openai.com/docs/pricing"));
        assert!(!source.should_index("https://other.com/docs"));
    }

    #[test]
    fn test_extract_category() {
        let config = SourceConfig {
            enabled: true,
            base_url: "https://platform.openai.com/docs".to_string(),
            rate_limit_per_second: 2,
            max_pages: 500,
            categories: None,
        };

        let source = OpenAISource::new(config).unwrap();

        assert_eq!(
            source.extract_category("https://platform.openai.com/docs/api-reference/chat"),
            Some("api-reference".to_string())
        );
    }
}
