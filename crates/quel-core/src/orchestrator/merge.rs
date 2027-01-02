//! Real diff-verified `/merge` helper.
//! Refuses fake merges when 0 commits or empty diffs exist.

use anyhow::{Context, Result};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergePreview {
    pub branch: String,
    pub commit_count: usize,
    pub diff_stat: String,
    pub touched_files: Vec<String>,
    pub has_conflicts: bool,
}

use super::contained_git::{repo, run};

fn oid(s: &str) -> Result<&str> {
    anyhow::ensure!(matches!(s.len(), 40 | 64) && s.bytes().all(|c| c.is_ascii_hexdigit()));
    Ok(s)
}

const PREVIEW: &str = r#"
git check-ref-format "$1"
dest=$(git symbolic-ref HEAD)
base=$(git rev-parse --verify HEAD)
tip=$(git show-ref --verify --hash "$1")
mkdir /tmp/objects
export GIT_ALTERNATE_OBJECT_DIRECTORIES="$root/.git/objects" GIT_OBJECT_DIRECTORY=/tmp/objects
tree=$(git merge-tree --write-tree -- "$base" "$tip")
printf '%s\n' "$dest" "$base" "$tip" "$tree"
git rev-list --count "$base..$tip" --
git diff --no-ext-diff --no-textconv --stat "$base" "$tip" --
printf '\000'
git diff --no-ext-diff --no-textconv --name-only "$base" "$tip" --
"#;

struct Checked {
    preview: MergePreview,
    dest: String,
    base: String,
    tip: String,
    tree: String,
    root: [(u64, u64); 2],
}

fn check(root: &Path, branch: &str) -> Result<Checked> {
    anyhow::ensure!(
        !branch.is_empty() && !branch.starts_with('-') && !branch.chars().any(char::is_control),
        "invalid branch"
    );
    let id = repo(root)?;
    let out = run(
        root,
        false,
        PREVIEW,
        &[&format!("refs/heads/{branch}")],
        None,
    )?;
    let (header, files) = out.split_once('\0').context("missing preview")?;
    let mut lines = header.splitn(6, '\n');
    let dest = lines.next().context("missing HEAD")?;
    anyhow::ensure!(dest.starts_with("refs/heads/"));
    let base = oid(lines.next().context("missing base")?)?;
    let tip = oid(lines.next().context("missing tip")?)?;
    let tree = oid(lines.next().context("missing merge tree")?)?;
    let commit_count = lines.next().context("missing count")?.parse()?;
    anyhow::ensure!(commit_count > 0, "0 new commits");
    let diff_stat = lines.next().context("missing stat")?.trim().to_owned();
    anyhow::ensure!(!diff_stat.is_empty() && !files.is_empty(), "empty diff");
    Ok(Checked {
        dest: dest.into(),
        base: base.into(),
        tip: tip.into(),
        tree: tree.into(),
        root: id,
        preview: MergePreview {
            branch: branch.into(),
            commit_count,
            diff_stat,
            touched_files: files.lines().map(str::to_owned).collect(),
            has_conflicts: false,
        },
    })
}

pub fn preview_merge(root: &Path, branch: &str) -> Result<MergePreview> {
    Ok(check(root, branch)?.preview)
}

fn apply(root: &Path, c: Checked) -> Result<MergePreview> {
    anyhow::ensure!(repo(root)? == c.root);
    run(
        root,
        true,
        r#"
status=$(git status --porcelain --untracked-files=all --ignore-submodules=none)
test -z "$status"
test "$(git symbolic-ref HEAD)" = "$1"
test "$(git rev-parse --verify HEAD)" = "$2"
test "$(git show-ref --verify --hash "$3")" = "$4"
if git config --get "branch.${1#refs/heads/}.mergeOptions"; then exit 1; else test "$?" = 1; fi
git merge --no-overwrite-ignore --no-ff --no-edit --no-gpg-sign -- "$4"
test "$(git rev-parse HEAD^{tree})" = "$5"
"#,
        &[
            &c.dest,
            &c.base,
            &format!("refs/heads/{}", c.preview.branch),
            &c.tip,
            &c.tree,
        ],
        None,
    )?;
    Ok(c.preview)
}

pub fn execute_merge(root: &Path, branch: &str) -> Result<MergePreview> {
    apply(root, check(root, branch)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn git(repo_root: &Path, args: &[&str]) -> Result<String> {
        let out = crate::security::safe_git_command()
            .arg("-C")
            .arg(repo_root)
            .args(args)
            .output()
            .with_context(|| format!("git {args:?}"))?;
        if !out.status.success() {
            anyhow::bail!(
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn init_temp_repo() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quel-merge-{}", uuid::Uuid::now_v7()));
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]).unwrap();
        git(&dir, &["config", "user.name", "Quel Test"]).unwrap();
        git(&dir, &["config", "user.email", "test@quel.local"]).unwrap();
        fs::write(dir.join("README.md"), "# base\n").unwrap();
        git(&dir, &["add", "README.md"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "initial"]).unwrap();
        dir
    }

    #[test]
    fn merge_rejects_zero_commit_branch_and_merges_real_branch() {
        let repo = init_temp_repo();

        // 0-commit branch must be refused cleanly.
        git(&repo, &["branch", "empty-branch"]).unwrap();
        let err = execute_merge(&repo, "empty-branch").unwrap_err();
        assert!(err.to_string().contains("0 new commits"), "{err}");

        // Real 1-commit branch previews diff and merges cleanly.
        git(&repo, &["checkout", "-q", "-b", "feat/add-note"]).unwrap();
        fs::write(repo.join("note.txt"), "hello merge\n").unwrap();
        git(&repo, &["add", "note.txt"]).unwrap();
        git(&repo, &["commit", "-q", "-m", "add note"]).unwrap();
        let main_branch = git(&repo, &["rev-parse", "--abbrev-ref", "HEAD~1"])
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "master".into());
        let _ = main_branch;
        git(&repo, &["checkout", "-q", "-"]).unwrap();

        let preview = execute_merge(&repo, "feat/add-note").unwrap();
        assert_eq!(preview.commit_count, 1);
        assert_eq!(preview.touched_files, vec!["note.txt".to_string()]);
        assert!(!preview.has_conflicts);
        assert!(repo.join("note.txt").exists());

        let _ = fs::remove_dir_all(&repo);
    }

    #[test]
    fn merge_rejects_flag_injection_ranges_whitespace_and_unknown_refs() {
        let repo = init_temp_repo();
        for bad in [
            "",
            "   ",
            "--allow-unrelated-histories",
            "-s",
            "main..HEAD",
            "feat/a feat/b",
            "feat/a\n--exec=evil",
            "nonexistent-branch-xyz",
        ] {
            assert!(
                preview_merge(&repo, bad).is_err(),
                "expected preview_merge to reject `{bad}`"
            );
            assert!(
                execute_merge(&repo, bad).is_err(),
                "expected execute_merge to reject `{bad}`"
            );
        }
        let _ = fs::remove_dir_all(&repo);
    }
    #[test]
    fn containment_and_stale_preview() {
        use std::os::unix::fs::PermissionsExt;
        let repo = init_temp_repo();
        let host = tempfile::tempdir().unwrap();
        let sentinel = host.path().join("keep");
        fs::write(&sentinel, "keep").unwrap();
        git(&repo, &["checkout", "-qb", "topic"]).unwrap();
        fs::write(repo.join("change"), "first").unwrap();
        git(&repo, &["add", "."]).unwrap();
        git(&repo, &["commit", "-qm", "first"]).unwrap();
        git(&repo, &["checkout", "-q", "-"]).unwrap();
        let hook = repo.join(".git/hooks/pre-merge-commit");
        fs::write(&hook, "#!/bin/sh\\nexit 1\\n").unwrap();
        fs::set_permissions(hook, fs::Permissions::from_mode(0o700)).unwrap();
        git(&repo, &["config", "diff.external", "false"]).unwrap();
        run(
            &repo,
            true,
            r#"test ! -e "$1"; if echo modified > "$1"; then exit 1; fi"#,
            &[sentinel.to_str().unwrap()],
            None,
        )
        .unwrap();
        assert_eq!(fs::read(&sentinel).unwrap(), b"keep");
        git(&repo, &["config", "filter.fixture.clean", "false"]).unwrap();
        assert!(execute_merge(&repo, "topic").is_err());
        assert!(!repo.join("change").exists());
        git(&repo, &["config", "--unset", "filter.fixture.clean"]).unwrap();
        let preview = check(&repo, "topic").unwrap();
        git(&repo, &["branch", "-f", "topic", "HEAD"]).unwrap();
        assert!(apply(&repo, preview).is_err());
        assert!(!repo.join("change").exists());
        std::os::unix::fs::symlink(&repo, host.path().join("alias")).unwrap();
        assert!(super::repo(&host.path().join("alias")).is_err());
        fs::remove_dir_all(repo).unwrap();
    }

    #[test]
    fn missing_or_wrong_warden_cannot_launch_git() {
        use std::os::unix::fs::PermissionsExt;
        if let Some(root) = std::env::var_os("QUEL_TEST_DENY_ROOT") {
            let error = preview_merge(Path::new(&root), "topic").unwrap_err();
            assert!(error.to_string().contains("verified Warden"));
            return;
        }
        let repo = init_temp_repo();
        let bin = tempfile::tempdir().unwrap();
        for name in ["git", "warden"] {
            let path = bin.path().join(name);
            fs::write(
                &path,
                format!(
                    "#!/bin/sh\n/usr/bin/touch {}/unexpected\n",
                    bin.path().display()
                ),
            )
            .unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
            assert!(
                std::process::Command::new(std::env::current_exe().unwrap())
                    .arg("missing_or_wrong_warden_cannot_launch_git")
                    .env("PATH", bin.path())
                    .env("QUEL_TEST_DENY_ROOT", &repo)
                    .status()
                    .unwrap()
                    .success()
            );
            assert!(!bin.path().join("unexpected").exists());
        }
        fs::remove_dir_all(repo).unwrap();
    }
}
