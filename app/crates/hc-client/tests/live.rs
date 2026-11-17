//! Against the real core on this machine. Opt-in: `cargo test -p hc-client --test live -- --ignored`.
//! Companion terminals are only ever attached with `observe` (never typed into
//! or resized); input is tested on a throwaway shell that is removed afterwards.

use hc_client::endpoint::{ProcessEnv, socket_path};
use hc_client::{AttachParams, Client, StreamMsg, TerminalTable};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn connect() -> Client {
    Client::connect(&socket_path(&ProcessEnv)).expect("a running herdr-core")
}

#[test]
#[ignore]
fn live_snapshot_is_fully_typed() {
    let c = connect();
    println!("core {} features {:?}", c.hello().version, c.hello().features);
    let (snap, _events) = c.subscribe(json!({})).unwrap();
    // Every live record deserialized (the typed model matched the real data).
    let raw: Value = c.call("terminal.list", json!({"all": true})).unwrap();
    assert_eq!(
        raw["terminals"].as_array().unwrap().iter().filter(|t| t["state"] == "live").count(),
        snap.terminals.iter().filter(|t| t.is_live()).count()
    );
    let table = TerminalTable::from_snapshot(snap.seq, snap.terminals);
    for t in table.companions() {
        let comp = t.companion().unwrap();
        println!(
            "  {:<6} {:<14} {:<7} status={:<8} turn={} parent={:?}",
            t.address,
            comp.character,
            comp.agent.unwrap_or_default(),
            t.status.as_ref().map_or("-", |s| s.state.as_str()),
            t.turn,
            comp.parent.map(|p| p.terminal)
        );
    }
}

#[test]
#[ignore]
fn live_observe_a_companion() {
    let c = connect();
    let (snap, _e) = c.subscribe(json!({})).unwrap();
    let table = TerminalTable::from_snapshot(snap.seq, snap.terminals);
    let Some(t) = table.companions().next() else {
        println!("no companion running; skipped");
        return;
    };
    let started = Instant::now();
    let mut a = c
        .attach(&AttachParams {
            terminal: t.address.clone(),
            cols: t.cols,
            rows: t.rows,
            observe: true,
            resize_notifications: true,
            ..Default::default()
        })
        .unwrap();
    let mut bytes = 0;
    let mut first = None;
    while let Some(m) = a.stream.recv_timeout(Duration::from_millis(500)) {
        if let StreamMsg::Data(d) = m {
            first.get_or_insert(started.elapsed());
            bytes += d.len();
            a.stream.credit(d.len()).unwrap();
        }
    }
    println!("observed {} ({}x{}): first paint {:?}, {bytes} bytes", t.address, t.cols, t.rows, first);
    assert!(bytes > 0);
}

#[test]
#[ignore]
fn live_type_into_a_scratch_shell() {
    let c = connect();
    let run: Value = c
        .call(
            "terminal.run",
            json!({"argv": ["/bin/sh"], "name": format!("hc-client-live-{}", std::process::id()), "labels": {"hc-client.test": "1"}}),
        )
        .unwrap();
    let addr = run["address"].as_str().or(run["terminal"]["address"].as_str()).expect("run result has an address").to_string();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut a = c.attach(&AttachParams { terminal: addr.clone(), cols: 80, rows: 24, ..Default::default() }).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let sent = Instant::now();
        a.input(b"echo hc-client-$((6*7))\r").unwrap();
        let mut out = String::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && !out.contains("hc-client-42") {
            if let Some(StreamMsg::Data(d)) = a.stream.recv_timeout(Duration::from_millis(200)) {
                a.stream.credit(d.len()).unwrap();
                out.push_str(&String::from_utf8_lossy(&d));
            }
        }
        println!("round trip {:?}", sent.elapsed());
        assert!(out.contains("hc-client-42"), "output was {out:?}");
    }));
    let _ = c.call::<Value>("terminal.kill", json!({"terminal": addr}));
    std::thread::sleep(Duration::from_millis(200));
    let _ = c.call::<Value>("terminal.rm", json!({"terminal": addr}));
    result.unwrap();
}
