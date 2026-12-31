//! Tell OpenCode about the configured models. Its own settings stay as they are.
use crate::{
    config::{Config, Kind, Model},
    engine::Engine,
    paths,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

/// The key of The Forge's entry among OpenCode's providers.
const ID: &str = "forge";
/// Used when the model's arguments do not say.
const CONTEXT: u64 = 32768;

/// The value after `--max-context`, also written `--max-context=N`.
fn context(args: &[String]) -> u64 {
    let flag = "--max-context";
    let next = args
        .iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str);
    let joined = || {
        args.iter()
            .find_map(|a| a.strip_prefix(flag)?.strip_prefix('='))
    };
    next.or_else(joined)
        .and_then(|v| v.parse().ok())
        .unwrap_or(CONTEXT)
}

/// One provider per port: OpenCode ties the address to the provider.
fn providers(cfg: &Config) -> Vec<(String, Value)> {
    let mut all: Vec<(String, u16, Value)> = vec![];
    let chat = |m: &Model| cfg.backend(m).kind == Kind::Basalt;
    for (id, model) in cfg.models.iter().filter(|(_, m)| chat(m)) {
        let port = cfg.backend(model).port;
        let context = context(&model.args);
        let entry = json!({
            "modelID": model.alias,
            "name": if model.description.is_empty() { id } else { &model.description },
            // Room for the answer has to fit in the same context.
            "limit": {"context": context, "output": (context / 4).min(8192)},
        });
        let at = match all.iter().position(|(_, p, _)| *p == port) {
            Some(i) => i,
            None => {
                let first = all.is_empty();
                all.push((
                    if first {
                        ID.into()
                    } else {
                        format!("{ID}-{}", model.backend)
                    },
                    port,
                    json!({
                        "name": if first { "The Forge".into() } else { format!("The Forge ({})", model.backend) },
                        "package": "@opencode/ai/providers/openai-compatible",
                        "settings": {"baseURL": Engine::new(port, None).endpoint()},
                        "models": {},
                    }),
                ));
                all.len() - 1
            }
        };
        all[at].2["models"][&model.alias] = entry;
    }
    all.into_iter().map(|(id, _, v)| (id, v)).collect()
}

/// What OpenCode needs in its configuration.
pub fn entry(cfg: &Config) -> Value {
    let map: serde_json::Map<_, _> = providers(cfg).into_iter().collect();
    json!({ "providers": map })
}

/// OpenCode reads `opencode.json` together with `opencode.jsonc`, so The Forge
/// uses the plain one and never has to rewrite a file with comments.
pub fn path() -> Result<PathBuf> {
    Ok(paths::config_home()?.join("opencode/opencode.json"))
}

/// Save the entry. Returns the file and whether it changed.
pub fn write(cfg: &Config) -> Result<(PathBuf, bool)> {
    let path = path()?;
    let old = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| path.display().to_string()),
    };
    let mut root: Value = match &old {
        Some(text) => serde_json::from_str(text).with_context(|| {
            format!(
                "{} is not plain JSON; add the output of `forge opencode config` to it by hand",
                path.display()
            )
        })?,
        None => json!({"$schema": "https://opencode.ai/config.json"}),
    };
    let root_map = root.as_object_mut();
    let list = root_map
        .map(|r| r.entry("providers").or_insert_with(|| json!({})))
        .and_then(Value::as_object_mut);
    ensure!(
        list.is_some(),
        "{} does not have the expected structure",
        path.display()
    );
    let list = list.expect("checked above");
    // Models that left the configuration must also leave OpenCode.
    list.retain(|id, _| id != ID && !id.starts_with(&format!("{ID}-")));
    list.extend(providers(cfg));
    let new = serde_json::to_string_pretty(&root)? + "\n";
    let changed = old.as_deref() != Some(&new);
    if changed {
        paths::replace(&path, new.as_bytes())?;
    }
    Ok((path, changed))
}

#[cfg(test)]
mod tests {
    use super::context;

    #[test]
    fn the_context_comes_from_the_arguments() {
        let args = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(context(&args("--kv int8 --max-context 65536")), 65536);
        assert_eq!(context(&args("--max-context=4096 --kv int8")), 4096);
        assert_eq!(context(&args("--kv int8")), 32768);
        assert_eq!(context(&args("--max-context")), 32768);
    }
}
