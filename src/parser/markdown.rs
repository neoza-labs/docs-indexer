use super::{CodeBlock, Header, Link, ParsedContent};
use anyhow::Result;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Parser, Tag, TagEnd};

pub struct MarkdownParser {
    preserve_code: bool,
    extract_headers: bool,
}

impl MarkdownParser {
    pub fn new(preserve_code: bool, extract_headers: bool) -> Self {
        Self {
            preserve_code,
            extract_headers,
        }
    }

    pub fn parse(&self, markdown: &str) -> Result<ParsedContent> {
        let parser = Parser::new(markdown);

        let mut text = String::new();
        let mut headers = Vec::new();
        let mut code_blocks = Vec::new();
        let mut links = Vec::new();

        let mut current_header_level = 0;
        let mut current_code_language: Option<String> = None;
        let mut current_code = String::new();
        let mut in_code_block = false;

        let mut title = String::new();
        let mut found_title = false;

        for event in parser {
            match event {
                Event::Start(tag) => match tag {
                    Tag::Heading { level, .. } => {
                        current_header_level = heading_level_to_u8(level);
                    }
                    Tag::CodeBlock(kind) => {
                        in_code_block = true;
                        current_code.clear();
                        current_code_language = match kind {
                            CodeBlockKind::Fenced(lang) => {
                                if lang.is_empty() {
                                    None
                                } else {
                                    Some(lang.to_string())
                                }
                            }
                            CodeBlockKind::Indented => None,
                        };
                    }
                    Tag::Link {
                        dest_url,
                        title: link_title,
                        ..
                    } => {
                        links.push(Link {
                            text: String::new(), // Will be filled in Text event
                            url: dest_url.to_string(),
                            title: if link_title.is_empty() {
                                None
                            } else {
                                Some(link_title.to_string())
                            },
                        });
                    }
                    _ => {}
                },
                Event::End(tag_end) => match tag_end {
                    TagEnd::Heading(_) => {
                        current_header_level = 0;
                    }
                    TagEnd::CodeBlock => {
                        if in_code_block && self.preserve_code {
                            code_blocks.push(CodeBlock {
                                language: current_code_language.clone(),
                                code: current_code.clone(),
                                line_start: None,
                            });
                        }
                        in_code_block = false;
                        current_code.clear();
                        current_code_language = None;
                    }
                    _ => {}
                },
                Event::Text(t) => {
                    if in_code_block {
                        current_code.push_str(&t);
                    } else if current_header_level > 0 {
                        let header_text = t.to_string();

                        // First header becomes title
                        if !found_title && current_header_level == 1 {
                            title = header_text.clone();
                            found_title = true;
                        }

                        if self.extract_headers {
                            headers.push(Header {
                                level: current_header_level,
                                text: header_text.clone(),
                                anchor: None,
                            });
                        }

                        text.push_str(&header_text);
                        text.push('\n');
                    } else {
                        // Update last link text if we're in a link
                        if let Some(last_link) = links.last_mut() {
                            if last_link.text.is_empty() {
                                last_link.text = t.to_string();
                            }
                        }

                        text.push_str(&t);
                    }
                }
                Event::Code(code) => {
                    text.push('`');
                    text.push_str(&code);
                    text.push('`');
                }
                Event::SoftBreak | Event::HardBreak => {
                    text.push('\n');
                }
                _ => {}
            }
        }

        Ok(ParsedContent {
            title: if title.is_empty() {
                "Untitled".to_string()
            } else {
                title
            },
            text: text.trim().to_string(),
            headers,
            code_blocks,
            links,
        })
    }
}

fn heading_level_to_u8(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_markdown() {
        let markdown = r#"
# Test Document

This is a test.

## Section 1

Content here.

```rust
fn main() {
    println!("Hello");
}
```

[Link](https://example.com)
        "#;

        let parser = MarkdownParser::new(true, true);
        let result = parser.parse(markdown).unwrap();

        assert_eq!(result.title, "Test Document");
        assert_eq!(result.headers.len(), 2);
        assert_eq!(result.code_blocks.len(), 1);
        assert_eq!(result.code_blocks[0].language, Some("rust".to_string()));
        assert_eq!(result.links.len(), 1);
    }
}
