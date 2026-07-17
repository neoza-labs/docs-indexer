use super::{CodeBlock, Header, Link, ParsedContent};
use anyhow::Result;
use html2text::from_read;
use scraper::{Html, Selector};

pub struct HtmlParser {
    preserve_code: bool,
    extract_headers: bool,
}

impl HtmlParser {
    pub fn new(preserve_code: bool, extract_headers: bool) -> Self {
        Self {
            preserve_code,
            extract_headers,
        }
    }

    pub fn parse(&self, html: &str, base_url: &str) -> Result<ParsedContent> {
        let document = Html::parse_document(html);

        // Extract title
        let title = self.extract_title(&document);

        // Extract main content
        let text = self.extract_text(&document);

        // Extract headers
        let headers = if self.extract_headers {
            self.extract_headers_from_doc(&document)
        } else {
            Vec::new()
        };

        // Extract code blocks
        let code_blocks = if self.preserve_code {
            self.extract_code_blocks(&document)
        } else {
            Vec::new()
        };

        // Extract links
        let links = self.extract_links(&document, base_url);

        Ok(ParsedContent {
            title,
            text,
            headers,
            code_blocks,
            links,
        })
    }

    fn extract_title(&self, document: &Html) -> String {
        let title_selector = Selector::parse("title").unwrap();

        document
            .select(&title_selector)
            .next()
            .map(|el| el.text().collect::<String>())
            .unwrap_or_else(|| {
                // Fallback to h1
                let h1_selector = Selector::parse("h1").unwrap();
                document
                    .select(&h1_selector)
                    .next()
                    .map(|el| el.text().collect::<String>())
                    .unwrap_or_else(|| "Untitled".to_string())
            })
            .trim()
            .to_string()
    }

    fn extract_text(&self, document: &Html) -> String {
        // Try to find main content area
        let content_selectors = [
            "main",
            "article",
            "[role='main']",
            ".content",
            "#content",
            ".documentation",
            ".docs-content",
        ];

        for selector_str in &content_selectors {
            if let Ok(selector) = Selector::parse(selector_str) {
                if let Some(element) = document.select(&selector).next() {
                    let html = element.html();
                    return from_read(html.as_bytes(), 100);
                }
            }
        }

        // Fallback: convert entire document
        from_read(document.html().as_bytes(), 100)
    }

    fn extract_headers_from_doc(&self, document: &Html) -> Vec<Header> {
        let mut headers = Vec::new();

        for level in 1..=6 {
            let selector = Selector::parse(&format!("h{}", level)).unwrap();

            for element in document.select(&selector) {
                let text = element.text().collect::<String>().trim().to_string();
                let anchor = element.value().attr("id").map(|s| s.to_string());

                headers.push(Header {
                    level: level as u8,
                    text,
                    anchor,
                });
            }
        }

        headers
    }

    fn extract_code_blocks(&self, document: &Html) -> Vec<CodeBlock> {
        let mut code_blocks = Vec::new();

        // Try <pre><code> blocks
        let pre_code_selector = Selector::parse("pre code").unwrap();
        for element in document.select(&pre_code_selector) {
            let code = element.text().collect::<String>();
            let language = element
                .value()
                .attr("class")
                .and_then(|c| c.strip_prefix("language-"))
                .or_else(|| element.value().attr("data-language"))
                .map(|s| s.to_string());

            code_blocks.push(CodeBlock {
                language,
                code,
                line_start: None,
            });
        }

        // Also try standalone <code> blocks
        let code_selector = Selector::parse("code").unwrap();
        for element in document.select(&code_selector) {
            // Skip if already captured in pre block
            if element
                .parent()
                .and_then(|p| p.value().as_element())
                .map(|e| e.name() == "pre")
                .unwrap_or(false)
            {
                continue;
            }

            let code = element.text().collect::<String>();
            if code.lines().count() > 1 {
                code_blocks.push(CodeBlock {
                    language: None,
                    code,
                    line_start: None,
                });
            }
        }

        code_blocks
    }

    fn extract_links(&self, document: &Html, base_url: &str) -> Vec<Link> {
        let mut links = Vec::new();
        let selector = Selector::parse("a[href]").unwrap();

        for element in document.select(&selector) {
            if let Some(href) = element.value().attr("href") {
                let text = element.text().collect::<String>().trim().to_string();
                let title = element.value().attr("title").map(|s| s.to_string());

                // Resolve relative URLs
                let url = if href.starts_with("http://") || href.starts_with("https://") {
                    href.to_string()
                } else if let Ok(base) = url::Url::parse(base_url) {
                    base.join(href)
                        .map(|u| u.to_string())
                        .unwrap_or_else(|_| href.to_string())
                } else {
                    href.to_string()
                };

                links.push(Link { text, url, title });
            }
        }

        links
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_title() {
        let html = r#"
        <html>
            <head><title>Test Page</title></head>
            <body><h1>Main Heading</h1></body>
        </html>
        "#;

        let parser = HtmlParser::new(true, true);
        let result = parser.parse(html, "https://example.com").unwrap();
        assert_eq!(result.title, "Test Page");
    }

    #[test]
    fn test_extract_code_blocks() {
        let html = r#"
        <html>
            <body>
                <pre><code class="language-rust">fn main() {}</code></pre>
            </body>
        </html>
        "#;

        let parser = HtmlParser::new(true, true);
        let result = parser.parse(html, "https://example.com").unwrap();
        assert_eq!(result.code_blocks.len(), 1);
        assert_eq!(result.code_blocks[0].language, Some("rust".to_string()));
    }
}
