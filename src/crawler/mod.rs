pub mod rate_limiter;
pub mod robots;
pub mod sitemap;

use anyhow::{anyhow, Result};
use reqwest::{header, redirect, Client};
use sha2::{Digest, Sha256};
use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;
use url::Url;

/// Maximum number of redirects the fetcher will follow before giving up.
const MAX_REDIRECTS: usize = 10;

pub struct PageFetcher {
    client: Client,
}

/// True if an IP is in a range we must never let a crawl reach: loopback,
/// private (RFC 1918 / ULA), link-local (includes the `169.254.169.254` cloud
/// metadata endpoint), CGNAT, or the unspecified address. This is the SSRF
/// guard: a public docs host must not be able to 3xx-redirect us into the
/// internal network or a metadata service.
fn is_blocked_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                // Carrier-grade NAT: 100.64.0.0/10
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0xc0) == 64)
        }
        IpAddr::V6(v6) => {
            // Treat IPv4-mapped addresses (::ffff:a.b.c.d) as their IPv4 form.
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_blocked_ip(&IpAddr::V4(mapped));
            }
            v6.is_loopback()
                || v6.is_unspecified()
                // Unique local addresses: fc00::/7
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                // Link-local unicast: fe80::/10
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Decide whether a redirect target is safe to follow. Literal IP hosts are
/// checked directly; hostnames are resolved (best effort) and rejected if any
/// resolved address falls in a blocked range. Resolution failures are left to
/// the normal connection path, which will simply fail.
fn redirect_target_is_safe(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Ipv4(ip)) => !is_blocked_ip(&IpAddr::V4(ip)),
        Some(url::Host::Ipv6(ip)) => !is_blocked_ip(&IpAddr::V6(ip)),
        Some(url::Host::Domain(host)) => {
            let port = url.port_or_known_default().unwrap_or(80);
            match (host, port).to_socket_addrs() {
                Ok(addrs) => !addrs.into_iter().any(|addr| is_blocked_ip(&addr.ip())),
                // Could not resolve here; let the real request attempt handle it.
                Err(_) => true,
            }
        }
        None => false,
    }
}

/// Redirect policy that follows up to `MAX_REDIRECTS` hops but refuses any hop
/// pointing at a private/loopback/link-local/metadata address.
fn ssrf_guard_redirect_policy() -> redirect::Policy {
    redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error("too many redirects".to_string());
        }
        if redirect_target_is_safe(attempt.url()) {
            attempt.follow()
        } else {
            let msg = format!("blocked redirect to disallowed address: {}", attempt.url());
            attempt.error(msg)
        }
    })
}

#[derive(Debug, Clone)]
pub struct FetchedPage {
    // The resolved request URL. Direct callers read it; the source-driven sync
    // path carries its own URL, so it is unread there.
    #[allow(dead_code)]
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
            .redirect(ssrf_guard_redirect_policy())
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

    pub async fn fetch_with_etag(
        &self,
        url: &str,
        etag: Option<&str>,
    ) -> Result<Option<FetchedPage>> {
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

// TODO: URL hygiene helpers, unit-tested but not yet used by the sitemap/source
// path (which filters via WebDocSource::should_index). Kept for recursive-crawl work.
#[allow(dead_code)]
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

#[allow(dead_code)]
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

    #[test]
    fn test_is_blocked_ip_ranges() {
        use std::net::{Ipv4Addr, Ipv6Addr};

        // Cloud metadata endpoint and other link-local addresses.
        assert!(is_blocked_ip(&IpAddr::V4(Ipv4Addr::new(
            169, 254, 169, 254
        ))));
        // Loopback / private / CGNAT / unspecified.
        assert!(is_blocked_ip(&IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))));
        assert!(is_blocked_ip(&IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5))));
        assert!(is_blocked_ip(&IpAddr::V4(Ipv4Addr::new(172, 16, 3, 4))));
        assert!(is_blocked_ip(&IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1))));
        assert!(is_blocked_ip(&IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1))));
        assert!(is_blocked_ip(&IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0))));
        // IPv6 loopback and IPv4-mapped metadata address.
        assert!(is_blocked_ip(&IpAddr::V6(Ipv6Addr::LOCALHOST)));
        assert!(is_blocked_ip(&IpAddr::V6(
            Ipv4Addr::new(169, 254, 169, 254).to_ipv6_mapped()
        )));

        // Ordinary public addresses are allowed.
        assert!(!is_blocked_ip(&IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8))));
        assert!(!is_blocked_ip(&IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))));
    }

    #[test]
    fn test_redirect_target_is_safe_literal_ips() {
        // A public docs host redirecting to the metadata IP or localhost is blocked.
        assert!(!redirect_target_is_safe(
            &Url::parse("http://169.254.169.254/latest/meta-data/").unwrap()
        ));
        assert!(!redirect_target_is_safe(
            &Url::parse("http://127.0.0.1:8080/admin").unwrap()
        ));
        assert!(!redirect_target_is_safe(
            &Url::parse("http://[::1]/").unwrap()
        ));
        assert!(!redirect_target_is_safe(
            &Url::parse("http://10.0.0.1/internal").unwrap()
        ));
        // A public literal IP is fine.
        assert!(redirect_target_is_safe(
            &Url::parse("https://8.8.8.8/").unwrap()
        ));
    }
}
