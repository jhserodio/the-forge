use crate::{Chat, Workspace, clients::Store};
use anyhow::{Result, ensure};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    fs,
    sync::Mutex,
};
use tempfile::TempDir;

pub fn fixture() -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("code")).unwrap();
    let mut ws = Workspace::open(dir.path().join("code")).unwrap();
    ws.state = Some(dir.path().join("state"));
    (dir, ws)
}
pub const EDIT: &str = "<<<BEGIN_REPLACEMENT>>>\nnew\n<<<END_REPLACEMENT>>>";
pub struct MockChat {
    pub calls: Mutex<Vec<(String, String, String)>>,
    replies: Mutex<VecDeque<String>>,
}
impl MockChat {
    pub fn new(replies: &[&str]) -> Self {
        Self {
            calls: Mutex::default(),
            replies: Mutex::new(replies.iter().map(|s| s.to_string()).collect()),
        }
    }
}
impl Chat for MockChat {
    fn complete(&self, op: &str, system: &str, user: &str) -> Result<String> {
        self.calls
            .lock()
            .unwrap()
            .push((op.into(), system.into(), user.into()));
        Ok(self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected chat call"))
    }
}
#[derive(Default)]
pub struct Memory {
    pub events: RefCell<Vec<&'static str>>,
    pub points: RefCell<Vec<Value>>,
    pub fail: Cell<bool>,
}
impl Store for Memory {
    fn model(&self) -> &str {
        "mock"
    }
    fn embed(&self, input: &[&str]) -> Result<Vec<Vec<f32>>> {
        self.events.borrow_mut().push("embed");
        ensure!(!self.fail.get(), "offline");
        Ok(vec![vec![1.0, 2.0]; input.len()])
    }
    fn existing(&self, repo: &str) -> Result<Vec<Value>> {
        self.events.borrow_mut().push("existing");
        Ok(self
            .points
            .borrow()
            .iter()
            .filter(|p| p["payload"]["repository_id"] == repo)
            .cloned()
            .collect())
    }
    fn ensure(&self, size: usize) -> Result<()> {
        assert_eq!(size, 2);
        Ok(())
    }
    fn upsert(&self, points: &[Value]) -> Result<()> {
        self.events.borrow_mut().push("upsert");
        let mut stored = self.points.borrow_mut();
        stored.retain(|p| !points.iter().any(|n| p["id"] == n["id"]));
        stored.extend_from_slice(points);
        Ok(())
    }
    fn delete(&self, ids: &[String]) -> Result<()> {
        self.events.borrow_mut().push("delete");
        self.points
            .borrow_mut()
            .retain(|p| !ids.iter().any(|id| p["id"] == *id));
        Ok(())
    }
    fn query(&self, _: &str, _: &[f32]) -> Result<Vec<Value>> {
        Ok(self.points.borrow().clone())
    }
}
