pub mod rate_limiter;
pub mod robots;
pub mod sitemap;

use anyhow::{Result, anyhow};
use reqwest::{Client, header};
use std::time::Duration;
use url::Url;
use sha2::{Sha256, Digest};
use hex;

pub struct PageFetcher {
    client: Client,
}

#[derive(Debug, Clone)]
pub struct FetchedPage {
    pub url: String,
    pub content: String,
    pub content_type: String,
    pub content_hash: String,
    pub last_modified: Option<String>,
    pub etag: Option<String>,
}

impl PageFetcher {
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .user_agent("docs-indexer/1.0 (Documentation indexer for internal knowledge base)")
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()?;

        Ok(Self { client })
    }

    pub async fn fetch(&self, url: &str) -> Result<FetchedPage> {
        let response = self.client.get(url).send().await?;

        if !response.status().is_success() {
            return Err(anyhow!("HTTP error {}: {}", response.status(), url));
        }

        let last_modified = response
            .headers()
            .get(header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/html")
            .to_string();

        let content = response.text().await?;

        // Calculate content hash
        let mut hasher = Sha256::new();
        hasher.update(content.as_bytes());
        let content_hash = hex::encode(hasher.finalize());

        Ok(FetchedPage {
            url: url.to_string(),
            content,
            content_type,
            content_hash,
            last_modified,
            etag,
        })
    }

    pub async fn fetch_with_etag(&self, url: &str, etag: Option<&str>) -> Result<Option<FetchedPage>> {
        let mut request = self.client.get(url);

        if let Some(etag) = etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        }

        let response = request.send().await?;

        if response.status() == 304 {
            // Not modified
            return Ok(None);
        }

        if !response.status().is_success() {
            return Err(anyhow!("HTTP error {}: {}", response.status(), url));
        }

        let last_modified = response
            .headers()
            .get(header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/html")
            .to_string();

        let content = response.text().await?;

        let mut hasher = Sha256::new();
        hasher.update(content.as_bytes());
        let content_hash = hex::encode(hasher.finalize());

        Ok(Some(FetchedPage {
            url: url.to_string(),
            content,
            content_type,
            content_hash,
            last_modified,
            etag,
        }))
    }
}

impl Default for PageFetcher {
    fn default() -> Self {
        Self::new().expect("Failed to create PageFetcher")
    }
}

pub fn normalize_url(url: &str) -> Result<String> {
    let parsed = Url::parse(url)?;

    // Remove fragments
    let mut normalized = Url::parse(&format!(
        "{}://{}{}",
        parsed.scheme(),
        parsed.host_str().unwrap_or(""),
        parsed.path()
    ))?;

    // Preserve query string if present
    if let Some(query) = parsed.query() {
        normalized.set_query(Some(query));
    }

    Ok(normalized.to_string())
}

pub fn is_same_domain(base_url: &str, url: &str) -> bool {
    let base = Url::parse(base_url).ok();
    let target = Url::parse(url).ok();

    match (base, target) {
        (Some(b), Some(t)) => b.host_str() == t.host_str(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_url() {
        let url = "https://example.com/docs/page#section";
        let normalized = normalize_url(url).unwrap();
        assert_eq!(normalized, "https://example.com/docs/page");
    }

    #[test]
    fn test_is_same_domain() {
        assert!(is_same_domain(
            "https://example.com/docs",
            "https://example.com/api"
        ));
        assert!(!is_same_domain(
            "https://example.com/docs",
            "https://other.com/docs"
        ));
    }
}
