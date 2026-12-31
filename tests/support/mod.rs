//! An isolated machine: its own HOME, XDG directories and PATH with simulated programs.
#![allow(dead_code)]
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

/// SHA-256 of "abc", the content of every fixture model.
pub const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

pub struct Machine {
    root: TempDir,
    pub port: u16,
}
/// Never leave a simulated service behind, even when an assertion fails.
impl Drop for Machine {
    fn drop(&mut self) {
        if self.path("unit.json").exists() {
            let _ = self.run(&["stop", "--force"]);
        }
    }
}
fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
impl Machine {
    /// Configured, with both models installed and simulated services.
    pub fn ready() -> Self {
        let m = Self::new();
        m.configure();
        m.install("one");
        m.install("two");
        m.copy("basalt", include_str!("engine.py"));
        for name in ["systemd-run", "systemctl", "journalctl"] {
            m.copy(name, include_str!("systemd.py"));
        }
        m
    }
    fn copy(&self, name: &str, text: &str) {
        let file = format!("bin/{name}");
        self.write(&file, text);
        fs::set_permissions(self.path(file), fs::Permissions::from_mode(0o755)).unwrap();
    }
    pub fn new() -> Self {
        let m = Self {
            root: TempDir::new().unwrap(),
            port: free_port(),
        };
        fs::create_dir_all(m.path("bin")).unwrap();
        fs::create_dir_all(m.path("run")).unwrap();
        m
    }
    pub fn path(&self, name: impl AsRef<Path>) -> PathBuf {
        self.root.path().join(name)
    }
    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap_or_default()
    }
    pub fn write(&self, name: &str, text: &str) {
        let p = self.path(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    /// Put a simulated program in PATH.
    pub fn program(&self, name: &str, script: &str) {
        self.copy(name, &format!("#!/bin/sh\n{script}\n"));
    }
    pub fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_forge"));
        c.env_clear()
            .env("HOME", self.root.path())
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.path("bin").display()),
            )
            .args(args);
        c
    }
    pub fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
    /// Run a command that must succeed and return its text.
    pub fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "forge {args:?}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    /// Run a command that must fail and return its error.
    pub fn fails(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            !out.status.success(),
            "forge {args:?} should fail: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        String::from_utf8(out.stderr).unwrap() + &String::from_utf8(out.stdout).unwrap()
    }
    pub fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend(args);
        serde_json::from_str(&self.ok(&all)).unwrap()
    }
    pub const CONFIG: &'static str = ".config/the-forge/forge.toml";
    /// Two small models, `one` and `two`, on a simulated Basalt.
    pub fn configure(&self) {
        let model = |id: &str| {
            format!(
                "[models.{id}]\nbackend = \"basalt\"\nalias = \"model-{id}\"\nargs = [\"--kv\", \"int8\"]\n\
                 [models.{id}.source]\nrepo = \"test/{id}\"\nrevision = \"{}\"\nfile = \"{id}.basalt\"\nbytes = 3\nsha256 = \"{ABC}\"\n",
                "a".repeat(40)
            )
        };
        self.write(
            Self::CONFIG,
            &format!(
                "default_model = \"one\"\n[backends.basalt]\nkind = \"basalt\"\nprogram = \"basalt\"\nport = {}\nstartup_timeout_seconds = 20\ndrain_timeout_seconds = 1\n{}{}",
                self.port,
                model("one"),
                model("two")
            ),
        );
    }
    /// `art`: a server with two files in its own directory, beside the two models.
    pub fn studio() -> Self {
        let m = Self::ready();
        m.program("studio", "exec python3 -I \"$HOME/server.py\" \"$@\"");
        m.write("server.py", include_str!("server.py"));
        let port = free_port();
        let file = |name: &str| {
            format!(
                "[[models.art.files]]\nrepo = \"test/art\"\nrevision = \"{}\"\nfile = \"{name}\"\nbytes = 3\nsha256 = \"{ABC}\"\npath = \"models/{name}\"\n",
                "a".repeat(40)
            )
        };
        m.write(
        Self::CONFIG,
        &format!(
            "{}[backends.studio]\nkind = \"command\"\nprogram = \"studio\"\nargs = [\"--port\", \"{{port}}\"]\ndirectory = \"~/studio\"\nport = {port}\ndrain_timeout_seconds = 1\nhealth = \"/stats\"\nbusy = {{ path = \"/queue\", pointer = \"/running/0\" }}\n[models.art]\nbackend = \"studio\"\nalias = \"artist\"\nargs = [\"--fast\"]\n{}{}",
            m.read(Self::CONFIG),
            file("paint.bin"),
            file("brush.bin"),
        ),
    );
        m.write("studio/models/paint.bin", "abc");
        m.write("studio/models/brush.bin", "abc");
        m
    }

    pub fn install(&self, id: &str) {
        self.write(
            &format!(".local/share/the-forge/models/{ABC}/{id}.basalt"),
            "abc",
        );
    }
}
