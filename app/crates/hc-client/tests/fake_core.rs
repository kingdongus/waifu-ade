//! Protocol tests against an in-process fake core on a Unix socket.

use hc_client::frame::{self, Kind};
use hc_client::{AttachParams, Change, Client, EventMsg, Session, SessionEvent, StreamMsg, TerminalTable};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

fn sock_path(name: &str) -> PathBuf {
    // Unix socket paths are short-limited: keep them in /tmp.
    let p = PathBuf::from(format!("/tmp/hcc-{}-{name}.sock", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

fn terminal(addr: &str, character: &str) -> Value {
    json!({"address":addr,"state":"live","cols":80,"rows":24,"labels":{"companion.character":character,"companion.agent":"claude"}})
}

/// What the fake core saw from the client, for assertions.
#[derive(Debug)]
enum Seen {
    Credit(u32, u32),
    Input(u32, Vec<u8>),
    Close(u32),
    Resize(u32, u16, u16),
}

/// Serves one connection: plain hello, then framed; scripted replies.
fn serve(stream: UnixStream, seen: Sender<Seen>) {
    let mut r = BufReader::new(stream.try_clone().unwrap());
    let mut w = stream;
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    let hello: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(hello["params"]["framed"], true);
    let reply = json!({"jsonrpc":"2.0","id":hello["id"],"result":{"generation":1,"version":"0.1.19-fake","framed":true,
        "methods":[],"features":["framed","attach","events","automatic_input"],"core":{}}});
    writeln!(w, "{reply}").unwrap();
    while let Ok(Some(f)) = frame::read(&mut r) {
        if f.channel != 0 {
            let _ = seen.send(match Kind::from_u8(f.kind) {
                Some(Kind::Credit) => Seen::Credit(f.channel, u32::from_le_bytes(f.payload[..4].try_into().unwrap())),
                Some(Kind::Data) => {
                    // Echo typed input back as output, like a shell would.
                    let mut out = b"echo:".to_vec();
                    out.extend(&f.payload);
                    frame::write(&mut w, f.channel, Kind::Data, &out).unwrap();
                    Seen::Input(f.channel, f.payload)
                }
                Some(Kind::Close) => {
                    frame::write(&mut w, f.channel, Kind::Close, b"").unwrap();
                    Seen::Close(f.channel)
                }
                Some(Kind::Resize) => Seen::Resize(
                    f.channel,
                    u16::from_le_bytes([f.payload[0], f.payload[1]]),
                    u16::from_le_bytes([f.payload[2], f.payload[3]]),
                ),
                _ => continue,
            });
            continue;
        }
        let msg: Value = serde_json::from_slice(&f.payload).unwrap();
        let id = msg["id"].clone();
        let reply = |result: Value| json!({"jsonrpc":"2.0","id":id,"result":result}).to_string();
        match msg["method"].as_str().unwrap() {
            "events.subscribe" => {
                frame::write(&mut w, 0, Kind::Data, reply(json!({"seq":5,"channel":1,"terminals":[terminal("t1","miso")]})).as_bytes())
                    .unwrap();
                // Two events split across three frames, then a heartbeat.
                let lines = format!(
                    "{}\n{}\n{}\n",
                    json!({"jsonrpc":"2.0","method":"event","params":{"seq":6,"type":"created","terminal":"t2","data":terminal("t2","mina")}}),
                    json!({"jsonrpc":"2.0","method":"event","params":{"seq":7,"type":"status","terminal":"t1","data":{"status":{"state":"blocked","app":"claude-code","kind":"permission","msg":""},"records":{},"reported":true}}}),
                    json!({"jsonrpc":"2.0","method":"heartbeat","params":{"seq":7}}),
                );
                let b = lines.as_bytes();
                for chunk in [&b[..10], &b[10..b.len() - 7], &b[b.len() - 7..]] {
                    frame::write(&mut w, 1, Kind::Data, chunk).unwrap();
                }
            }
            "terminal.attach" => {
                let observe = msg["params"]["observe"].as_bool().unwrap();
                frame::write(
                    &mut w,
                    0,
                    Kind::Data,
                    reply(json!({"channel":2,"terminal":terminal("t1","miso"),"resize_notifications":observe,"automatic_input":true}))
                        .as_bytes(),
                )
                .unwrap();
                // First paint immediately after the reply: must not be lost.
                frame::write(&mut w, 2, Kind::Data, b"\x1b[2Jpaint").unwrap();
                if observe {
                    frame::write(&mut w, 2, Kind::Resize, &[100, 0, 30, 0]).unwrap();
                }
            }
            "terminal.get" => {
                let e = json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":"no terminal t9","data":{"kind":"not_found","hint":"hc ls"}}});
                frame::write(&mut w, 0, Kind::Data, e.to_string().as_bytes()).unwrap();
            }
            "slow" => {} // never answered
            m => panic!("unexpected method {m}"),
        }
    }
}

struct FakeCore {
    seen: std::sync::mpsc::Receiver<Seen>,
    conn: std::sync::Arc<std::sync::Mutex<Option<UnixStream>>>,
}

impl FakeCore {
    /// What a core restart looks like to a client: the connection drops.
    fn kill(&self) {
        if let Some(s) = self.conn.lock().unwrap().take() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
}

fn start_core(path: &PathBuf) -> FakeCore {
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path).unwrap();
    let (tx, rx) = channel();
    let conn = std::sync::Arc::new(std::sync::Mutex::new(None));
    let c2 = conn.clone();
    std::thread::spawn(move || {
        if let Ok((s, _)) = listener.accept() {
            *c2.lock().unwrap() = Some(s.try_clone().unwrap());
            serve(s, tx);
        }
    });
    FakeCore { seen: rx, conn }
}

#[test]
fn hello_subscribe_events_and_errors() {
    let path = sock_path("events");
    let _core = start_core(&path);
    let c = Client::connect(&path).unwrap();
    assert_eq!(c.hello().version, "0.1.19-fake");
    assert!(c.hello().has_feature("automatic_input"));

    let (snap, mut events) = c.subscribe(json!({})).unwrap();
    let mut table = TerminalTable::from_snapshot(snap.seq, snap.terminals);
    let mut changes = vec![];
    while let Some(m) = events.recv_timeout(Duration::from_secs(2)) {
        let heartbeat = matches!(m, EventMsg::Heartbeat { .. });
        changes.push(table.apply(&m));
        if heartbeat {
            break;
        }
    }
    assert_eq!(changes, vec![Change::Added("t2".into()), Change::Updated("t1".into()), Change::None]);
    assert_eq!(table.companions().count(), 2);
    assert_eq!(table.get("t1").unwrap().status.as_ref().unwrap().kind.as_deref(), Some("permission"));

    let err = c.call::<Value>("terminal.get", json!({"terminal":"t9"})).unwrap_err();
    assert_eq!(err.kind(), Some("not_found"));

    let slow = c.call_timeout::<Value>("slow", json!({}), Duration::from_millis(200)).unwrap_err();
    assert!(matches!(slow, hc_client::Error::Timeout));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn attach_paint_input_credit_resize_close() {
    let path = sock_path("attach");
    let core = start_core(&path);
    let seen = &core.seen;
    let c = Client::connect(&path).unwrap();
    let mut a = c
        .attach(&AttachParams {
            terminal: "t1".into(),
            cols: 80,
            rows: 24,
            observe: true,
            resize_notifications: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(a.info.channel, 2);

    // The first paint races the reply on the reader thread; it must arrive.
    assert_eq!(a.stream.recv_timeout(Duration::from_secs(2)), Some(StreamMsg::Data(b"\x1b[2Jpaint".to_vec())));
    a.stream.credit(10).unwrap();
    assert_eq!(a.stream.recv_timeout(Duration::from_secs(2)), Some(StreamMsg::Resize { cols: 100, rows: 30 }));

    a.input(b"ls\r").unwrap();
    assert_eq!(a.stream.recv_timeout(Duration::from_secs(2)), Some(StreamMsg::Data(b"echo:ls\r".to_vec())));
    a.resize(120, 40).unwrap();

    let got: Vec<Seen> = (0..3).map(|_| seen.recv_timeout(Duration::from_secs(2)).unwrap()).collect();
    assert!(matches!(got[0], Seen::Credit(2, 10)), "{got:?}");
    assert!(matches!(&got[1], Seen::Input(2, b) if b == b"ls\r"), "{got:?}");
    assert!(matches!(got[2], Seen::Resize(2, 120, 40)), "{got:?}");

    drop(a); // detaching sends CLOSE
    assert!(matches!(seen.recv_timeout(Duration::from_secs(2)).unwrap(), Seen::Close(2)));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn session_reconnects_after_core_restart() {
    let path = sock_path("session");
    let core1 = start_core(&path);
    let session = Session::start(
        path.clone(),
        hc_client::Backoff { first: Duration::from_millis(50), max: Duration::from_millis(200), silence: Duration::from_secs(45) },
    );

    let first = session.recv_timeout(Duration::from_secs(3)).unwrap();
    let SessionEvent::Connected { seq, terminals, .. } = first else { panic!("{first:?}") };
    assert_eq!((seq, terminals.len()), (5, 1));

    // Restart: the old connection drops, a new core listens on the same path.
    core1.kill();
    let wait = |want_up: bool| {
        for _ in 0..40 {
            match session.recv_timeout(Duration::from_millis(250)) {
                Some(SessionEvent::Disconnected(_)) if !want_up => return true,
                Some(SessionEvent::Connected { seq, .. }) if want_up => return seq == 5,
                _ => {}
            }
        }
        false
    };
    assert!(wait(false), "session never noticed the loss");
    let _core2 = start_core(&path);
    assert!(wait(true), "session never reconnected");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn receiver_can_move_to_another_thread() {
    let path = sock_path("split");
    let core = start_core(&path);
    let c = Client::connect(&path).unwrap();
    let mut a = c.attach(&AttachParams { terminal: "t1".into(), cols: 80, rows: 24, ..Default::default() }).unwrap();
    let rx = a.stream.take_receiver();
    let reader = std::thread::spawn(move || {
        let mut got = vec![];
        while let Ok(m) = rx.recv_timeout(Duration::from_secs(2)) {
            let done = matches!(&m, StreamMsg::Data(d) if d.starts_with(b"echo:"));
            got.push(m);
            if done {
                break;
            }
        }
        got
    });
    a.input(b"x").unwrap(); // the sending side stays here
    let got = reader.join().unwrap();
    assert_eq!(got.first(), Some(&StreamMsg::Data(b"\x1b[2Jpaint".to_vec())));
    assert_eq!(got.last(), Some(&StreamMsg::Data(b"echo:x".to_vec())));
    assert!(a.stream.try_recv().is_none());
    drop(a);
    assert!(matches!(core.seen.recv_timeout(Duration::from_secs(2)).unwrap(), Seen::Input(2, _)));
    assert!(matches!(core.seen.recv_timeout(Duration::from_secs(2)).unwrap(), Seen::Close(2)));
    let _ = std::fs::remove_file(&path);
}
