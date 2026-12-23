//! `koalaty hooks` against a home folder made for the test: what is written, what is left alone.

use super::*;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicU32, Ordering};

/// A home folder of its own for a test, gone when the test ends.
struct Home(PathBuf);

/// 2026-12-17 22:15:30 UTC.
const NOW: u64 = 1_797_545_730;

impl Home {
    fn new() -> Home {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("koalaty-hooks-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Home(path)
    }

    fn env(&self) -> Env {
        Env { home: self.0.clone(), vars: HashMap::new(), path: Vec::new(), now: NOW }
    }

    fn put(&self, file: &str, text: &str) -> PathBuf {
        let path = self.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    fn get(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    }

    fn has(&self, file: &str) -> bool {
        self.0.join(file).exists()
    }

    /// The names in a folder, sorted.
    fn names(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.0.join(folder))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// A program on the path of `env` that says `version`.
    fn program(&self, env: &mut Env, name: &str, version: &str) {
        let file = self.put(&format!("bin/{name}"), &format!("#!/bin/sh\necho '{version}'\n"));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        env.path = vec![self.0.join("bin")];
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(env: &Env, line: &str) -> serde_json::Value {
    let args: Vec<String> = line.split_whitespace().map(String::from).collect();
    run_in(env, &args).unwrap_or_else(|e| panic!("{line}: {e:#}")).0
}

fn fails(env: &Env, line: &str) -> String {
    let args: Vec<String> = line.split_whitespace().map(String::from).collect();
    format!("{:#}", run_in(env, &args).err().unwrap_or_else(|| panic!("{line} should fail")))
}

/// A harness's row of `koalaty hooks list`.
fn row(env: &Env, id: &str) -> serde_json::Value {
    run(env, "list")["harnesses"].as_array().unwrap().iter().find(|row| row["harness"] == id).unwrap().clone()
}

/// The wiring of a harness with a script at a fixed path.
fn wiring(events: &str) -> Json {
    Json::parse(events).unwrap().replaced(PLACE, "/data/koalaty/hooks/koalaty-status.sh")
}

fn gemini() -> Json {
    wiring(include_str!("../../hooks/gemini.json"))
}

fn claude() -> Json {
    wiring(include_str!("../../hooks/claude.json"))
}

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// `text` with the value of its `hooks` key cut out, to compare what is around it.
fn around_hooks(text: &str) -> String {
    let doc = Document::parse(text).unwrap();
    let hooks = doc.members.iter().find(|member| member.key.value == "hooks").unwrap();
    format!("{}<hooks>{}", &text[..hooks.value_at], &text[hooks.end..])
}

// ---- JSON that keeps its spelling ----

#[test]
fn json_comes_back_as_it_was_spelled() {
    let text = r#"{"zeta": 123456789012345678901234567890, "alpha": [true, null, -2, 1.50, 1e5, 18446744073709551615], "mid": {"b": "x\ny \u00e9 \/ \ud83d\ude00", "a": {}, "e": []}}"#;
    let json = Json::parse(text).unwrap();
    let Json::Object(top) = &json else { panic!("an object") };
    assert_eq!(top.iter().map(|(key, _)| key.value.as_str()).collect::<Vec<_>>(), ["zeta", "alpha", "mid"]);
    // On one line every number and string is as it was written.
    let compact = json.print(None, "");
    assert_eq!(compact, text.replace(": ", ":").replace(", ", ","));
    // On lines of its own it means the same, and the spellings are still there.
    let pretty = json.print(Some("\t"), "");
    assert_eq!(Json::parse(&pretty).unwrap(), json);
    for spelled in [
        "123456789012345678901234567890",
        "1.50",
        "1e5",
        r#""x\ny \u00e9 \/ \ud83d\ude00""#,
        "\n\t\"mid\": {\n\t\t\"b\"",
        "\"a\": {}",
        "\"e\": []",
    ] {
        assert!(pretty.contains(spelled), "{spelled} in {pretty}");
    }
    // Keys in another order mean the same. Other values do not.
    assert_eq!(
        Json::parse(r#"{"a": 1, "b": [1, {"c": 2, "d": 3}]}"#).unwrap(),
        Json::parse(r#"{"b":[1,{"d":3,"c":2}],"a":1}"#).unwrap()
    );
    assert_ne!(Json::parse(r#"{"a": 1, "b": 2}"#).unwrap(), Json::parse(r#"{"a": 1, "b": 3}"#).unwrap());
    assert_ne!(Json::parse("[1, 2]").unwrap(), Json::parse("[2, 1]").unwrap());
    for (number, good) in [
        ("0", true),
        ("-0.5e-7", true),
        ("1E+400", true),
        ("10", true),
        ("01", false),
        ("1.", false),
        (".5", false),
        ("1e", false),
        ("--1", false),
        ("+1", false),
    ] {
        assert_eq!(Json::parse(number).is_ok(), good, "{number}");
    }
    // A string is compared by what it says, not by how it is spelled.
    assert_eq!(Json::parse(r#""\u00e9\/""#).unwrap(), Json::parse("\"\u{e9}/\"").unwrap());
    let Json::Text(text) = Json::parse(r#""a\/b\u0041""#).unwrap() else { panic!("a string") };
    assert_eq!(text.value, "a/bA");
    // A string koalaty writes is escaped.
    assert_eq!(Json::Text("a\"b\\c\n".into()).print(None, ""), r#""a\"b\\c\n""#);
}

#[test]
fn what_is_no_json_is_refused() {
    for bad in [
        "",
        "{",
        "{\"a\": 1,}",
        "{\"a\" 1}",
        "{a: 1}",
        "[1,]",
        "[1 2]",
        "01",
        "1.",
        "-",
        "nul",
        "\"a",
        "\"\\x\"",
        "{} x",
        "\u{feff}{}",
        "{ // c\n}",
        "{\"a\": 1} {}",
    ] {
        assert!(Json::parse(bad).is_err(), "{bad:?}");
    }
    assert!(Json::parse(&("[".repeat(200) + &"]".repeat(200))).is_err());
    assert!(Document::parse("[]").is_err() && Document::parse("3").is_err());
    let error = format!("{:#}", Json::parse("{\n\"a\": 1,\n\"b\": tru\n}").unwrap_err());
    assert!(error.contains("line 3"), "{error}");
    let doc = Document::parse(" {\"a\": [1, {\"hooks\": 2}], \"hooks\" : {\"x\": 1} }\n").unwrap();
    let text = " {\"a\": [1, {\"hooks\": 2}], \"hooks\" : {\"x\": 1} }\n";
    assert_eq!((doc.open, &text[doc.close..=doc.close], doc.members.len()), (1, "}", 2));
    let hooks = &doc.members[1];
    assert_eq!((&text[hooks.key_at..hooks.key_at + 7], &text[hooks.value_at..hooks.end]), ("\"hooks\"", "{\"x\": 1}"));
}

// ---- merging ----

#[test]
fn hooks_go_into_an_empty_or_missing_settings_file() {
    for old in ["", "  \n", "{}", "{}\n", "{\n}\n"] {
        let new = merged(old, Some(&gemini())).unwrap().unwrap();
        let json = value(&new);
        assert_eq!(
            json["hooks"]["BeforeAgent"][0]["hooks"][0]["command"],
            "/data/koalaty/hooks/koalaty-status.sh gemini working"
        );
        assert_eq!(
            json["hooks"]["Notification"][0]["hooks"][0]["command"],
            "/data/koalaty/hooks/koalaty-status.sh gemini notify"
        );
        assert_eq!(json.as_object().unwrap().len(), 1);
        assert!(new.starts_with("{\n  \"hooks\": {\n    \"SessionStart\": [\n      {\n"), "{new}");
        // A file that ended without a line end still does.
        assert_eq!(new.ends_with('\n'), old != "{}", "{old:?}");
        // Out again, an object that was there is as it was.
        let out = merged(&new, None).unwrap().unwrap();
        assert_eq!(out, if old.starts_with("{}") { old } else { "{}\n" });
    }
    assert_eq!(merged("", None).unwrap(), None);
}

#[test]
fn only_the_hooks_change_and_the_rest_stays_byte_for_byte() {
    // Compact, oddly laid out, with tabs, with Windows line ends, with numbers and strings no reader keeps.
    let files = [
        r#"{"theme":"dark","big":123456789012345678901234567890,"n":1e5,"s":"\u00e9\/","list":[1,2,3]}"#,
        "{\"theme\" :\"dark\",\n\n      \"list\": [1,\n2,   3],\"deep\":{\"a\":{ \"b\":[ ] }}   ,\n \"last\":1.0\n\n}\n\n",
        "{\n\t\"model\": \"x\",\n\t\"env\": {\"A\": \"1\", \"B\": \"2\"}\n}\n",
        "{\r\n    \"model\": \"x\",\r\n    \"big\": 1.2345678901234567890123456789e+400\r\n}\r\n",
        "\n\n  {\"a\":1}",
    ];
    for old in files {
        let new = merged(old, Some(&claude())).unwrap().unwrap();
        // What was there is there still, to the byte, and the hooks come after it.
        let cut = old.rfind('}').unwrap();
        let kept = old[..cut].trim_end();
        assert!(new.starts_with(kept), "{old:?} -> {new:?}");
        assert!(new.ends_with(&old[kept.len()..]), "{old:?} -> {new:?}");
        assert!(has_ours(&new) && new.contains("\"/data/koalaty/hooks/koalaty-status.sh claude-code done\""), "{new}");
        // A second install changes nothing, and taking them out gives the file back.
        assert_eq!(merged(&new, Some(&claude())).unwrap(), None);
        assert_eq!(merged(&new, None).unwrap().unwrap(), old);
    }
    // A file on one line stays on one line, one on several gets the hooks at its indent.
    let one = merged(files[0], Some(&gemini())).unwrap().unwrap();
    assert!(
        !one.contains('\n') && one.contains(r#"[1,2,3],"hooks":{"SessionStart":[{"hooks":[{"name":"koalaty-status","#),
        "{one}"
    );
    let tabs = merged(files[2], Some(&gemini())).unwrap().unwrap();
    assert!(tabs.contains("\"2\"},\n\t\"hooks\": {\n\t\t\"SessionStart\": [\n\t\t\t{\n"), "{tabs}");
}

#[test]
fn hooks_that_are_there_keep_their_place_and_their_spelling() {
    let old = r#"{
  "theme": "dark",
  "hooks": {
    "Stop": [{"hooks": [{"type": "command", "command": "notify-send \u00e9 done", "timeout": 1e1}]}],
    "SessionStart": [
      {
        "matcher": "^(startup|resume|clear|compact|fork)$",
        "hooks": [{"type": "command", "command": "bash '/home/me/.claude/hooks/herdr-agent-state.sh' session", "timeout": 10}]
      }
    ]
  },
  "permissions": {"allow": ["Bash(ls:*)"]},
  "big": 123456789012345678901234567890,
  "model": "opus"
}
"#;
    let new = merged(old, Some(&claude())).unwrap().unwrap();
    // Around the hooks not a byte moved.
    assert_eq!(around_hooks(&new), around_hooks(old));
    let (was, is) = (value(old), value(&new));
    // The other hooks stay first in their events, koalaty's come after them.
    assert_eq!(is["hooks"]["Stop"][0], was["hooks"]["Stop"][0]);
    assert_eq!(is["hooks"]["Stop"][1]["hooks"][0]["command"], "/data/koalaty/hooks/koalaty-status.sh claude-code done");
    assert_eq!(is["hooks"]["SessionStart"][0], was["hooks"]["SessionStart"][0]);
    assert_eq!(is["hooks"]["SessionStart"][1]["matcher"], "startup|resume|clear");
    // The events that were there keep their order, new ones follow.
    let place = |key: &str| new.find(&format!("\"{key}\"")).unwrap();
    assert!(place("Stop") < place("SessionStart") && place("SessionStart") < place("UserPromptSubmit"));
    // Inside the hooks, numbers and strings are as they were written.
    assert!(new.contains(r#""notify-send \u00e9 done""#) && new.contains("\"timeout\": 1e1"), "{new}");
    // Taking them out again leaves the hooks that were there, and the rest untouched.
    let out = merged(&new, None).unwrap().unwrap();
    assert_eq!(around_hooks(&out), around_hooks(old));
    assert_eq!(Json::parse(&out).unwrap(), Json::parse(old).unwrap());
    assert!(out.contains(r#""notify-send \u00e9 done""#) && out.contains("\"timeout\": 1e1"));
}

#[test]
fn installing_twice_changes_nothing_however_the_file_is_laid_out() {
    for wiring in [gemini(), claude(), wiring(include_str!("../../hooks/qwen.json"))] {
        let once = merged("{\"a\": 1}", Some(&wiring)).unwrap().unwrap();
        assert_eq!(merged(&once, Some(&wiring)).unwrap(), None);
        // A formatter went over the file: the hooks still say the same.
        let pretty = serde_json::to_string_pretty(&value(&once)).unwrap();
        let compact = value(&once).to_string();
        let escaped = once.replace("/koalaty/hooks/", "\\/koalaty\\/hooks\\/");
        for laid_out in [pretty, compact, escaped] {
            assert_eq!(merged(&laid_out, Some(&wiring)).unwrap(), None, "{laid_out}");
            assert!(has_ours(&laid_out));
        }
        // Nor does taking out what is not there change anything.
        assert_eq!(merged("{\n  \"a\": 1\n}\n", None).unwrap(), None);
    }
}

#[test]
fn hooks_of_an_older_koalaty_are_replaced_not_doubled() {
    // Another data folder, an event koalaty no longer uses, and a group shared with someone's own hook.
    let old = r#"{
  "hooks": {
    "BeforeAgent": [
      {"hooks": [{"type": "command", "command": "/old/share/koalaty/hooks/koalaty-status.sh gemini working"}]}
    ],
    "BeforeModel": [
      {"hooks": [{"type": "command", "command": "'/old dir/koalaty/hooks/koalaty-status.sh' gemini working"}]}
    ],
    "AfterAgent": [
      {"hooks": [
        {"type": "command", "command": "/old/share/koalaty/hooks/koalaty-status.sh gemini done"},
        {"type": "command", "command": "say finished"}
      ]}
    ]
  }
}"#;
    let new = merged(old, Some(&gemini())).unwrap().unwrap();
    let json = value(&new);
    assert!(!new.contains("/old"), "{new}");
    assert!(json["hooks"].get("BeforeModel").is_none());
    assert_eq!(json["hooks"]["BeforeAgent"].as_array().unwrap().len(), 1);
    assert_eq!(
        json["hooks"]["AfterAgent"][0]["hooks"],
        serde_json::json!([{"type": "command", "command": "say finished"}])
    );
    assert_eq!(
        json["hooks"]["AfterAgent"][1]["hooks"][0]["command"],
        "/data/koalaty/hooks/koalaty-status.sh gemini done"
    );
    assert_eq!(new.matches(MARK).count(), 7);
    assert_eq!(merged(&new, Some(&gemini())).unwrap(), None);
    // Out again: only the other hook is left.
    let out = value(&merged(&new, None).unwrap().unwrap());
    assert_eq!(
        out,
        serde_json::json!({"hooks": {"AfterAgent": [{"hooks": [{"type": "command", "command": "say finished"}]}]}})
    );
}

#[test]
fn taking_the_hooks_out_leaves_no_empty_shell() {
    // The key goes with its comma, wherever it is among the others.
    for old in ["{\"a\": 1}", "{\n  \"a\": 1,\n  \"b\": [2]\n}\n"] {
        let new = merged(old, Some(&gemini())).unwrap().unwrap();
        assert_eq!(merged(&new, None).unwrap().unwrap(), old);
    }
    let script = "/x/koalaty/hooks/koalaty-status.sh";
    let first = format!(
        "{{\n  \"hooks\": {{\"Stop\": [{{\"hooks\": [{{\"command\": \"{script} a done\"}}]}}]}},\n  \"b\": 2,\n  \"c\": 3\n}}\n"
    );
    assert_eq!(merged(&first, None).unwrap().unwrap(), "{\n  \"b\": 2,\n  \"c\": 3\n}\n");
    let middle =
        format!("{{\"a\":1,\"hooks\":{{\"Stop\":[{{\"hooks\":[{{\"command\":\"{script} a done\"}}]}}]}},\"c\":3}}");
    assert_eq!(merged(&middle, None).unwrap().unwrap(), "{\"a\":1,\"c\":3}");
    // An event that was empty before cannot be told from one koalaty emptied. No hook is lost with it.
    let with = merged("{\n  \"hooks\": {\n    \"Stop\": []\n  }\n}\n", Some(&claude())).unwrap().unwrap();
    assert_eq!(merged(&with, None).unwrap().unwrap(), "{}\n");
    // Without hooks of koalaty's nothing is tidied.
    assert_eq!(merged("{\n  \"hooks\": {}\n}\n", None).unwrap(), None);
    assert_eq!(merged("{\n  \"hooks\": {\n    \"Stop\": []\n  }\n}\n", None).unwrap(), None);
}

#[test]
fn hooks_wired_by_hand_are_told_apart_from_koalatys() {
    // The form the docs described before, a copy in the harness's folder, and a hook that is no status script.
    let text = r#"{"hooks": {
      "Stop": [{"hooks": [{"type": "command", "command": "/src/koalaty/hooks/claude-status.sh done"}, {"type": "command", "command": "say hi"}]}],
      "PreToolUse": [{"hooks": [{"type": "command", "command": "\"${CLAUDE_CONFIG_DIR:-$HOME/.claude}/hooks/koalaty-status.sh\" working"}]}],
      "SessionEnd": [{"type": "command", "bash": "~/bin/koalaty-status.sh x clear"}]
    }}"#;
    assert!(!has_ours(text));
    assert_eq!(merged(text, None).unwrap(), None);
    let found = by_hand(&hooks_of(text).unwrap());
    assert_eq!(found.len(), 3, "{found:?}");
    assert_eq!(found[0], "/src/koalaty/hooks/claude-status.sh done");
    // Koalaty's own are not among them, and they are left where they are.
    let new = merged(text, Some(&claude())).unwrap().unwrap();
    assert_eq!(by_hand(&hooks_of(&new).unwrap()).len(), 3);
    assert!(has_ours(&new) && new.contains("claude-status.sh done") && new.contains("say hi"));
    assert_eq!(Json::parse(&merged(&new, None).unwrap().unwrap()).unwrap(), Json::parse(text).unwrap());
}

#[test]
fn settings_koalaty_cannot_merge_into_are_refused() {
    let bad = [
        "[]",
        "3",
        "{\"hooks\": []}",
        "{\"hooks\": {\"BeforeAgent\": {}}}",
        "{ // a comment\n}",
        "{\"a\": 1,}",
        "{",
        "\u{feff}{}",
        "{\"hooks\": {}, \"hooks\": {}}",
    ];
    for bad in bad {
        assert!(merged(bad, Some(&gemini())).is_err(), "{bad}");
    }
    // Hooks under events koalaty does not use are no business of its.
    assert!(merged("{\"hooks\": {\"Other\": 3}}", Some(&gemini())).is_ok());
}

#[test]
fn every_wiring_file_runs_the_script_for_its_harness() {
    for harness in HARNESSES {
        let templates: Vec<&str> = match &harness.wiring {
            Wiring::Settings { events, .. } => vec![events],
            Wiring::Files { files, .. } => {
                files(&Home::new().env()).into_iter().map(|(_, template)| template).collect()
            }
            _ => continue,
        };
        let text = templates.concat();
        Json::parse(templates[0]).unwrap();
        let commands: Vec<&str> = text.lines().filter_map(|line| line.split(PLACE).nth(1)).collect();
        assert!(commands.len() >= 5, "{}", harness.id);
        for command in commands {
            let words: Vec<&str> = command.split('"').next().unwrap().split_whitespace().collect();
            // The hook reports under the name the harness reports under itself.
            assert_eq!(words[0], harness.app, "{}", harness.id);
            let states = ["idle", "working", "done", "blocked", "error", "clear", "tool", "notify"];
            assert!(states.contains(&words[1]), "{} {command}", harness.id);
            assert!(
                words.len() == 2 || (words[1] == "blocked" && ["permission", "question", "auth"].contains(&words[2]))
            );
        }
    }
    // Every harness goes by its id, by what it reports as, and by the names of its agent.
    for (word, id) in [
        ("claude", "claude"),
        ("claude-code", "claude"),
        ("qwen-code", "qwen"),
        ("github-copilot", "copilot"),
        ("oh-my-pi", "omp"),
    ] {
        assert_eq!(harness(word).unwrap().id, id);
    }
}

#[test]
fn versions_times_and_shell_words() {
    assert_eq!(version("2.1.352 (Claude Code)"), Some([2, 1, 352]));
    assert_eq!(version("claude v2.0.9\n"), Some([2, 0, 9]));
    assert_eq!(version("codex-cli 0.178.0"), Some([0, 178, 0]));
    assert_eq!(version("no numbers. 1.2 here"), None);
    assert!([2, 1, 352] >= [2, 1, 295] && [2, 1, 294] < [2, 1, 295] && [2, 2, 0] >= [2, 1, 295]);
    assert_eq!(quoted(Path::new("/home/me/.local/share/koalaty/x.sh")), "/home/me/.local/share/koalaty/x.sh");
    assert_eq!(quoted(Path::new("/Users/me/My Files/it's/x.sh")), "'/Users/me/My Files/it'\\''s/x.sh'");
    assert_eq!((stamp(0), stamp(NOW)), ("19700101-000000".to_string(), "20261217-221530".to_string()));
    // 2000 had a 29 February, 2100 has none.
    assert_eq!(
        (stamp(951_782_400), stamp(4_107_542_399)),
        ("20000229-000000".to_string(), "21000228-235959".to_string())
    );
    assert_eq!(
        (stamp(4_107_542_400), stamp(4_133_980_799)),
        ("21000301-000000".to_string(), "21001231-235959".to_string())
    );
}

// ---- end to end, in a home folder of the test's own ----

#[test]
fn install_writes_the_script_merges_the_settings_and_keeps_a_copy() {
    let home = Home::new();
    let mut env = home.env();
    let old = "{\"theme\":\"GitHub\",  \"n\": 123456789012345678901234567890,\n \"hooks\": {\"AfterAgent\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"say done\"}]}]}}\n";
    home.put(".gemini/settings.json", old);

    // A dry run and a print say what would happen and touch nothing.
    for line in ["install gemini --dry-run", "install gemini --print"] {
        let dry = run(&env, line);
        assert_eq!((&dry["changed"], &dry["dry_run"]), (&json!(true), &json!(true)));
        assert_eq!(dry["files"][0]["action"], "create");
        assert_eq!(dry["files"][1]["action"], "update");
        assert_eq!(dry["files"][1]["content"].is_string(), line.ends_with("--print"));
        assert_eq!(home.get(".gemini/settings.json"), old);
        assert!(!home.has(".local/share/koalaty"));
        assert_eq!(home.names(".gemini"), ["settings.json"]);
    }

    let first = run(&env, "install gemini");
    assert_eq!((&first["changed"], &first["dry_run"]), (&json!(true), &json!(false)));
    let script = home.0.join(".local/share/koalaty/hooks/koalaty-status.sh");
    assert_eq!(first["files"][0]["path"], json!(script));
    let copy = ".gemini/settings.json.koalaty.20261217-221530.bak";
    assert_eq!(first["files"][1]["backup"], json!(home.0.join(copy)));
    assert_eq!(std::fs::read_to_string(&script).unwrap(), SCRIPT);
    assert_eq!(std::fs::metadata(&script).unwrap().permissions().mode() & 0o777, 0o755);
    assert_eq!(home.get(copy), old);
    let after = home.get(".gemini/settings.json");
    assert_eq!(around_hooks(&after), around_hooks(old));
    let new = value(&after);
    assert_eq!(new["hooks"]["AfterAgent"][0]["hooks"][0]["command"], "say done");
    assert_eq!(new["hooks"]["AfterAgent"][1]["hooks"][0]["command"], format!("{} gemini done", script.display()));
    // No temporary file is left beside it.
    assert_eq!(home.names(".gemini"), ["settings.json", "settings.json.koalaty.20261217-221530.bak"]);

    // Again: nothing changes and no copy is made.
    let again = run(&env, "install gemini");
    assert_eq!(again["changed"], false);
    assert!(
        again["files"].as_array().unwrap().iter().all(|file| file["action"] == "unchanged" && file["backup"].is_null())
    );
    assert_eq!((home.get(".gemini/settings.json"), home.names(".gemini").len()), (after.clone(), 2));

    let listed = row(&env, "gemini");
    assert_eq!(
        (&listed["installed"], &listed["detected"], &listed["hook"], &listed["native"]),
        (&json!("yes"), &json!(true), &json!(true), &json!(false))
    );
    assert_eq!((&row(&env, "qwen")["installed"], &row(&env, "qwen")["detected"]), (&json!("no"), &json!(false)));
    let codex = row(&env, "codex");
    assert_eq!((&codex["installed"], &codex["native"], &codex["hook"]), (&json!(null), &json!(true), &json!(false)));
    assert_eq!(run(&env, "list")["script"], json!(script));

    // Out again, a second later: the copy of the first install is still the file from before koalaty.
    env.now += 1;
    let out = run(&env, "uninstall gemini");
    assert_eq!(out["changed"], true);
    assert_eq!(Json::parse(&home.get(".gemini/settings.json")).unwrap(), Json::parse(old).unwrap());
    assert_eq!(around_hooks(&home.get(".gemini/settings.json")), around_hooks(old));
    assert_eq!(
        (home.get(copy), home.get(".gemini/settings.json.koalaty.20261217-221531.bak")),
        (old.to_string(), after.clone())
    );
    assert!(script.exists());
    assert_eq!(run(&env, "uninstall gemini")["changed"], false);
    assert_eq!(row(&env, "gemini")["installed"], "no");

    // In the same second again: a copy is never written over.
    run(&env, "install gemini");
    assert_eq!(home.get(".gemini/settings.json.koalaty.20261217-221531.bak"), after);
    assert!(home.has(".gemini/settings.json.koalaty.20261217-221531-2.bak"));
    run(&env, "uninstall gemini");
    assert_eq!(home.get(".gemini/settings.json.koalaty.20261217-221531-3.bak"), after);
    assert_eq!(home.names(".gemini").len(), 5);
}

#[test]
fn a_missing_settings_file_is_made_and_an_unreadable_one_is_left_alone() {
    let home = Home::new();
    let env = home.env();
    let made = run(&env, "install qwen");
    assert_eq!(made["files"][1]["action"], "create");
    assert!(made["files"][1]["backup"].is_null());
    assert_eq!(home.names(".qwen"), ["settings.json"]);
    let hook = value(&home.get(".qwen/settings.json"))["hooks"]["Stop"][0]["hooks"][0].clone();
    assert_eq!(hook["name"], "koalaty-status");
    assert!(hook["command"].as_str().unwrap().ends_with("koalaty-status.sh qwen-code done"));
    // Uninstall keeps the file: it is the harness's.
    run(&env, "uninstall qwen");
    assert_eq!(home.get(".qwen/settings.json"), "{}\n");

    let comments = "{\n  // my settings\n  \"theme\": \"x\"\n}\n";
    home.put(".gemini/settings.json", comments);
    let error = fails(&env, "install gemini");
    assert!(
        error.contains("settings.json as JSON") && error.contains("Nothing was changed") && error.contains("line 2"),
        "{error}"
    );
    assert_eq!(home.get(".gemini/settings.json"), comments);
    assert_eq!(home.names(".gemini"), ["settings.json"]);
    // The error sends the user to --print, which shows the hooks to add by hand and changes nothing.
    assert!(error.contains("`koalaty hooks install gemini --print` shows them"), "{error}");
    let (shown, text) = run_in(&env, &["install".to_string(), "gemini".to_string(), "--print".to_string()]).unwrap();
    assert_eq!((&shown["changed"], &shown["dry_run"], &shown["files"]), (&json!(false), &json!(true), &json!([])));
    assert!(shown["notes"][0].as_str().unwrap().contains("settings.json as JSON"));
    let hooks = value(shown["hooks"].as_str().unwrap());
    assert!(hooks["hooks"].as_object().is_some_and(|events| !events.is_empty()), "{hooks}");
    assert!(text.contains("# the hooks, to add by hand\n{") && text.contains(MARK), "{text}");
    assert_eq!(home.get(".gemini/settings.json"), comments);
    assert_eq!(home.names(".gemini"), ["settings.json"]);
    // Nothing of koalaty's can be in there, so there is nothing to take out.
    assert_eq!(run(&env, "uninstall gemini")["changed"], false);
    assert_eq!(home.get(".gemini/settings.json"), comments);
}

#[test]
fn settings_that_must_not_be_written_are_not() {
    let home = Home::new();
    let env = home.env();
    // Read-only: someone meant it.
    let file = home.put(".gemini/settings.json", "{\"a\": 1}\n");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o400)).unwrap();
    assert!(fails(&env, "install gemini").contains("is read-only"));
    assert_eq!(
        (home.get(".gemini/settings.json"), home.names(".gemini")),
        ("{\"a\": 1}\n".to_string(), vec!["settings.json".to_string()])
    );
    // A private file stays private, and so does its copy.
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    run(&env, "install gemini");
    let mode = |name: &str| std::fs::metadata(home.0.join(".gemini").join(name)).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode("settings.json"), mode("settings.json.koalaty.20261217-221530.bak")), (0o600, 0o600));

    // Someone wrote the file after koalaty read it: their change stays.
    let changes = plan(harness("gemini").unwrap(), &env, true).unwrap();
    home.put(".gemini/settings.json", "{\"theirs\": true}\n");
    let error = format!("{:#}", apply(&changes).unwrap_err());
    assert!(error.contains("changed while koalaty worked"), "{error}");
    assert_eq!(home.get(".gemini/settings.json"), "{\"theirs\": true}\n");
    assert!(home.names(".gemini").iter().all(|name| !name.starts_with('.')), "a temporary file is left");
}

#[test]
fn an_outdated_install_is_told_and_repaired() {
    let home = Home::new();
    let env = home.env();
    run(&env, "install gemini");
    assert_eq!(row(&env, "gemini")["installed"], "yes");
    // The script is from another koalaty.
    home.put(".local/share/koalaty/hooks/koalaty-status.sh", "#!/bin/sh\n");
    assert_eq!(row(&env, "gemini")["installed"], "outdated");
    let fixed = run(&env, "install gemini");
    assert_eq!((&fixed["files"][0]["action"], &fixed["files"][1]["action"]), (&json!("update"), &json!("unchanged")));
    // Our own script is replaced without a copy.
    assert!(fixed["files"][0]["backup"].is_null());
    assert_eq!(home.names(".local/share/koalaty/hooks"), ["koalaty-status.sh"]);
    // A formatter laid the settings out anew: they are still current.
    let compact = value(&home.get(".gemini/settings.json")).to_string();
    home.put(".gemini/settings.json", &compact);
    assert_eq!(row(&env, "gemini")["installed"], "yes");
    assert_eq!(run(&env, "install gemini")["changed"], false);
    assert_eq!(home.get(".gemini/settings.json"), compact);
    // The data folder moved: the settings name the old place.
    let mut moved = home.env();
    moved.vars.insert("XDG_DATA_HOME".into(), home.0.join("data dir").display().to_string());
    assert_eq!(row(&moved, "gemini")["installed"], "outdated");
    run(&moved, "install gemini");
    assert_eq!(row(&moved, "gemini")["installed"], "yes");
    let settings = home.get(".gemini/settings.json");
    assert_eq!(settings.matches(MARK).count(), 7);
    let command = value(&settings)["hooks"]["AfterAgent"][0]["hooks"][0]["command"].as_str().unwrap().to_string();
    assert_eq!(command, format!("'{}/data dir/koalaty/hooks/koalaty-status.sh' gemini done", home.0.display()));
}

#[test]
fn config_folders_follow_the_variables_of_each_harness() {
    let home = Home::new();
    let mut env = home.env();
    let moved = [
        ("CLAUDE_CONFIG_DIR", "cc"),
        ("GEMINI_CLI_HOME", "gh"),
        ("COPILOT_HOME", "ch"),
        ("XDG_CONFIG_HOME", "xdg"),
        ("GOOSE_PATH_ROOT", "gr"),
    ];
    for (name, folder) in moved {
        env.vars.insert(name.into(), home.0.join(folder).display().to_string());
    }
    env.vars.insert("QWEN_HOME".into(), "~/qh".into());
    for id in ["claude", "gemini", "copilot", "qwen", "goose"] {
        run(&env, &format!("install {id}"));
    }
    for file in [
        "cc/settings.json",
        "gh/.gemini/settings.json",
        "ch/hooks/koalaty.json",
        "qh/settings.json",
        "gr/.agents/plugins/koalaty-status/plugin.json",
    ] {
        assert!(home.has(file), "{file}");
    }
    for folder in [".claude", ".gemini", ".copilot", ".qwen", ".agents"] {
        assert!(!home.has(folder), "{folder}");
    }
    // A config folder is enough to count as there.
    std::fs::create_dir_all(home.0.join("xdg/opencode")).unwrap();
    std::fs::create_dir_all(home.0.join("gr/config")).unwrap();
    let listed = run(&env, "list");
    let there: Vec<&str> = listed["harnesses"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["detected"] == true)
        .map(|row| row["harness"].as_str().unwrap())
        .collect();
    assert_eq!(there, ["claude", "opencode", "goose", "qwen", "copilot", "gemini"]);
}

#[test]
fn files_of_koalatys_own_are_written_and_removed_whole() {
    let home = Home::new();
    let env = home.env();
    home.put(".copilot/hooks/mine.json", "{}");
    let first = run(&env, "install copilot");
    assert_eq!(first["files"][1]["action"], "create");
    let file = value(&home.get(".copilot/hooks/koalaty.json"));
    let script = home.0.join(".local/share/koalaty/hooks/koalaty-status.sh");
    assert_eq!(file["version"], 1);
    assert_eq!(file["hooks"]["agentStop"][0]["bash"], format!("{} copilot done", script.display()));
    assert_eq!(run(&env, "install copilot")["changed"], false);
    // A formatter went over it: it still says the same.
    home.put(".copilot/hooks/koalaty.json", &file.to_string());
    assert_eq!(row(&env, "copilot")["installed"], "yes");
    // A file of ours that says something else is replaced without a copy.
    home.put(".copilot/hooks/koalaty.json", "{\"bash\": \"/x/koalaty/hooks/koalaty-status.sh copilot idle\"}");
    assert_eq!(row(&env, "copilot")["installed"], "outdated");
    assert_eq!(run(&env, "install copilot")["files"][1]["action"], "update");
    assert_eq!(home.names(".copilot/hooks"), ["koalaty.json", "mine.json"]);
    run(&env, "uninstall copilot");
    assert_eq!(home.names(".copilot/hooks"), ["mine.json"]);
    // Someone's own file of that name is not removed.
    home.put(".copilot/hooks/koalaty.json", "{\"mine\": true}");
    assert!(fails(&env, "uninstall copilot").contains("is not koalaty's"));
    assert!(home.has(".copilot/hooks/koalaty.json"));

    run(&env, "install goose");
    let plugin = ".agents/plugins/koalaty-status";
    assert_eq!(value(&home.get(&format!("{plugin}/plugin.json")))["name"], "koalaty-status");
    let hooks = value(&home.get(&format!("{plugin}/hooks/hooks.json")));
    assert_eq!(hooks["hooks"]["Stop"][0]["hooks"][0]["command"], format!("{} goose done", script.display()));
    assert_eq!(row(&env, "goose")["installed"], "yes");
    home.put(".agents/plugins/other/plugin.json", "{}");
    let out = run(&env, "uninstall goose");
    assert_eq!(out["files"].as_array().unwrap().len(), 2);
    // The plugin's folder goes, the folder it was in stays.
    assert!(!home.has(plugin) && home.has(".agents/plugins/other/plugin.json"));
    assert_eq!(run(&env, "uninstall goose")["files"], json!([]));
}

#[test]
fn a_linked_settings_file_stays_a_link() {
    let home = Home::new();
    let env = home.env();
    let real = home.put("dotfiles/gemini.json", "{\"theme\": \"x\"}\n");
    std::fs::create_dir_all(home.0.join(".gemini")).unwrap();
    std::os::unix::fs::symlink(&real, home.0.join(".gemini/settings.json")).unwrap();
    run(&env, "install gemini");
    let link = |file: &str| std::fs::symlink_metadata(home.0.join(file)).unwrap().file_type().is_symlink();
    assert!(link(".gemini/settings.json"));
    assert!(home.get("dotfiles/gemini.json").contains(MARK));
    assert_eq!(home.get(".gemini/settings.json.koalaty.20261217-221530.bak"), "{\"theme\": \"x\"}\n");
    // A link to a file that is not there yet, written relative to its folder: the file is made where it points.
    std::fs::create_dir_all(home.0.join(".qwen")).unwrap();
    std::os::unix::fs::symlink("../dotfiles/qwen.json", home.0.join(".qwen/settings.json")).unwrap();
    assert_eq!(run(&env, "install qwen")["files"][1]["action"], "create");
    assert!(link(".qwen/settings.json") && !link("dotfiles/qwen.json"));
    assert!(home.get("dotfiles/qwen.json").contains(MARK) && home.get(".qwen/settings.json").contains(MARK));
}

#[test]
fn no_folder_is_made_where_a_link_points() {
    let home = Home::new();
    let env = home.env();
    std::fs::create_dir_all(home.0.join(".gemini")).unwrap();
    std::os::unix::fs::symlink(home.0.join("gone/deeper/gemini.json"), home.0.join(".gemini/settings.json")).unwrap();
    let said = fails(&env, "install gemini");
    assert!(said.contains("is a link to") && said.contains("whose folder is not there"), "{said}");
    assert!(!home.has("gone"));
}

#[test]
fn a_new_file_follows_the_umask_and_an_old_one_keeps_its_mode() {
    // Whether the mode is set exactly, or given to the system, which cuts it by the umask.
    assert_eq!(mode_for(None, false), (0o644, false));
    assert_eq!(mode_for(None, true), (0o755, false));
    assert_eq!(mode_for(Some(0o600), false), (0o600, true));
    assert_eq!(mode_for(Some(0o640), false), (0o640, true));
    assert_eq!(mode_for(Some(0o700), true), (0o755, true));
    // A settings file that was private stays private through an install.
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let settings = home.put(".gemini/settings.json", "{}\n");
    std::fs::set_permissions(&settings, std::fs::Permissions::from_mode(0o600)).unwrap();
    run(&home.env(), "install gemini");
    assert_eq!(std::fs::metadata(&settings).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn harnesses_that_always_reported_themselves_get_no_hook() {
    let home = Home::new();
    let env = home.env();
    for id in ["codex", "opencode", "pi", "omp", "crush", "amp", "cursor", "aider"] {
        let out = run(&env, &format!("install {id}"));
        assert_eq!((&out["changed"], &out["files"]), (&json!(false), &json!([])), "{id}");
        assert!(out["notes"][0].as_str().unwrap().contains(if matches!(id, "cursor" | "aider") {
            "no hook"
        } else {
            "itself"
        }));
    }
    assert!(!home.has(".local"));
    assert!(fails(&env, "install emacs").contains("unknown harness"));
    assert!(
        fails(&env, "install").contains("Usage") && fails(&env, "install gemini --bogus").contains("unknown option")
    );
    // Another name of the same agent will do.
    assert_eq!(run(&env, "install claude-code --dry-run")["harness"], "claude");
}

#[test]
fn a_harness_that_reports_itself_by_now_is_not_given_the_hook() {
    // Each with the first version that reports itself, and the one before.
    for (id, program, native, older, file) in [
        ("claude", "claude", "2.1.295 (Claude Code)", "2.1.294 (Claude Code)", ".claude/settings.json"),
        ("goose", "goose", " 1.56.0", " 1.55.0", ".agents/plugins/koalaty-status/hooks/hooks.json"),
        ("qwen", "qwen", "0.27.0", "0.26.9", ".qwen/settings.json"),
        ("copilot", "copilot", "GitHub Copilot CLI 1.0.107", "1.0.106", ".copilot/hooks/koalaty.json"),
    ] {
        let home = Home::new();
        let mut env = home.env();
        home.program(&mut env, program, native);
        let refused = fails(&env, &format!("install {id}"));
        assert!(refused.contains("reports its status itself") && refused.contains("--force"), "{refused}");
        assert!(!home.has(file) && !home.has(".local"), "{id}");
        assert_eq!(row(&env, id)["installed"], "no");
        // A dry run and a print go through, and say that an install would not.
        for line in [format!("install {id} --dry-run"), format!("install {id} --print")] {
            let dry = run(&env, &line);
            assert_eq!(dry["changed"], true, "{line}");
            assert!(dry["notes"][0].as_str().unwrap().contains("Without --force it is not installed"), "{dry}");
            assert!(!home.has(file));
        }
        assert_eq!(run(&env, &format!("install {id} --force"))["changed"], true);
        assert!(home.get(file).contains(MARK));
        // The hook is in and reports over the harness: list says so, and how to get rid of it.
        let listed = row(&env, id);
        assert_eq!(listed["installed"], "not needed", "{id}");
        assert!(listed["note"].as_str().unwrap().ends_with(&format!("koalaty hooks uninstall {id}")), "{listed}");
        assert!(list_text(&run(&env, "list")).contains("not needed"));
        // Taking it out needs no force.
        assert_eq!(run(&env, &format!("uninstall {id}"))["changed"], true);
        assert_eq!(row(&env, id)["installed"], "no");
        // The version before gets the hook.
        home.program(&mut env, program, older);
        assert_eq!(run(&env, &format!("install {id}"))["changed"], true, "{id}");
        assert_eq!(row(&env, id)["installed"], "yes");
    }
    // A program that never answers is not waited for long.
    let home = Home::new();
    let mut env = home.env();
    home.program(&mut env, "claude", "x'; sleep 30; echo '");
    let started = Instant::now();
    assert_eq!(env.version("claude"), None);
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn install_tells_of_status_hooks_wired_by_hand() {
    let home = Home::new();
    let env = home.env();
    let by_hand = r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "/src/koalaty/hooks/claude-status.sh done"}]}]}}"#;
    home.put(".claude/settings.json", by_hand);
    let out = run(&env, "install claude");
    let notes: Vec<&str> = out["notes"].as_array().unwrap().iter().map(|note| note.as_str().unwrap()).collect();
    assert!(
        notes.iter().any(|note| note.contains("1 hook entries koalaty did not write")
            && note.contains("/src/koalaty/hooks/claude-status.sh done")),
        "{notes:?}"
    );
    assert!(notes.iter().any(|note| note.contains("Take them out by hand")));
    // They are left in.
    assert!(home.get(".claude/settings.json").contains("claude-status.sh done"));
    let (_, text) = run_in(&env, &["install".to_string(), "claude".to_string()]).unwrap();
    assert!(text.contains("did not write"), "{text}");
    // Without any, nothing is said about them.
    assert_eq!(run(&env, "install gemini")["notes"].as_array().unwrap().len(), 1);
}

#[test]
fn the_script_alone_can_be_installed() {
    let home = Home::new();
    let env = home.env();
    let dry = run(&env, "script --dry-run");
    assert!(!home.has(".local") && dry["dry_run"] == true);
    let out = run(&env, "script");
    assert_eq!(
        (&out["action"], home.get(".local/share/koalaty/hooks/koalaty-status.sh").as_str()),
        (&json!("create"), SCRIPT)
    );
    assert_eq!(run(&env, "script")["action"], "unchanged");
}

// ---- the script ----

/// Runs the script with `stdin` and returns what it reports and what it prints.
fn report(home: &Home, args: &[&str], stdin: &str, to_file: bool) -> (String, String) {
    use std::process::{Command, Stdio};
    let script = home.put("status.sh", SCRIPT);
    let out = home.0.join("report");
    let _ = std::fs::remove_file(&out);
    let mut command = Command::new("sh");
    command.arg(&script).args(args).env_remove("HC_TERMINAL_ID").env_remove("KOALATY_STATUS_FILE");
    if to_file {
        command.env("KOALATY_STATUS_FILE", &out);
    }
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // A script that does not read the event closes the pipe: that is no failure.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    let done = child.wait_with_output().unwrap();
    assert_eq!(done.status.code(), Some(0), "{args:?}");
    let printed = String::from_utf8_lossy(&done.stdout).into_owned() + &String::from_utf8_lossy(&done.stderr);
    (std::fs::read_to_string(&out).unwrap_or_default().trim().to_string(), printed)
}

#[test]
fn the_script_reports_each_state_and_prints_nothing() {
    let home = Home::new();
    let says = |args: &[&str], stdin: &str| {
        let (report, printed) = report(&home, args, stdin, true);
        assert_eq!(printed, "", "{args:?}");
        report
    };
    assert_eq!(says(&["gemini", "working"], ""), "state=working:app=gemini");
    assert_eq!(says(&["claude-code", "idle"], ""), "state=idle:app=claude-code");
    assert_eq!(says(&["qwen-code", "done"], ""), "state=done:app=qwen-code");
    assert_eq!(says(&["goose", "error"], ""), "state=error:app=goose");
    // As herdr-core orders the fields: state, kind, app.
    assert_eq!(says(&["copilot", "blocked", "permission"], ""), "state=blocked:kind=permission:app=copilot");
    assert_eq!(says(&["copilot", "blocked"], ""), "state=blocked:app=copilot");
    assert_eq!(says(&["gemini", "clear"], ""), "state=clear");
    // Words the protocol has no place for are not reported.
    assert_eq!(says(&["gemini", "dancing"], ""), "");
    assert_eq!(says(&["ge:mini", "working"], ""), "");
    assert_eq!(says(&["gemini", "blocked", "a;b"], ""), "");
}

#[test]
fn the_script_reads_the_events_own_fields() {
    let home = Home::new();
    let says = |mode: &str, stdin: &str| {
        let (report, printed) = report(&home, &["x", mode], stdin, true);
        assert_eq!(printed, "", "{stdin}");
        report
    };
    assert_eq!(
        says("tool", r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"ls"}}"#),
        "state=working:app=x"
    );
    assert_eq!(
        says("tool", r#"{"tool_name": "AskUserQuestion", "tool_input": {"questions": []}}"#),
        "state=blocked:kind=question:app=x"
    );
    assert_eq!(says("tool", "{\n  \"tool_name\" :\n \"ExitPlanMode\"\n}"), "state=blocked:kind=question:app=x");
    // The event's tool, not one named in what the tool was given.
    assert_eq!(
        says("tool", r#"{"tool_name":"mcp__x__run","tool_input":{"tool_name":"AskUserQuestion"}}"#),
        "state=working:app=x"
    );
    assert_eq!(
        says("tool", r#"{"tool_name":"AskUserQuestion","tool_input":{"tool_name":"Bash"}}"#),
        "state=blocked:kind=question:app=x"
    );
    // A tool that only talks about the question tool is at work.
    assert_eq!(
        says("tool", r#"{"tool_name":"Bash","tool_input":{"command":"grep \"tool_name\":\"AskUserQuestion\" x"}}"#),
        "state=working:app=x"
    );
    assert_eq!(says("tool", "{}"), "state=working:app=x");
    // Wherever the event's own field stands: after what the tool was given, which names another tool.
    assert_eq!(
        says("tool", r#"{"tool_input":{"tool_name":"AskUserQuestion"},"tool_name":"Bash"}"#),
        "state=working:app=x"
    );
    assert_eq!(
        says("tool", r#"{"tool_input":{"a":[{"tool_name":"Bash"}],"b":"} \" {"},"tool_name":"ask_user"}"#),
        "state=blocked:kind=question:app=x"
    );
    // A string that looks like the field, and one that ends in a backslash.
    assert_eq!(
        says("tool", r#"{"note":"\"tool_name\":\"AskUserQuestion\"","path":"C:\\","tool_name":"Read"}"#),
        "state=working:app=x"
    );
    assert_eq!(
        says("tool", r#"{"tool_input":{"text":"x\\"},"tool_name":"exit_plan_mode"}"#),
        "state=blocked:kind=question:app=x"
    );
    // A field of the event that is no string, and an event that is no object.
    assert_eq!(says("tool", r#"{"tool_name":{"tool_name":"AskUserQuestion"}}"#), "state=working:app=x");
    assert_eq!(says("tool", r#"[{"tool_name":"AskUserQuestion"}]"#), "state=working:app=x");
    assert_eq!(says("tool", "not json \" at all"), "state=working:app=x");

    assert_eq!(
        says("notify", r#"{"notification_type":"permission_prompt","message":"x"}"#),
        "state=blocked:kind=permission:app=x"
    );
    assert_eq!(says("notify", r#"{"notification_type":"elicitation_dialog"}"#), "state=blocked:kind=question:app=x");
    assert_eq!(says("notify", r#"{"notification_type":"idle_prompt"}"#), "state=idle:app=x");
    assert_eq!(
        says("notify", r#"{"notification_type":"ToolPermission","details":{"type":"exec"}}"#),
        "state=blocked:kind=permission:app=x"
    );
    assert_eq!(
        says("notify", r#"{"notification_type": "ToolPermission", "details": {"type": "ask_user"}}"#),
        "state=blocked:kind=question:app=x"
    );
    assert_eq!(
        says(
            "notify",
            r#"{"notification_type":"shell_completed","details":{"notification_type":"permission_prompt"}}"#
        ),
        ""
    );
    assert_eq!(says("notify", r#"{"message":"no type"}"#), "");
    assert_eq!(
        says("notify", r#"{"details":{"notification_type":"permission_prompt"},"notification_type":"idle_prompt"}"#),
        "state=idle:app=x"
    );
}

#[test]
fn the_script_writes_nothing_where_nobody_reads_it() {
    let home = Home::new();
    // Outside a core terminal.
    assert_eq!(report(&home, &["gemini", "working"], "", false), (String::new(), String::new()));
    assert_eq!(
        report(&home, &["gemini", "notify"], "{\"notification_type\":\"idle_prompt\"}", false),
        (String::new(), String::new())
    );
    // In one, but with no terminal above it: a test runs without.
    let script = home.put("status.sh", SCRIPT);
    let out = std::process::Command::new("setsid")
        .arg("sh")
        .arg(&script)
        .args(["gemini", "working"])
        .env("HC_TERMINAL_ID", "t1")
        .env_remove("KOALATY_STATUS_FILE")
        .stdin(std::process::Stdio::null())
        .output();
    if let Ok(out) = out {
        assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    }
}
