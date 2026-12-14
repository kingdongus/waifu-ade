#!/usr/bin/env python3
"""Exercise the Telegram bridge through the app with a fake Bot API and fake core.

Build with --features selftest, then run python3 scripts/smoke-telegram.py --output /tmp/telegram-shots.
"""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("hearth", Path(__file__).with_name("smoke-hearth.py"))
hearth = importlib.util.module_from_spec(spec)
spec.loader.exec_module(hearth)

PROJECT = "/hearth-smoke/project-0"
PROMPT = "Which check failed on main?"
ANSWER = "The isolated payment test failed."


def message(number, text, reply=None, sender=42):
    m = {"chat": {"type": "private", "id": sender}, "from": {"id": sender, "is_bot": False},
         "date": int(time.time()), "text": text, "message_id": number}
    if reply:
        m["reply_to_message"] = {"message_id": reply, "from": {"id": 10, "is_bot": True}}
    return {"update_id": number, "message": m}


def report(state):
    folder = state / "inbox"
    folder.mkdir()
    with sqlite3.connect(folder / "inbox.sqlite") as db:
        db.execute("""CREATE TABLE notices (id TEXT PRIMARY KEY, ts INTEGER, updated INTEGER, terminal TEXT, spawn TEXT,
                    character TEXT, agent TEXT, project TEXT, worktree TEXT, kind TEXT, title TEXT, body TEXT,
                    url TEXT, key TEXT, state TEXT)""")
        now = int(time.time() * 1000)
        db.execute("INSERT INTO notices VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                   ("test", now, now, "tH0", "hearth-smoke", "mina", "codex", PROJECT, PROJECT,
                    "needs-you", "Build failed", "private description", "", "", "unread"))


def transcript(state):
    folder = state / "messages"
    folder.mkdir(exist_ok=True)
    item = dict(v=2, terminal="tH0", character="mina", spawn="hearth-smoke", agent="codex", parts=[], ts=round(time.time()*1000))
    items = [dict(item, kind="you", text=PROMPT, id="q", ended=True),
             dict(item, kind="say", text=ANSWER, id="a", turn="q"),
             dict(item, kind="you", text="Unrelated", id="other", ended=True),
             dict(item, kind="say", text="private answer", id="other-a", turn="other")]
    (folder / "tH0.jsonl").write_text("".join(json.dumps(i) + "\n" for i in items))


def run(output, case):
    with tempfile.TemporaryDirectory(prefix="ade-telegram-", dir="/tmp") as tmp:
        root = Path(tmp)
        home, state, endpoint = root / "home", root / "state", root / "core.sock"
        home.mkdir()
        state.mkdir()
        updates = home / "telegram-updates.json"
        calls = home / "telegram-calls.jsonl"
        updates.write_text("[]")
        steps = "3 click menu-section-telegram"
        seconds = 5
        if case != "setup":
            config = dict(id=10, bot="ade_test_bot", filters=dict(projects={PROJECT: 1}))
            if case == "pair":
                steps += "; 4.2 click telegram-pair"
                seconds = 6
            else:
                config.update(account=42, enabled=True)
                report(state)
                seconds = 10
            (home / "telegram.json").write_text(json.dumps(config))
        fixture = dict(count=2, idle=True, accept_send=True, expected_sends=[])
        if case == "questions":
            asks = state / "asks"
            asks.mkdir()
            request = dict(id="codex-sample-0", ts=round(time.time()*1000), spawn="hearth-smoke",
                           tool="request_user_input", codex=dict(callId="sample"), summary="secret summary",
                           request="secret request", detail="secret detail",
                           questions=[dict(question="Which Signal setup?", options=[
                               dict(label="Dedicated account"), dict(label="Note to Self")])])
            (asks / "tH0.json").write_text(json.dumps(request))
            steps += "; 3.7 press pagedown; 4.5 click telegram-questions"
        if case in ("pause", "unshare"):
            fixture.update(idle=False, change="idle-all", change_after=7)
            toggle = "telegram-enabled" if case == "pause" else f"telegram-project-{PROJECT}"
            steps += f"; 4.1 click {toggle}; 5.6 click {toggle}"
        errors = []
        env = dict(os.environ, WAIFU_HOME=str(home), COMPANION_STATE_DIR=str(state), HC_SOCKET=str(endpoint))
        env.pop("HC_TERMINAL_ID", None)
        if case == "background":
            env["WAIFU_TEST_PAUSE_HUB"] = "1"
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
                asked = answered = False
                deadline = time.monotonic() + seconds + 15
                while app.poll() is None:
                    if time.monotonic() > deadline:
                        app.kill()
                        raise TimeoutError(case)
                    if case == "background" and calls.exists() and not asked:
                        asks = state / "asks"
                        asks.mkdir(exist_ok=True)
                        request = dict(id="permission", ts=round(time.time()*1000), spawn="hearth-smoke",
                                       tool="Read", summary="secret request", detail="secret detail",
                                       canAlways=False, request="secret file", partial=False, rules=[])
                        (asks / "tH0.json").write_text(json.dumps(request))
                        asked = True
                    if case == "background" and asked and not answered:
                        for line in calls.read_text().splitlines():
                            if "Permission requested" in line:
                                updates.write_text(json.dumps([message(20, "approve", json.loads(line)["id"])]))
                                answered = True
                                break
                    if case == "questions" and calls.exists() and not asked:
                        for line in calls.read_text().splitlines():
                            if "Which Signal setup?" in line:
                                reply = json.loads(line)["id"]
                                updates.write_text(json.dumps([message(20, "/pending"), message(21, "1", reply)]))
                                asked = True
                                break
                    if case != "questions" and calls.exists() and not asked:
                        for line in calls.read_text().splitlines():
                            if "Build failed" in line:
                                reply = json.loads(line)["id"]
                                incoming = [message(20, "stranger", reply, 78), message(21, "/waifus"), message(22, "/pending"),
                                            message(23, PROMPT, reply), message(24, "duplicate", reply)]
                                incoming[-1]["message"]["message_id"] = 23
                                temp = updates.with_suffix(".tmp")
                                temp.write_text(json.dumps(incoming))
                                temp.replace(updates)
                                asked = True
                                break
                    if fixture.get("sent_texts") and not answered:
                        transcript(state)
                        answered = True
                    time.sleep(.1)
            server.join(timeout=3)
        if case == "background":
            assert answered and not list((state / "answers").glob("*.json"))
        if case in ("pause", "unshare"):
            config = json.loads((home / "telegram.json").read_text())
            assert config["enabled"] and config["filters"]["projects"][PROJECT] > 1, config
        text = log.read_text()
        assert app.returncode == 0 and not errors and "step: click failed" not in text, (errors, text[-1500:])
        assert (output / f"{case}.png").stat().st_size > 0
        if case == "chat":
            sent = calls.read_text() if calls.exists() else ""
            assert fixture.get("sent_texts") == [PROMPT], (fixture, sent, text[-500:])
            assert sent.count(ANSWER) == 1, sent
            assert not any(word in sent for word in ("private description", "private answer", "stranger", "Miso", PROJECT)), sent
        elif case == "questions":
            sent = calls.read_text()
            assert json.loads((home / "telegram.json").read_text())["filters"]["questions"]
            assert "Question waiting" in sent and "secret" not in sent, sent
            assert sent.count("Which Signal setup?") >= 2 and "1. Dedicated account" in sent and "2. Note to Self" in sent, sent
            assert "cannot be answered" in sent and not fixture.get("sent_texts") and not list((state / "answers").glob("*.json")), sent
        elif case in ("pause", "unshare", "background"):
            sent = calls.read_text()
            assert not fixture.get("sent_texts"), (fixture, sent)
            if case == "background":
                assert "secret" not in sent and "cannot be answered" in sent, sent
            else:
                assert "Queued in Waifu ADE" in sent, sent
        elif case == "pair":
            assert "code=true" in text, text[-800:]
        else:
            assert "bot=false" in text and "telegram" in text, text[-800:]
        print("PASS", case, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("cases", nargs="*", default=["setup", "pair", "chat", "pause", "unshare", "background", "questions"])
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    for name in args.cases:
        run(args.output, name)
