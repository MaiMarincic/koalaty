//! The client against a fake core on a Unix socket, and against a real
//! `hc` when one is installed.

use super::fake::{self, CLOSE, CREDIT, DATA, EVENTS, Fake, frame};
use super::*;
use std::time::Duration;

type Inbox = mpsc::UnboundedReceiver<Incoming>;

async fn next(inbox: &mut Inbox) -> Incoming {
    tokio::time::timeout(Duration::from_secs(5), inbox.recv())
        .await
        .expect("nothing came from the core")
        .expect("the client is gone")
}

async fn connected() -> (Fake, Arc<Core>, Inbox) {
    let fake = Fake::start();
    let (core, inbox) = Core::connect_to(&fake.path).await.unwrap();
    (fake, core, inbox)
}

#[test]
fn the_socket_is_where_the_core_puts_it() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| PathBuf::from(value))
    };
    let at = |pairs, run_user: Option<&str>| {
        socket_in(&env(pairs), "/home/me".into(), run_user.map(PathBuf::from)).to_string_lossy().into_owned()
    };
    assert_eq!(at(&[("HC_SOCKET", "/x/core.sock"), ("XDG_RUNTIME_DIR", "/run/user/7")], None), "/x/core.sock");
    assert_eq!(at(&[("XDG_RUNTIME_DIR", "/run/user/7")], Some("/run/user/9")), "/run/user/7/herdr-core/default.sock");
    assert_eq!(
        at(&[("XDG_RUNTIME_DIR", "/run/user/7"), ("HC_SESSION", " work ")], None),
        "/run/user/7/herdr-core/work.sock"
    );
    // A login without the variable still has the folder.
    assert_eq!(at(&[("HC_SESSION", "work")], Some("/run/user/9")), "/run/user/9/herdr-core/work.sock");
    assert_eq!(real_uid("Name:\tkoalaty\nUid:\t1000\t1001\t1002\t1003\nGid:\t7\t7\t7\t7\n"), Some(1000));
    assert_eq!((real_uid("Name:\tkoalaty\n"), real_uid("Uid:\tme\n")), (None, None));
    // Without a runtime dir the socket is beside the session's state.
    assert_eq!(at(&[], None), "/home/me/.local/state/herdr-core/default/default.sock");
    assert_eq!(at(&[("XDG_STATE_HOME", "/s"), ("HC_SESSION", "work")], None), "/s/herdr-core/work/work.sock");
}

#[tokio::test]
async fn hello_names_the_generation_and_keeps_what_the_core_said() {
    let (fake, core, _inbox) = connected().await;
    assert_eq!(core.hello, Checked { version: compat::CORE.into(), notice: None, read_only: None });
    let (_, method, params) = fake.state().calls[0].clone();
    assert_eq!((method.as_str(), params), ("hello", json!({"framed": true, "generation": 1})));
}

#[tokio::test]
async fn a_core_koalaty_does_not_know_is_refused_or_read_only() {
    // Another generation: the core refuses, and the message says what to do.
    let fake = Fake::start();
    fake.state().hello = json!({"error": {"code": -32000, "message": "protocol generation 1 not supported", "data": {"kind": "unsupported_generation", "hint": "this core speaks generation 2"}}});
    let why = Core::connect_to(&fake.path).await.err().unwrap().to_string();
    assert!(
        why.contains("does not speak protocol generation 1")
            && why.contains("this core speaks generation 2")
            && why.contains("Update koalaty"),
        "{why}"
    );
    // A core that answers with another generation without refusing.
    let mut other = fake::hello(compat::CORE);
    other["generation"] = json!(3);
    fake.state().hello = other;
    assert!(Core::connect_to(&fake.path).await.err().unwrap().to_string().contains("generation 3"));
    // Too old: a method is missing.
    let mut old = fake::hello("0.1.2");
    old["methods"] = json!(["terminal.run", "terminal.list"]);
    fake.state().hello = old;
    assert!(Core::connect_to(&fake.path).await.err().unwrap().to_string().contains("herdr-core 0.1.2 is too old"));
    // A series koalaty does not know connects, read-only. An older release connects with a notice.
    fake.state().hello = fake::hello("0.2.0");
    let (core, _inbox) = Core::connect_to(&fake.path).await.unwrap();
    assert!(core.hello.read_only.as_deref().unwrap().contains("herdr-core 0.2.0 is newer"));
    fake.state().hello = fake::hello("0.1.20");
    let (core, _inbox) = Core::connect_to(&fake.path).await.unwrap();
    assert!(core.hello.read_only.is_none() && core.hello.notice.as_deref().unwrap().contains("older than 0.1.23"));
    // Any other error of hello is passed on as the core worded it.
    fake.state().hello = json!({"error": fake::error("denied", "not for you")});
    assert_eq!(Core::connect_to(&fake.path).await.err().unwrap().to_string(), "not for you");
    // Something that is not a core.
    let path = std::env::temp_dir().join(format!("kt-none-{}.sock", std::process::id()));
    assert!(Core::connect_to(&path).await.err().unwrap().to_string().contains("no core at"));
}

#[tokio::test]
async fn a_call_is_one_json_rpc_frame_and_gets_its_own_answer() {
    let (fake, core, _inbox) = connected().await;
    fake.state().answers.insert("terminal.get".into(), Ok(json!({"address": "t1"})));
    assert_eq!(core.call("terminal.get", json!({"terminal": "t1"})).await.unwrap(), json!({"address": "t1"}));
    let (id, method, params) = fake.state().calls[1].clone();
    assert_eq!((id, method.as_str(), params), (1, "terminal.get", json!({"terminal": "t1"})));
    // An error keeps the core's word for it and its hint.
    let failed = core.call("terminal.rm", json!({})).await.unwrap_err();
    assert_eq!(
        (kind(&failed), failed.to_string().as_str()),
        ("method_not_found", "no method terminal.rm (see hc schema)")
    );
    fake.state().answers.insert("doc.set".into(), Err(fake::error("conflict", "someone wrote first")));
    let failed = core.call("doc.set", json!({})).await.unwrap_err();
    assert_eq!((kind(&failed), failed.to_string().as_str()), ("conflict", "someone wrote first"));
    assert_eq!(kind(&anyhow!("not the core's answer")), "");
    // Calls run side by side: the answers come back in any order and each finds its call.
    fake.state().silent.extend(["slow".to_string(), "fast".to_string()]);
    let (first, second) = (core.clone(), core.clone());
    let slow = tokio::spawn(async move { first.call("slow", json!({})).await });
    let fast = tokio::spawn(async move { second.call("fast", json!({})).await });
    fake.wait("both calls", |state| state.calls.len() == 6).await;
    let id_of = |method: &str| fake.state().calls.iter().find(|(_, name, _)| name == method).unwrap().0;
    // An answer nobody waits for, and bytes that are not JSON, are passed over.
    fake.reply(999, json!("stray"));
    fake.send(frame(0, DATA, b"not json"));
    fake.reply(id_of("fast"), json!("fast one"));
    fake.reply(id_of("slow"), json!("slow one"));
    assert_eq!(fast.await.unwrap().unwrap(), json!("fast one"));
    assert_eq!(slow.await.unwrap().unwrap(), json!("slow one"));
}

#[tokio::test]
async fn what_the_viewer_sends_is_framed_as_the_core_reads_it() {
    let (fake, core, _inbox) = connected().await;
    core.input(7, b"ls\r").await.unwrap();
    core.credit(7, 70_000).await.unwrap();
    core.resize(7, 120, 40).await.unwrap();
    core.focus(7, true).await.unwrap();
    core.focus(7, false).await.unwrap();
    core.close(7).await.unwrap();
    fake.wait("six frames", |state| state.frames.len() == 6).await;
    let frames = fake.state().frames.clone();
    assert_eq!(frames[0], (7, DATA, b"ls\r".to_vec()));
    assert_eq!(frames[1], (7, CREDIT, 70_000u32.to_le_bytes().to_vec()));
    assert_eq!(frames[2], (7, 3, vec![120, 0, 40, 0]));
    assert_eq!((frames[3].clone(), frames[4].clone()), ((7, 4, vec![1]), (7, 4, vec![0])));
    assert_eq!(frames[5], (7, CLOSE, Vec::new()));
    // The bytes themselves: channel, kind, length, payload, all little endian.
    assert_eq!(frame(0x0102_0304, CREDIT, &[9, 8]), [4, 3, 2, 1, 1, 2, 0, 0, 0, 9, 8]);
}

#[tokio::test]
async fn output_and_the_end_of_a_channel_reach_the_app() {
    let (fake, core, mut inbox) = connected().await;
    let attached = core.call("terminal.attach", json!({"terminal": "t1"})).await.unwrap();
    let channel = attached["channel"].as_u64().unwrap() as u32;
    // Two frames in one write, and one frame in two writes.
    let mut both = frame(channel, DATA, b"hello ");
    both.extend(frame(channel, DATA, b"world"));
    fake.send(both);
    let split = frame(channel, DATA, &[b'x'; 300]);
    fake.send(split[..5].to_vec());
    fake.send(split[5..].to_vec());
    for wanted in [b"hello ".to_vec(), b"world".to_vec(), vec![b'x'; 300]] {
        let Incoming::Output { channel: on, bytes } = next(&mut inbox).await else { panic!("not output") };
        assert_eq!((on, bytes), (channel, wanted));
    }
    // Frame kinds this client does not know are passed over, as a newer core may send them:
    // 3 is a size for an observer, 7 says who sets the size.
    fake.send(frame(channel, 3, &[80, 0, 24, 0]));
    fake.send(frame(channel, 7, &[80, 0, 24, 0, 1]));
    fake.send(frame(channel, 200, b"from the future"));
    // An empty frame is output too.
    fake.send(frame(channel, DATA, b""));
    let Incoming::Output { bytes, .. } = next(&mut inbox).await else { panic!("not output") };
    assert!(bytes.is_empty());
    // The program ended: the reason is the core's JSON. A detach is answered with an empty close.
    fake.send(frame(channel, CLOSE, br#"{"reason":"exited","exit_code":0,"signal":null}"#));
    let Incoming::Closed { channel: on, reason } = next(&mut inbox).await else { panic!("not closed") };
    assert_eq!((on, reason["reason"].as_str(), reason["exit_code"].as_u64()), (channel, Some("exited"), Some(0)));
    fake.send(frame(channel, CLOSE, b""));
    let Incoming::Closed { reason, .. } = next(&mut inbox).await else { panic!("not closed") };
    assert_eq!(reason, Value::Null);
    // Output is not credited by the client itself: the app does that once it drew the bytes.
    assert!(fake.state().frames.is_empty());
}

#[tokio::test]
async fn events_are_credited_and_arrive_in_order() {
    let (fake, core, mut inbox) = connected().await;
    fake.state().terminals = vec![json!({"address": "t1", "state": "live"})];
    let snapshot = core.call("events.subscribe", json!({})).await.unwrap();
    assert_eq!(
        (snapshot["channel"].as_u64(), snapshot["terminals"][0]["address"].as_str()),
        (Some(EVENTS as u64), Some("t1"))
    );
    // One notification per frame, then several in one frame, with a heartbeat and a line that is not JSON.
    let created = json!({"jsonrpc": "2.0", "method": "event", "params": {"seq": 1, "type": "created", "terminal": "t2", "data": {"address": "t2"}}});
    fake.event(created.clone());
    let status = json!({"jsonrpc": "2.0", "method": "event", "params": {"seq": 2, "type": "status", "terminal": "t2", "data": {"status": {"state": "working"}}}});
    let heartbeat = json!({"jsonrpc": "2.0", "method": "heartbeat", "params": {"seq": 2}});
    // After events were lost the core sends the terminals again, as `missed`.
    let missed = json!({"jsonrpc": "2.0", "method": "missed", "params": {"seq": 9, "terminals": [{"address": "t1"}, {"address": "t2"}]}});
    let several = format!("{status}\n{heartbeat}\nnot json\n{missed}\n");
    fake.send(frame(EVENTS, DATA, several.as_bytes()));
    for wanted in [&created, &status, &heartbeat, &missed] {
        let Incoming::Event(event) = next(&mut inbox).await else { panic!("not an event") };
        assert_eq!(&event, wanted);
    }
    // Each frame is credited in full, or the core stops sending events.
    fake.wait("two credits", |state| state.frames.len() == 2).await;
    let credits: Vec<(u32, u8, u32)> = fake
        .state()
        .frames
        .iter()
        .map(|(channel, kind, payload)| (*channel, *kind, u32::from_le_bytes(payload[..].try_into().unwrap())))
        .collect();
    assert_eq!(
        credits,
        [(EVENTS, CREDIT, format!("{created}\n").len() as u32), (EVENTS, CREDIT, several.len() as u32)]
    );
    // Another channel's bytes are output, not events, and are not credited here.
    fake.send(frame(EVENTS + 5, DATA, b"{}"));
    assert!(matches!(next(&mut inbox).await, Incoming::Output { channel, .. } if channel == EVENTS + 5));
    assert_eq!(fake.state().frames.len(), 2);
}

#[tokio::test]
async fn a_lost_connection_fails_the_waiting_calls_and_the_later_ones() {
    let (fake, core, mut inbox) = connected().await;
    fake.state().silent.insert("terminal.list".into());
    let waiting = core.clone();
    let call = tokio::spawn(async move { waiting.call("terminal.list", json!({})).await });
    fake.wait("the call", |state| state.calls.len() == 2).await;
    fake.hang_up();
    assert_eq!(call.await.unwrap().unwrap_err().to_string(), "lost the core during terminal.list");
    assert!(matches!(next(&mut inbox).await, Incoming::Lost(_)));
    // Nothing reads answers any more: a call fails at once instead of waiting for ever.
    let later = tokio::time::timeout(Duration::from_secs(5), core.call("doc.get", json!({"name": "x"})))
        .await
        .expect("the call hangs");
    assert!(later.unwrap_err().to_string().contains("lost the core"));
}

#[tokio::test]
async fn a_frame_too_large_to_be_one_ends_the_connection() {
    let (fake, _core, mut inbox) = connected().await;
    let mut header = frame(4, DATA, b"");
    header[5..9].copy_from_slice(&((MAX_PAYLOAD as u32) + 1).to_le_bytes());
    fake.send(header);
    let Incoming::Lost(why) = next(&mut inbox).await else { panic!("not lost") };
    assert_eq!(why, format!("frame of {} bytes", MAX_PAYLOAD + 1));
}

/// A real core in a session of its own, stopped when the test ends.
struct RealCore {
    folder: PathBuf,
    session: String,
}

impl RealCore {
    fn hc(&self) -> std::process::Command {
        let mut hc = std::process::Command::new("hc");
        hc.env("HC_SESSION", &self.session).env("HC_SOCKET", self.folder.join("core.sock"));
        // Its state and its settings are its own too: nothing of the person's core is read or written.
        hc.env("XDG_STATE_HOME", self.folder.join("state")).env("XDG_CONFIG_HOME", self.folder.join("config"));
        hc.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        hc
    }
}

impl Drop for RealCore {
    fn drop(&mut self) {
        let _ = self.hc().args(["server", "stop"]).status();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Runs only where `hc` is installed. The core is a throwaway one: its own
/// session, socket and state folder.
#[tokio::test]
async fn a_real_core_speaks_the_protocol_the_fake_one_does() {
    if std::process::Command::new("hc").arg("--version").output().is_err() {
        return crate::skip_test("a_real_core_speaks_the_protocol_the_fake_one_does", "hc is not on PATH");
    }
    let session = format!("kt-test-{}", std::process::id());
    let real = RealCore { folder: std::env::temp_dir().join(&session), session };
    std::fs::create_dir_all(&real.folder).unwrap();
    assert!(real.hc().args(["server", "start"]).status().unwrap().success(), "hc server start failed");
    let (core, mut inbox) = Core::connect_to(&real.folder.join("core.sock")).await.unwrap();
    // The installed core passes the check, whatever it says about its age.
    assert!(!core.hello.version.is_empty());
    // A document nobody wrote is null at version 0. A write gives the next version, and a
    // write with an old version is a conflict that leaves the document as it is.
    let name = crate::shared::DOC;
    let fresh = core.call("doc.get", json!({"name": name})).await.unwrap();
    assert_eq!((fresh["value"].clone(), fresh["version"].as_u64()), (Value::Null, Some(0)));
    let value: Value = serde_json::from_str(include_str!("../../tests/fixtures/app-0.1.21-splits.json")).unwrap();
    let written = core.call("doc.set", json!({"name": name, "version": 0, "value": value})).await.unwrap();
    let version = written["version"].as_u64().unwrap();
    assert!(version > 0);
    let late = core.call("doc.set", json!({"name": name, "version": 0, "value": {"spaces": []}})).await.unwrap_err();
    assert_eq!(kind(&late), "conflict");
    let read = core.call("doc.get", json!({"name": name})).await.unwrap();
    assert_eq!((read["value"].clone(), read["version"].as_u64()), (value.clone(), Some(version)));
    // The two-writer round of koalaty against it: a stale write reads what the core holds.
    let stale = crate::shared::Document::default();
    let crate::sync::DocOutcome::Conflict(held, at) =
        crate::sync::round(&core, crate::state::LOCAL, 0, Some(stale)).await
    else {
        panic!("no conflict")
    };
    assert_eq!((held, at), (value, version));
    // Events come on the channel the subscription names, and a terminal that starts is one.
    let snapshot = core.call("events.subscribe", json!({})).await.unwrap();
    assert!(snapshot["channel"].as_u64().is_some_and(|channel| channel > 0) && snapshot["terminals"].is_array());
    let run = json!({"argv": ["sh", "-c", "sleep 30"], "labels": {crate::shared::SEEN_LABEL: "0"}, "no_parent": true, "size": {"cols": 80, "rows": 24}});
    let started = core.call("terminal.run", run).await.unwrap();
    let address = started["address"].as_str().unwrap().to_string();
    loop {
        let Incoming::Event(event) = next(&mut inbox).await else { continue };
        if event["params"]["type"] == "created" && event["params"]["terminal"] == address.as_str() {
            assert_eq!(event["params"]["data"]["labels"][crate::shared::SEEN_LABEL], "0");
            break;
        }
    }
    let unknown = core.call("terminal.get", json!({"terminal": "t999"})).await.unwrap_err();
    assert_eq!(kind(&unknown), "not_found");
    core.call("terminal.kill", json!({"terminal": address})).await.unwrap();
}

#[test]
fn a_failed_call_is_logged_by_its_kind_without_the_cores_words() {
    let quoting = RpcError { message: "no terminal for `deploy --token hunter2`".into(), kind: "not_found".into() };
    assert_eq!(for_log(&anyhow::Error::new(quoting)), "not_found");
    let plain = RpcError { message: "cannot run /srv/secret/tool".into(), kind: String::new() };
    assert_eq!(for_log(&anyhow::Error::new(plain)), "an error of no kind");
    // What koalaty says itself names a method, nothing of the user's.
    assert_eq!(for_log(&anyhow!("lost the core during terminal.run")), "lost the core during terminal.run");
}
