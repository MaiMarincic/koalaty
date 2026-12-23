//! What the top row shows: git state and the status lines
//! of user actions. Each is read by a short command on the space's machine.

use crate::core::Core;
use crate::ops::exec;
use anyhow::Result;

/// Seconds a status command may take.
const TIMEOUT: u32 = 20;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GitInfo {
    /// The top folder of the checkout the terminal is in, or its folder outside git.
    pub top: String,
    /// The main checkout of that repository. A worktree has another top than this.
    pub repo: String,
    /// Branch name, or a short commit id when detached.
    pub branch: String,
    pub ahead: u32,
    pub behind: u32,
    pub staged: u32,
    pub changed: u32,
    pub untracked: u32,
    pub conflicts: u32,
    /// Lines added and deleted against the last commit.
    pub added: u32,
    pub deleted: u32,
}

impl GitInfo {
    /// Reads `git status --porcelain=v2 --branch`.
    pub fn parse(output: &str) -> GitInfo {
        let mut info = GitInfo::default();
        let mut commit = "";
        for line in output.lines() {
            let mut words = line.split(' ');
            match (words.next(), words.next()) {
                (Some("#"), Some("branch.head")) => info.branch = words.next().unwrap_or("").to_string(),
                (Some("#"), Some("branch.oid")) => commit = words.next().unwrap_or(""),
                (Some("#"), Some("branch.ab")) => {
                    let count = |word: Option<&str>| word.and_then(|w| w.get(1..)?.parse().ok()).unwrap_or(0);
                    info.ahead = count(words.next());
                    info.behind = count(words.next());
                }
                (Some("1" | "2"), Some(xy)) => {
                    let mut xy = xy.chars();
                    info.staged += (xy.next() != Some('.')) as u32;
                    info.changed += (xy.next() != Some('.')) as u32;
                }
                (Some("u"), _) => info.conflicts += 1,
                (Some("?"), _) => info.untracked += 1,
                _ => {}
            }
        }
        if info.branch == "(detached)" {
            info.branch = commit.chars().take(7).collect();
        }
        info
    }
}

/// Where a space's first terminal is, as the Herdr app works it out: the
/// folder of what runs there, else the folder of the terminal's own
/// process, else the folder it started in.
pub struct Whereabouts {
    pub machine: String,
    /// The folder of the program in the foreground, when the core knows it.
    pub running: Option<String>,
    pub pid: Option<u64>,
    pub started: String,
    /// The home folder of this machine. A terminal there is in no checkout.
    pub home: String,
}

/// The folder a process is in, on Linux and on macOS.
const PROCESS_FOLDER: &str =
    "readlink \"/proc/$1/cwd\" 2>/dev/null || lsof -a -p \"$1\" -d cwd -Fn 2>/dev/null | sed -n 's/^n//p'";

/// The folder a terminal is in now.
pub async fn folder(core: &Core, at: &Whereabouts) -> Result<String> {
    let mut folder = at.running.clone().filter(|f| !f.is_empty());
    if let (None, Some(pid)) = (&folder, at.pid) {
        let found =
            exec(core, &at.machine, None, &["sh", "-c", PROCESS_FOLDER, "sh", &pid.to_string()], TIMEOUT).await?;
        folder = Some(found.stdout.trim().to_string()).filter(|f| f.starts_with('/'));
    }
    Ok(folder.unwrap_or_else(|| at.started.clone()))
}

/// The folder a terminal is in, and the top folder of its checkout when it is in one.
pub async fn top(core: &Core, at: &Whereabouts) -> Result<(String, Option<Checkout>)> {
    let machine = at.machine.as_str();
    let folder = folder(core, at).await?;
    if folder.is_empty() || (machine.is_empty() && folder == at.home) {
        return Ok((folder, None));
    }
    let argv = ["git", "-C", &folder, "rev-parse", "--path-format=absolute", "--show-toplevel", "--git-common-dir"];
    let out = exec(core, machine, None, &argv, TIMEOUT).await?;
    let checkout = (out.code == 0).then_some(out.stdout.as_str()).and_then(Checkout::parse);
    Ok((folder, checkout))
}

/// A checkout: its top folder, and the main checkout of its repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    pub top: String,
    pub repo: String,
}

impl Checkout {
    /// Reads the two lines of `git rev-parse --show-toplevel --git-common-dir`.
    /// The common folder of a worktree is the `.git` of the main checkout. A bare repository hidden beside its
    /// worktrees, `<project>/.bare`, is itself the repository of each of them: none is the main checkout.
    pub fn parse(out: &str) -> Option<Checkout> {
        let mut lines = out.lines().map(str::trim).filter(|line| !line.is_empty());
        let top = lines.next()?.to_string();
        let common = lines.next().unwrap_or("");
        let beside = common.strip_suffix("/.bare").is_some_and(|project| !project.is_empty());
        let main = common.strip_suffix("/.git").filter(|repo| !repo.is_empty());
        let repo = if beside { common } else { main.unwrap_or(&top) }.to_string();
        Some(Checkout { top, repo })
    }
}

/// The folder a repository is named after: its own, or for a bare one at `<project>/.bare` the project's.
pub fn project_folder(repo: &str) -> &str {
    repo.strip_suffix("/.bare").filter(|project| !project.is_empty()).unwrap_or(repo)
}

/// The project a space belongs to: its repository by name, so worktrees
/// and the same repository on another machine fall under one. Outside git
/// it is the folder's name.
pub fn project_name(repo: &str, home: &str) -> String {
    let repo = project_folder(repo);
    space_name("", Some(repo), repo, home)
}

/// What a space is called, as in the Herdr app: the name someone gave it,
/// else the checkout its first terminal is in, else its folder. The home
/// folder is `~`.
pub fn space_name(name: &str, top: Option<&str>, path: &str, home: &str) -> String {
    if !name.is_empty() {
        return name.to_string();
    }
    let folder = top.filter(|top| !top.is_empty()).unwrap_or(path);
    if folder.is_empty() || folder.trim_end_matches('/') == home.trim_end_matches('/') {
        return "~".to_string();
    }
    crate::state::folder_name(folder).to_string()
}

/// The checkout and git state of the folder a terminal is in. Outside git
/// only the folder is known. An error means the machine did not answer.
pub async fn git(core: &Core, at: &Whereabouts) -> Result<GitInfo> {
    let machine = at.machine.as_str();
    let (folder, checkout) = top(core, at).await?;
    let outside = GitInfo { top: folder.clone(), repo: folder.clone(), ..GitInfo::default() };
    let Some(Checkout { top, repo }) = checkout else { return Ok(outside) };
    let path = folder.as_str();
    let argv = ["git", "-C", path, "--no-optional-locks", "status", "--porcelain=v2", "--branch"];
    let out = exec(core, machine, None, &argv, TIMEOUT).await?;
    if out.code != 0 {
        return Ok(outside);
    }
    let mut info = GitInfo::parse(&out.stdout);
    (info.top, info.repo) = (top, repo);
    if let Ok(stat) =
        exec(core, machine, None, &["git", "-C", path, "--no-optional-locks", "diff", "--shortstat", "HEAD"], TIMEOUT)
            .await
    {
        (info.added, info.deleted) = shortstat(&stat.stdout);
    }
    Ok(info)
}

/// Lines added and deleted in `3 files changed, 20 insertions(+), 10 deletions(-)`.
pub fn shortstat(text: &str) -> (u32, u32) {
    let count = |word: &str| {
        let part = text.split(',').find(|part| part.contains(word));
        part.and_then(|p| p.split_whitespace().next()?.parse().ok()).unwrap_or(0)
    };
    (count("insertion"), count("deletion"))
}

/// A line of a program's output as text for a row of the screen: without the escape sequences that colour it or
/// move the cursor, and without other control characters.
pub fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            if !c.is_control() {
                out.push(c);
            }
            continue;
        }
        match chars.next() {
            // CSI: parameters, then one final character.
            Some('[') => while chars.next().is_some_and(|c| !('\x40'..='\x7e').contains(&c)) {},
            // OSC and the other strings: up to BEL or ESC \.
            Some(']' | 'P' | 'X' | '^' | '_') => {
                while let Some(c) = chars.next() {
                    if c == '\x07' || (c == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            // A character set: one more character.
            Some('(' | ')' | '*' | '+') => drop(chars.next()),
            _ => {}
        }
    }
    out
}

/// Runs a status line in the space's folder, with the folder's direnv
/// environment when it has one, so an AWS_PROFILE set for that folder applies.
/// Returns the first line of output, or of the error.
pub async fn status(core: &Core, machine: &str, path: &str, line: &str) -> String {
    let script = "if [ -f .envrc ] && command -v direnv >/dev/null 2>&1; \
                  then exec direnv exec . sh -c \"$1\"; else exec sh -c \"$1\"; fi";
    let cwd = Some(path).filter(|p| !p.is_empty());
    match exec(core, machine, cwd, &["sh", "-c", script, "sh", line], TIMEOUT).await {
        Ok(out) => {
            let first = |text: &str| {
                let lines = text.lines().map(plain);
                lines.map(|l| l.trim().to_string()).find(|l| !l.is_empty() && !l.starts_with("direnv:"))
            };
            match (out.code, first(&out.stdout)) {
                (0, Some(line)) => line,
                (0, None) => String::new(),
                (_, shown) => shown.or_else(|| first(&out.stderr)).unwrap_or_else(|| "failed".into()),
            }
        }
        Err(_) => "unreachable".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_belongs_to_the_project_of_its_repository() {
        let main = Checkout::parse("/w/app\n/w/app/.git\n").unwrap();
        assert_eq!((main.top.as_str(), main.repo.as_str()), ("/w/app", "/w/app"));
        let tree = Checkout::parse("/wt/app/feat-x\n/w/app/.git\n").unwrap();
        assert_eq!((tree.top.as_str(), tree.repo.as_str()), ("/wt/app/feat-x", "/w/app"));
        // A bare repository has no main checkout: the worktree stands for itself.
        assert_eq!(Checkout::parse("/wt/x\n/srv/app.git\n").unwrap().repo, "/wt/x");
        // One hidden beside its worktrees is their repository, named after the project. No worktree of it is
        // the main checkout, so each can be deleted.
        let beside = Checkout::parse("/w/app/feat-x\n/w/app/.bare\n").unwrap();
        assert_eq!((beside.top.as_str(), beside.repo.as_str()), ("/w/app/feat-x", "/w/app/.bare"));
        assert_eq!(project_name(&beside.repo, "/home/m"), "app");
        assert_eq!(Checkout::parse("/w/app/main\n/w/app/.bare\n").unwrap().repo, "/w/app/.bare");
        assert_eq!(
            (
                project_name(&tree.repo, "/home/m"),
                project_name("/home/m", "/home/m"),
                project_name("/w/notes/", "/home/m")
            ),
            ("app".into(), "~".into(), "notes".into())
        );
    }

    #[test]
    fn a_space_is_named_as_in_the_herdr_app() {
        let name = |name, top, path| space_name(name, top, path, "/home/m");
        assert_eq!(name("docs", Some("/w/app"), "/home/m"), "docs");
        assert_eq!(name("", Some("/w/app"), "/home/m"), "app");
        assert_eq!(name("", None, "/w/notes/"), "notes");
        assert_eq!(
            (name("", None, "/home/m"), name("", Some("/home/m"), "/w"), name("", None, "")),
            ("~".into(), "~".into(), "~".into())
        );
    }

    #[test]
    fn shortstat_reads_added_and_deleted_lines() {
        assert_eq!(shortstat(" 3 files changed, 20 insertions(+), 10 deletions(-)\n"), (20, 10));
        assert_eq!(shortstat(" 1 file changed, 1 deletion(-)"), (0, 1));
        assert_eq!(shortstat(""), (0, 0));
    }

    #[test]
    fn output_for_a_row_has_no_escape_sequences() {
        assert_eq!(plain("\x1b[31mdirenv: error\x1b[0m .envrc is blocked"), "direnv: error .envrc is blocked");
        assert_eq!(plain("\x1b[1;38;5;111m123456789012\x1b[m"), "123456789012");
        assert_eq!(plain("\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x07 \x1b(Bdone\r\x08"), "link done");
        assert_eq!(plain("plain äö ✓"), "plain äö ✓");
        // A sequence that is cut off takes the rest of the line with it, not the next line.
        assert_eq!(plain("ok \x1b[3"), "ok ");
    }

    #[test]
    fn git_status_is_counted() {
        let info = GitInfo::parse(
            "# branch.oid 1234567890abcdef\n# branch.head feat/login\n# branch.upstream origin/feat/login\n# branch.ab +2 -1\n\
             1 M. N... 100644 100644 100644 a b src/a.rs\n1 .M N... 100644 100644 100644 a b src/b.rs\n\
             1 MM N... 100644 100644 100644 a b src/c.rs\n2 R. N... 100644 100644 100644 a b R100 new\told\n\
             u UU N... 100644 100644 100644 100644 a b c d.rs\n? notes.txt\n? x\n",
        );
        let want = GitInfo {
            branch: "feat/login".into(),
            ahead: 2,
            behind: 1,
            staged: 3,
            changed: 2,
            untracked: 2,
            conflicts: 1,
            ..GitInfo::default()
        };
        assert_eq!(info, want);
        let detached = GitInfo::parse("# branch.oid 1234567890abcdef\n# branch.head (detached)\n");
        assert_eq!(detached.branch, "1234567");
    }
}
