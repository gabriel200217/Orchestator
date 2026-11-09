use std::path::Path;
use std::process::Command;

use chrono::{DateTime, TimeZone, Utc};
use orchestator_core::CoreError;
use orchestator_core::ports::{GIT_UNAVAILABLE, VcsProvider};
use orchestator_git::GitCli;

fn git(dir: &Path, args: &[&str], date: Option<&str>) {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(dir);
    if let Some(d) = date {
        cmd.env("GIT_AUTHOR_DATE", d).env("GIT_COMMITTER_DATE", d);
    }
    let out = cmd.output().expect("git en el PATH");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"], None);
    git(dir.path(), &["config", "core.autocrlf", "false"], None);
    git(dir.path(), &["config", "user.email", "ana@x"], None);
    git(dir.path(), &["config", "user.name", "Ana"], None);
    dir
}

fn write(dir: &Path, name: &str, lines: usize) {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, "x\n".repeat(lines)).unwrap();
}

fn commit_all(dir: &Path, msg: &str, date: &str) {
    git(dir, &["add", "-A"], None);
    git(dir, &["commit", "-q", "-m", msg], Some(date));
}

fn utc(d: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(d).unwrap().with_timezone(&Utc)
}

#[test]
fn not_a_repo_and_missing_path_are_false() {
    let dir = tempfile::tempdir().unwrap();
    let cli = GitCli::new();
    assert!(!cli.is_repo(dir.path()).unwrap());
    assert!(!cli.is_repo(&dir.path().join("no-existe")).unwrap());
}

#[test]
fn missing_git_binary_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let cli = GitCli::with_program("git-que-no-existe", std::time::Duration::from_secs(10));
    assert_eq!(
        cli.is_repo(dir.path()),
        Err(CoreError::Vcs(GIT_UNAVAILABLE.into()))
    );
}

#[test]
fn repo_without_head_has_no_commits_and_pending_against_empty_tree() {
    let dir = repo();
    write(dir.path(), "a.txt", 3);
    git(dir.path(), &["add", "a.txt"], None);
    let cli = GitCli::new();
    assert!(cli.is_repo(dir.path()).unwrap());
    let from = Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap();
    assert!(
        cli.commits(dir.path(), from, Utc::now())
            .unwrap()
            .is_empty()
    );
    assert_eq!(cli.pending(dir.path()).unwrap().get("a.txt"), Some(&(3, 0)));
}

#[test]
fn commits_use_author_date_all_local_branches_and_skip_merges() {
    let dir = repo();
    let d = dir.path();
    write(d, "a.txt", 4);
    // Autor en enero, commit en marzo: cuenta en enero.
    git(d, &["add", "-A"], None);
    let mut cmd = Command::new("git");
    cmd.args(["commit", "-q", "-m", "c1"])
        .current_dir(d)
        .env("GIT_AUTHOR_DATE", "2026-01-10T10:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-03-01T10:00:00Z");
    assert!(cmd.output().unwrap().status.success());
    git(d, &["checkout", "-q", "-b", "feature"], None);
    write(d, "b.txt", 2);
    commit_all(d, "c2", "2026-01-11T10:00:00Z");
    git(d, &["checkout", "-q", "main"], None);
    write(d, "c.txt", 1);
    commit_all(d, "c3", "2026-01-12T10:00:00Z");
    git(
        d,
        &["merge", "-q", "--no-ff", "-m", "merge", "feature"],
        Some("2026-01-13T10:00:00Z"),
    );

    let cli = GitCli::new();
    let jan = cli
        .commits(d, utc("2026-01-01T00:00:00Z"), utc("2026-02-01T00:00:00Z"))
        .unwrap();
    assert_eq!(
        jan.len(),
        3,
        "c1, c2 (rama feature) y c3; el merge no cuenta"
    );
    assert!(jan.iter().all(|c| c.files.len() == 1));
    assert!(jan.iter().all(|c| c.author_email == "ana@x"));
    let only_11 = cli
        .commits(d, utc("2026-01-11T00:00:00Z"), utc("2026-01-12T00:00:00Z"))
        .unwrap();
    assert_eq!(only_11.len(), 1);
    assert_eq!(only_11[0].files[0].path, "b.txt");
    assert_eq!(only_11[0].files[0].added, 2);
}

#[test]
fn subfolder_limits_commits_and_pending() {
    let dir = repo();
    let d = dir.path();
    write(d, "fuera.txt", 1);
    write(d, "sub/dentro.txt", 2);
    commit_all(d, "c1", "2026-01-10T10:00:00Z");
    let cli = GitCli::new();
    let sub = d.join("sub");
    let all = cli
        .commits(
            &sub,
            utc("2026-01-01T00:00:00Z"),
            utc("2026-02-01T00:00:00Z"),
        )
        .unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].files.len(), 1, "solo el archivo de la subcarpeta");
    write(d, "fuera.txt", 5);
    write(d, "sub/dentro.txt", 4);
    let snap = cli.pending(&sub).unwrap();
    assert_eq!(snap.len(), 1);
}

#[test]
fn pending_includes_staged_and_unstaged_but_not_untracked() {
    let dir = repo();
    let d = dir.path();
    write(d, "a.txt", 2);
    write(d, "b.txt", 2);
    commit_all(d, "c1", "2026-01-10T10:00:00Z");
    write(d, "a.txt", 5); // no staged
    write(d, "b.txt", 3);
    git(d, &["add", "b.txt"], None); // staged
    write(d, "nuevo.txt", 9); // sin seguimiento
    let snap = GitCli::new().pending(d).unwrap();
    assert_eq!(snap.get("a.txt"), Some(&(3, 0)));
    assert_eq!(snap.get("b.txt"), Some(&(1, 0)));
    assert!(!snap.contains_key("nuevo.txt"));
}
