# Documentation Sources

This document describes the documentation sources indexed by the docs-indexer service and their coverage.

## AI Documentation Sources

### OpenAI

**Base URL**: https://platform.openai.com/docs

**Sections Indexed**:
- API Reference: Complete API documentation for all endpoints
- Guides: Best practices and tutorials
- Examples: Code examples and use cases

**Key Content**:
- Chat Completions API
- Embeddings API
- Fine-tuning
- Function calling
- Vision capabilities
- Audio capabilities
- Error handling
- Rate limits
- Authentication

**Update Frequency**: Daily incremental sync

**Estimated Pages**: ~500

### Anthropic Claude

**Base URL**: https://docs.anthropic.com

**Sections Indexed**:
- API Reference: Claude API endpoints
- Claude Documentation: Model capabilities and features
- Prompt Engineering: Best practices for prompting

**Key Content**:
- Messages API
- Streaming responses
- System prompts
- Tool use (function calling)
- Vision
- Prompt engineering techniques
- Context window optimization
- Safety and alignment

**Update Frequency**: Daily incremental sync

**Estimated Pages**: ~200

### Prompt Engineering Resources

**Sources**:
- Best practices from both OpenAI and Anthropic docs
- Chain-of-thought prompting
- Few-shot learning examples
- Role prompting
- Output formatting

### LLM Best Practices

**Topics Covered**:
- Temperature and sampling parameters
- Token management
- Context window optimization
- Error handling and retries
- Cost optimization
- Latency optimization

### AI Safety Guidelines

**Topics Covered**:
- Content filtering
- Prompt injection prevention
- Output validation
- Privacy considerations
- Bias mitigation

## Ops Documentation Sources

### Kubernetes

**Base URL**: https://kubernetes.io/docs

**Sections Indexed**:
- **Concepts**: Core Kubernetes concepts
  - Workloads (Pods, Deployments, StatefulSets, Jobs)
  - Services and networking
  - Storage
  - Configuration
  - Security
  - Policies
  - Cluster architecture

- **Tasks**: How-to guides
  - Configure Pods and Containers
  - Manage Kubernetes objects
  - Inject data into applications
  - Run applications
  - Access applications
  - Monitoring, logging, debugging
  - Extend Kubernetes

- **Reference**: Technical reference
  - API reference
  - kubectl commands
  - Component tools reference

**Sections Excluded**:
- Blog posts
- Release notes
- Contributor documentation
- Community information

**Update Frequency**: Weekly full sync

**Estimated Pages**: ~1000

### Docker Best Practices

**Topics Covered** (from various sources):
- Dockerfile best practices
- Multi-stage builds
- Layer optimization
- Security scanning
- Image tagging strategies
- Registry management

### Infrastructure as Code

#### Terraform

**Topics Covered**:
- Resource management
- State management
- Module development
- Provider configuration
- Best practices
- Security considerations

#### Helm

**Topics Covered**:
- Chart structure
- Values and templates
- Hooks and tests
- Dependencies
- Repository management

### SRE Runbooks

**Custom Source**: Internal markdown files

**Location**: `/data/runbooks`

**Topics Covered**:
- Incident response procedures
- System recovery procedures
- Deployment procedures
- Rollback procedures
- Debugging guides
- Common issues and solutions

### Monitoring and Alerting

**Topics Covered**:
- Prometheus configuration
- Grafana dashboards
- Alert rules
- SLO/SLI definitions
- On-call procedures

### Incident Response

**Topics Covered**:
- Incident classification
- Escalation procedures
- Communication templates
- Post-mortem templates
- Root cause analysis

## Custom Sources

### Internal Documentation

You can add custom documentation sources in two ways:

#### 1. Markdown Files

```yaml
custom_sources:
  - name: "internal-runbooks"
    type: "markdown"
    location: "/data/runbooks"
    pattern: "**/*.md"
```

This indexes all markdown files recursively in the specified directory.

#### 2. Web-based Documentation

```yaml
custom_sources:
  - name: "terraform-docs"
    type: "url"
    base_url: "https://docs.company.com/terraform"
```

This crawls web-based documentation starting from the base URL.

## Adding New Sources

### Process

1. **Identify Documentation Source**:
   - Determine if it's web-based or file-based
   - Check if sitemap.xml is available
   - Review robots.txt for crawling rules

2. **Configure Source**:
   - Add to `config.yaml`
   - Set appropriate rate limits
   - Define include/exclude patterns

3. **Test Indexing**:
   ```bash
   docs-indexer sync-source <source-name>
   ```

4. **Verify Results**:
   ```bash
   docs-indexer stats
   ```

### Example: Adding Terraform Documentation

```yaml
sources:
  custom_sources:
    - name: "terraform"
      type: "url"
      base_url: "https://developer.hashicorp.com/terraform/docs"
      rate_limit_per_second: 2
```

### Example: Adding Internal Wiki

```yaml
sources:
  custom_sources:
    - name: "internal-wiki"
      type: "url"
      base_url: "https://wiki.company.com"
      rate_limit_per_second: 5
```

## Source Selection Guidelines

### Criteria for Adding Sources

1. **Relevance**: Is this documentation frequently needed?
2. **Quality**: Is the documentation well-structured and up-to-date?
3. **Accessibility**: Can we crawl it ethically and legally?
4. **Maintenance**: How often does it change?
5. **Size**: How many pages will it add?

### Recommended Additional Sources

#### AI/ML Documentation
- LangChain documentation
- LlamaIndex documentation
- Hugging Face documentation
- Vector database documentation (Qdrant, Pinecone, Weaviate)

#### Infrastructure Documentation
- AWS documentation (specific services)
- GCP documentation (specific services)
- ArgoCD documentation
- Istio documentation
- Cert-manager documentation

#### Development Documentation
- Go documentation
- Rust documentation
- Python documentation (specific libraries)
- gRPC documentation
- Protocol Buffers documentation

## Indexing Statistics

To view current indexing statistics:

```bash
docs-indexer stats
```

Example output:
```
=== Documentation Indexing Statistics ===

Source: openai
  Documents: 487
  Last Sync: 2026-02-27 06:00:00 UTC

Source: anthropic
  Documents: 156
  Last Sync: 2026-02-27 06:15:00 UTC

Source: kubernetes
  Documents: 1024
  Last Sync: 2026-02-24 03:00:00 UTC

Source: internal-runbooks
  Documents: 45
  Last Sync: 2026-02-27 06:30:00 UTC
```

## Content Processing

### What Gets Indexed

- Main content text
- Code examples (with language tags)
- Headers (for context)
- Links (for reference)

### What Gets Excluded

- Navigation elements
- Footers and headers
- Advertisements
- Cookie banners
- JavaScript/CSS

### Code Block Handling

Code blocks are:
- Extracted separately
- Annotated with language
- Preserved formatting
- Linked to parent context

### Chunking Strategy

- Respects section boundaries (headers)
- Maximum 1000 tokens per chunk
- 100 token overlap between chunks
- Preserves code blocks intact

## Maintenance

### Sync Schedule

- **Full Sync**: Sunday 3 AM UTC
- **Incremental Sync**: Daily 6 AM UTC

### Manual Sync

Force sync for specific source:
```bash
docs-indexer sync-source <source-name>
```

### Monitoring

Check for:
- Failed fetches
- 404 errors (dead links)
- Rate limit violations
- Parsing errors

## Future Sources

Planned additions:
- [ ] Vector database documentation
- [ ] LangChain documentation
- [ ] Prometheus documentation
- [ ] Grafana documentation
- [ ] Jenkins documentation (if needed)
- [ ] GitLab CI documentation
- [ ] Security best practices documentation
