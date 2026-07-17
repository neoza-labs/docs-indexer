use std::collections::HashMap;
use std::time::Duration;

use anyhow::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

/// A single document to embed, matching embedding-service's expected shape.
/// `metadata` accepts arbitrary JSON.
#[derive(Debug, Clone, Serialize)]
pub struct EmbedDocument {
    pub text: String,
    pub metadata: JsonValue,
}

/// Request body for `POST {service_url}/embed/batch`.
#[derive(Debug, Clone, Serialize)]
pub struct EmbedBatchRequest {
    pub documents: Vec<EmbedDocument>,
    pub collection: String,
}

/// Response body returned by embedding-service.
#[derive(Debug, Clone, Deserialize)]
pub struct EmbedBatchResponse {
    pub success: bool,
    // Part of the embedding-service response contract; deserialized but not
    // currently inspected by the caller.
    #[allow(dead_code)]
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub documents: u32,
}

/// Thin HTTP client for pushing crawled documentation into the vector store
/// via embedding-service. This is the piece that was previously missing: pages
/// were only ever written to Postgres and never handed off for embedding.
pub struct EmbeddingClient {
    client: Client,
    service_url: String,
}

impl EmbeddingClient {
    pub fn new(service_url: &str) -> Result<Self> {
        let client = Client::builder().timeout(Duration::from_secs(30)).build()?;

        Ok(Self {
            client,
            service_url: service_url.trim_end_matches('/').to_string(),
        })
    }

    /// Push a batch of documents into the given vector-store collection.
    pub async fn embed_batch(
        &self,
        documents: Vec<EmbedDocument>,
        collection: &str,
    ) -> Result<EmbedBatchResponse> {
        let request = EmbedBatchRequest {
            documents,
            collection: collection.to_string(),
        };

        let response = self
            .client
            .post(format!("{}/embed/batch", self.service_url))
            .json(&request)
            .send()
            .await?
            .error_for_status()?
            .json::<EmbedBatchResponse>()
            .await?;

        Ok(response)
    }
}

/// Map a documentation source to its configured vector-store collection.
///
/// AI-provider docs (openai, anthropic) route to the `ai_docs` collection;
/// everything else (kubernetes, custom infra/ops sources) routes to `ops_docs`.
/// The concrete collection name is resolved from the config's
/// `embedding.collections` map, falling back to the routing key itself when the
/// map doesn't define it.
pub fn collection_for_source(source: &str, collections: &HashMap<String, String>) -> String {
    let key = match source {
        "openai" | "anthropic" => "ai_docs",
        _ => "ops_docs",
    };

    collections
        .get(key)
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_embed_batch_request_serialization_shape() {
        let request = EmbedBatchRequest {
            documents: vec![EmbedDocument {
                text: "hello world".to_string(),
                metadata: json!({
                    "source": "openai",
                    "url": "https://platform.openai.com/docs/guides",
                    "title": "Guides",
                    "content_hash": "abc123",
                }),
            }],
            collection: "ai_docs".to_string(),
        };

        let value = serde_json::to_value(&request).unwrap();

        // Top-level shape: { documents: [...], collection: "..." }
        assert_eq!(value["collection"], "ai_docs");
        assert!(value["documents"].is_array());
        assert_eq!(value["documents"].as_array().unwrap().len(), 1);

        // Each document is { text, metadata }.
        let doc = &value["documents"][0];
        assert_eq!(doc["text"], "hello world");
        assert_eq!(doc["metadata"]["source"], "openai");
        assert_eq!(doc["metadata"]["content_hash"], "abc123");
    }

    #[test]
    fn test_embed_batch_response_deserialization() {
        let raw = r#"{"success": true, "message": null, "documents": 3}"#;
        let resp: EmbedBatchResponse = serde_json::from_str(raw).unwrap();

        assert!(resp.success);
        assert!(resp.message.is_none());
        assert_eq!(resp.documents, 3);
    }

    #[test]
    fn test_collection_for_source_routing() {
        let mut collections = HashMap::new();
        collections.insert("ai_docs".to_string(), "ai_docs".to_string());
        collections.insert("ops_docs".to_string(), "ops_docs".to_string());

        assert_eq!(collection_for_source("openai", &collections), "ai_docs");
        assert_eq!(collection_for_source("anthropic", &collections), "ai_docs");
        assert_eq!(
            collection_for_source("kubernetes", &collections),
            "ops_docs"
        );
        assert_eq!(
            collection_for_source("internal-runbooks", &collections),
            "ops_docs"
        );
    }

    #[test]
    fn test_collection_for_source_falls_back_to_routing_key() {
        let collections = HashMap::new();
        assert_eq!(collection_for_source("openai", &collections), "ai_docs");
        assert_eq!(collection_for_source("whatever", &collections), "ops_docs");
    }
}
