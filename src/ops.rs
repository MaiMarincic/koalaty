//! Work that runs on a machine through the core. It can take seconds, so the app runs it as a job.

use crate::core::Core;
use crate::state::LOCAL;
use anyhow::{Result, bail};
use base64::Engine;
use serde_json::{Value, json};

/// What a job has to tell when it is through.
#[derive(Debug)]
pub enum Outcome {
    Note(String),
    /// A worktree is ready, for the space with this id to open a space in.
    Worktree {
        from: String,
        worktree: Worktree,
    },
}

/// A git worktree a space can open in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: String,
    pub branch: String,
    /// The main checkout of its repository.
    pub repo: String,
    /// False when the branch already had a checkout, which is then the one given.
    pub created: bool,
    /// The files it got from the checkout it was made in.
    pub copied: Vec<String>,
    /// An `.envrc` is among them that direnv was not told to allow, see `COPY`.
    pub envrc_held: bool,
}

pub struct Output {
    pub code: i64,
    pub stdout: String,
    pub stderr: String,
}

fn decode(value: &Value) -> String {
    let bytes = base64::engine::general_purpose::STANDARD.decode(value.as_str().unwrap_or("")).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// `machine` as the core's `on` parameter.
fn on(machine: &str) -> Value {
    if machine == LOCAL { Value::Null } else { json!(machine) }
}

pub fn machine_label(machine: &str) -> &str {
    if machine == LOCAL { "this machine" } else { machine }
}

pub async fn exec(core: &Core, machine: &str, cwd: Option<&str>, argv: &[&str], timeout: u32) -> Result<Output> {
    let params = json!({"argv": argv, "cwd": cwd, "on": on(machine), "timeout": timeout});
    let r = core.call("machine.exec", params).await?;
    if r["timed_out"].as_bool() == Some(true) {
        log_warn!("a command run through machine.exec took longer than {timeout} s");
        bail!("`{}` took longer than {timeout} s", argv.join(" "));
    }
    Ok(Output { code: r["code"].as_i64().unwrap_or(-1), stdout: decode(&r["stdout"]), stderr: decode(&r["stderr"]) })
}

/// An absolute path from what a person typed: `~`, `~/x`, `x` (under home) or `/x`.
pub fn expand(path: &str, home: &str) -> String {
    let path = path.trim();
    match path.strip_prefix('~') {
        Some("") => home.to_string(),
        Some(rest) if rest.starts_with('/') => format!("{home}{rest}"),
        _ if path.starts_with('/') => path.to_string(),
        _ => format!("{home}/{path}"),
    }
}

/// The folder of a new space from what a person typed. A slash at the end, as tab completion leaves one, is not
/// part of it.
pub fn space_folder(path: &str, home: &str) -> String {
    let folder = expand(if path.trim().is_empty() { "~" } else { path }, home);
    match folder.trim_end_matches('/') {
        "" => "/".to_string(),
        trimmed => trimmed.to_string(),
    }
}

/// The folder name of a branch's worktree, as the Herdr app makes it:
/// what is not a letter, a digit, `.`, `_` or `-` becomes one `-`.
pub fn branch_folder(branch: &str) -> String {
    let mut name = String::new();
    for c in branch.chars() {
        match c.is_alphanumeric() || matches!(c, '.' | '_' | '-') {
            true => name.push(c),
            false if !name.ends_with('-') => name.push('-'),
            false => {}
        }
    }
    let name = name.trim_matches('-');
    if !name.is_empty() {
        return name.to_string();
    }
    // A name of signs only still gets a folder of its own.
    let hash = branch.chars().fold(2166136261u32, |hash, c| (hash ^ c as u32).wrapping_mul(16777619));
    format!("branch-{hash:08x}")
}

/// The checkout of `branch` in the output of `git worktree list --porcelain`.
pub fn checkout_of(list: &str, branch: &str) -> Option<String> {
    let wanted = format!("branch refs/heads/{branch}");
    list.split("\n\n").find_map(|record| {
        let mut lines = record.lines();
        let path = lines.next()?.strip_prefix("worktree ")?;
        lines.any(|line| line == wanted).then(|| path.to_string())
    })
}

/// Copies the files of `$3...` that are in `$1` and not in `$2` and prints each. An `.envrc` that came along is
/// allowed for direnv only when direnv allows the one it was copied from: `direnv exec` runs nothing in a folder
/// whose `.envrc` is blocked. Otherwise a file that nobody read, which any program may have put into the
/// checkout, would run in the next shell of the worktree. The status `HELD` says the copy was left blocked.
const COPY: &str = r#"src=$1; dst=$2; shift 2
held=0
for f; do
  if [ -e "$src/$f" ] && [ ! -e "$dst/$f" ]; then
    mkdir -p "$(dirname "$dst/$f")" && cp -R "$src/$f" "$dst/$f" || continue
    printf '%s\n' "$f"
    if [ "$f" = .envrc ] && command -v direnv >/dev/null 2>&1; then
      if direnv exec "$src" true >/dev/null 2>&1; then direnv allow "$dst" >/dev/null 2>&1; else held=3; fi
    fi
  fi
done
exit "$held""#;

/// Deletes the worktree `$2` of the repository `$1` with `git worktree remove`, which refuses one that has
/// changes or files git does not know. The files named after that are the ones koalaty copies into a new
/// worktree: a copy git does not track, and that is still the same as the one in the main checkout, is no change
/// of the user's, so it is set aside first. When git refuses all the same, the copies are put back.
const REMOVE: &str = r#"repo=$1; top=$2; shift 2
aside=$(mktemp -d) || exit 1
n=0
for f; do
  [ -e "$top/$f" ] && [ -e "$repo/$f" ] || continue
  git -C "$top" ls-files --error-unmatch -- "$f" >/dev/null 2>&1 && continue
  if [ -d "$top/$f" ]; then diff -r "$repo/$f" "$top/$f" >/dev/null 2>&1; else cmp -s "$repo/$f" "$top/$f"; fi || continue
  n=$((n + 1))
  mkdir "$aside/$n" && printf '%s' "$f" >"$aside/$n/name" && mv "$top/$f" "$aside/$n/file"
done
git -C "$repo" worktree remove "$top"
status=$?
if [ "$status" -ne 0 ]; then
  for kept in "$aside"/*; do
    [ -e "$kept/file" ] && mv "$kept/file" "$top/$(cat "$kept/name")"
  done
fi
rm -rf "$aside"
exit "$status""#;

/// Deletes a worktree, with the files of `copy` that koalaty put there and nobody changed. Nothing is forced:
/// git's refusal comes back as the output.
pub async fn remove_worktree(core: &Core, machine: &str, repo: &str, top: &str, copy: &[String]) -> Result<Output> {
    let mut argv = vec!["sh", "-c", REMOVE, "sh", repo, top];
    argv.extend(copy.iter().map(String::as_str));
    exec(core, machine, None, &argv, 60).await
}

/// The status of `COPY` after it copied an `.envrc` and did not allow it.
const HELD: i64 = 3;

/// What to say about a copied `.envrc` that direnv was not told to allow.
pub const ENVRC_HELD: &str = ".envrc was copied and not allowed: direnv does not allow the one it came from";

/// Makes a git worktree for `branch` the way the Herdr app does: in
/// `<directory>/<repository>/<branch>` on the machine, from the checkout
/// `folder` is in. A branch that exists, here or on origin, is checked out.
/// A new one starts from `base`, else from where that checkout is. A branch
/// that already has a checkout gives that checkout back.
pub async fn add_worktree(
    core: &Core,
    machine: &str,
    folder: &str,
    branch: &str,
    base: &str,
    directory: &str,
    copy: &[String],
) -> Result<Worktree> {
    let (branch, base) = (branch.trim(), base.trim());
    if branch.is_empty() || branch.starts_with('-') || base.starts_with('-') {
        bail!("the worktree needs a branch name");
    }
    let folder = Some(folder).filter(|f| !f.is_empty());
    let git = async |cwd: Option<&str>, args: &[&str], timeout: u32| {
        let argv: Vec<&str> = std::iter::once("git").chain(args.iter().copied()).collect();
        exec(core, machine, cwd, &argv, timeout).await
    };
    let found =
        git(folder, &["rev-parse", "--path-format=absolute", "--show-toplevel", "--git-common-dir"], 20).await?;
    let Some(checkout) = (found.code == 0).then_some(found.stdout.as_str()).and_then(crate::info::Checkout::parse)
    else {
        bail!("{} is in no git repository", folder.unwrap_or("the home folder"));
    };
    let (top, repo) = (checkout.top.as_str(), checkout.repo.as_str());
    let listed = git(Some(repo), &["-c", "core.quotePath=false", "worktree", "list", "--porcelain"], 20).await?;
    if let Some(path) = checkout_of(&listed.stdout, branch) {
        return Ok(Worktree {
            path,
            branch: branch.to_string(),
            repo: repo.to_string(),
            created: false,
            copied: Vec::new(),
            envrc_held: false,
        });
    }
    let home = exec(core, machine, None, &["sh", "-c", "printf %s \"$HOME\""], 20).await?;
    let home = home.stdout.trim();
    if home.is_empty() {
        bail!("cannot find the home folder of {}", machine_label(machine));
    }
    // A bare repository hidden beside its worktrees, `<project>/.bare`, is named after its project.
    let name = crate::state::folder_name(crate::info::project_folder(repo));
    let path = format!("{}/{name}/{}", expand(directory, home).trim_end_matches('/'), branch_folder(branch));
    let has = async |reference: String| {
        git(Some(repo), &["show-ref", "--verify", "--quiet", &reference], 20).await.is_ok_and(|out| out.code == 0)
    };
    let local = has(format!("refs/heads/{branch}")).await;
    let add: Vec<&str> = if local || (base.is_empty() && has(format!("refs/remotes/origin/{branch}")).await) {
        // Git makes the local branch of one that is only on origin.
        vec!["worktree", "add", &path, branch]
    } else {
        vec!["worktree", "add", "-b", branch, &path, if base.is_empty() { "HEAD" } else { base }]
    };
    let added = git(Some(top), &add, 600).await?;
    if added.code != 0 {
        log_warn!("git worktree add ended with status {}", added.code);
        bail!("{}", Some(added.stderr.trim()).filter(|e| !e.is_empty()).unwrap_or("git worktree add failed"));
    }
    let mut argv = vec!["sh", "-c", COPY, "sh", top, &path];
    argv.extend(copy.iter().map(String::as_str));
    let (copied, envrc_held) = match copy.is_empty() {
        true => (Vec::new(), false),
        false => exec(core, machine, None, &argv, 60)
            .await
            .map(|out| (out.stdout.lines().map(String::from).collect(), out.code == HELD))
            .unwrap_or_default(),
    };
    Ok(Worktree { path, branch: branch.to_string(), repo: repo.to_string(), created: true, copied, envrc_held })
}

/// What the bottom row says while a machine is added: its name, or its ssh target when it has none yet.
pub fn adding_machine(target: &str, name: &str) -> String {
    let shown = [name.trim(), target.trim()].into_iter().find(|text| !text.is_empty()).unwrap_or_default();
    format!("adding machine {shown}").trim_end().to_string()
}

pub async fn add_machine(core: &Core, target: &str, name: &str, via: &str) -> Result<Outcome> {
    let text = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
    let (target, name, via) = (text(target), text(name), text(via));
    if target.is_none() == via.is_none() {
        bail!("the machine needs an ssh target or a command, not both");
    }
    if via.is_some() && name.is_none() {
        bail!("a machine reached by a command needs a name");
    }
    let target = target.as_deref().unwrap_or("");
    let added = core
        .call("machine.add", json!({"target": Some(target).filter(|t| !t.is_empty()), "name": name, "via": via}))
        .await?;
    Ok(Outcome::Note(format!("added machine {}", added["name"].as_str().unwrap_or(target))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleting_a_worktree_takes_the_copies_nobody_changed_and_nothing_else() {
        let root = std::env::temp_dir().join(format!("koalaty-remove-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let main = root.join("main");
        std::fs::create_dir_all(main.join("config")).unwrap();
        let git = |folder: &std::path::Path, args: &[&str]| {
            let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
            let out = std::process::Command::new("git").arg("-C").arg(folder).args(identity).args(args).output();
            out.is_ok_and(|out| out.status.success())
        };
        if !git(&main, &["init", "-q", "-b", "main"]) {
            return crate::skip_test("deleting_a_worktree_takes_the_copies_nobody_changed_and_nothing_else", "no git");
        }
        // Neither file is ignored, so git counts a copy of them as a file it does not know.
        for file in [".env", "config/local.toml"] {
            std::fs::write(main.join(file), "secret").unwrap();
        }
        std::fs::write(main.join("tracked"), "x").unwrap();
        assert!(git(&main, &["add", "tracked"]) && git(&main, &["commit", "-q", "-m", "one"]));
        let made = |name: &str| {
            let tree = root.join(name);
            assert!(git(&main, &["worktree", "add", "-q", tree.to_str().unwrap(), "-b", name]));
            std::fs::create_dir_all(tree.join("config")).unwrap();
            for file in [".env", "config/local.toml"] {
                std::fs::copy(main.join(file), tree.join(file)).unwrap();
            }
            tree
        };
        let remove = |tree: &std::path::Path| {
            let out = std::process::Command::new("sh")
                .args(["-c", REMOVE, "sh"])
                .args([&main, tree])
                .args([".env", "config", "tracked", "missing"])
                .output()
                .unwrap();
            (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
        };
        // Only koalaty's copies are in the way: the worktree goes.
        let clean = made("clean");
        let (gone, said) = remove(&clean);
        assert!(gone && !clean.exists(), "{said}");
        // A copy that was changed is the user's: git refuses, and every file is where it was.
        let changed = made("changed");
        std::fs::write(changed.join(".env"), "another secret").unwrap();
        let (gone, said) = remove(&changed);
        assert!(!gone && said.contains("untracked"), "{said}");
        assert_eq!(std::fs::read_to_string(changed.join(".env")).unwrap(), "another secret");
        assert_eq!(std::fs::read_to_string(changed.join("config/local.toml")).unwrap(), "secret");
        // So is a file of the user's own beside untouched copies.
        let own = made("own");
        std::fs::write(own.join("notes.txt"), "mine").unwrap();
        let (gone, _) = remove(&own);
        assert!(!gone && own.join("notes.txt").exists() && own.join(".env").exists());
        assert!(own.join("config/local.toml").exists() && own.join("tracked").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_copied_envrc_is_allowed_only_when_its_source_is() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("koalaty-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (bin, src) = (root.join("bin"), root.join("src"));
        for folder in [&bin, &src, &src.join("config")] {
            std::fs::create_dir_all(folder).unwrap();
        }
        // A direnv that allows what `allowed` names and writes down what it was asked.
        let direnv = "#!/bin/sh\necho \"$*\" >> \"$LOG\"\ncase $1 in exec) grep -qx \"$2\" \"$ALLOWED\" ;; esac\n";
        std::fs::write(bin.join("direnv"), direnv).unwrap();
        std::fs::set_permissions(bin.join("direnv"), std::fs::Permissions::from_mode(0o755)).unwrap();
        for file in [".envrc", ".env", "config/local.toml"] {
            std::fs::write(src.join(file), "x").unwrap();
        }
        let (log, allowed) = (root.join("log"), root.join("allowed"));
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let copy = |dst: &str, path: &str| {
            let _ = std::fs::remove_file(&log);
            let out = std::process::Command::new("sh")
                .args(["-c", COPY, "sh"])
                .args([&src, &root.join(dst)])
                .args([".env", ".envrc", "config/local.toml", "missing"])
                .env("PATH", path)
                .env("LOG", &log)
                .env("ALLOWED", &allowed)
                .output()
                .unwrap();
            let asked = std::fs::read_to_string(&log).unwrap_or_default();
            (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code(), asked)
        };
        // direnv does not allow the checkout's own: the copy is there and stays blocked.
        std::fs::write(&allowed, "").unwrap();
        std::fs::create_dir_all(root.join("held")).unwrap();
        let (copied, status, asked) = copy("held", &path);
        assert_eq!((copied.as_str(), status), (".env\n.envrc\nconfig/local.toml\n", Some(HELD as i32)));
        assert_eq!(asked, format!("exec {} true\n", src.display()));
        assert!(root.join("held/.envrc").is_file() && root.join("held/config/local.toml").is_file());
        // It allows it: the copy is allowed too.
        std::fs::write(&allowed, format!("{}\n", src.display())).unwrap();
        std::fs::create_dir_all(root.join("free")).unwrap();
        let (copied, status, asked) = copy("free", &path);
        assert_eq!((copied.lines().count(), status), (3, Some(0)));
        assert_eq!(asked, format!("exec {} true\nallow {}\n", src.display(), root.join("free").display()));
        // A file git brought is not written over, and then direnv is not asked.
        let (copied, status, asked) = copy("free", &path);
        assert_eq!((copied.as_str(), status, asked.as_str()), ("", Some(0), ""));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_job_of_adding_a_machine_names_it_once() {
        assert_eq!(adding_machine("me@box", ""), "adding machine me@box");
        assert_eq!(adding_machine("me@box", " box "), "adding machine box");
        assert_eq!(adding_machine("", "far"), "adding machine far");
        assert_eq!(adding_machine("", ""), "adding machine");
    }

    #[test]
    fn a_branch_gets_the_folder_the_herdr_app_gives_it() {
        assert_eq!(branch_folder("feat/login"), "feat-login");
        assert_eq!(branch_folder("fix//a b_c.d"), "fix-a-b_c.d");
        assert_eq!(branch_folder("/\u{17e}ir/"), "\u{17e}ir");
        assert_eq!(branch_folder("@{}"), branch_folder("@{}"));
        assert!(branch_folder("@").starts_with("branch-") && branch_folder("@") != branch_folder("+"));
    }

    #[test]
    fn a_branch_that_is_checked_out_is_found() {
        let list = "worktree /w/alpha\nHEAD 1\nbranch refs/heads/main\n\nworktree /wt/alpha/feat-login\nHEAD 2\nbranch refs/heads/feat/login\n\nworktree /wt/alpha/x\nHEAD 3\ndetached\n";
        assert_eq!(checkout_of(list, "feat/login").as_deref(), Some("/wt/alpha/feat-login"));
        assert_eq!(checkout_of(list, "main").as_deref(), Some("/w/alpha"));
        assert_eq!(checkout_of(list, "feat"), None);
    }

    #[test]
    fn typed_paths_become_absolute() {
        assert_eq!(expand("~", "/home/m"), "/home/m");
        assert_eq!(expand("~/Projects/x", "/home/m"), "/home/m/Projects/x");
        assert_eq!(expand(" /srv/x ", "/home/m"), "/srv/x");
        assert_eq!(expand("Projects/x", "/home/m"), "/home/m/Projects/x");
        // A new space's folder has no slash at its end, whatever completion left there.
        assert_eq!(space_folder("~/Projects/webapp/", "/home/m"), "/home/m/Projects/webapp");
        assert_eq!(space_folder("/srv/x//", "/home/m"), "/srv/x");
        assert_eq!((space_folder("", "/home/m"), space_folder(" ", "/home/m")), ("/home/m".into(), "/home/m".into()));
        assert_eq!((space_folder("/", "/home/m"), space_folder("~/", "/home/m")), ("/".into(), "/home/m".into()));
    }
}
