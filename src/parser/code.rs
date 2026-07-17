// TODO: code-block annotation is implemented and unit-tested but not yet wired
// into the HTML/Markdown parse path. Kept for that follow-up.
#![allow(dead_code)]

use super::CodeBlock;

pub struct CodeExtractor;

impl CodeExtractor {
    pub fn annotate_code_block(block: &CodeBlock) -> String {
        let mut annotated = String::new();

        if let Some(lang) = &block.language {
            annotated.push_str(&format!("Language: {}\n", lang));
        }

        annotated.push_str("```\n");
        annotated.push_str(&block.code);
        if !block.code.ends_with('\n') {
            annotated.push('\n');
        }
        annotated.push_str("```\n");

        annotated
    }

    pub fn extract_yaml_examples(code: &str) -> Vec<String> {
        let mut examples = Vec::new();
        let mut current_example = String::new();
        let mut in_yaml = false;

        for line in code.lines() {
            let trimmed = line.trim();

            // Detect YAML block start (only when not already inside a block, so
            // an apiVersion+kind pair in one document isn't split into two)
            if !in_yaml && (trimmed.starts_with("apiVersion:") || trimmed.starts_with("kind:")) {
                if !current_example.is_empty() {
                    examples.push(current_example.clone());
                }
                current_example.clear();
                in_yaml = true;
            }

            if in_yaml {
                current_example.push_str(line);
                current_example.push('\n');

                // Detect end of YAML block (empty line or ----)
                if trimmed.is_empty() || trimmed == "---" {
                    if !current_example.trim().is_empty() {
                        examples.push(current_example.trim().to_string());
                    }
                    current_example.clear();
                    in_yaml = false;
                }
            }
        }

        if !current_example.trim().is_empty() {
            examples.push(current_example.trim().to_string());
        }

        examples
    }

    pub fn detect_language(code: &str) -> Option<String> {
        let code = code.trim();

        // Kubernetes YAML
        if code.contains("apiVersion:") && code.contains("kind:") {
            return Some("kubernetes-yaml".to_string());
        }

        // Terraform
        if code.contains("resource \"") || code.contains("provider \"") {
            return Some("terraform".to_string());
        }

        // Dockerfile
        if code.starts_with("FROM ") || code.contains("\nFROM ") {
            return Some("dockerfile".to_string());
        }

        // Shell/Bash
        if code.starts_with("#!/bin/bash") || code.starts_with("#!/bin/sh") {
            return Some("bash".to_string());
        }

        // Python
        if code.contains("def ") || code.contains("import ") || code.contains("class ") {
            return Some("python".to_string());
        }

        // Rust
        if code.contains("fn main()") || code.contains("use std::") {
            return Some("rust".to_string());
        }

        // Go
        if code.contains("package main") || code.contains("func main()") {
            return Some("go".to_string());
        }

        // JavaScript/TypeScript
        if code.contains("function ") || code.contains("const ") || code.contains("=>") {
            if code.contains(": string") || code.contains(": number") {
                return Some("typescript".to_string());
            }
            return Some("javascript".to_string());
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_kubernetes_yaml() {
        let yaml = r#"
apiVersion: v1
kind: Pod
metadata:
  name: test
        "#;

        assert_eq!(
            CodeExtractor::detect_language(yaml),
            Some("kubernetes-yaml".to_string())
        );
    }

    #[test]
    fn test_extract_yaml_examples() {
        let code = r#"
apiVersion: v1
kind: Pod
metadata:
  name: test1

---

apiVersion: v1
kind: Service
metadata:
  name: test2
        "#;

        let examples = CodeExtractor::extract_yaml_examples(code);
        assert_eq!(examples.len(), 2);
        assert!(examples[0].contains("kind: Pod"));
        assert!(examples[1].contains("kind: Service"));
    }
}
