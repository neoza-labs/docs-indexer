use super::{ContentType, DocumentationSource, PageContent, PageMetadata};
use crate::config::SourceConfig;
use crate::crawler::{robots::RobotsChecker, sitemap::SitemapParser, PageFetcher};
use anyhow::Result;
use async_trait::async_trait;
use url::Url;

/// User-agent token matched against robots.txt groups. Kept short (sites key
/// robots groups on the product token, not the full UA string).
const ROBOTS_USER_AGENT: &str = "docs-indexer";

/// A unified web documentation source that replaces the per-provider copy-paste
/// implementations (OpenAI, Anthropic, Kubernetes). The only real differences
/// between providers are skip patterns, category extraction, and version
/// extraction — all configurable via closures set by named constructors.
pub struct WebDocSource {
    name: &'static str,
    config: SourceConfig,
    fetcher: PageFetcher,
    sitemap_parser: SitemapParser,
    robots: RobotsChecker,
    skip_patterns: Vec<&'static str>,
    extract_category: fn(&str) -> Option<String>,
    extract_version: fn(&str) -> Option<String>,
}

impl WebDocSource {
    pub fn openai(config: SourceConfig) -> Result<Self> {
        Ok(Self {
            name: "openai",
            config,
            fetcher: PageFetcher::new()?,
            sitemap_parser: SitemapParser::new(),
            robots: RobotsChecker::new(),
            skip_patterns: vec![
                "/changelog",
                "/pricing",
                "/login",
                "/signup",
                "/account",
                "/settings",
            ],
            extract_category: |url| {
                let parsed = Url::parse(url).ok()?;
                let parts: Vec<&str> = parsed.path().split('/').collect();
                if parts.len() > 2 {
                    Some(parts[2].to_string())
                } else {
                    None
                }
            },
            extract_version: |_| None,
        })
    }

    pub fn anthropic(config: SourceConfig) -> Result<Self> {
        Ok(Self {
            name: "anthropic",
            config,
            fetcher: PageFetcher::new()?,
            sitemap_parser: SitemapParser::new(),
            robots: RobotsChecker::new(),
            skip_patterns: vec![
                "/changelog",
                "/pricing",
                "/login",
                "/signup",
                "/account",
                "/settings",
                "/legal",
                "/privacy",
            ],
            extract_category: |url| {
                let parsed = Url::parse(url).ok()?;
                let parts: Vec<&str> = parsed.path().split('/').filter(|p| !p.is_empty()).collect();
                if !parts.is_empty() {
                    Some(parts.last().unwrap_or(&"general").to_string())
                } else {
                    None
                }
            },
            extract_version: |_| None,
        })
    }

    pub fn kubernetes(config: SourceConfig) -> Result<Self> {
        Ok(Self {
            name: "kubernetes",
            config,
            fetcher: PageFetcher::new()?,
            sitemap_parser: SitemapParser::new(),
            robots: RobotsChecker::new(),
            skip_patterns: vec!["/community", "/partners", "/training", "/case-studies"],
            extract_category: |url| {
                let parsed = Url::parse(url).ok()?;
                let parts: Vec<&str> = parsed.path().split('/').filter(|p| !p.is_empty()).collect();
                if parts.len() > 1 && parts[0] == "docs" {
                    Some(parts[1].to_string())
                } else {
                    None
                }
            },
            extract_version: |url| {
                let re = regex::Regex::new(r"/v(\d+\.\d+)/").ok()?;
                re.captures(url)?.get(1).map(|m| format!("v{}", m.as_str()))
            },
        })
    }
}

#[async_trait]
impl DocumentationSource for WebDocSource {
    async fn list_pages(&self) -> Result<Vec<PageMetadata>> {
        let mut pages = Vec::new();

        // Try sitemap first, fall back to crawling
        let urls = {
            let sitemap_urls = self
                .sitemap_parser
                .parse_sitemap(&self.config.base_url)
                .await
                .unwrap_or_default();

            if !sitemap_urls.is_empty() {
                sitemap_urls
            } else {
                self.sitemap_parser
                    .discover_pages(&self.config.base_url, 3)
                    .await?
            }
        };

        for url in urls {
            if !self.should_index(&url) {
                continue;
            }

            // Respect robots.txt before enqueuing. The checker caches per host
            // and fails open (missing/unreachable robots.txt => allowed), so a
            // fetch problem never silently halts indexing.
            match self.robots.is_allowed(&url, ROBOTS_USER_AGENT).await {
                Ok(false) => {
                    tracing::debug!("robots.txt disallows, skipping: {}", url);
                    continue;
                }
                Ok(true) => {}
                Err(e) => {
                    tracing::debug!("robots.txt check failed ({}), allowing: {}", e, url);
                }
            }

            pages.push(PageMetadata {
                url: url.clone(),
                title: None,
                category: (self.extract_category)(&url),
                version: (self.extract_version)(&url),
            });

            if pages.len() >= self.config.max_pages {
                break;
            }
        }

        Ok(pages)
    }

    async fn fetch_page(&self, url: &str) -> Result<PageContent> {
        let fetched = self.fetcher.fetch(url).await?;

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
                category: (self.extract_category)(url),
                version: (self.extract_version)(url),
            },
        })
    }

    fn should_index(&self, url: &str) -> bool {
        if !url.starts_with(&self.config.base_url) {
            return false;
        }

        // Check skip patterns
        for pattern in &self.skip_patterns {
            if url.contains(pattern) {
                return false;
            }
        }

        // Check exclude sections
        if let Some(excludes) = &self.config.exclude_sections {
            for exclude in excludes {
                if url.contains(&format!("/{}/", exclude)) {
                    return false;
                }
            }
        }

        // Check include sections
        if let Some(includes) = &self.config.include_sections {
            if !includes.is_empty()
                && !includes
                    .iter()
                    .any(|inc| url.contains(&format!("/{}/", inc)))
            {
                return false;
            }
        }

        // Check categories
        if let Some(categories) = &self.config.categories {
            return categories.iter().any(|cat| url.contains(cat));
        }

        true
    }

    fn name(&self) -> &str {
        self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_openai_should_index() {
        let config = SourceConfig {
            enabled: true,
            base_url: "https://platform.openai.com/docs".to_string(),
            rate_limit_per_second: 2,
            max_pages: 500,
            categories: Some(vec!["api-reference".to_string(), "guides".to_string()]),
            include_sections: None,
            exclude_sections: None,
        };

        let source = WebDocSource::openai(config).unwrap();

        assert!(source.should_index("https://platform.openai.com/docs/api-reference/chat"));
        assert!(source.should_index("https://platform.openai.com/docs/guides/text-generation"));
        assert!(!source.should_index("https://platform.openai.com/docs/pricing"));
        assert!(!source.should_index("https://other.com/docs"));
    }

    #[test]
    fn test_anthropic_should_index() {
        let config = SourceConfig {
            enabled: true,
            base_url: "https://docs.anthropic.com".to_string(),
            rate_limit_per_second: 2,
            max_pages: 200,
            categories: Some(vec!["api".to_string(), "claude".to_string()]),
            include_sections: None,
            exclude_sections: None,
        };

        let source = WebDocSource::anthropic(config).unwrap();

        assert!(source.should_index("https://docs.anthropic.com/claude/docs/api"));
        assert!(!source.should_index("https://docs.anthropic.com/pricing"));
        assert!(!source.should_index("https://other.com/docs"));
    }

    #[test]
    fn test_kubernetes_should_index() {
        let config = SourceConfig {
            enabled: true,
            base_url: "https://kubernetes.io/docs".to_string(),
            rate_limit_per_second: 1,
            max_pages: 1000,
            categories: None,
            include_sections: Some(vec![
                "concepts".to_string(),
                "tasks".to_string(),
                "reference".to_string(),
            ]),
            exclude_sections: Some(vec!["blog".to_string(), "releases".to_string()]),
        };

        let source = WebDocSource::kubernetes(config).unwrap();

        assert!(source.should_index("https://kubernetes.io/docs/concepts/workloads/pods/"));
        assert!(source.should_index("https://kubernetes.io/docs/tasks/configure-pod-container/"));
        assert!(!source.should_index("https://kubernetes.io/docs/blog/"));
        assert!(!source.should_index("https://kubernetes.io/docs/releases/"));
        assert!(!source.should_index("https://other.com/docs"));
    }

    #[test]
    fn test_openai_extract_category() {
        let config = SourceConfig {
            enabled: true,
            base_url: "https://platform.openai.com/docs".to_string(),
            rate_limit_per_second: 2,
            max_pages: 500,
            categories: None,
            include_sections: None,
            exclude_sections: None,
        };

        let source = WebDocSource::openai(config).unwrap();
        let extract = source.extract_category;

        assert_eq!(
            extract("https://platform.openai.com/docs/api-reference/chat"),
            Some("api-reference".to_string())
        );
    }

    #[test]
    fn test_kubernetes_extract_category() {
        let config = SourceConfig {
            enabled: true,
            base_url: "https://kubernetes.io/docs".to_string(),
            rate_limit_per_second: 1,
            max_pages: 1000,
            categories: None,
            include_sections: None,
            exclude_sections: None,
        };

        let source = WebDocSource::kubernetes(config).unwrap();
        let extract = source.extract_category;

        assert_eq!(
            extract("https://kubernetes.io/docs/concepts/workloads/pods/"),
            Some("concepts".to_string())
        );
        assert_eq!(
            extract("https://kubernetes.io/docs/tasks/configure-pod-container/"),
            Some("tasks".to_string())
        );
    }
}
