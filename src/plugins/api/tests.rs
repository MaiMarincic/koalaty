//! What a program may ask and when, against an app on a fake core and a
//! program that is a few lines of shell.

use super::*;
use crate::config::Config;
use crate::core::Core;
use crate::core::fake::Fake;
use crate::plugins::tests::{scratch, write};
use crate::plugins::{MANIFEST, Status, read};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;
use tokio::sync::mpsc;

const NAME: &str = "probe";
const TOML: &str =
    "api = 0\n[process]\ncommand = [\"sh\", \"main.sh\"]\nstart = \"startup\"\n[[segment]]\nid = \"s\"\n";

/// An app with one allowed plugin. Its program answers `initialize` and
/// writes every line it gets to `heard`, outside its folder.
struct Bench {
    app: App,
    root: PathBuf,
    heard: PathBuf,
    _fake: Fake,
    _jobs: mpsc::UnboundedReceiver<Job>,
}

impl Bench {
    async fn new(tag: &str) -> Bench {
        let fake = Fake::start();
        let (core, _inbox) = Core::connect_to(&fake.path).await.unwrap();
        let (tx, jobs) = mpsc::unbounded_channel();
        let mut app = App::new(core, Config::parse("").unwrap(), true, (120, 40), tx);
        let root = scratch(tag);
        let heard = root.join("heard");
        let dir = root.join(NAME);
        write(&dir, MANIFEST, TOML);
        let script = format!(
            "while read -r line; do printf '%s\\n' \"$line\" >> '{}'; case \"$line\" in *initialize*) echo '{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{{\"api\":0}}}}';; esac; done\n",
            heard.display()
        );
        write(&dir, "main.sh", &script);
        let fingerprint = read(NAME, &dir, &app.plugins.trust).fingerprint;
        app.plugins.trust.allow(NAME, &fingerprint);
        let plugin = read(NAME, &dir, &app.plugins.trust);
        assert_eq!(plugin.status, Status::Loaded);
        app.plugins.list.push(plugin);
        Bench { app, root, heard, _fake: fake, _jobs: jobs }
    }

    fn dir(&self) -> PathBuf {
        self.root.join(NAME)
    }

    /// Waits until the program got a line with `needle` in it.
    async fn hears(&self, needle: &str) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if std::fs::read_to_string(&self.heard).is_ok_and(|text| text.contains(needle)) {
                return true;
            }
            if Instant::now() > until {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn ask(&mut self, method: &str, params: Value) -> Result<Option<Value>, Refusal> {
        self.app.plugin_request(NAME, method, &params, Some(&json!(7))).await
    }

    /// The user runs a command of the plugin, which starts its program.
    fn command(&mut self) {
        self.app.plugin_command(NAME, "go", "Probe: go").unwrap();
    }

    fn touched(&self) -> bool {
        self.app.plugins.live.procs[NAME].touched.is_some()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn code(answer: Result<Option<Value>, Refusal>) -> i64 {
    answer.unwrap_err().0
}

#[test]
fn text_of_a_program_is_cut_and_cleaned() {
    assert_eq!(clean("a\u{1b}[31mb\nc\td", 20), "a[31mb c d");
    assert_eq!(clean("abcdef", 3), "abc");
    // A wide character that does not fit is left out whole.
    assert_eq!(clean("a\u{4e16}\u{754c}", 4), "a\u{4e16}");
}

#[tokio::test]
async fn a_program_starts_only_as_it_was_allowed() {
    let mut bench = Bench::new("api-start").await;
    // Its program changed and koalaty has not looked at the folder since.
    write(&bench.dir(), "main.sh", "echo changed\n");
    let refused = bench.app.plugin_command(NAME, "go", "Probe: go").unwrap_err();
    assert!(refused.contains("changed on disk"), "{refused}");
    assert_eq!(bench.app.plugins.live.run_of(NAME), None);
    // The manifest broke too, and the list still has the last good one.
    write(&bench.dir(), MANIFEST, "api = \n");
    assert!(bench.app.start_plugin(NAME).is_err());
    assert_eq!(bench.app.plugins.live.run_of(NAME), None);
    assert!(!bench.heard.exists());
}

#[tokio::test]
async fn data_is_answered_and_mistakes_have_their_code() {
    let mut bench = Bench::new("api-data").await;
    bench.command();
    assert!(bench.hears("\"method\":\"command\"").await);
    assert_eq!(bench.ask("spaces", json!({})).await.unwrap(), Some(json!([])));
    assert_eq!(bench.ask("agents", json!({})).await.unwrap(), Some(json!([])));
    assert_eq!(bench.ask("terminals", json!({})).await.unwrap(), Some(json!([])));
    // No space is open.
    assert_eq!(bench.ask("focused", json!({})).await.unwrap(), Some(Value::Null));
    let theme = bench.ask("theme", json!({})).await.unwrap().unwrap();
    assert!(theme["accent"].as_str().is_some_and(|hex| hex.starts_with('#') && hex.len() == 7));
    assert_eq!(code(bench.ask("nope", json!({})).await), NO_METHOD);
    assert_eq!(code(bench.ask("subscribe", json!({"topics": ["weather"]})).await), BAD_PARAMS);
    let now = bench.ask("subscribe", json!({"topics": ["agents", "focused"]})).await.unwrap().unwrap();
    assert_eq!(now, json!({"agents": [], "focused": null}));
    assert!(bench.app.plugins.live.procs[NAME].subscribed.contains("agents"));
    // A segment the manifest names is set, another is refused.
    assert_eq!(code(bench.ask("segment.set", json!({"id": "other", "text": "x"})).await), BAD_PARAMS);
    bench.ask("segment.set", json!({"id": "s", "text": "a\u{7}b", "color": "done"})).await.unwrap();
    assert_eq!(segments(&bench.app, Place::Top), [("ab".to_string(), crate::ui::theme_color("done"))]);
    // One message a second reaches the bottom row.
    bench.ask("notify", json!({"body": "first"})).await.unwrap();
    bench.ask("notify", json!({"body": "second"})).await.unwrap();
    assert_eq!(bench.app.message.as_ref().unwrap().0, "first");
}

#[tokio::test]
async fn a_dialog_opens_only_right_after_the_user_turned_to_the_plugin() {
    let mut bench = Bench::new("api-ask").await;
    let pick = json!({"title": "Pick", "items": ["a", {"label": "B", "value": "b"}]});
    // The program is not even running.
    assert_eq!(code(bench.ask("pick", pick.clone()).await), REFUSED);
    bench.app.start_plugin(NAME).unwrap();
    // It runs, and the user did nothing with it.
    assert_eq!(code(bench.ask("pick", pick.clone()).await), REFUSED);
    assert_eq!(code(bench.ask("panel.open", json!({"id": "p"})).await), REFUSED);
    assert_eq!(code(bench.ask("run", json!({"command": "koalaty.commands"})).await), REFUSED);
    assert!(bench.app.modal.is_none());
    // The user ran its command, then pressed a key for something else.
    bench.command();
    bench.app.plugins_saw_key();
    assert!(!bench.touched());
    assert_eq!(code(bench.ask("pick", pick.clone()).await), REFUSED);
    // The command is too long ago.
    bench.command();
    bench.app.plugins.live.procs.get_mut(NAME).unwrap().touched = Instant::now().checked_sub(ASKS_IN);
    assert_eq!(code(bench.ask("confirm", json!({"question": "Really?"})).await), REFUSED);
    // Right after the command it opens, and the answer comes when the dialog closes.
    bench.command();
    assert_eq!(bench.ask("pick", pick.clone()).await.unwrap(), None);
    assert!(matches!(bench.app.modal, Some(Modal::Picker(_))));
    // A key in its dialog is a key for the plugin.
    bench.app.plugins_saw_key();
    assert!(bench.touched());
    // While it is open, no second one.
    assert_eq!(code(bench.ask("confirm", json!({"question": "Really?"})).await), REFUSED);
    let serial = bench.app.open_dialog().unwrap();
    bench.app.modal = None;
    bench.app.on_plugin_done(Ask::Reply { serial }, vec!["b".into()]).await.unwrap();
    assert!(bench.hears("{\"id\":7,\"jsonrpc\":\"2.0\",\"result\":\"b\"}").await);
    // The answer was a turn to the plugin: a next dialog may follow it.
    let fields = json!({"fields": [{"label": "name", "value": "x"}]});
    assert_eq!(bench.app.plugin_request(NAME, "ask", &fields, Some(&json!(8))).await.unwrap(), None);
    assert!(matches!(bench.app.modal, Some(Modal::Form(_))));
    // Closed without an answer: the tick sees that and says so.
    bench.app.modal = None;
    bench.app.pulse_plugins();
    assert!(bench.hears("{\"id\":8,\"jsonrpc\":\"2.0\",\"result\":null}").await);
    // What a dialog needs is checked.
    bench.command();
    assert_eq!(code(bench.ask("pick", json!({"items": []})).await), BAD_PARAMS);
    assert_eq!(code(bench.ask("ask", json!({"fields": []})).await), BAD_PARAMS);
    assert_eq!(code(bench.ask("confirm", json!({})).await), BAD_PARAMS);
    // A question answers true or false.
    assert_eq!(
        bench.app.plugin_request(NAME, "confirm", &json!({"question": "Go?"}), Some(&json!(9))).await.unwrap(),
        None
    );
    let serial = bench.app.open_dialog().unwrap();
    bench.app.modal = None;
    bench.app.answer_plugin_dialog(serial, None);
    assert!(bench.hears("{\"id\":9,\"jsonrpc\":\"2.0\",\"result\":false}").await);
}

#[tokio::test]
async fn a_panel_gets_its_keys_and_the_leave_key_always_closes_it() {
    let mut bench = Bench::new("api-panel").await;
    // No panel: the key is not taken.
    assert!(!bench.app.panel_key(&press(KeyCode::Char('j'))));
    bench.command();
    let size = bench.ask("panel.open", json!({"id": "p", "width": 40, "height": 10})).await.unwrap().unwrap();
    assert_eq!(size, json!({"width": 40, "height": 10}));
    bench.ask("panel.draw", json!({"id": "p", "lines": ["one"]})).await.unwrap();
    assert_eq!(code(bench.ask("panel.draw", json!({"id": "other", "lines": []})).await), REFUSED);
    // A key in the panel goes to the program, and counts as a turn to the plugin.
    bench.app.plugins.live.procs.get_mut(NAME).unwrap().touched = None;
    bench.app.plugins_saw_key();
    assert!(bench.app.panel_key(&press(KeyCode::Char('j'))));
    assert!(bench.touched());
    assert!(bench.hears("\"method\":\"panel.key\",\"params\":{\"key\":\"j\",\"panel\":\"p\"}").await);
    // Esc closes it and tells the program.
    assert!(bench.app.panel_key(&press(KeyCode::Esc)));
    assert!(bench.app.plugins.live.panel.is_none());
    assert!(bench.hears("\"method\":\"panel.closed\"").await);
    // With every key asked for, esc goes to the program. The key that leaves input mode still closes.
    bench.command();
    bench.ask("panel.open", json!({"id": "q", "keys": "all"})).await.unwrap();
    assert!(bench.app.panel_key(&press(KeyCode::Esc)));
    assert!(bench.app.plugins.live.panel.is_some());
    assert!(bench.hears("{\"key\":\"esc\",\"panel\":\"q\"}").await);
    let (leave, mods) = bench.app.config.leave_input;
    assert!(bench.app.panel_key(&KeyEvent::new(leave, mods)));
    assert!(bench.app.plugins.live.panel.is_none());
    // The leave key itself was not sent: two keys reached the program and two panels closed.
    let heard = || std::fs::read_to_string(&bench.heard).unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    while heard().matches("panel.closed").count() < 2 && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(heard().matches("panel.closed").count(), 2);
    assert_eq!(heard().matches("panel.key").count(), 2);
    // The program closes its own panel, and a panel goes with its program.
    bench.command();
    bench.ask("panel.open", json!({"id": "r"})).await.unwrap();
    bench.ask("panel.close", json!({"id": "r"})).await.unwrap();
    assert!(bench.app.plugins.live.panel.is_none());
    bench.ask("panel.open", json!({"id": "r"})).await.unwrap();
    let run = bench.app.plugins.live.run_of(NAME).unwrap();
    bench.app.on_plugin(Event::Exited { plugin: NAME.into(), run, why: "it ended".into() }).await;
    bench.app.pulse_plugins();
    assert!(bench.app.plugins.live.panel.is_none());
}

#[tokio::test]
async fn a_program_gets_few_run_calls_in_a_second() {
    let mut bench = Bench::new("api-run").await;
    bench.app.start_plugin(NAME).unwrap();
    // No tab is open, so each call is refused for its arguments: but it is counted.
    let rename = json!({"command": "tab.rename", "args": {"name": "x"}});
    for _ in 0..RUNS_PER_SECOND {
        assert_eq!(code(bench.ask("run", rename.clone()).await), BAD_PARAMS);
    }
    let refused = bench.ask("run", rename.clone()).await.unwrap_err();
    assert_eq!(refused.0, REFUSED);
    assert!(refused.1.contains("run calls in a second"), "{}", refused.1);
    // A second later it has its calls again.
    bench.app.plugins.live.procs.get_mut(NAME).unwrap().runs.0 =
        Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
    assert_eq!(code(bench.ask("run", rename).await), BAD_PARAMS);
    assert_eq!(code(bench.ask("run", json!({"command": "space.destroy"})).await), NO_METHOD);
    assert_eq!(code(bench.ask("run", json!({})).await), BAD_PARAMS);
}

#[tokio::test]
async fn a_program_that_dies_is_started_again_a_few_times() {
    let mut bench = Bench::new("api-retry").await;
    for (death, wait) in RETRY.iter().enumerate() {
        bench.app.start_plugin(NAME).unwrap();
        let run = bench.app.plugins.live.run_of(NAME).unwrap();
        bench.app.on_plugin(Event::Exited { plugin: NAME.into(), run, why: "it ended with 1".into() }).await;
        assert_eq!(bench.app.plugins.live.run_of(NAME), None);
        let retry = &bench.app.plugins.live.retries[NAME];
        assert_eq!(retry.deaths, death + 1);
        let left = retry.at.unwrap().saturating_duration_since(Instant::now());
        assert!(left <= *wait && left + Duration::from_secs(1) > *wait, "{left:?}");
        assert!(bench.app.message.as_ref().unwrap().0.contains("stopped: it ended with 1"));
    }
    // Once more, and it stays off.
    bench.app.start_plugin(NAME).unwrap();
    let run = bench.app.plugins.live.run_of(NAME).unwrap();
    bench.app.on_plugin(Event::Exited { plugin: NAME.into(), run, why: "it ended with 1".into() }).await;
    assert!(bench.app.plugins.live.retries[NAME].at.is_none());
    assert!(bench.app.message.as_ref().unwrap().0.contains("stays off"));
    // The tick starts one that is due, and not one that is off.
    bench.app.pulse_plugins();
    assert_eq!(bench.app.plugins.live.run_of(NAME), None);
    bench.app.plugins.live.retries.get_mut(NAME).unwrap().at = Some(Instant::now());
    bench.app.pulse_plugins();
    assert!(bench.app.plugins.live.run_of(NAME).is_some());
    // An exit of an older run is not this one's.
    let run = bench.app.plugins.live.run_of(NAME).unwrap();
    bench.app.on_plugin(Event::Exited { plugin: NAME.into(), run: run - 1, why: "old".into() }).await;
    assert_eq!(bench.app.plugins.live.run_of(NAME), Some(run));
    // One that was stopped on purpose is not started again.
    bench.app.plugins.live.retries.clear();
    bench.app.on_plugin(Event::Exited { plugin: NAME.into(), run, why: "stopped".into() }).await;
    assert!(bench.app.plugins.live.retries.is_empty());
}

#[tokio::test]
async fn a_program_with_the_wrong_api_is_ended() {
    let mut bench = Bench::new("api-version").await;
    for (answer, ends) in [(json!({"api": 0}), false), (json!({"api": 4294967296u64}), true), (json!({}), true)] {
        bench.app.plugins.live.procs.clear();
        bench.app.start_plugin(NAME).unwrap();
        let run = bench.app.plugins.live.run_of(NAME).unwrap();
        bench.app.on_plugin_answer(NAME, Some(1), &json!({"id": 1, "result": answer}));
        let gone = async {
            loop {
                match bench._jobs.recv().await {
                    Some(Job::Plugin(Event::Exited { run: ended, why, .. })) if ended == run => return why,
                    Some(_) => {}
                    None => return "no jobs".to_string(),
                }
            }
        };
        match tokio::time::timeout(Duration::from_millis(700), gone).await {
            Ok(why) => assert!(ends && why.contains("another api"), "{answer}: {why}"),
            Err(_) => assert!(!ends, "{answer}"),
        }
    }
}
