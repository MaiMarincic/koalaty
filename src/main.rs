//! Koalaty: a keyboard-first terminal UI on herdr-core. This file reads the arguments, runs the commands for
//! scripts and starts the UI.

#[macro_use]
mod log;

mod actions;
mod agents;
mod app;
mod cli;
mod compat;
mod complete;
mod config;
mod core;
mod doctor;
mod hooks;
mod icons;
mod info;
mod keys;
mod links;
mod migrate;
mod modal;
mod nav;
mod ops;
mod panels;
mod plugins;
mod shared;
mod state;
mod store;
mod sync;
mod theme;
mod tty;
mod ui;
mod visual;
mod vt;

use anyhow::{Result, bail};
use std::io::IsTerminal;

const HELP: &str = "koalaty: a keyboard-first terminal UI on herdr-core

Usage: koalaty [--debug] [--no-plugins]
       koalaty --version | --help | --skill [koalaty|spin-off] [agents]
       koalaty doctor [--json] [--debug]
       koalaty plugins [check <folder> [--run] | allow <name>]
       koalaty spaces
       koalaty space [<folder>] [--on <machine>] [--name <name>] [-- command...]
       koalaty tab [--space <id>] [--name <name>] [command...]
       koalaty worktree <branch> [--base <ref>] [--space <id>] [--name <name>] [-- command...]
       koalaty here | agents | tabs [--space <id>] | layout [--on <machine>]
       koalaty split [--beside <target>] [--side right|down|left|up] [--name <name>] [-- command...]
       koalaty rename space <name> [--space <id>] | rename tab <name> [--tab <target>]
       koalaty close <target> | pin [<target>] | unpin [<target>]
       koalaty hooks [list | install <harness> | uninstall <harness> | script]

Spaces and machines live in the sidebar. Press ? in normal mode for keys.
Settings and your own keys go in ~/.config/koalaty/config.toml. HC_SESSION
and HC_SOCKET select the core. --skill prints the skill that teaches coding
agents to open tabs here: as a SKILL.md file, or with --skill agents as a
section for AGENTS.md. --skill spin-off prints the one with which an agent
hands a topic to another agent. Every command answers --help. hooks makes coding agents that do not report their
status by themselves report it: see koalaty hooks --help.

doctor checks the setup and prints what a bug report needs: the versions,
the core, the terminal, the config files and where the log is. Warnings
and errors go to that log. --debug, or KOALATY_LOG=debug, logs everything.

Spaces, tabs and splits are the Herdr desktop app's: both read and write the
core document herdr-app of the machine they are on. This koalaty matches
{matched}.

spaces and the commands under it are for coding agents and scripts, and print
JSON. here, tabs and agents say what is open, and layout prints the document
herdr-app as it is. split, rename, close and pin change it. A target is the
id of a tab or a pane, or a terminal's address or name. spaces lists every space. space opens a new one in a folder, on another
machine with --on. tab starts a command, or a shell, as a background
tab of a space. worktree makes a git worktree of the repository a space is
in, under ~/.herdr/worktrees/<repository>/<branch>, and opens a space in it
whose first tab runs the command, or a shell. A branch that exists is
checked out, a new one starts from --base, else from where the space is. A
branch that is checked out already gives the space of that checkout. They
write the layout themselves, so the result shows at once and no koalaty has
to run. The space of tab and worktree defaults to the one of the pane the command runs in
(KOALATY_SPACE). In a pane on another machine, they see that machine's
spaces.

Plugins are folders in ~/.config/koalaty/plugins. plugins lists them as
JSON, check reads one folder, allow loads one without the dialog.
--no-plugins, or KOALATY_NO_PLUGINS=1, starts without them.";

/// Says that a test did not run, past the capture of the test harness, so that a run without `hc`, `git` or
/// `python3` does not look like one that tested everything. With `KOALATY_TESTS_NO_SKIP` set, as in CI, it fails.
#[cfg(test)]
fn skip_test(test: &str, why: &str) {
    use std::io::Write;
    assert!(std::env::var_os("KOALATY_TESTS_NO_SKIP").is_none(), "{test} cannot run: {why}");
    let _ = writeln!(std::io::stderr(), "SKIPPED {test}: {why}");
}

#[tokio::main]
async fn main() -> Result<()> {
    // An argument that is not UTF-8 is read as far as it can be, not a panic.
    let args: Vec<String> = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    let (debug, args) = split_debug(args);
    // The command alone names the process in the log: what follows it may be someone's command line.
    let what = args.first().map_or("tui", |arg| arg.trim_start_matches('-'));
    let known = [
        "skill", "doctor", "plugins", "hooks", "spaces", "space", "tabs", "tab", "worktree", "layout", "here",
        "agents", "rename", "split", "close", "pin", "unpin", "version", "V", "help", "h",
    ];
    let what = if what == "no-plugins" { "tui" } else { what };
    log::init(debug, if known.contains(&what) || what == "tui" { what } else { "unknown command" });
    tty::install_panic_hook();
    let tui = what == "tui";
    let result = run(args).await;
    if let Err(error) = &result {
        log_error!("{}", for_log(error, tui));
    }
    result
}

/// Takes `--debug` out of the arguments. It is koalaty's own in front, and anywhere after `doctor` or
/// `--no-plugins`. After another command it may belong to a command line that is passed on.
fn split_debug(mut args: Vec<String>) -> (bool, Vec<String>) {
    let own = args.first().is_some_and(|first| ["--debug", "doctor", "--no-plugins"].contains(&first.as_str()));
    let before = args.len();
    if own {
        args.retain(|arg| arg != "--debug");
    }
    (args.len() != before, args)
}

/// An error that ends koalaty, as the log has it. The TUI's is written out: it is about the core, the terminal
/// or a file. That of a command may quote its arguments, and a config that is not TOML is quoted by its error,
/// so those are named without what they quote.
fn for_log(error: &anyhow::Error, tui: bool) -> String {
    if let Some(toml) = error.chain().find_map(|cause| cause.downcast_ref::<toml::de::Error>()) {
        let line = toml.message().lines().next().unwrap_or("not valid");
        return format!("the config file is not TOML: {line}");
    }
    match tui {
        true => format!("{error:#}"),
        false => "the command ended with an error".to_string(),
    }
}

async fn run(args: Vec<String>) -> Result<()> {
    let rest = || args.iter().skip(1).cloned().collect::<Vec<String>>();
    // Right after the command it is a question about the command. Later it may belong to a command line.
    if let (Some(command), Some("--help" | "-h")) = (args.first(), args.get(1).map(String::as_str))
        && let Some(usage) = cli::usage(command)
    {
        cli::print(&format!("{usage}\n"));
        return Ok(());
    }
    match args.first().map(String::as_str) {
        None => {}
        Some("--version" | "-V") => {
            cli::print(&format!("koalaty {}\n{}\n", env!("CARGO_PKG_VERSION"), compat::version()));
            return Ok(());
        }
        Some("--skill") => {
            cli::print(&agents::skill(&args[1..].iter().map(String::as_str).collect::<Vec<_>>())?);
            return Ok(());
        }
        Some("doctor") => return doctor::run(rest()).await,
        Some("hooks") => return hooks::run(rest()),
        Some("spaces") => return cli::spaces().await,
        Some("plugins") => return plugins::cli(rest()).await,
        Some("--no-plugins") => plugins::disable(),
        Some("space") => return cli::space(rest()).await,
        Some("tab") => return cli::tab(rest()).await,
        Some("worktree") => return cli::worktree(rest()).await,
        Some("layout") => return cli::layout(rest()).await,
        Some("here") => return cli::whereabouts(rest()).await,
        Some("tabs") => return cli::tabs(rest()).await,
        Some("agents") => return cli::agents(rest()).await,
        Some("rename") => return cli::rename(rest()).await,
        Some("split") => return cli::split(rest()).await,
        Some("close") => return cli::close(rest()).await,
        Some("pin") => return cli::pin(rest(), true).await,
        Some("unpin") => return cli::pin(rest(), false).await,
        Some("--help" | "-h") => {
            cli::print(&format!("{}\n", HELP.replace("{matched}", &compat::matched())));
            return Ok(());
        }
        Some(other) => bail!("unknown argument {other:?} (try --help)"),
    }
    let (config, problems) = config::Config::load()?;
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        bail!("koalaty needs a terminal");
    }
    config.dress();
    // Before the terminal is taken, so that a kill at any moment gives it back.
    let stop = tty::watch_signals(app::SIGNAL_GRACE)?;
    let (mut terminal, kitty) = tty::enter()?;
    log_info!(
        "terminal taken: kitty keyboard protocol {}",
        if kitty { "on" } else { "off, input mode ends on ctrl+\\" }
    );
    let result = app::run(&mut terminal, kitty, config, problems, stop).await;
    tty::leave();
    // Dropped, ratatui shows the cursor once more and prints when it cannot, which is a panic when the terminal's
    // window is gone. `leave` gave everything back already.
    std::mem::forget(terminal);
    if let Some(signal) = tty::signalled() {
        if let Err(error) = &result {
            log_error!("{error:#}");
        }
        tty::end_after_signal(signal, result.is_ok());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_is_taken_in_front_and_after_doctor_only() {
        let args = |words: &[&str]| words.iter().map(|word| word.to_string()).collect::<Vec<String>>();
        assert_eq!(split_debug(args(&["--debug"])), (true, args(&[])));
        assert_eq!(split_debug(args(&["--debug", "spaces"])), (true, args(&["spaces"])));
        assert_eq!(split_debug(args(&["doctor", "--json", "--debug"])), (true, args(&["doctor", "--json"])));
        assert_eq!(split_debug(args(&["--no-plugins", "--debug"])), (true, args(&["--no-plugins"])));
        assert_eq!(split_debug(args(&["doctor"])), (false, args(&["doctor"])));
        // What follows `tab` may be someone's command line.
        assert_eq!(
            split_debug(args(&["tab", "new", "--", "cargo", "--debug"])),
            (false, args(&["tab", "new", "--", "cargo", "--debug"]))
        );
    }

    #[test]
    fn an_error_is_logged_without_what_it_quotes() {
        let typed = anyhow::anyhow!("unknown argument \"hunter2\" (try --help)");
        assert_eq!(for_log(&typed, false), "the command ended with an error");
        let core = anyhow::anyhow!("no core at /run/x.sock");
        assert_eq!(for_log(&core, true), "no core at /run/x.sock");
        let config =
            config::Config::read("[[action]]\nsend = \"a secret\nname = 1").unwrap_err().context("in config.toml");
        let said = for_log(&config, true);
        assert!(said.starts_with("the config file is not TOML: ") && !said.contains("secret"), "{said}");
    }
}
