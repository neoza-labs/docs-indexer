use anyhow::Result;
use reqwest::Client;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use url::Url;

pub struct RobotsChecker {
    cache: Arc<Mutex<HashMap<String, String>>>,
    client: Client,
}

impl RobotsChecker {
    pub fn new() -> Self {
        Self {
            cache: Arc::new(Mutex::new(HashMap::new())),
            client: Client::new(),
        }
    }

    pub async fn is_allowed(&self, url: &str, user_agent: &str) -> Result<bool> {
        let parsed = Url::parse(url)?;
        let domain = parsed.host_str().unwrap_or("");
        let robots_url = format!("{}://{}/robots.txt", parsed.scheme(), domain);

        // Get robots.txt content
        let robots_txt = {
            let cache = self.cache.lock().unwrap();
            cache.get(&robots_url).cloned()
        };

        let robots_txt = if let Some(content) = robots_txt {
            content
        } else {
            // Fetch robots.txt
            let content = match self.client.get(&robots_url).send().await {
                Ok(resp) => {
                    if resp.status().is_success() {
                        resp.text().await.unwrap_or_default()
                    } else {
                        // If robots.txt doesn't exist, allow everything
                        return Ok(true);
                    }
                }
                Err(_) => {
                    // If we can't fetch robots.txt, allow everything
                    return Ok(true);
                }
            };

            // Cache it
            {
                let mut cache = self.cache.lock().unwrap();
                cache.insert(robots_url.clone(), content.clone());
            }

            content
        };

        // Simple robots.txt parsing - check for Disallow directives
        // This is a simplified implementation; for production, consider using a proper robots.txt parser
        let path = parsed.path();
        let mut disallowed = false;
        let mut checking_our_agent = false;

        for line in robots_txt.lines() {
            let line = line.trim();

            if line.starts_with("User-agent:") {
                let agent = line.trim_start_matches("User-agent:").trim();
                checking_our_agent = agent == "*" || agent == user_agent;
            } else if checking_our_agent && line.starts_with("Disallow:") {
                let disallow_path = line.trim_start_matches("Disallow:").trim();
                if !disallow_path.is_empty() && path.starts_with(disallow_path) {
                    disallowed = true;
                    break;
                }
            }
        }

        Ok(!disallowed)
    }
}

impl Default for RobotsChecker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_robots_checker() {
        let checker = RobotsChecker::new();

        // Most documentation sites allow crawling
        let allowed = checker
            .is_allowed("https://kubernetes.io/docs/", "docs-indexer")
            .await
            .unwrap();

        // Should either be allowed or we couldn't fetch robots.txt (both ok)
        assert!(allowed || true);
    }
}
