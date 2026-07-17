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

        // Apply the robots.txt group that best matches our agent, honouring
        // Allow directives, longest-match precedence, and exact-agent over the
        // `*` wildcard.
        Ok(is_path_allowed(&robots_txt, user_agent, parsed.path()))
    }
}

/// Decide whether `path` is crawlable for `user_agent` given a robots.txt body.
///
/// Improves on naive prefix-only Disallow matching by:
/// - selecting the most specific matching group (an exact `User-agent` match
///   beats the `*` wildcard),
/// - honouring `Allow` directives, and
/// - applying the longest matching rule (with `Allow` winning length ties),
///   which is how mainstream crawlers resolve conflicting rules.
fn is_path_allowed(robots_txt: &str, user_agent: &str, path: &str) -> bool {
    // agent (lowercased) -> list of (is_allow, path_prefix)
    let mut groups: HashMap<String, Vec<(bool, String)>> = HashMap::new();
    let mut current_agents: Vec<String> = Vec::new();
    let mut expecting_rules = false;

    for line in robots_txt.lines() {
        // Strip inline comments and surrounding whitespace.
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }

        let (key, value) = match line.split_once(':') {
            Some((k, v)) => (k.trim().to_ascii_lowercase(), v.trim().to_string()),
            None => continue,
        };

        match key.as_str() {
            "user-agent" => {
                // Consecutive User-agent lines share one group; a User-agent
                // line that follows rules opens a fresh group.
                if expecting_rules {
                    current_agents.clear();
                    expecting_rules = false;
                }
                current_agents.push(value.to_ascii_lowercase());
            }
            "allow" | "disallow" => {
                expecting_rules = true;
                let is_allow = key == "allow";
                for agent in &current_agents {
                    groups
                        .entry(agent.clone())
                        .or_default()
                        .push((is_allow, value.clone()));
                }
            }
            _ => {}
        }
    }

    let ua = user_agent.to_ascii_lowercase();
    let rules = match groups.get(&ua).or_else(|| groups.get("*")) {
        Some(rules) => rules,
        None => return true, // No applicable group => nothing disallowed.
    };

    // Longest matching rule wins; on equal length, Allow beats Disallow.
    let mut best: Option<(usize, bool)> = None;
    for (is_allow, rule_path) in rules {
        // An empty Disallow means "allow everything"; an empty Allow is a no-op.
        if rule_path.is_empty() || !path.starts_with(rule_path.as_str()) {
            continue;
        }
        let len = rule_path.len();
        let better = match best {
            None => true,
            Some((best_len, _)) if len > best_len => true,
            Some((best_len, best_allow)) if len == best_len => *is_allow && !best_allow,
            _ => false,
        };
        if better {
            best = Some((len, *is_allow));
        }
    }

    best.map(|(_, is_allow)| is_allow).unwrap_or(true)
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

        // is_allowed fails open: a real docs host allows /docs/, and an
        // unreachable robots.txt also yields true. Either way this must hold.
        assert!(allowed);
    }

    #[test]
    fn test_allow_overrides_disallow_by_longest_match() {
        let robots = "User-agent: *\nDisallow: /docs\nAllow: /docs/public\n";
        // The more specific Allow wins over the broader Disallow.
        assert!(is_path_allowed(robots, "docs-indexer", "/docs/public/page"));
        // Paths only covered by the Disallow stay blocked.
        assert!(!is_path_allowed(
            robots,
            "docs-indexer",
            "/docs/private/page"
        ));
    }

    #[test]
    fn test_specific_user_agent_group_beats_wildcard() {
        let robots = "User-agent: *\nDisallow: /\n\nUser-agent: docs-indexer\nDisallow: /admin\n";
        // Our named group only blocks /admin, so /docs is fine despite the
        // wildcard group blocking everything.
        assert!(is_path_allowed(robots, "docs-indexer", "/docs/guide"));
        assert!(!is_path_allowed(robots, "docs-indexer", "/admin/panel"));
        // A different agent falls under the wildcard group.
        assert!(!is_path_allowed(robots, "other-bot", "/docs/guide"));
    }

    #[test]
    fn test_empty_disallow_allows_everything() {
        let robots = "User-agent: *\nDisallow:\n";
        assert!(is_path_allowed(robots, "docs-indexer", "/anything"));
    }

    #[test]
    fn test_no_matching_rule_defaults_to_allowed() {
        let robots = "User-agent: *\nDisallow: /private\n";
        assert!(is_path_allowed(robots, "docs-indexer", "/public/page"));
    }
}
