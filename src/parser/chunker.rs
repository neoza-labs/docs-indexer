use super::{Chunk, ChunkMetadata, ParsedContent};

pub struct ContentChunker {
    chunk_size: usize,
    overlap: usize,
}

impl ContentChunker {
    pub fn new(chunk_size: usize, overlap: usize) -> Self {
        Self {
            chunk_size,
            overlap,
        }
    }

    pub fn chunk(&self, content: &ParsedContent) -> Vec<Chunk> {
        // If content has headers, chunk by sections
        if !content.headers.is_empty() {
            self.chunk_by_sections(content)
        } else {
            self.chunk_by_size(content)
        }
    }

    fn chunk_by_sections(&self, content: &ParsedContent) -> Vec<Chunk> {
        let mut chunks = Vec::new();
        let lines: Vec<&str> = content.text.lines().collect();

        let mut current_section = String::new();
        let mut header_path: Vec<String> = vec![content.title.clone()];
        let mut last_header_level = 0;

        for line in lines {
            // Check if this line is a header
            let is_header = content
                .headers
                .iter()
                .any(|h| line.trim().starts_with(&h.text));

            if is_header {
                // Flush current section if it's getting large
                if current_section.len() > self.chunk_size {
                    let section_chunks = self.split_section(&current_section, &header_path);
                    chunks.extend(section_chunks);
                    current_section.clear();
                }

                // Update header path
                if let Some(header) = content
                    .headers
                    .iter()
                    .find(|h| line.trim().starts_with(&h.text))
                {
                    // Pop headers of same or lower level
                    while header_path.len() > 1 && last_header_level >= header.level {
                        header_path.pop();
                        last_header_level = last_header_level.saturating_sub(1);
                    }

                    header_path.push(header.text.clone());
                    last_header_level = header.level;
                }
            }

            current_section.push_str(line);
            current_section.push('\n');
        }

        // Flush remaining content
        if !current_section.trim().is_empty() {
            let section_chunks = self.split_section(&current_section, &header_path);
            chunks.extend(section_chunks);
        }

        // Set chunk indices
        let total = chunks.len();
        for (i, chunk) in chunks.iter_mut().enumerate() {
            chunk.metadata.chunk_index = i;
            chunk.metadata.total_chunks = total;
        }

        chunks
    }

    fn split_section(&self, section: &str, header_path: &[String]) -> Vec<Chunk> {
        let mut chunks = Vec::new();

        if section.len() <= self.chunk_size {
            chunks.push(Chunk {
                content: section.to_string(),
                metadata: ChunkMetadata {
                    header_path: header_path.to_vec(),
                    chunk_index: 0,
                    total_chunks: 1,
                    has_code: section.contains("```") || section.contains("    "), // Indented code
                },
            });
        } else {
            let words: Vec<&str> = section.split_whitespace().collect();
            let mut current_chunk = String::new();

            for word in words {
                if current_chunk.len() + word.len() + 1 > self.chunk_size
                    && !current_chunk.is_empty()
                {
                    chunks.push(Chunk {
                        content: current_chunk.trim().to_string(),
                        metadata: ChunkMetadata {
                            header_path: header_path.to_vec(),
                            chunk_index: 0,  // Will be set later
                            total_chunks: 0, // Will be set later
                            has_code: current_chunk.contains("```"),
                        },
                    });

                    // Add overlap
                    let overlap_words: Vec<&str> = current_chunk
                        .split_whitespace()
                        .rev()
                        .take(self.overlap / 10) // Approximate overlap in words
                        .collect();
                    current_chunk = overlap_words
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join(" ");
                    current_chunk.push(' ');
                }

                current_chunk.push_str(word);
                current_chunk.push(' ');
            }

            if !current_chunk.trim().is_empty() {
                chunks.push(Chunk {
                    content: current_chunk.trim().to_string(),
                    metadata: ChunkMetadata {
                        header_path: header_path.to_vec(),
                        chunk_index: 0,
                        total_chunks: 0,
                        has_code: current_chunk.contains("```"),
                    },
                });
            }
        }

        chunks
    }

    fn chunk_by_size(&self, content: &ParsedContent) -> Vec<Chunk> {
        let header_path = vec![content.title.clone()];
        self.split_section(&content.text, &header_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chunk_by_size() {
        let content = ParsedContent {
            title: "Test".to_string(),
            text: "word ".repeat(2000),
            headers: vec![],
            code_blocks: vec![],
            links: vec![],
        };

        let chunker = ContentChunker::new(1000, 100);
        let chunks = chunker.chunk(&content);

        assert!(chunks.len() > 1);
        for chunk in &chunks {
            assert!(chunk.content.len() <= 1200); // Allow some overflow for word boundaries
        }
    }
}
