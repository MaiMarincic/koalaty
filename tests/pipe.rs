//! A command whose reader left ends quietly: no panic, no crash file.

use std::process::{Command, Stdio};

#[test]
fn a_closed_pipe_ends_a_command_quietly() {
    let state = std::env::temp_dir().join(format!("koalaty-pipe-{}", std::process::id()));
    std::fs::create_dir_all(&state).unwrap();
    // --help and --skill print more than one line and need no core.
    for args in [&["--help"][..], &["--version"], &["--skill"], &["hooks", "--help"], &["doctor", "--help"]] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_koalaty"))
            .args(args)
            .env("XDG_STATE_HOME", &state)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // The reader leaves before a byte was read.
        drop(child.stdout.take());
        let done = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success() && said.is_empty(), "{args:?}: {:?} {said}", done.status);
    }
    // Every command answers --help, and none of them needs a core for it.
    for command in [
        "spaces", "space", "tab", "worktree", "layout", "here", "tabs", "agents", "split", "close", "pin", "plugins",
        "hooks", "doctor",
    ] {
        let done = Command::new(env!("CARGO_BIN_EXE_koalaty"))
            .args([command, "--help"])
            .env("XDG_STATE_HOME", &state)
            .env("HC_SESSION", "kt-polish-none")
            .env_remove("HC_SOCKET")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&done.stdout);
        assert!(done.status.success() && said.starts_with(&format!("Usage: koalaty {command}")), "{command}: {said}");
    }
    let left: Vec<_> = std::fs::read_dir(state.join("koalaty")).map(|dir| dir.flatten().collect()).unwrap_or_default();
    assert!(left.iter().all(|file| !file.file_name().to_string_lossy().starts_with("crash-")), "{left:?}");
    let _ = std::fs::remove_dir_all(&state);
}
