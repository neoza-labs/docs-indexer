use anyhow::{Context, Result};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    pub sources: SourcesConfig,
    pub parsing: ParsingConfig,
    pub embedding: EmbeddingConfig,
    pub database: DatabaseConfig,
    pub scheduler: SchedulerConfig,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SourcesConfig {
    pub openai: Option<SourceConfig>,
    pub anthropic: Option<SourceConfig>,
    pub kubernetes: Option<SourceConfig>,
    pub custom_sources: Option<Vec<CustomSource>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SourceConfig {
    pub enabled: bool,
    pub base_url: String,
    pub rate_limit_per_second: u32,
    pub max_pages: usize,
    pub categories: Option<Vec<String>>,
    #[serde(default)]
    pub include_sections: Option<Vec<String>>,
    #[serde(default)]
    pub exclude_sections: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CustomSource {
    pub name: String,
    #[serde(rename = "type")]
    pub source_type: String,
    pub location: Option<String>,
    pub base_url: Option<String>,
    pub pattern: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ParsingConfig {
    pub chunk_size: usize,
    pub overlap: usize,
    pub preserve_code_blocks: bool,
    pub extract_headers: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EmbeddingConfig {
    pub service_url: String,
    pub collections: HashMap<String, String>,
    pub batch_size: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DatabaseConfig {
    pub url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SchedulerConfig {
    pub full_sync_cron: String,
    pub incremental_sync_cron: String,
}

impl Config {
    pub fn load(path: &str) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read config file: {}", path))?;

        let resolved = interpolate_env(&content);

        let config: Config =
            serde_yaml::from_str(&resolved).with_context(|| "Failed to parse config file")?;

        Ok(config)
    }

    // TODO: convenience loader not yet used by main (which passes an explicit path).
    #[allow(dead_code)]
    pub fn load_from_env() -> Result<Self> {
        Self::load("config.yaml")
    }
}

/// Expand `${VAR}` placeholders in the raw config text using the process
/// environment. This is what makes `database.url: "${DATABASE_URL}"` (and any
/// other `${VAR}`) actually resolve, as the README/QUICKSTART promise.
///
/// Unset variables are left as their literal `${VAR}` placeholder so the
/// resulting parse/connect error still points at the offending key rather than
/// silently substituting an empty string.
fn interpolate_env(content: &str) -> String {
    static ENV_VAR: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}").unwrap());

    ENV_VAR
        .replace_all(content, |caps: &regex::Captures| {
            let name = &caps[1];
            std::env::var(name).unwrap_or_else(|_| caps[0].to_string())
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_interpolate_env_resolves_from_environment() {
        std::env::set_var(
            "DOCS_INDEXER_TEST_DB",
            "postgresql://user:pass@localhost/db",
        );
        let raw = "database:\n  url: \"${DOCS_INDEXER_TEST_DB}\"\n";

        let resolved = interpolate_env(raw);

        assert!(resolved.contains("postgresql://user:pass@localhost/db"));
        assert!(!resolved.contains("${DOCS_INDEXER_TEST_DB}"));
        std::env::remove_var("DOCS_INDEXER_TEST_DB");
    }

    #[test]
    fn test_interpolate_env_supports_multiple_vars() {
        std::env::set_var("DOCS_INDEXER_HOST", "db.internal");
        std::env::set_var("DOCS_INDEXER_PORT", "5432");
        let raw = "url: \"postgresql://${DOCS_INDEXER_HOST}:${DOCS_INDEXER_PORT}/docs\"";

        let resolved = interpolate_env(raw);

        assert_eq!(resolved, "url: \"postgresql://db.internal:5432/docs\"");
        std::env::remove_var("DOCS_INDEXER_HOST");
        std::env::remove_var("DOCS_INDEXER_PORT");
    }

    #[test]
    fn test_interpolate_env_leaves_unset_placeholder_untouched() {
        std::env::remove_var("DOCS_INDEXER_DEFINITELY_UNSET");
        let raw = "url: ${DOCS_INDEXER_DEFINITELY_UNSET}";

        let resolved = interpolate_env(raw);

        assert_eq!(resolved, "url: ${DOCS_INDEXER_DEFINITELY_UNSET}");
    }
}
