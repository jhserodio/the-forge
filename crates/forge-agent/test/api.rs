use super::*;
use crate::support::*;
use std::fs;
use tempfile::TempDir;
const AUTH: &str = "Bearer 01234567890123456789012345678912";
fn server(apply: bool, replies: &[&str]) -> (TempDir, Arc<Api>) {
    let (dir, workspace) = fixture();
    let api = Api {
        workspace,
        repository: "demo".into(),
        chat: Box::new(MockChat::new(replies)),
        bearer: AUTH.into(),
        allow_apply: apply,
        model: Arc::new(Semaphore::new(1)),
    };
    (dir, Arc::new(api))
}
fn request(path: &str, body: Option<Value>) -> Request<Full<Bytes>> {
    Request::builder()
        .method(if body.is_some() {
            Method::POST
        } else {
            Method::GET
        })
        .uri(path)
        .header("authorization", AUTH)
        .header("content-type", "application/json; charset=utf-8")
        .body(Full::new(Bytes::from(body.unwrap_or_default().to_string())))
        .unwrap()
}
fn call(api: &Arc<Api>, req: Request<Full<Bytes>>) -> ApiResult<Value> {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(handle(api.clone(), req))
}
#[test]
fn require_auth_deny_browser_and_honor_cli_only() {
    let (_dir, api) = server(false, &[]);
    let health = || request("/v1/health", None);
    let mut req = health();
    req.headers_mut().remove("authorization");
    assert_eq!(call(&api, req), Err(Status::UNAUTHORIZED));
    let mut req = health();
    req.headers_mut()
        .insert("origin", "http://localhost".parse().unwrap());
    assert_eq!(call(&api, req), Err(Status::FORBIDDEN));
    let data = call(&api, health()).unwrap();
    assert_eq!(data["apply"], "interactive-cli-only");
    assert_eq!(reply(Ok(data)).headers()["cache-control"], "no-store");
    assert_eq!(
        call(
            &api,
            request("/v1/edits/invalid/apply", Some(json!({"confirm":true})))
        ),
        Err(Status::NOT_FOUND)
    );
}
#[test]
fn invalid_requests_fail_before_model() {
    let (_dir, api) = server(true, &[]);
    for body in [
        json!([]),
        json!({"question":""}),
        json!({"question":"x","files":[1]}),
        json!({"question":"x","context":"maybe"}),
    ] {
        assert_eq!(
            call(&api, request("/v1/ask", Some(body))),
            Err(Status::BAD_REQUEST)
        );
    }
    let mut req = request("/v1/review", Some(json!({})));
    req.headers_mut().remove("content-type");
    assert_eq!(call(&api, req), Err(Status::UNSUPPORTED_MEDIA_TYPE));
    assert_eq!(
        call(
            &api,
            request("/v1/ask", Some(json!({"x":"x".repeat(16384)})))
        ),
        Err(Status::PAYLOAD_TOO_LARGE)
    );
    assert_eq!(
        call(&api, request("/v1/edits/bad", None)),
        Err(Status::BAD_REQUEST)
    );
    assert_eq!(
        call(&api, request("/v1/health?foo", None)),
        Err(Status::BAD_REQUEST)
    );
    assert_eq!(
        call(&api, request("/v1/ask", None)),
        Err(Status::METHOD_NOT_ALLOWED)
    );
    assert_eq!(
        call(&api, request("/v1/unknown", None)),
        Err(Status::NOT_FOUND)
    );
}
#[test]
fn model_busy_keeps_health_available() {
    let (_dir, api) = server(false, &[]);
    let _busy = api.model.try_acquire().unwrap();
    assert_eq!(
        call(&api, request("/v1/ask", Some(json!({})))),
        Err(Status::TOO_MANY_REQUESTS)
    );
    assert!(call(&api, request("/v1/health", None)).is_ok());
}
#[test]
fn ask_review_stage_preview_and_only_apply_boolean_confirmation() {
    let (_dir, api) = server(true, &["answer", "finding", EDIT]);
    let path = api.workspace.root.join("a.rs");
    fs::write(&path, "old").unwrap();
    fs::write(api.workspace.root.join("a.diff"), "-a\n+b").unwrap();
    let post = |url: &str, body| call(&api, request(url, Some(body)));
    let data = post("/v1/ask", json!({"files":["a.rs"],"question":"why"})).unwrap();
    assert_eq!(data, json!({"answer":"answer","sources":[]}));
    assert_eq!(
        post("/v1/review", json!({"diff":"a.diff"})).unwrap()["answer"],
        "finding"
    );
    let staged = post(
        "/v1/edits/propose",
        json!({"file":"a.rs","instruction":"change"}),
    )
    .unwrap();
    let url = format!("/v1/edits/{}", staged["id"].as_str().unwrap());
    assert_eq!(
        call(&api, request(&url, None)).unwrap()["diff"],
        staged["diff"]
    );
    let apply = format!("{url}/apply");
    for body in [
        json!({}),
        json!({"confirm":"true"}),
        json!({"confirm":false}),
    ] {
        assert_eq!(post(&apply, body), Err(Status::BAD_REQUEST));
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    assert_eq!(
        post(&apply, json!({"confirm":true})).unwrap()["status"],
        "applied"
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "new");
    assert_eq!(
        call(&api, request(&url, None)),
        Err(Status::UNPROCESSABLE_ENTITY)
    );
    assert_eq!(post(&apply, json!({"confirm":true})), Err(Status::CONFLICT));
}
