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
}
impl Machine {
    pub fn new() -> Self {
        let m = Self {
            root: TempDir::new().unwrap(),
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
        let file = format!("bin/{name}");
        self.write(&file, &format!("#!/bin/sh\n{script}\n"));
        fs::set_permissions(self.path(file), fs::Permissions::from_mode(0o755)).unwrap();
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
                "default_model = \"one\"\n[backends.basalt]\nkind = \"basalt\"\nprogram = \"basalt\"\nport = 18080\nstartup_timeout_seconds = 5\n{}{}",
                model("one"),
                model("two")
            ),
        );
    }
    pub fn install(&self, id: &str) {
        self.write(
            &format!(".local/share/the-forge/models/{ABC}/{id}.basalt"),
            "abc",
        );
    }
}
