//! The checks that the CI makes of a contribution.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

const ANA: &str = "Ana Conceição <ana@example.com>";

/// A repository with one signed commit, tagged `base`.
fn repository() -> TempDir {
    let dir = TempDir::new().unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    commit(&dir, "README.md", "Hello.\n", "docs: begin", ANA, Some(ANA));
    git(&dir, &["tag", "base"]);
    dir
}
fn git(dir: &TempDir, args: &[&str]) {
    let done = run(dir, "git", args, &[]);
    assert!(done.status.success(), "{args:?}: {done:?}");
}
fn run(dir: &TempDir, program: &str, args: &[&str], env: &[(&str, &str)]) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_EVENT_PATH")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_COMMITTER_NAME", "Someone")
        .env("GIT_COMMITTER_EMAIL", "someone@example.com")
        .envs(env.iter().copied())
        .output()
        .unwrap()
}
fn commit(dir: &TempDir, file: &str, text: &str, title: &str, author: &str, signer: Option<&str>) {
    fs::write(dir.path().join(file), text).unwrap();
    git(dir, &["add", "."]);
    let signer = signer.map_or(String::new(), |s| format!("\n\nSigned-off-by: {s}"));
    let message = format!("{title}{signer}");
    git(dir, &["commit", "-q", "--author", author, "-m", &message]);
}
fn script(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("ci").join(name);
    path.to_str().unwrap().into()
}
/// Whether the check passed, and what it said.
fn check(dir: &TempDir, name: &str, args: &[&str], env: &[(&str, &str)]) -> (bool, String) {
    let out = run(dir, &script(name), args, env);
    let text = String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap();
    (out.status.success(), text)
}

#[test]
fn each_author_signs_their_own_commits() {
    let dir = repository();
    let bia = "Bia <Bia@Example.com>";
    commit(&dir, "a", "1", "feat: one", ANA, Some(ANA));
    commit(
        &dir,
        "a",
        "2",
        "feat: two",
        bia,
        Some("Bia <bia@example.com>"),
    );
    let (ok, text) = check(&dir, "signoff.sh", &["base"], &[]);
    assert!(ok && text.contains("every commit (2)"), "{text}");
    commit(&dir, "a", "3", "feat: unsigned", ANA, None);
    commit(&dir, "a", "4", "feat: signed by another", bia, Some(ANA));
    let (ok, text) = check(&dir, "signoff.sh", &["base", "HEAD"], &[]);
    assert!(!ok && text.contains("2 of 4 commits"), "{text}");
    assert!(text.contains("Ana Conceição: feat: unsigned"), "{text}");
    assert!(text.contains("Bia: feat: signed by another"), "{text}");
    // An address that ends like the author's is of someone else.
    let mariana = Some("Mariana <mariana@example.com>");
    commit(&dir, "a", "6", "feat: similar", ANA, mariana);
    assert!(!check(&dir, "signoff.sh", &["HEAD~1"], &[]).0);
    // A mention in the text is not a sign-off.
    commit(
        &dir,
        "a",
        "5",
        &format!("feat: x\n\nSigned-off-by: {ANA}\n\nmore"),
        ANA,
        None,
    );
    assert!(!check(&dir, "signoff.sh", &["HEAD~1"], &[]).0);
}

#[test]
fn a_base_that_is_gone_means_every_commit() {
    let dir = repository();
    let zeros = "0".repeat(40);
    let (ok, text) = check(&dir, "signoff.sh", &[&zeros, "HEAD"], &[]);
    assert!(ok && text.contains("every commit (1)"), "{text}");
    commit(&dir, "a", "1", "feat: unsigned", ANA, None);
    assert!(!check(&dir, "signoff.sh", &[&zeros, "HEAD"], &[]).0);
}

#[test]
fn a_squash_made_by_github_keeps_the_sign_off_of_the_pull_request() {
    let dir = repository();
    let hidden = "Ana <1+ana@users.noreply.github.com>";
    let web = [("GIT_COMMITTER_EMAIL", "noreply@github.com")];
    for (signer, expected) in [
        (format!("\n\nSigned-off-by: {ANA}"), true),
        (String::new(), false),
    ] {
        let message = format!("feat: squashed (#1){signer}");
        let args = [
            "commit",
            "-q",
            "--allow-empty",
            "--author",
            hidden,
            "-m",
            &message,
        ];
        assert!(run(&dir, "git", &args, &web).status.success());
        assert_eq!(check(&dir, "signoff.sh", &["HEAD~1"], &[]).0, expected);
    }
}

#[test]
fn another_language_is_pointed_out_and_english_is_not() {
    let dir = repository();
    let wrong = [
        "run: rustup default stable || echo 'Falha ao instalar o Rust'", // language-data: example
        "bail!(\"modelo não encontrado\");",                             // language-data: example
        "// Abre a pasta quando o modelo termina",                       // language-data: example
        "let caminhoArquivo = 1;",                                       // language-data: example
        "echo \"Nenhum modelo ativo\"",                                  // language-data: example
        "No se pudo abrir el archivo",                                   // language-data: example
    ];
    let right = [
        "Written by José Conceição and João Araújo, from São Paulo.",
        "Open https://example.com.br/arquivo/nao-existe in the browser.", // language-data: example
        "The model para is modelled as an enum; a server in Los Angeles.",
        "let modelo = data[\"nome\"]; // language-data: key of an external file",
        "Stop, start, sleep, wake: the pasta recipe has no error.",
    ];
    let all: Vec<_> = wrong.iter().chain(&right).copied().collect();
    commit(
        &dir,
        "notes.txt",
        &all.join("\n"),
        "docs: add notes",
        ANA,
        None,
    );
    let (ok, text) = check(&dir, "language.py", &["base", "HEAD"], &[]);
    assert!(ok, "it never blocks: {text}");
    for (i, line) in wrong.iter().enumerate() {
        assert!(
            text.contains(&format!("notes.txt:{}:", i + 1)),
            "{line}\n{text}"
        );
    }
    assert!(text.contains("6 lines to look at"), "{text}");
}

#[test]
fn only_what_was_added_is_read_with_messages_and_new_files() {
    let dir = repository();
    let old = "# Configuração\n"; // language-data: example
    commit(&dir, "old.md", old, "docs: old", ANA, None);
    git(&dir, &["tag", "-f", "base"]);
    commit(
        &dir,
        "old.md",
        &format!("{old}New.\n"),
        "docs: improve",
        ANA,
        None,
    );
    let clean = check(&dir, "language.py", &["base"], &[]).1;
    assert!(clean.contains("No other language"), "{clean}");
    assert!(
        check(&dir, "language.py", &["--all"], &[])
            .1
            .contains("old.md:1:")
    );
    let title = "fix: corrige o erro"; // language-data: example
    commit(&dir, "b", "x", title, ANA, None);
    fs::write(dir.path().join("new file.sh"), "echo 1\n# não usar\n").unwrap(); // language-data: example
    let text = check(&dir, "language.py", &["base"], &[]).1;
    assert!(
        text.contains("commit ") && text.contains("new file.sh:2:"),
        "{text}"
    );
}

#[test]
fn hints_become_annotations_that_cannot_give_orders() {
    let dir = repository();
    let line = "x ::error::não 100%\n"; // language-data: example
    commit(&dir, "a,b.txt", line, "docs: x", ANA, None);
    let event = dir.path().join("event.json");
    let body = "Resumo\r\n::stop-commands::não"; // language-data: example
    let request = serde_json::json!({"pull_request": {"title": "Add x", "body": body}});
    fs::write(&event, request.to_string()).unwrap();
    let env = [
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_EVENT_PATH", event.to_str().unwrap()),
    ];
    let (ok, text) = check(&dir, "language.py", &["base", "HEAD"], &env);
    assert!(
        ok && text.contains("::warning file=a%2Cb.txt,line=1::"),
        "{text}"
    );
    assert!(
        text.contains("100%25") && text.contains("pull request body:"),
        "{text}"
    );
    let orders = text.lines().filter(|l| l.starts_with("::"));
    assert!(
        orders.into_iter().all(|l| l.starts_with("::warning file=")),
        "{text}"
    );
}

#[test]
fn the_workflows_are_pinned_and_only_read() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut actions = 0;
    for file in fs::read_dir(root.join(".github/workflows")).unwrap() {
        let text = fs::read_to_string(file.unwrap().path()).unwrap();
        assert!(text.contains("\npermissions:\n  contents: read\n"));
        assert!(!text.contains("pull_request_target") && !text.contains("secrets."));
        for line in text.lines().filter_map(|l| l.split_once("uses: ")) {
            let (action, version) = line
                .1
                .split_once(" # v")
                .expect("a version beside the commit");
            let commit = action.split_once('@').unwrap().1;
            assert!(commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(version.starts_with(|c: char| c.is_ascii_digit()));
            actions += 1;
        }
    }
    assert!(actions > 0);
}
