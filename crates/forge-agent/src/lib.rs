//! Local coding agent shared by `forge agent` and the loopback HTTP server.
//! It reads chosen files, asks a local model, and stages changes that only a
//! person can apply.
mod api;
mod clients;
mod context;
mod ingestion;
mod proposals;
mod runtime;
#[cfg(test)]
#[path = "../test/support.rs"]
mod support;
mod workspace;

pub use api::serve;
pub use clients::{Engine, Index, Ollama, local_url};
pub use context::{Source, retrieve};
pub use ingestion::{ingest, valid_repository};
pub use runtime::{Chat, ask, edit, review};
pub use workspace::Workspace;
