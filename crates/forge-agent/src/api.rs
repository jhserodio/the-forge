use crate::{
    Index, Workspace, ask, edit,
    proposals::{Stale, valid_id},
    retrieve, review,
    runtime::Chat,
};
use anyhow::{Result, ensure};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Method, Request, Response, StatusCode as Status,
    body::{Body, Bytes},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::{Value, json};
use std::{convert::Infallible, sync::Arc, time::Duration};
use subtle::ConstantTimeEq;
use tokio::{net::TcpListener, sync::Semaphore, time::timeout};

type Reply = Response<Full<Bytes>>;
type ApiResult<T> = std::result::Result<T, Status>;

struct Api {
    workspace: Workspace,
    repository: String,
    chat: Box<dyn Chat>,
    bearer: String,
    allow_apply: bool,
    model: Arc<Semaphore>,
}
enum Route {
    Health,
    Ask,
    Review,
    Propose,
    Preview(String),
    Apply(String),
}
fn route<B>(api: &Api, req: &Request<B>) -> ApiResult<Route> {
    let headers = req.headers();
    if headers.contains_key("origin") {
        return Err(Status::FORBIDDEN);
    }
    let auth = headers
        .get("authorization")
        .map(|s| s.as_bytes())
        .unwrap_or_default();
    if !bool::from(auth.ct_eq(api.bearer.as_bytes())) {
        return Err(Status::UNAUTHORIZED);
    }
    if req.uri().query().is_some() {
        return Err(Status::BAD_REQUEST);
    }
    let path = req.uri().path().split('/').collect::<Vec<_>>();
    let (method, route) = match path.as_slice() {
        ["", "v1", "health"] => (Method::GET, Route::Health),
        ["", "v1", "ask"] => (Method::POST, Route::Ask),
        ["", "v1", "review"] => (Method::POST, Route::Review),
        ["", "v1", "edits", "propose"] => (Method::POST, Route::Propose),
        ["", "v1", "edits", id, "apply"] if api.allow_apply => {
            (Method::POST, Route::Apply((*id).into()))
        }
        ["", "v1", "edits", id] => (Method::GET, Route::Preview((*id).into())),
        _ => return Err(Status::NOT_FOUND),
    };
    if method != req.method() {
        return Err(Status::METHOD_NOT_ALLOWED);
    }
    if let Route::Preview(id) | Route::Apply(id) = &route
        && !valid_id(id)
    {
        return Err(Status::BAD_REQUEST);
    }
    Ok(route)
}
async fn read_body<B>(req: Request<B>) -> ApiResult<Value>
where
    B: Body<Data = Bytes> + Unpin,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    if !req
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| {
            s.split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
    {
        return Err(Status::UNSUPPORTED_MEDIA_TYPE);
    }
    let body = timeout(
        Duration::from_secs(20),
        Limited::new(req.into_body(), 16 * 1024).collect(),
    )
    .await
    .map_err(|_| Status::REQUEST_TIMEOUT)?
    .map_err(|_| Status::PAYLOAD_TOO_LARGE)?
    .to_bytes();
    serde_json::from_slice::<Value>(&body)
        .ok()
        .filter(Value::is_object)
        .ok_or(Status::BAD_REQUEST)
}
fn field<'a>(body: &'a Value, key: &str, max: usize) -> ApiResult<&'a str> {
    body[key]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= max)
        .ok_or(Status::BAD_REQUEST)
}
fn checked<T>(result: Result<T>) -> ApiResult<T> {
    result.map_err(|err| {
        if err.is::<Stale>() {
            return Status::CONFLICT;
        }
        eprintln!("[agent-api] {err:#}");
        Status::UNPROCESSABLE_ENTITY
    })
}
fn execute(api: &Api, route: Route, body: Value) -> ApiResult<Value> {
    let ws = &api.workspace;
    let chat = api.chat.as_ref();
    Ok(match route {
        Route::Health => {
            let mut capabilities = vec!["ask", "review", "edit-propose", "edit-preview"];
            if api.allow_apply {
                capabilities.push("edit-apply");
            }
            json!({"status":"ok","capabilities":capabilities,"apply":if api.allow_apply{"human-confirmation-required"}else{"interactive-cli-only"}})
        }
        // Preview historically uses 422 for unavailable proposals, including stale ones.
        Route::Preview(id) => json!(ws.preview(&id).map_err(|_| Status::UNPROCESSABLE_ENTITY)?),
        Route::Apply(id) => {
            if body["confirm"] != true {
                return Err(Status::BAD_REQUEST);
            }
            json!(checked(ws.apply(&id, &format!("APPLY {id}")))?)
        }
        Route::Propose => json!(checked(edit(
            ws,
            chat,
            field(&body, "file", 512)?,
            field(&body, "instruction", 4096)?
        ))?),
        Route::Review => {
            let question = body
                .get("question")
                .map(|_| field(&body, "question", 4096))
                .transpose()?;
            let answer = checked(review(ws, chat, field(&body, "diff", 512)?, question))?;
            json!({"answer":answer})
        }
        Route::Ask => {
            let question = field(&body, "question", 4096)?;
            let files: Vec<String> = body
                .get("files")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(|_| Status::BAD_REQUEST)?
                .unwrap_or_default();
            if files.len() > 4 || files.iter().any(|f| f.trim().is_empty() || f.len() > 512) {
                return Err(Status::BAD_REQUEST);
            }
            let auto = match body.get("context") {
                None => files.is_empty(),
                Some(c) if c == "auto" => true,
                Some(c) if c == "none" => false,
                _ => return Err(Status::BAD_REQUEST),
            };
            let sources = if auto {
                checked(retrieve(
                    ws,
                    &checked(Index::from_env())?,
                    &api.repository,
                    question,
                    6,
                ))?
            } else {
                vec![]
            };
            let answer = checked(ask(ws, chat, question, &files, &sources))?;
            json!({"answer":answer,"sources":sources})
        }
    })
}
async fn handle<B>(api: Arc<Api>, req: Request<B>) -> ApiResult<Value>
where
    B: Body<Data = Bytes> + Unpin,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let action = route(&api, &req)?;
    if matches!(action, Route::Health) {
        return execute(&api, action, Value::Null);
    }
    let permit = if matches!(action, Route::Ask | Route::Review | Route::Propose) {
        Some(
            api.model
                .clone()
                .try_acquire_owned()
                .map_err(|_| Status::TOO_MANY_REQUESTS)?,
        )
    } else {
        None
    };
    let body = if req.method() == Method::POST {
        read_body(req).await?
    } else {
        Value::Null
    };
    // A disconnected caller must not release the model while its worker is running.
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        execute(&api, action, body)
    })
    .await
    .map_err(|_| Status::INTERNAL_SERVER_ERROR)?
}
fn reply(result: ApiResult<Value>) -> Reply {
    let (status, body) = match result {
        Ok(data) => (Status::OK, data),
        Err(status) => {
            let msg = match status {
                Status::CONFLICT => "Proposal is stale",
                Status::TOO_MANY_REQUESTS => "Another model request is running",
                Status::UNPROCESSABLE_ENTITY => "Operation failed. Inspect the local server log.",
                _ => status.canonical_reason().unwrap_or("Invalid request"),
            };
            (status, json!({"error":msg}))
        }
    };
    Response::builder()
        .status(status)
        .header("content-type", "application/json; charset=utf-8")
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .body(Full::new(Bytes::from(body.to_string())))
        .unwrap()
}
pub fn serve(
    workspace: Workspace,
    repository: String,
    chat: Box<dyn Chat>,
    token: String,
    port: u16,
    cli_only: bool,
) -> Result<()> {
    ensure!(
        token.len() >= 32 && token.bytes().all(|c| c.is_ascii_graphic()),
        "invalid token"
    );
    let api = Arc::new(Api {
        workspace,
        repository,
        bearer: format!("Bearer {token}"),
        chat,
        allow_apply: !cli_only,
        model: Arc::new(Semaphore::new(1)),
    });
    tokio::runtime::Runtime::new()?.block_on(async move {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
        eprintln!(
            "http://127.0.0.1:{port} | {} | {} | HTTP APPLY = {}",
            api.workspace.root.display(),
            api.repository,
            api.allow_apply
        );
        let sockets = Arc::new(Semaphore::new(100));
        loop {
            let permit = sockets.clone().acquire_owned().await?;
            let (stream, _) = listener.accept().await?;
            let api = api.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let service = service_fn(move |req| {
                    let api = api.clone();
                    async move { Ok::<_, Infallible>(reply(handle(api, req).await)) }
                });
                let _ = http1::Builder::new()
                    .timer(TokioTimer::new())
                    .header_read_timeout(Duration::from_secs(10))
                    .keep_alive(false)
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            });
        }
    })
}

#[cfg(test)]
#[path = "../test/api.rs"]
mod tests;
