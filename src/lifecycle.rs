//! Bring one model up, take it down, or replace it with another.
use crate::{
    config::{Backend, Config, Model},
    engine::{Engine, Health},
    paths, unit,
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{IsTerminal, Write},
    net::TcpListener,
    path::PathBuf,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// What The Forge started. Only trusted while the same service run is alive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Active {
    pub model: String,
    pub alias: String,
    pub backend: String,
    pub port: u16,
    pub started_at: u64,
    pub invocation: String,
}

#[derive(Debug, Serialize)]
pub struct Started {
    pub model: String,
    pub alias: String,
    pub endpoint: String,
    /// `false` when the model was already running.
    pub changed: bool,
    /// The model that left to make room.
    pub replaced: Option<String>,
    pub seconds: f64,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub struct Forge {
    pub cfg: Config,
}

impl Forge {
    pub fn new(cfg: Config) -> Self {
        Self { cfg }
    }
    fn record(&self) -> Result<PathBuf> {
        Ok(self.cfg.state()?.join("active.json"))
    }
    /// The running model, or `None`. systemd decides; the record only describes it.
    pub fn active(&self) -> Result<Option<Active>> {
        let unit = unit::read()?;
        if !unit.running() {
            return Ok(None);
        }
        let record = fs::read(self.record()?)
            .ok()
            .and_then(|b| serde_json::from_slice::<Active>(&b).ok())
            .filter(|a| a.invocation == unit.invocation);
        record.map(Some).with_context(|| {
            format!(
                "{} is running but The Forge did not record it; run `forge stop --force`",
                unit::NAME
            )
        })
    }
    pub fn engine(active: &Active) -> Engine {
        Engine::new(active.port)
    }
    /// Only one start, stop, sleep or wake at a time.
    fn exclusive(&self) -> Result<File> {
        let dir = self.cfg.state()?;
        fs::create_dir_all(&dir)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("lifecycle.lock"))?;
        lock.try_lock()
            .map_err(|_| anyhow!("another forge command is changing the active model"))?;
        Ok(lock)
    }

    /// The exact program and arguments a start would run.
    pub fn command(&self, model: &Model) -> Result<Vec<String>> {
        let backend = self.cfg.backend(model);
        let program = paths::program(&backend.program).with_context(|| {
            format!(
                "backend {}: {} is not an executable program",
                model.backend,
                backend.program.display()
            )
        })?;
        let file = self
            .cfg
            .installed(&model.source)?
            .with_context(|| format!("{} is not installed", model.source.file_name()))?;
        let mut command = vec![
            program.display().to_string(),
            "serve".into(),
            file.display().to_string(),
        ];
        for (flag, value) in [
            ("--alias", model.alias.clone()),
            ("--host", "127.0.0.1".into()),
            ("--port", backend.port.to_string()),
            // Answer 503 until the weights are in place, so ready means ready.
            ("--health-loading", "503".into()),
        ] {
            command.extend([flag.to_owned(), value]);
        }
        command.extend(model.args.iter().cloned());
        Ok(command)
    }

    /// Make `name` the active model. Whatever was running leaves first.
    pub fn start(&self, name: &str, force: bool) -> Result<Started> {
        let (id, model) = self.cfg.model(name)?;
        let _lock = self.exclusive()?;
        // Find configuration problems while the current model is still running.
        self.command(model)?;
        let clock = Instant::now();
        let done = |changed, replaced| Started {
            model: id.into(),
            alias: model.alias.clone(),
            endpoint: Engine::new(self.cfg.backend(model).port).endpoint(),
            changed,
            replaced,
            seconds: (clock.elapsed().as_secs_f64() * 10.).round() / 10.,
        };
        let current = self.active()?;
        if let Some(active) = &current {
            let engine = Self::engine(active);
            if active.model == id && engine.health() == Health::Ready {
                let slept = engine.asleep();
                if slept {
                    engine.wake()?;
                }
                return Ok(done(slept, None));
            }
            self.shut_down(active, force)?;
        }
        let Err(error) = self.launch(id, model) else {
            return Ok(done(true, current.map(|a| a.model).filter(|m| m != id)));
        };
        let error = error.context(format!("{id} did not start"));
        // Do not leave the machine without a model because the next one is broken.
        if let Some(previous) = current.filter(|a| a.model != id)
            && let Ok((old, m)) = self.cfg.model(&previous.model)
        {
            return Err(match self.launch(old, m) {
                Ok(()) => error.context(format!("{old} was brought back")),
                Err(e) => error.context(format!("{old} could not be brought back either: {e:#}")),
            });
        }
        Err(error)
    }

    fn launch(&self, id: &str, model: &Model) -> Result<()> {
        let backend = self.cfg.backend(model);
        let lock = self.cfg.gpu_lock()?;
        fs::create_dir_all(lock.parent().context("gpu_lock has no directory")?)?;
        {
            let probe = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&lock)?;
            probe.try_lock().map_err(|_| {
                anyhow!(
                    "the GPU is in use: another program holds {}",
                    lock.display()
                )
            })?;
        }
        TcpListener::bind(("127.0.0.1", backend.port))
            .with_context(|| format!("port {} is in use", backend.port))?;
        // The engine inherits the lock and holds it for as long as it lives.
        let mut command: Vec<String> = ["flock", "--nonblock", "--no-fork"].map(Into::into).into();
        command.push(lock.display().to_string());
        command.extend(self.command(model)?);
        unit::run(&format!("The Forge: {id}"), &command)?;
        let active = Active {
            model: id.into(),
            alias: model.alias.clone(),
            backend: model.backend.clone(),
            port: backend.port,
            started_at: now(),
            invocation: unit::read()?.invocation,
        };
        self.save(&active)?;
        self.wait_ready(&active, backend)
    }
    fn save(&self, active: &Active) -> Result<()> {
        let path = self.record()?;
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("state directory")?)?;
        tmp.write_all(&serde_json::to_vec(active)?)?;
        tmp.persist(path)?;
        Ok(())
    }
    fn wait_ready(&self, active: &Active, backend: &Backend) -> Result<()> {
        let engine = Self::engine(active);
        let limit = Duration::from_secs(backend.startup_timeout_seconds);
        let clock = Instant::now();
        let terminal = std::io::stderr().is_terminal();
        while clock.elapsed() < limit {
            if !unit::read()?.running() {
                bail!("the engine exited while starting:\n{}", unit::tail(8));
            }
            let health = engine.health();
            if health == Health::Ready && engine.serves(&active.alias) {
                if terminal {
                    eprint!("\r\x1b[K");
                }
                return Ok(());
            }
            if terminal {
                let percent = match health {
                    Health::Loading(Some(p)) => format!(" {p:.0}%"),
                    _ => String::new(),
                };
                eprint!(
                    "\r\x1b[KLoading {}{percent} ({}s)",
                    active.model,
                    clock.elapsed().as_secs()
                );
            }
            thread::sleep(Duration::from_millis(250));
        }
        unit::stop()?;
        bail!(
            "not ready after {}s:\n{}",
            backend.startup_timeout_seconds,
            unit::tail(8)
        )
    }

    /// Let running requests finish, then end the service.
    fn shut_down(&self, active: &Active, force: bool) -> Result<()> {
        let engine = Self::engine(active);
        if !force && engine.health() == Health::Ready {
            let limit = self
                .cfg
                .backends
                .get(&active.backend)
                .map_or(120, |b| b.drain_timeout_seconds);
            let clock = Instant::now();
            // An engine that stops answering has nothing left to drain.
            while let Ok(false) = engine.drain() {
                if clock.elapsed() >= Duration::from_secs(limit) {
                    engine.wake().context("could not resume requests")?;
                    bail!(
                        "{} is still answering after {limit}s; it was left running. Use --force to interrupt it",
                        active.model
                    );
                }
                thread::sleep(Duration::from_millis(500));
            }
        }
        unit::stop()
    }
    /// The model that was stopped, or `None` when nothing was running.
    pub fn stop(&self, force: bool) -> Result<Option<String>> {
        let _lock = self.exclusive()?;
        match self.active() {
            Ok(None) => Ok(None),
            Ok(Some(active)) => {
                self.shut_down(&active, force)?;
                Ok(Some(active.model))
            }
            Err(_) if force => {
                unit::stop()?;
                Ok(Some("unknown".into()))
            }
            Err(e) => Err(e),
        }
    }
    pub fn sleep(&self) -> Result<Active> {
        self.control(Engine::sleep)
    }
    pub fn wake(&self) -> Result<Active> {
        self.control(Engine::wake)
    }
    fn control(&self, action: fn(&Engine) -> Result<()>) -> Result<Active> {
        let _lock = self.exclusive()?;
        let active = self.active()?.context("no model is running")?;
        let engine = Self::engine(&active);
        ensure!(
            engine.health() == Health::Ready,
            "{} is not ready yet",
            active.model
        );
        action(&engine)?;
        Ok(active)
    }
}
