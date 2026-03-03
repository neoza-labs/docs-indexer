use super::{DocumentationSource, PageMetadata, PageContent, ContentType};
use crate::crawler::{PageFetcher, sitemap::SitemapParser};
use crate::config::KubernetesConfig;
use async_trait::async_trait;
use anyhow::Result;
use url::Url;

pub struct KubernetesSource {
    config: KubernetesConfig,
    fetcher: PageFetcher,
    sitemap_parser: SitemapParser,
}

impl KubernetesSource {
    pub fn new(config: KubernetesConfig) -> Result<Self> {
        Ok(Self {
            config,
            fetcher: PageFetcher::new()?,
            sitemap_parser: SitemapParser::new(),
        })
    }
}

#[async_trait]
impl DocumentationSource for KubernetesSource {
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
                        version: self.extract_version(&url),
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
                        version: self.extract_version(&url),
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

        // Parse HTML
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
                version: self.extract_version(url),
            },
        })
    }

    fn should_index(&self, url: &str) -> bool {
        // Must be under base URL
        if !url.starts_with(&self.config.base_url) {
            return false;
        }

        // Check exclude sections
        for exclude in &self.config.exclude_sections {
            if url.contains(&format!("/{}/", exclude)) {
                return false;
            }
        }

        // Check include sections
        if !self.config.include_sections.is_empty() {
            let mut included = false;
            for include in &self.config.include_sections {
                if url.contains(&format!("/{}/", include)) {
                    included = true;
                    break;
                }
            }
            if !included {
                return false;
            }
        }

        // Skip non-documentation pages
        let skip_patterns = [
            "/community",
            "/partners",
            "/training",
            "/case-studies",
        ];

        for pattern in &skip_patterns {
            if url.contains(pattern) {
                return false;
            }
        }

        true
    }

    fn name(&self) -> &str {
        "kubernetes"
    }
}

impl KubernetesSource {
    fn extract_category(&self, url: &str) -> Option<String> {
        let parsed = Url::parse(url).ok()?;
        let path = parsed.path();

        // Extract category from URL path
        // e.g., /docs/concepts/workloads -> concepts
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();

        // Skip "docs" part
        if parts.len() > 1 && parts[0] == "docs" {
            Some(parts[1].to_string())
        } else {
            None
        }
    }

    fn extract_version(&self, url: &str) -> Option<String> {
        // K8s docs sometimes include version in URL like /docs/v1.28/
        let version_pattern = regex::Regex::new(r"/v(\d+\.\d+)/").ok()?;

        if let Some(captures) = version_pattern.captures(url) {
            captures.get(1).map(|m| format!("v{}", m.as_str()))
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
        let config = KubernetesConfig {
            enabled: true,
            base_url: "https://kubernetes.io/docs".to_string(),
            rate_limit_per_second: 1,
            max_pages: 1000,
            include_sections: vec![
                "concepts".to_string(),
                "tasks".to_string(),
                "reference".to_string(),
            ],
            exclude_sections: vec!["blog".to_string(), "releases".to_string()],
        };

        let source = KubernetesSource::new(config).unwrap();

        assert!(source.should_index("https://kubernetes.io/docs/concepts/workloads/pods/"));
        assert!(source.should_index("https://kubernetes.io/docs/tasks/configure-pod-container/"));
        assert!(!source.should_index("https://kubernetes.io/docs/blog/"));
        assert!(!source.should_index("https://kubernetes.io/docs/releases/"));
        assert!(!source.should_index("https://other.com/docs"));
    }

    #[test]
    fn test_extract_category() {
        let config = KubernetesConfig {
            enabled: true,
            base_url: "https://kubernetes.io/docs".to_string(),
            rate_limit_per_second: 1,
            max_pages: 1000,
            include_sections: vec![],
            exclude_sections: vec![],
        };

        let source = KubernetesSource::new(config).unwrap();

        assert_eq!(
            source.extract_category("https://kubernetes.io/docs/concepts/workloads/pods/"),
            Some("concepts".to_string())
        );

        assert_eq!(
            source.extract_category("https://kubernetes.io/docs/tasks/configure-pod-container/"),
            Some("tasks".to_string())
        );
    }
}
