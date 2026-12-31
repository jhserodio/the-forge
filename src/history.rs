//! What ran, when, with which settings and how it ended. One JSON line per event.
use crate::lifecycle::{Active, now};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};

/// Token counts only. Prompts and answers never reach The Forge.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub requests: u64,
    pub prompt_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Stopped,
    Replaced,
    NotStarted,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
enum Event {
    Started {
        model: String,
        alias: String,
        backend: String,
        /// SHA-256 of every model file.
        #[serde(default)]
        files: Vec<String>,
        args: Vec<String>,
    },
    Ready,
    Asleep,
    Awake,
    /// The Forge asked the engine to end.
    Stopping {
        reason: Reason,
        totals: Option<Totals>,
    },
    /// Not about one session: every earlier one of `from` now belongs to `to`.
    Renamed {
        from: String,
        to: String,
    },
    /// systemd saw the process end; `clean` is false for a crash.
    Ended {
        clean: bool,
    },
}
#[derive(Debug, Serialize, Deserialize)]
struct Line {
    session: String,
    at: u64,
    #[serde(flatten)]
    event: Event,
}

/// How a session ended, or that it has not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Running,
    Stopped,
    Replaced,
    /// Ended before it was ever ready.
    FailedToStart,
    /// Ended with an error after being ready.
    Crashed,
    /// No end was recorded: power loss or a killed session.
    Interrupted,
}

#[derive(Debug, Clone, Serialize)]
pub struct Session {
    pub session: String,
    pub model: String,
    pub alias: String,
    pub backend: String,
    /// SHA-256 of every model file.
    pub files: Vec<String>,
    pub args: Vec<String>,
    pub started_at: u64,
    pub ready_at: Option<u64>,
    pub ended_at: Option<u64>,
    pub outcome: Outcome,
    pub totals: Option<Totals>,
}

pub struct History {
    path: PathBuf,
}
impl History {
    pub fn new(state: &Path) -> Self {
        Self {
            path: state.join("history.jsonl"),
        }
    }
    fn append(&self, session: &str, event: Event) -> Result<()> {
        fs::create_dir_all(self.path.parent().context("state directory")?)?;
        let mut line = serde_json::to_vec(&Line {
            session: session.into(),
            at: now(),
            event,
        })?;
        line.push(b'\n');
        let mut file = File::options().create(true).append(true).open(&self.path)?;
        // systemd's end-of-service hook may write at the same time.
        file.lock()?;
        file.write_all(&line)
            .with_context(|| self.path.display().to_string())
    }
    pub fn started(&self, a: &Active, files: Vec<String>, args: &[String]) -> Result<()> {
        self.append(
            &a.session,
            Event::Started {
                model: a.model.clone(),
                alias: a.alias.clone(),
                backend: a.backend.clone(),
                files,
                args: redact(args),
            },
        )
    }
    pub fn ready(&self, session: &str) -> Result<()> {
        self.append(session, Event::Ready)
    }
    pub fn asleep(&self, session: &str, asleep: bool) -> Result<()> {
        let event = if asleep { Event::Asleep } else { Event::Awake };
        self.append(session, event)
    }
    pub fn stopping(&self, session: &str, reason: Reason, totals: Option<Totals>) -> Result<()> {
        self.append(session, Event::Stopping { reason, totals })
    }
    pub fn renamed(&self, from: &str, to: &str) -> Result<()> {
        let (from, to) = (from.into(), to.into());
        self.append("", Event::Renamed { from, to })
    }
    pub fn ended(&self, session: &str, clean: bool) -> Result<()> {
        self.append(session, Event::Ended { clean })
    }

    /// Sessions in the order they started. `active` is the one still running.
    pub fn sessions(&self, active: Option<&str>) -> Result<Vec<Session>> {
        let file = match File::open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e).with_context(|| self.path.display().to_string()),
        };
        let mut all: Vec<(Session, Option<Reason>)> = vec![];
        for line in BufReader::new(file).lines() {
            // A power loss can cut the last line; the others are still good.
            let Ok(line) = serde_json::from_str::<Line>(&line?) else {
                continue;
            };
            if let Event::Started {
                model,
                alias,
                backend,
                files,
                args,
            } = line.event
            {
                all.push((
                    Session {
                        outcome: if active == Some(line.session.as_str()) {
                            Outcome::Running
                        } else {
                            Outcome::Interrupted
                        },
                        session: line.session,
                        model,
                        alias,
                        backend,
                        files,
                        args,
                        started_at: line.at,
                        ready_at: None,
                        ended_at: None,
                        totals: None,
                    },
                    None,
                ));
                continue;
            }
            if let Event::Renamed { from, to } = &line.event {
                for (s, _) in all.iter_mut().filter(|(s, _)| s.model == *from) {
                    s.model.clone_from(to);
                    s.alias.clone_from(to);
                }
                continue;
            }
            let Some((s, asked)) = all
                .iter_mut()
                .rev()
                .find(|(s, _)| s.session == line.session)
            else {
                continue;
            };
            match line.event {
                Event::Ready => s.ready_at = Some(line.at),
                Event::Stopping { reason, totals } => {
                    *asked = Some(reason);
                    s.totals = totals;
                    s.ended_at = Some(line.at);
                    s.outcome = match reason {
                        Reason::Stopped => Outcome::Stopped,
                        Reason::Replaced => Outcome::Replaced,
                        Reason::NotStarted => Outcome::FailedToStart,
                    };
                }
                Event::Ended { clean } => {
                    s.ended_at = s.ended_at.or(Some(line.at));
                    if asked.is_none() {
                        s.outcome = if s.ready_at.is_none() {
                            Outcome::FailedToStart
                        } else if clean {
                            // Stopped through systemd, or the session was closed.
                            Outcome::Stopped
                        } else {
                            Outcome::Crashed
                        };
                    }
                }
                Event::Started { .. } | Event::Renamed { .. } | Event::Asleep | Event::Awake => {}
            }
        }
        Ok(all.into_iter().map(|(s, _)| s).collect())
    }
}

/// Hide the value of any flag that looks like a credential.
fn redact(args: &[String]) -> Vec<String> {
    let secret = |flag: &str| {
        let flag = flag.to_ascii_lowercase();
        flag.starts_with('-')
            && ["key", "token", "secret", "password"]
                .iter()
                .any(|w| flag.split(['-', '_']).any(|part| part == *w))
    };
    let mut hide = false;
    args.iter()
        .map(|arg| {
            if std::mem::take(&mut hide) {
                return "[hidden]".into();
            }
            match arg.split_once('=') {
                Some((flag, _)) if secret(flag) => format!("{flag}=[hidden]"),
                None if secret(arg) => {
                    hide = true;
                    arg.clone()
                }
                _ => arg.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_are_hidden() {
        let args = ["--api-key", "abc", "--hf-token=x", "--max-tokens", "9"].map(String::from);
        assert_eq!(
            redact(&args),
            [
                "--api-key",
                "[hidden]",
                "--hf-token=[hidden]",
                "--max-tokens",
                "9"
            ]
        );
    }
    #[test]
    fn a_cut_line_does_not_hide_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let h = History::new(dir.path());
        let active = Active {
            session: "s1".into(),
            model: "a".into(),
            alias: "a".into(),
            backend: "b".into(),
            port: 1,
            started_at: 0,
            invocation: "i1".into(),
            service: None,
        };
        h.started(&active, vec![], &[]).unwrap();
        h.ready("s1").unwrap();
        File::options()
            .append(true)
            .open(&h.path)
            .unwrap()
            .write_all(b"{\"session\":\"s1\",\"ev")
            .unwrap();
        let all = h.sessions(None).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].outcome, Outcome::Interrupted);
        assert_eq!(h.sessions(Some("s1")).unwrap()[0].outcome, Outcome::Running);
    }
}
