use anyhow::Result;
use reqwest::Client;
use scraper::{Html, Selector};
use url::Url;

pub struct SitemapParser {
    client: Client,
}

impl SitemapParser {
    pub fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }

    pub async fn parse_sitemap(&self, base_url: &str) -> Result<Vec<String>> {
        let sitemap_url = format!("{}/sitemap.xml", base_url.trim_end_matches('/'));

        let response = match self.client.get(&sitemap_url).send().await {
            Ok(resp) if resp.status().is_success() => resp,
            _ => return Ok(Vec::new()), // No sitemap available
        };

        let text = response.text().await?;
        let urls = self.extract_urls_from_xml(&text);

        Ok(urls)
    }

    fn extract_urls_from_xml(&self, xml: &str) -> Vec<String> {
        let mut urls = Vec::new();

        // Try to parse as HTML to extract loc tags
        let document = Html::parse_document(xml);

        if let Ok(selector) = Selector::parse("loc") {
            for element in document.select(&selector) {
                let url = element.text().collect::<String>().trim().to_string();
                if !url.is_empty() {
                    urls.push(url);
                }
            }
        }

        // Also try urlset > url > loc for proper sitemap format
        if let Ok(selector) = Selector::parse("urlset url loc") {
            for element in document.select(&selector) {
                let url = element.text().collect::<String>().trim().to_string();
                if !url.is_empty() && !urls.contains(&url) {
                    urls.push(url);
                }
            }
        }

        urls
    }

    pub async fn discover_pages(&self, base_url: &str, max_depth: usize) -> Result<Vec<String>> {
        let mut discovered = Vec::new();
        let mut visited = std::collections::HashSet::new();
        let mut to_visit = vec![(base_url.to_string(), 0)];

        while let Some((url, depth)) = to_visit.pop() {
            if depth > max_depth || visited.contains(&url) {
                continue;
            }

            visited.insert(url.clone());

            let response = match self.client.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => resp,
                _ => continue,
            };

            let text = response.text().await?;
            let document = Html::parse_document(&text);

            discovered.push(url.clone());

            // Extract links
            if depth < max_depth {
                if let Ok(selector) = Selector::parse("a[href]") {
                    for element in document.select(&selector) {
                        if let Some(href) = element.value().attr("href") {
                            if let Ok(base) = Url::parse(&url) {
                                if let Ok(link) = base.join(href) {
                                    let link_str = link.to_string();

                                    // Only follow links on the same domain
                                    if link.host_str() == base.host_str()
                                        && !visited.contains(&link_str)
                                    {
                                        to_visit.push((link_str, depth + 1));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(discovered)
    }
}

impl Default for SitemapParser {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_urls_from_xml() {
        let xml = r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
            <url>
                <loc>https://example.com/page1</loc>
            </url>
            <url>
                <loc>https://example.com/page2</loc>
            </url>
        </urlset>
        "#;

        let parser = SitemapParser::new();
        let urls = parser.extract_urls_from_xml(xml);

        assert_eq!(urls.len(), 2);
        assert!(urls.contains(&"https://example.com/page1".to_string()));
        assert!(urls.contains(&"https://example.com/page2".to_string()));
    }
}
