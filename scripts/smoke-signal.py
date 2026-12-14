#!/usr/bin/env python3
"""Drive Signal through the native Workshop, an isolated RPC child and the chat queue.

Build with --features selftest, then run scripts/smoke-signal.py --output /tmp/signal-shots.
"""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
import time

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("telegram", Path(__file__).with_name("smoke-telegram.py"))
tg = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tg)
hearth = tg.hearth
BOT = "11111111-1111-4111-8111-111111111111"
ME = "22222222-2222-4222-8222-222222222222"
OTHER = "33333333-3333-4333-8333-333333333333"
ACCOUNT = "+15550000000"
LINK = "sgnl://linkdevice?uuid=SIMULATED&pub_key=OFFLINE-TEST-KEY-ONLY"


def rpc():
    """Acts only on the pipes the app creates. No account, external requests or Keychain."""
    device = Path(sys.argv[sys.argv.index("--data-dir") + 1])
    root = device.parent
    assert device.name == "device" and root.name == "signal"
    device.mkdir(exist_ok=True)
    identity = dict(number=ACCOUNT, aci=BOT)
    sent = 0

    def notify(ts, body, quote=None, sender=ME, **extra):
        data = dict(timestamp=ts, message=body, **extra)
        if quote is not None:
            data.update(quote=dict(id=quote, authorUuid=BOT))
        env = dict(timestamp=ts, sourceUuid=sender, dataMessage=data)
        print(json.dumps(dict(jsonrpc="2.0", method="receive", params=dict(account=ACCOUNT, envelope=env))), flush=True)

    for line in sys.stdin:
        request = json.loads(line)
        method, params = request["method"], request["params"]
        with (root / "calls.jsonl").open("a") as log:
            log.write(line)
        deliver = False
        if method == "listAccounts":
            result = [identity] if (root / "bridge.json").exists() else []
        elif method == "startLink":
            result = dict(deviceLinkUri=LINK)
        elif method == "finishLink":
            assert params == dict(deviceLinkUri=LINK, deviceName="Waifu ADE")
            if os.environ["SIGNAL_CASE"] in ("qr", "cancel"):
                time.sleep(20)
            result = identity
        elif method == "send":
            assert params["account"] == ACCOUNT and params["recipient"] == [ME]
            sent += 1
            ts = round(time.time() * 1000)
            result = dict(timestamp=ts, results=[dict(type="SUCCESS")])
            deliver = sent == 1 and "Build failed" in params["message"]
        else:
            raise ValueError(method)
        print(json.dumps(dict(jsonrpc="2.0", id=request["id"], result=result)), flush=True)
        if deliver:
            # Even a correct quote is not enough for a group or a different sender.
            notify(ts + 1, "stranger", ts, OTHER)
            notify(ts + 2, "group", ts, groupInfo=dict(groupId="group"))
            notify(ts + 3, "/waifus")
            notify(ts + 4, "/pending")
            notify(ts + 5, tg.PROMPT, ts)
            notify(ts + 5, tg.PROMPT, ts)
            notify(ts - 7200000, "expired", ts)


def run(output, case):
    with tempfile.TemporaryDirectory(prefix="ade-signal-", dir="/tmp") as tmp:
        base = Path(tmp)
        home, state, endpoint = base / "home", base / "state", base / "core.sock"
        home.mkdir()
        state.mkdir()
        root = home / "signal"
        cli = base / "signal-cli"
        cli.write_text(f'#!/bin/sh\nexec "{sys.executable}" "{Path(__file__).resolve()}" --rpc "$@"\n')
        cli.chmod(0o700)
        steps = "3 click menu-section-signal"
        seconds = 5
        fixture = dict(count=2, idle=True, accept_send=True, expected_sends=[])
        if case in ("qr", "pair", "cancel"):
            steps += "; 4 click signal-link"
            seconds = 7
            if case == "cancel":
                steps += "; 5.5 click signal-cancel"
                seconds = 8
        if case in ("chat", "pause", "unshare", "disconnect"):
            root.mkdir()
            config = dict(device=BOT, pairing=42, enabled=True, since=1, filters=dict(projects={tg.PROJECT: 1}))
            (root / "bridge.json").write_text(json.dumps(config))
            (root / "test-owner").write_text(json.dumps([BOT, 42, ME]))
            tg.report(state)
            seconds = 14
            if case in ("pause", "unshare", "disconnect"):
                fixture.update(idle=False, change="idle-all", change_after=9)
                steps += {
                    "pause": "; 5 click signal-enabled; 7 click signal-enabled",
                    "unshare": f"; 5 click signal-project-{tg.PROJECT}",
                    "disconnect": "; 5 click signal-forget; 6 click signal-confirm",
                }[case]
        errors = []
        env = dict(os.environ, WAIFU_HOME=str(home), COMPANION_STATE_DIR=str(state), HC_SOCKET=str(endpoint),
                   WAIFU_TEST_SIGNAL_CLI=str(cli), SIGNAL_CASE=case)
        env.pop("HC_TERMINAL_ID", None)
        with socket.socket(socket.AF_UNIX) as listener:
            listener.bind(str(endpoint))
            listener.listen(1)
            listener.settimeout(20)
            server = threading.Thread(target=hearth.serve, args=(listener, fixture, errors), daemon=True)
            server.start()
            command = [str(hearth.REPO / "app/target/release/waifu-ade"), "--selftest", "--panel", "settings",
                       "--window", "1280x900", "--steps", steps, "--exit-after", str(seconds), "--shot", str(output / f"{case}.png")]
            log = output / f"{case}.log"
            with log.open("w") as out, subprocess.Popen(command, env=env, stdout=out, stderr=out) as app:
                answered = False
                deadline = time.monotonic() + seconds + 15
                while app.poll() is None:
                    if time.monotonic() > deadline:
                        app.kill()
                        raise TimeoutError(case)
                    if fixture.get("sent_texts") and not answered:
                        tg.transcript(state)
                        answered = True
                    time.sleep(.1)
            server.join(timeout=3)
        text = log.read_text()
        assert app.returncode == 0 and not errors and "step: click failed" not in text, (errors, text[-1500:])
        assert "section=signal " in text and LINK not in text and ME not in text, text[-1200:]
        assert (output / f"{case}.png").stat().st_size > 0
        calls = root / "calls.jsonl"
        requests = [json.loads(line) for line in calls.read_text().splitlines()] if calls.exists() else []
        if case == "setup":
            assert not requests
        elif case in ("qr", "pair", "cancel"):
            assert any(r["method"] == "finishLink" for r in requests), requests
            if case == "cancel":
                assert not (root / "device").exists()
            if case == "pair":
                assert json.loads((root / "bridge.json").read_text())["device"] == BOT
        else:
            messages = [r["params"] for r in requests if r["method"] == "send"]
            assert all(p["recipient"] == [ME] and p["account"] == ACCOUNT for p in messages)
            assert all(word not in str(messages) for word in ("private description", "private answer", "stranger", "Miso", tg.PROJECT))
            assert any("Queued in Waifu ADE" in p["message"] for p in messages), messages
            if case == "chat":
                assert fixture.get("sent_texts") == [tg.PROMPT], (fixture, messages)
                answers = [p for p in messages if tg.ANSWER in p["message"]]
                assert len(answers) == 1 and answers[0]["quoteAuthor"] == ME and answers[0]["quoteTimestamp"] > 0, messages
            else:
                assert not fixture.get("sent_texts"), fixture
                saved = json.loads((root / "bridge.json").read_text())
                if case == "disconnect":
                    assert not saved["enabled"] and not any((root / k).exists() for k in ("device", "routes.json", "test-owner"))
                elif case == "unshare":
                    assert saved["enabled"] and tg.PROJECT not in saved["filters"]["projects"]
                    assert tg.PROJECT not in (root / "routes.json").read_text()
                else:
                    assert saved["enabled"] and saved["since"] > 1
        print("PASS", case, flush=True)


if __name__ == "__main__":
    if "--rpc" in sys.argv:
        rpc()
        sys.exit()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("cases", nargs="*", default=["setup", "qr", "cancel", "pair", "chat", "pause", "unshare", "disconnect"])
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    for name in args.cases:
        run(args.output, name)
