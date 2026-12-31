use super::*;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
#[derive(Clone, Default)]
struct Fake {
    sent: Arc<Mutex<Vec<Value>>>,
    answers: Arc<Mutex<VecDeque<Value>>>,
}
impl Transport for Fake {
    fn request(
        &self,
        method: &str,
        url: &str,
        body: Option<Value>,
        key: Option<&str>,
    ) -> Result<Option<Value>> {
        self.sent
            .lock()
            .unwrap()
            .push(json!({"method":method,"url":url,"body":body,"key":key}));
        Ok(Some(
            self.answers
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected call"),
        ))
    }
}
fn index(fake: &Fake) -> Index {
    Index {
        ollama: "http://localhost:11434".into(),
        model: "mock".into(),
        prefix: "http://localhost:6333/collections/demo".into(),
        key: Some("test".into()),
        http: Box::new(fake.clone()),
    }
}
#[test]
fn local_http_only() {
    for url in [
        "http://localhost:11434",
        "http://127.0.0.1:6333/",
        "http://[::1]:6333",
    ] {
        assert!(local_url(url).is_ok())
    }
    for url in [
        "http://localhost.example",
        "http://user@remote",
        "file:///etc/passwd",
        "http://127.0.0.1/path",
    ] {
        assert!(local_url(url).is_err())
    }
}
#[test]
fn textual_calls_remain_inert_and_truncated_responses_fail() -> Result<()> {
    let fake = Fake::default();
    let chat = Ollama {
        base: "http://localhost".into(),
        context: 8192,
        model: "model".into(),
        http: Box::new(fake.clone()),
    };
    let text = r#"<tool>{"cmd":"write"}</tool>"#;
    fake.answers.lock().unwrap().extend([
        json!({"message":{"content":text}}),
        json!({"message":{"content":"cut"},"done_reason":"length"}),
    ]);
    assert_eq!(chat.complete("ask", "system", "question")?, text);
    assert!(chat.complete("edit-retry", "system", "question").is_err());
    let calls = fake.sent.lock().unwrap();
    assert!(calls[0]["body"].get("tools").is_none());
    assert_eq!(calls[1]["body"]["options"]["temperature"], 0.0);
    assert_eq!(calls[0]["body"]["options"]["num_ctx"], 8192);
    Ok(())
}
#[test]
fn embeddings_are_batched_and_validate_dimensions() -> Result<()> {
    let fake = Fake::default();
    let store = index(&fake);
    fake.answers.lock().unwrap().extend([
        json!({"embeddings":vec![vec![1];16]}),
        json!({"embeddings":[[2]]}),
        json!({"embeddings":[[1],[2,3]]}),
    ]);
    assert_eq!(store.embed(&["x"; 17])?.len(), 17);
    assert!(store.embed(&["x", "y"]).is_err());
    let calls = fake.sent.lock().unwrap();
    assert_eq!(calls[0]["url"], "http://localhost:11434/api/embed");
    assert!(calls[0]["key"].is_null());
    assert_eq!(calls[0]["body"]["truncate"], false);
    assert_eq!(calls[0]["body"]["options"]["num_gpu"], 0, "on the CPU");
    assert_eq!(calls[1]["body"]["input"], json!(["x"]));
    Ok(())
}
#[test]
fn scroll_and_query_filter_repository_and_model() -> Result<()> {
    let fake = Fake::default();
    let store = index(&fake);
    fake.answers.lock().unwrap().extend([
        json!({}),
        json!({"status":"ok","result":{"points":[{}],"next_page_offset":"page"}}),
        json!({"status":"ok","result":{"points":[{}],"next_page_offset":null}}),
        json!({}),
        json!({"status":"ok","result":{"points":[]}}),
    ]);
    assert_eq!(store.existing("demo")?.len(), 2);
    store.query("demo", &[1.0])?;
    let calls = fake.sent.lock().unwrap();
    for i in [1, 2, 4] {
        assert_eq!(
            calls[i]["body"]["filter"]["must"][0],
            json!({"key":"repository_id","match":{"value":"demo"}})
        );
        assert_eq!(calls[i]["key"], "test");
    }
    assert_eq!(calls[2]["body"]["offset"], "page");
    assert_eq!(
        calls[4]["body"]["filter"]["must"][1],
        json!({"key":"embedding_model","match":{"value":"mock"}})
    );
    assert_eq!(calls[4]["body"]["limit"], 48);
    Ok(())
}
#[test]
fn the_engine_uses_the_openai_api_and_refuses_cut_answers() -> Result<()> {
    let fake = Fake::default();
    let chat = Engine {
        base: "http://127.0.0.1:8080".into(),
        model: "model-one".into(),
        http: Box::new(fake.clone()),
    };
    let reply = |text: Value, end: &str| json!({"choices":[{"message":{"content":text},"finish_reason":end}]});
    fake.answers.lock().unwrap().extend([
        reply(json!("fine"), "stop"),
        reply(json!("cut"), "length"),
        // Only reasoning, no answer.
        reply(Value::Null, "stop"),
    ]);
    assert_eq!(chat.complete("ask", "rules", "question")?, "fine");
    assert!(chat.complete("edit-retry", "s", "u").is_err());
    assert!(chat.complete("ask", "s", "u").is_err());
    let calls = fake.sent.lock().unwrap();
    assert_eq!(calls[0]["url"], "http://127.0.0.1:8080/v1/chat/completions");
    assert_eq!(calls[0]["body"]["model"], "model-one");
    assert_eq!(calls[0]["body"]["messages"][0]["content"], "rules");
    assert!(calls[0]["body"].get("tools").is_none());
    assert_eq!(calls[1]["body"]["temperature"], 0.0);
    assert!(Engine::new("http://example.com", "x").is_err());
    Ok(())
}
