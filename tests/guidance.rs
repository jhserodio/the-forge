//! The guide and skills for agents point to things that exist.
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

const SKILLS: [&str; 3] = ["forge-performance", "forge-review", "forge-spec-plan"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}
fn names(folder: &Path) -> Vec<String> {
    let mut all: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    all.sort();
    all
}
fn guidance() -> Vec<PathBuf> {
    let skills = root().join(".agents/skills");
    let mut files = vec![root().join("AGENTS.md")];
    files.extend(SKILLS.map(|s| skills.join(s).join("SKILL.md")));
    files.push(skills.join("forge-review/references/contracts.md"));
    files
}

#[test]
fn every_skill_can_be_discovered() {
    assert_eq!(names(&root().join(".agents/skills")), SKILLS);
    for skill in SKILLS {
        let text = fs::read_to_string(root().join(".agents/skills").join(skill).join("SKILL.md"));
        let text = text.unwrap();
        let header = text.strip_prefix("---\n").unwrap();
        let (header, body) = header.split_once("\n---\n").unwrap();
        let field = |key: &str| {
            let line = header.lines().find_map(|l| l.strip_prefix(key));
            line.unwrap_or_else(|| panic!("{skill}: no {key}")).trim()
        };
        assert_eq!(field("name:"), skill);
        // The description is all an agent sees when it chooses: what for, and when not.
        let description = field("description:");
        assert!(
            description.len() < 1024 && !description.contains(": "),
            "{skill}"
        );
        assert!(body.trim_start().starts_with("# "), "{skill}");
        let guide = fs::read_to_string(root().join("AGENTS.md")).unwrap();
        assert!(guide.contains(&format!(".agents/skills/{skill}/SKILL.md")));
        // Claude Code reads the same file, not a copy.
        let linked = root().join(".claude/skills").join(skill).join("SKILL.md");
        assert_eq!(fs::read_to_string(linked).unwrap(), text);
    }
    assert!(root().join(".claude/skills").is_symlink());
    let claude = fs::read_to_string(root().join("CLAUDE.md")).unwrap();
    assert_eq!(claude, "@AGENTS.md\n");
}

#[test]
fn every_link_leads_somewhere() {
    for file in guidance() {
        let text = fs::read_to_string(&file).unwrap();
        for link in text.split("](").skip(1) {
            let link = link.split(')').next().unwrap();
            let path = link.split('#').next().unwrap();
            if !link.starts_with("http") && !path.is_empty() {
                let target = file.parent().unwrap().join(path);
                assert!(target.exists(), "{}: {link}", file.display());
            }
        }
    }
}

#[test]
fn every_test_it_names_exists() {
    let mut known = BTreeSet::new();
    for folder in ["src", "tests"] {
        for name in names(&root().join(folder)) {
            let text = fs::read_to_string(root().join(folder).join(name)).unwrap_or_default();
            let found = text.split("#[test]").skip(1).filter_map(|t| {
                let name = t.split_once("fn ")?.1;
                Some(name.split_once('(')?.0.to_owned())
            });
            known.extend(found);
        }
    }
    let mut named = 0;
    for file in guidance() {
        let text = fs::read_to_string(&file).unwrap();
        // Names of tests are sentences: at least three words.
        let quoted = text.split('`').skip(1).step_by(2);
        for name in quoted.filter(|q| {
            q.matches('_').count() > 2 && q.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        }) {
            assert!(known.contains(name), "{}: {name}", file.display());
            named += 1;
        }
    }
    assert!(named > 15, "{named}");
}
