#!/usr/bin/env python3
"""Real GUI restart checks with one private home and a read-only fake core.

Build waifu-ade --release --features selftest, then run on a desktop:
  python3 scripts/smoke-view-session.py --output /tmp/waifu-view-shots
"""
import argparse
import copy
import importlib.util
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import tempfile
import threading

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("hearth", Path(__file__).with_name("smoke-hearth.py"))
hearth = importlib.util.module_from_spec(spec)
spec.loader.exec_module(hearth)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path("/tmp/waifu-view-shots"))
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="waifu-view-", dir="/tmp") as temporary:
        root = Path(temporary)
        home = root / "home"
        home.mkdir()
        (root / "state").mkdir()
        saved = home / "workspace-view.json"
        env = dict(os.environ, WAIFU_HOME=str(home), COMPANION_STATE_DIR=str(root / "state"), COMPANION_STANDALONE="1")
        env.pop("HC_TERMINAL_ID", None)

        def run(name, extra=(), delay=0, seconds=4.5):
            errors = []
            endpoint = root / (name + ".sock")
            with socket.socket(socket.AF_UNIX) as listener:
                listener.bind(str(endpoint))
                listener.listen(1)
                listener.settimeout(15)
                fixture = dict(count=3, pending_input=True, snapshot_delay=delay)
                server = threading.Thread(target=hearth.serve, args=(listener, fixture, errors), daemon=True)
                server.start()
                command = [str(hearth.REPO / "app/target/release/waifu-ade"), "--selftest", "--restore-view", "--no-heartbeat",
                           "--shot", str(args.output / (name + ".png")), "--exit-after", str(seconds), *extra]
                result = subprocess.run(command, cwd=hearth.REPO, env=dict(env, HC_SOCKET=str(endpoint)),
                                        capture_output=True, text=True, timeout=30)
                log = result.stdout + result.stderr
                (args.output / (name + ".log")).write_text(log)
                server.join(timeout=10)
                assert result.returncode == 0 and "panicked at" not in log, (name, log[-4000:])
                assert not errors, (name, errors)
                print("PASS", name, flush=True)
                return log

        def load():
            return json.loads(saved.read_text())

        def chat_windows(state):
            return [w for w in state["windows"] if w["content"]["kind"] == "chat"]

        def assert_chat(log, terminal):
            tabs = re.search(r"tabs=(\[[^\n]*?\])", log)
            assert "chat:" + terminal in log or (tabs and terminal in tabs[1]), log[-4000:]

        run("first-launch", ["--terminal", "tH0", "--type", "Keep my unsent\ndraft", "--panel", "party",
                             "--focus-project", "project-0", "--zoom", "0.62"])
        first = load()
        assert len(first["windows"]) == 2, first
        assert chat_windows(first)[0]["content"]["session"]["draft"] == "Keep my unsent\ndraft"
        assert abs(first["camera"]["zoom"] - .62) < .0001
        assert saved.stat().st_mode & 0o777 == 0o600
        log = run("second-launch")
        assert_chat(log, "tH0")
        assert "panel:party" in log
        second = load()
        assert second["windows"] == first["windows"], (first, second)
        assert second["camera"] == first["camera"], (first["camera"], second["camera"])

        # Restore a mixed view: a dedicated chat tab, Archive, floating chats,
        # folded windows, moved/resized bounds, attachments and a hidden panel.
        mixed = copy.deepcopy(second)
        mixed["tabs"] += [{"kind": "chat", "session": {"terminal": "tH1", "spawn": "hearth-smoke", "draft": "Tab draft"}, "terminal": False},
                          {"kind": "archive"}]
        mixed["active_tab"] = 1
        mixed["party_collapsed"] = ["project:/hearth-smoke/project-1"]
        for w in mixed["windows"]:
            if w["content"]["kind"] == "chat":
                w["bounds"] = dict(x=220., y=100., w=720., h=560.)
                image = next((hearth.REPO / "app/assets").rglob("*.png"))
                w["content"]["session"]["attachments"] = [dict(path=str(image), preview=str(image), width=32, height=32),
                                                           dict(path="/missing/paste.png", preview="/missing/paste.png", width=32, height=32)]
        mixed["windows"].append(dict(content=dict(kind="panel", id="settings"), bounds=dict(x=44., y=60., w=800., h=600.), folded=True))
        saved.write_text(json.dumps(mixed))
        log = run("mixed-active-chat", ["--press", "x"])
        third = load()
        assert_chat(log, "tH1")
        assert third["active_tab"] == 1 and third["tabs"][2]["kind"] == "archive", third
        assert third["tabs"][1]["session"]["draft"] == "Tab draftx", third
        assert len(chat_windows(third)[0]["content"]["session"]["attachments"]) == 1
        assert third["windows"][-1]["folded"]
        assert third["camera"] == first["camera"]
        assert third["party_collapsed"] == mixed["party_collapsed"]

        # Panels fit a smaller display; switching to Hub shows the restored view.
        run("smaller-display", ["--window", "600x620", "--press", "alt-left"])
        small = load()
        assert small["active_tab"] == 0, small
        for w in small["windows"]:
            b = w["bounds"]
            assert 0 <= b["x"] and 0 <= b["y"] and b["x"] + b["w"] <= 600, b
        assert small["native_size"] == [600., 620.]

        # A terminal ID reused by another spawn must not inherit the old draft.
        stale = copy.deepcopy(small)
        chat_windows(stale)[0]["content"]["session"]["spawn"] = "ended-session"
        saved.write_text(json.dumps(stale))
        run("ended-session", ["--panel", "settings"])
        ended = load()
        assert not chat_windows(ended), ended
        assert all(w["content"].get("id") != "settings" for w in ended["windows"])
        assert ended["tabs"][1]["session"]["draft"] == "Tab draftx"
        run("closed-stays-closed")
        assert load()["windows"] == ended["windows"]

        # Quitting before the first complete snapshot must leave the view intact.
        before = saved.read_bytes()
        log = run("disconnected-startup", delay=6, seconds=2.0)
        assert saved.read_bytes() == before
        assert "windows=[]" in log
        log = run("delayed-restore", delay=1.5)
        assert "panel:party" in log
        assert_chat(log, "tH1")
        run("interactive-during-connect", ["--panel", "library"], delay=2)
        assert load()["windows"][-1]["content"] == dict(kind="panel", id="library")

        # An invalid or newer format is recoverable and never overwritten.
        saved.write_text('{"version":999}')
        run("future-version")
        assert saved.read_text() == '{"version":999}'
        saved.write_text("{broken")
        run("corrupt-file")
        assert saved.read_text() == "{broken"
    print("PASS all restart checks; no prompts, keys, interrupts or approvals sent")


if __name__ == "__main__":
    main()
