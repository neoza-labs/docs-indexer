pub const CREATE_TABLE: &str = r#"
CREATE TABLE IF NOT EXISTS documentation_pages (
    id UUID PRIMARY KEY,
    source VARCHAR(50) NOT NULL,
    url TEXT NOT NULL,
    title TEXT NOT NULL,
    content_hash VARCHAR(64) NOT NULL,
    last_modified TIMESTAMPTZ,
    etag VARCHAR(255),
    last_indexed_at TIMESTAMPTZ NOT NULL,
    metadata JSONB,
    UNIQUE(source, url)
)
"#;

pub const CREATE_INDEXES: &str = r#"
CREATE INDEX IF NOT EXISTS idx_source ON documentation_pages(source);
CREATE INDEX IF NOT EXISTS idx_last_indexed ON documentation_pages(last_indexed_at);
CREATE INDEX IF NOT EXISTS idx_content_hash ON documentation_pages(content_hash)
"#;
