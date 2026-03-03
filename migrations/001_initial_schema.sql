-- Initial schema for documentation indexer

-- Enable UUID extension
CREATE EXTENSION IF NOT EXISTS "uuid-ossp";

-- Main documentation pages table
CREATE TABLE IF NOT EXISTS documentation_pages (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    source VARCHAR(50) NOT NULL,
    url TEXT NOT NULL,
    title TEXT NOT NULL,
    content_hash VARCHAR(64) NOT NULL,
    last_modified TIMESTAMPTZ,
    etag VARCHAR(255),
    last_indexed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    metadata JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(source, url)
);

-- Indexes for performance
CREATE INDEX IF NOT EXISTS idx_documentation_pages_source
    ON documentation_pages(source);

CREATE INDEX IF NOT EXISTS idx_documentation_pages_last_indexed
    ON documentation_pages(last_indexed_at DESC);

CREATE INDEX IF NOT EXISTS idx_documentation_pages_content_hash
    ON documentation_pages(content_hash);

CREATE INDEX IF NOT EXISTS idx_documentation_pages_url
    ON documentation_pages(url);

CREATE INDEX IF NOT EXISTS idx_documentation_pages_metadata
    ON documentation_pages USING GIN(metadata);

-- Function to update updated_at timestamp
CREATE OR REPLACE FUNCTION update_updated_at_column()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$ language 'plpgsql';

-- Trigger to automatically update updated_at
CREATE TRIGGER update_documentation_pages_updated_at
    BEFORE UPDATE ON documentation_pages
    FOR EACH ROW
    EXECUTE FUNCTION update_updated_at_column();

-- Comments for documentation
COMMENT ON TABLE documentation_pages IS 'Stores indexed documentation pages from various sources';
COMMENT ON COLUMN documentation_pages.source IS 'Source name (e.g., openai, anthropic, kubernetes)';
COMMENT ON COLUMN documentation_pages.url IS 'Original URL of the documentation page';
COMMENT ON COLUMN documentation_pages.content_hash IS 'SHA-256 hash of the content for change detection';
COMMENT ON COLUMN documentation_pages.etag IS 'HTTP ETag for efficient change detection';
COMMENT ON COLUMN documentation_pages.metadata IS 'Additional metadata (category, version, etc.) in JSON format';
