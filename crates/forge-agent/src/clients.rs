use crate::{ingestion::valid_repository, runtime::Chat};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    env,
    time::{Duration, Instant},
};

fn setting(name: &str, fallback: &str) -> String {
    env::var(name).unwrap_or_else(|_| fallback.to_owned())
}
pub fn local_url(value: &str) -> Result<String> {
    let url = url::Url::parse(value).context("invalid local address")?;
    ensure!(
        url.scheme() == "http"
            && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path() == "/",
        "use HTTP on 127.0.0.1, localhost or [::1], without a path"
    );
    Ok(url.origin().ascii_serialization())
}

trait Transport: Send + Sync {
    fn request(
        &self,
        method: &str,
        url: &str,
        body: Option<Value>,
        key: Option<&str>,
    ) -> Result<Option<Value>>;
}
fn transport(seconds: u64) -> Box<dyn Transport> {
    Box::new(
        ureq::AgentBuilder::new()
            .redirects(0)
            .try_proxy_from_env(false)
            .timeout_connect(Duration::from_secs(5))
            .timeout(Duration::from_secs(seconds))
            .build(),
    )
}
impl Transport for ureq::Agent {
    fn request(
        &self,
        method: &str,
        url: &str,
        body: Option<Value>,
        key: Option<&str>,
    ) -> Result<Option<Value>> {
        let mut req = self.request(method, url);
        if let Some(key) = key {
            req = req.set("api-key", key);
        }
        let result = match body {
            Some(body) => req.send_json(body),
            None => req.call(),
        };
        let response = match result {
            Err(ureq::Error::Status(404, _)) if method == "GET" => return Ok(None),
            other => other?,
        };
        ensure!(
            (200..300).contains(&response.status()),
            "unexpected HTTP answer"
        );
        Ok(Some(response.into_json()?))
    }
}

/// Answers that were cut or left empty must not look like answers.
fn checked(text: &Value, truncated: bool) -> Result<String> {
    ensure!(!truncated, "the answer was cut because it is too long");
    let text = text.as_str().filter(|s| !s.trim().is_empty());
    Ok(text.context("the model gave an empty answer")?.into())
}
fn temperature(operation: &str) -> f32 {
    if operation == "edit-retry" { 0.0 } else { 0.1 }
}
/// Counts and time only. Prompts and answers are never logged.
fn log(operation: &str, model: &str, start: Instant, read: &Value, written: &Value) {
    eprintln!(
        "[{model}] {operation}: {} tokens read, {} written, {:.1}s",
        read.as_u64().unwrap_or_default(),
        written.as_u64().unwrap_or_default(),
        start.elapsed().as_secs_f64()
    );
}

/// A local server with the OpenAI chat API, such as the one of the active model.
pub struct Engine {
    base: String,
    model: String,
    http: Box<dyn Transport>,
}
impl Engine {
    pub fn new(base: &str, model: &str) -> Result<Self> {
        Ok(Self {
            base: local_url(base)?,
            model: model.into(),
            // A large model may take minutes to write a whole file.
            http: transport(900),
        })
    }
}
impl Chat for Engine {
    fn complete(&self, op: &str, system: &str, user: &str) -> Result<String> {
        let start = Instant::now();
        let data = self
            .http
            .request(
                "POST",
                &format!("{}/v1/chat/completions", self.base),
                Some(json!({
                    "model": self.model,
                    "stream": false,
                    "temperature": temperature(op),
                    "messages": [
                        {"role": "system", "content": system},
                        {"role": "user", "content": user}
                    ]
                })),
                None,
            )
            .with_context(|| format!("{} did not answer", self.model))?
            .with_context(|| format!("{} is not available", self.model))?;
        let usage = &data["usage"];
        log(
            op,
            &self.model,
            start,
            &usage["prompt_tokens"],
            &usage["completion_tokens"],
        );
        let choice = &data["choices"][0];
        checked(
            &choice["message"]["content"],
            choice["finish_reason"] == "length",
        )
    }
}

pub struct Ollama {
    base: String,
    model: String,
    context: u32,
    http: Box<dyn Transport>,
}
impl Ollama {
    pub fn new(model: &str) -> Result<Self> {
        let context = setting("AGENT_CONTEXT", "16384").parse()?;
        ensure!(
            (1024..=32768).contains(&context),
            "AGENT_CONTEXT must be from 1024 to 32768"
        );
        Ok(Self {
            base: local_url(&setting("OLLAMA_URL", "http://127.0.0.1:11434"))?,
            model: model.into(),
            context,
            http: transport(900),
        })
    }
}
impl Chat for Ollama {
    fn complete(&self, op: &str, system: &str, user: &str) -> Result<String> {
        let start = Instant::now();
        let data = self
            .http
            .request(
                "POST",
                &format!("{}/api/chat", self.base),
                Some(json!({
                    "model": self.model,
                    "stream": false,
                    "options": {"num_ctx": self.context, "temperature": temperature(op)},
                    "messages": [
                        {"role": "system", "content": system},
                        {"role": "user", "content": user}
                    ]
                })),
                None,
            )
            .with_context(|| format!("Ollama did not answer with {}", self.model))?
            .context("Ollama is not available")?;
        log(
            op,
            &self.model,
            start,
            &data["prompt_eval_count"],
            &data["eval_count"],
        );
        ensure!(data["error"].is_null(), "Ollama answered with an error");
        checked(&data["message"]["content"], data["done_reason"] == "length")
    }
}

pub(crate) trait Store {
    fn model(&self) -> &str;
    fn embed(&self, input: &[&str]) -> Result<Vec<Vec<f32>>>;
    fn existing(&self, repo: &str) -> Result<Vec<Value>>;
    fn ensure(&self, size: usize) -> Result<()>;
    fn upsert(&self, points: &[Value]) -> Result<()>;
    fn delete(&self, ids: &[String]) -> Result<()>;
    fn query(&self, repo: &str, vector: &[f32]) -> Result<Vec<Value>>;
}
pub struct Index {
    ollama: String,
    model: String,
    prefix: String,
    key: Option<String>,
    http: Box<dyn Transport>,
}
impl Index {
    pub fn new(
        ollama: Option<String>,
        qdrant: Option<String>,
        collection: Option<String>,
        model: Option<String>,
    ) -> Result<Self> {
        let ollama =
            local_url(&ollama.unwrap_or_else(|| setting("OLLAMA_URL", "http://127.0.0.1:11434")))?;
        let qdrant =
            local_url(&qdrant.unwrap_or_else(|| setting("QDRANT_URL", "http://127.0.0.1:6333")))?;
        let collection =
            collection.unwrap_or_else(|| setting("QDRANT_COLLECTION", "code_chunks_node_v1"));
        ensure!(
            !collection.is_empty()
                && collection
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)),
            "invalid collection name"
        );
        let model = model.unwrap_or_else(|| setting("EMBEDDING_MODEL", "nomic-embed-text:latest"));
        ensure!(!model.trim().is_empty(), "the embedding model is empty");
        Ok(Self {
            ollama,
            model,
            prefix: format!("{qdrant}/collections/{collection}"),
            key: env::var("QDRANT_API_KEY").ok().filter(|s| !s.is_empty()),
            http: transport(120),
        })
    }
    pub fn from_env() -> Result<Self> {
        Self::new(None, None, None, None)
    }
    fn info(&self) -> Result<Option<Value>> {
        self.http
            .request("GET", &self.prefix, None, self.key.as_deref())
    }
    fn call(&self, method: &str, path: &str, body: Value) -> Result<Value> {
        let response = self
            .http
            .request(
                method,
                &format!("{}{path}", self.prefix),
                Some(body),
                self.key.as_deref(),
            )?
            .context("the collection is not available")?;
        ensure!(
            response["status"] == "ok" && !response["result"].is_null(),
            "invalid answer from Qdrant"
        );
        Ok(response["result"].clone())
    }
}
fn filter(repo: &str) -> Value {
    json!({"key":"repository_id","match":{"value":repo}})
}
impl Store for Index {
    fn model(&self) -> &str {
        &self.model
    }
    fn embed(&self, input: &[&str]) -> Result<Vec<Vec<f32>>> {
        let mut vectors = Vec::new();
        for batch in input.chunks(16) {
            let result = self
                .http
                .request(
                    "POST",
                    &format!("{}/api/embed", self.ollama),
                    // On the CPU: the GPU belongs to the active model.
                    Some(json!({"model":self.model,"input":batch,"truncate":false,
                        "options":{"num_gpu":0}})),
                    None,
                )?
                .context("no embedding was returned")?;
            let batch_vectors: Vec<Vec<f32>> =
                serde_json::from_value(result["embeddings"].clone())?;
            ensure!(
                batch_vectors.len() == batch.len(),
                "wrong number of embeddings"
            );
            vectors.extend(batch_vectors);
        }
        ensure!(
            vectors.iter().all(|v| !v.is_empty()
                && v.len() == vectors[0].len()
                && v.iter().all(|n| n.is_finite())),
            "invalid embedding"
        );
        Ok(vectors)
    }
    fn ensure(&self, size: usize) -> Result<()> {
        if let Some(info) = self.info()? {
            let v = &info["result"]["config"]["params"]["vectors"];
            ensure!(
                v["size"] == size
                    && v["distance"]
                        .as_str()
                        .is_some_and(|d| d.eq_ignore_ascii_case("cosine")),
                "the Qdrant collection has another vector size or distance"
            );
        } else {
            ensure!(
                self.call(
                    "PUT",
                    "",
                    json!({"vectors":{"size":size,"distance":"Cosine"}})
                )? == true,
                "the collection could not be created"
            );
        }
        Ok(())
    }
    fn existing(&self, repo: &str) -> Result<Vec<Value>> {
        if self.info()?.is_none() {
            return Ok(vec![]);
        }
        let mut request = json!({"filter":{"must":[filter(repo)]},"limit":256,"with_vector":false,
            "with_payload":["repository_id","relative_path","embedding_model","source_hash"]});
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        loop {
            let page = self.call("POST", "/points/scroll", request.clone())?;
            out.extend_from_slice(
                page["points"]
                    .as_array()
                    .context("invalid page from Qdrant")?,
            );
            let offset = &page["next_page_offset"];
            if offset.is_null() {
                break;
            }
            ensure!(seen.insert(offset.clone()), "Qdrant repeated a page");
            request["offset"] = offset.clone();
        }
        Ok(out)
    }
    fn upsert(&self, points: &[Value]) -> Result<()> {
        for batch in points.chunks(64) {
            let r = self.call("PUT", "/points?wait=true", json!({"points":batch}))?;
            ensure!(r["status"] == "completed", "Qdrant did not finish saving");
        }
        Ok(())
    }
    fn delete(&self, ids: &[String]) -> Result<()> {
        for batch in ids.chunks(256) {
            let r = self.call("POST", "/points/delete?wait=true", json!({"points":batch}))?;
            ensure!(r["status"] == "completed", "Qdrant did not finish deleting");
        }
        Ok(())
    }
    fn query(&self, repo: &str, vector: &[f32]) -> Result<Vec<Value>> {
        ensure!(
            valid_repository(repo) && !vector.is_empty() && vector.iter().all(|n| n.is_finite()),
            "invalid query"
        );
        ensure!(
            self.info()?.is_some(),
            "index the project first with `forge agent ingest`"
        );
        let hits=self.call("POST","/points/query",json!({
            "query":vector,"limit":48,"with_vector":false,
            "filter":{"must":[filter(repo),{"key":"embedding_model","match":{"value":self.model}}]},
            "with_payload":["repository_id","relative_path","start_line","end_line","source_hash","chunk_hash","embedding_model","content"]
        }))?;
        Ok(hits["points"]
            .as_array()
            .context("invalid search result from Qdrant")?
            .clone())
    }
}

#[cfg(test)]
#[path = "../test/clients.rs"]
mod tests;
