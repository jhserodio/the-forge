//! The HTTP side of a running engine.
use crate::{config::Service, history::Totals};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{io::Read, time::Duration};

pub struct Engine {
    base: String,
    /// Set for a server that is not an inference engine.
    service: Option<Service>,
}

#[derive(Debug, PartialEq)]
pub enum Health {
    /// Nothing answers yet.
    Down,
    /// Answering, still loading; percent when the engine reports it.
    Loading(Option<f64>),
    Ready,
}

impl Engine {
    pub fn new(port: u16, service: Option<Service>) -> Self {
        Self {
            base: format!("http://127.0.0.1:{port}"),
            service,
        }
    }
    pub fn endpoint(&self) -> String {
        match self.service {
            Some(_) => self.base.clone(),
            None => format!("{}/v1", self.base),
        }
    }
    /// Seconds to wait for an answer. A server may take long while it loads a model.
    fn patience(&self) -> u64 {
        if self.service.is_some() { 10 } else { 2 }
    }
    fn agent(seconds: u64) -> ureq::Agent {
        ureq::AgentBuilder::new()
            .redirects(0)
            .try_proxy_from_env(false)
            .timeout(Duration::from_secs(seconds))
            .build()
    }
    pub fn get(&self, path: &str) -> Result<Value> {
        Ok(Self::agent(self.patience())
            .get(&format!("{}{path}", self.base))
            .call()?
            .into_json()?)
    }
    /// The status code and body, whether or not the engine accepted.
    pub fn post(&self, path: &str, body: Value, seconds: u64) -> Result<(u16, Value)> {
        let sent = Self::agent(seconds)
            .post(&format!("{}{path}", self.base))
            .send_json(body);
        let response = match sent {
            Ok(r) | Err(ureq::Error::Status(_, r)) => r,
            Err(e) => return Err(e).with_context(|| format!("engine {path}")),
        };
        let status = response.status();
        Ok((status, response.into_json().unwrap_or(Value::Null)))
    }
    /// Send one file as a form. The answer, or the reason it was refused.
    pub fn upload(&self, path: &str, name: &str, content: &[u8]) -> Result<Value> {
        // Longer than any text a picture could hold by accident.
        let mark = format!("the-forge-{:032x}", u128::from(std::process::id()) << 64);
        let mut body = format!(
            "--{mark}\r\nContent-Disposition: form-data; name=\"type\"\r\n\r\ntemp\r\n\
             --{mark}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{name}\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .into_bytes();
        body.extend(content);
        body.extend(format!("\r\n--{mark}--\r\n").bytes());
        Ok(Self::agent(60)
            .post(&format!("{}{path}", self.base))
            .set(
                "Content-Type",
                &format!("multipart/form-data; boundary={mark}"),
            )
            .send_bytes(&body)?
            .into_json()?)
    }
    pub fn download(&self, path: &str, query: &[(&str, &str)]) -> Result<Vec<u8>> {
        let mut request = Self::agent(300).get(&format!("{}{path}", self.base));
        for (key, value) in query {
            request = request.query(key, value);
        }
        let mut content = vec![];
        request.call()?.into_reader().read_to_end(&mut content)?;
        Ok(content)
    }
    pub fn health(&self) -> Health {
        let path = self.service.as_ref().map_or("/health", |s| &s.health);
        let sent = Self::agent(self.patience())
            .get(&format!("{}{path}", self.base))
            .call();
        let (accepted, response) = match sent {
            Ok(r) => (true, r),
            Err(ureq::Error::Status(_, r)) => (false, r),
            Err(_) => return Health::Down,
        };
        if self.service.is_some() {
            return if accepted {
                Health::Ready
            } else {
                Health::Loading(None)
            };
        }
        let body: Value = response.into_json().unwrap_or(Value::Null);
        // Basalt answers 200 with `loaded: false` for a moment before it begins to load.
        if accepted && body["loaded"] != false {
            Health::Ready
        } else {
            Health::Loading(body["percent"].as_f64())
        }
    }
    /// Whether the engine answers for this model, not just any model.
    pub fn serves(&self, alias: &str) -> bool {
        self.service.is_some()
            || self.get("/v1/models").is_ok_and(|v| {
                v["data"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|r| r["id"] == alias))
            })
    }
    pub fn asleep(&self) -> bool {
        self.service.is_none()
            && self
                .get("/v1/status")
                .is_ok_and(|v| v["external_sleep"] == true)
    }
    /// What this run has served so far, when the engine counts it.
    pub fn totals(&self) -> Option<Totals> {
        if self.service.is_some() {
            return None;
        }
        let metrics = self.get("/metrics").ok()?;
        let count = |key: &str| metrics["totals"][key].as_u64();
        Some(Totals {
            requests: count("requests")?,
            prompt_tokens: count("prompt")?,
            output_tokens: count("written")?,
        })
    }
    /// Whether a server says it is working. `None` when it cannot say.
    pub fn busy(&self) -> Result<Option<bool>> {
        let Some(busy) = self.service.as_ref().and_then(|s| s.busy.as_ref()) else {
            return Ok(None);
        };
        let answer = self.get(&busy.path)?;
        Ok(Some(answer.pointer(&busy.pointer).is_some_and(|v| {
            !matches!(v, Value::Null | Value::Bool(false)) && v.as_u64() != Some(0)
        })))
    }
    /// Refuse new requests and unload once the running ones finish.
    /// `false` means requests are still running.
    pub fn drain(&self) -> Result<bool> {
        if self.service.is_some() {
            return Ok(self.busy()? != Some(true));
        }
        let (_, body) = self.post("/pause", json!({"unload": true}), 60)?;
        Ok(body["unload"] != "busy")
    }
    pub fn sleep(&self) -> Result<()> {
        self.control("/sleep", "asleep")
    }
    /// Take requests again, reloading the model if needed.
    pub fn wake(&self) -> Result<()> {
        if self.service.is_some() {
            return Ok(());
        }
        self.control("/wake", "awake")
    }
    fn control(&self, path: &str, expected: &str) -> Result<()> {
        ensure!(
            self.service.is_none(),
            "this server cannot sleep; use `forge stop` to free the GPU"
        );
        let (code, body) = self.post(path, json!({}), 300)?;
        if code == 200 && body["status"] == expected {
            return Ok(());
        }
        let why = ["reason", "error", "status"]
            .iter()
            .find_map(|k| body[k].as_str())
            .unwrap_or("no reason given");
        bail!("the engine refused {path} (HTTP {code}): {why}")
    }
}
