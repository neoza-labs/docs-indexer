use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use anyhow::{Context, Result};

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
    pub kubernetes: Option<KubernetesConfig>,
    pub custom_sources: Option<Vec<CustomSource>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SourceConfig {
    pub enabled: bool,
    pub base_url: String,
    pub rate_limit_per_second: u32,
    pub max_pages: usize,
    pub categories: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct KubernetesConfig {
    pub enabled: bool,
    pub base_url: String,
    pub rate_limit_per_second: u32,
    pub max_pages: usize,
    pub include_sections: Vec<String>,
    pub exclude_sections: Vec<String>,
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

        let config: Config = serde_yaml::from_str(&content)
            .with_context(|| "Failed to parse config file")?;

        Ok(config)
    }

    pub fn load_from_env() -> Result<Self> {
        Self::load("config.yaml")
    }
}
