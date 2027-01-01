#!/usr/bin/env python3
"""Read-only native UI smoke tests against an isolated fake herdr-core.

Build waifu-ade with --release --features selftest, then run this on a desktop (Python 3.12+):
  python3 scripts/smoke-hearth.py [case ...] [--output /tmp/hearth-shots]
  python3 scripts/smoke-hearth.py --list [word ...]     the cases whose name has every word
No real core, helpers, chats, permission hooks or user settings are touched.

Each case opens a real window that takes the keyboard focus for its `seconds` (4.5 by default):
run the cases a change touches, and not with the screen locked. A case passes when the app's
exit report holds what the case expects and its screenshot was written; whether the screenshot
looks right is for whoever reads it.

A case is a dict of options. The ones most cases use:
  count, idle, same_project, project_count, characters   how many sessions the fake core has, in
                                                          which state, on how many projects, as whom
  args            flags for waifu-ade (`waifu-ade --help`): --panel NAME, --zoom N, --window WxH,
                  --focus-project NAME, and --steps "3.1 click NAME; 3.9 press escape", which clicks
                  what a view marked with `probe::mark`. Click by name, not by `--click-at X,Y`:
                  a pixel moves with the next layout change.
  seconds         how long the window stays open
  hearth          False: do not start with the camera on the Hearth
  expected        how many sessions the Hearth should count as busy (default: count)
  stdout_expect   texts the exit report must hold; menu_expect, chat_expect, hall_expect,
                  bestiary_expect and editor_expect are the same for one view's line
  saved_settings  settings the run must have written
  until           end the run as soon as the report holds these
The rest set up one fixture each (quests, memories, Key Items, combat, weather, lighting) and are
read with `spec.get("name")` in `serve` and `run`: search for the name. When this file is run,
an option of a case here that no code reads is refused, so a misspelt one cannot quietly do
nothing. Several cases still click content by pixel after a named click; a case whose expected
state is also its starting state (bestiary-reset-cancel) can pass with those clicks missing.
"""
import argparse
import json
import os
from pathlib import Path
import re
import select
import shutil
import socket
import sqlite3
import struct
import subprocess
import tempfile
import threading
import time

REPO = Path(__file__).resolve().parents[1]
CASES = {
    "combat-worm-crowded": dict(count=6, characters=["stonksworth","soleil","shub-niggurath","mythical-tiger-chicken","boggi","pilates-hippo"],same_project=True,combat="working",all_foes=True,hearth=False,biomes={"/hearth-smoke/project-0":"poison_swamp"},args=["--focus-project","project-0","--zoom","1.33"]),
    "memories-approve": dict(count=2, memories=True, memory_expect="approved",args=["--panel","memories","--click-at","164,405"]),
    "memories-edit-save": dict(count=2, memories=True, memory_expect="approved",args=["--panel","memories","--click-at","95,405","--click-later","140,560"]),
    "memories-reject": dict(count=2, memories=True, memory_expect="removed",args=["--panel","memories","--click-at","365,405"]),
    "memories-promote": dict(count=2, memories=True, memory_expect="draft",args=["--panel","memories","--click-at","180,595"],window="panel:key-items"),
    "memories-chat": dict(count=1, memories=True, chat_history=2,args=["--terminal","tH0","--tab","chat"]),
    "memories": dict(count=2, memories=True, args=["--panel","memories"]),
    "memories-new": dict(count=2, memories=True, args=["--panel","memories","--click-at","120,224"]),
    # Perchers can rest for 24 seconds; observe a full idle/signature cycle in the hearth.
    "ambient-hearth": dict(count=0, ambient=True, seconds=27, args=["--zoom", "1"]),
    "ambient-unlit": dict(count=0, ambient=True, seconds=27, lighting={"enabled":False}, args=["--zoom", "1"]),
    "ambient-desert": dict(count=2, idle=True, expected=0, ambient=True, seconds=11, hearth=False, args=["--focus-project", "project-0", "--zoom", "1.5"]),
    "ambient-crystal": dict(count=2, idle=True, expected=0, ambient=True, seconds=11, hearth=False, args=["--focus-project", "project-1", "--zoom", "1.5"]),
    "ambient-small": dict(count=0, ambient=True, args=["--window", "600x620"]),
    "ambient-reduced": dict(count=0, ambient=True, reduced=True, args=["--zoom", "1"]),
    "ambient-distant": dict(count=2, idle=True, expected=0, ambient=True, hearth=False, args=["--zoom", "0.25"]),
    "ambient-crowded": dict(count=18, combat="working", ambient=True, hearth=False, args=["--focus-project", "project-0", "--zoom", "1"]),
    "combat-desert": dict(count=2, combat="working", hearth=False, args=["--focus-project", "project-0", "--zoom", "1"]),
    "combat-crystal": dict(count=2, combat="working", hearth=False, args=["--focus-project", "project-1", "--zoom", "1.5"]),
    "combat-small": dict(count=2, combat="working", hearth=False, args=["--focus-project", "project-0", "--window", "600x620"]),
    "combat-crowded": dict(count=18, combat="working", hearth=False, args=["--focus-project", "project-0", "--zoom", "1"]),
    "combat-reduced": dict(count=2, combat="working", reduced=True, hearth=False, args=["--focus-project", "project-0", "--zoom", "1.5"]),
    "combat-waiting": dict(count=2, combat="waiting", hearth=False, args=["--focus-project", "project-0", "--zoom", "1.5"]),
    "combat-needs-input": dict(count=2, combat="needs_input", hearth=False, args=["--focus-project", "project-0", "--zoom", "1.5"]),
    "combat-success": dict(count=2, combat="succeeded", victories=1, hearth=False, args=["--focus-project", "project-0", "--zoom", "1.5"]),
    "combat-cancelled": dict(count=2, combat="cancelled", victories=0, hearth=False, args=["--focus-project", "project-0", "--zoom", "1.5"]),
    "combat-failed": dict(count=2, combat="failed", victories=0, hearth=False, args=["--focus-project", "project-0", "--zoom", "1.5"]),
    "combat-historical": dict(count=2, combat="historical", victories=0, hearth=False, args=["--focus-project", "project-0", "--zoom", "1.5"]),
    "combat-click": dict(count=2, combat="working", hearth=False, window="chat:tH0", args=["--focus-project", "project-0", "--zoom", "1", "--click-at", "591,428"]),
    "combat-mail": dict(count=2, combat="working", hearth=False, args=["--mail-demo"]),
    "combat-drag": dict(count=2, combat="working", hearth=False, window="windows=[]", args=["--focus-project", "project-0", "--zoom", "1", "--drag-at", "591,428,630,460"]),
    "combat-drag-edge": dict(count=2, combat="working", hearth=False, window="windows=[]", args=["--focus-project", "project-0", "--zoom", "1", "--drag-at", "591,428,800,600"]),
    "combat-tool-error": dict(count=2, combat="tool-error", hearth=False, args=["--focus-project", "project-0", "--zoom", "2"]),
    "combat-start": dict(count=2, combat="start", hearth=False, args=["--focus-project", "project-0", "--zoom", "2"]),
    "combat-victory-art": dict(count=2, combat="succeeded", victories=1, hearth=False, seconds=3.8, args=["--focus-project", "project-0", "--zoom", "2"]),
    "terrain-overview": dict(count=2, hearth=False, terrain=True),
    "terrain-desert": dict(count=2, hearth=False, terrain=True, args=["--focus-project", "project-0", "--zoom", "1"]),
    "terrain-crystal": dict(count=2, hearth=False, terrain=True, args=["--focus-project", "project-1", "--zoom", "1"]),
    "terrain-pan-x": dict(count=2, hearth=False, terrain=True, args=["--zoom", "0.65", "--pan-demo", "x"]),
    "terrain-pan-y": dict(count=2, hearth=False, terrain=True, args=["--zoom", "0.65", "--pan-demo", "y"]),
    "terrain-zoom": dict(count=2, hearth=False, terrain=True, args=["--zoom", "0.8", "--pan-demo", "zoom"]),
    "empty": dict(count=0, stdout_expect=["sky_beam=0.00", "sky_swirl=0 "]),
    "menu-collapse": dict(count=2, args=["--menu-toggle-at", "2"], menu_collapsed=True),
    "menu-roundtrip": dict(count=2, args=["--menu-toggle-at", "1.6,2.8"], menu_collapsed=False),
    "menu-rapid": dict(count=0, args=["--menu-toggle-at", "2,2.1"], menu_collapsed=False),
    "menu-wrapped": dict(count=0, args=["--window", "430x620", "--menu-toggle-at", "2"], menu_collapsed=True),
    "menu-reduced": dict(count=0, reduced=True, args=["--menu-toggle-at", "2"], menu_collapsed=True),
    "menu-restored": dict(count=0, initial_menu_collapsed=True, menu_collapsed=True),
    "menu-keyboard": dict(count=0, args=["--menu-toggle-at", "1.6", "--press", "space"], menu_collapsed=False),
    "awakened": dict(count=1, stdout_expect=["sky_beam=0.69"]),
    "radiant": dict(count=3),
    "ascendant": dict(count=6),
    "uncapped": dict(count=15, stdout_expect=["sky_beam=2.77"], swirl=(40, 60)),
    "small": dict(count=6, args=["--window", "600x620"]),
    "distant": dict(count=6, args=["--zoom", "0.18"]),
    "reduced": dict(count=6, reduced=True, args=["--reward-demo"], seconds=5.4),
    "pulse": dict(count=3, args=["--reward-demo"], seconds=5.45),
    "tavern": dict(count=3, target="tavern"),
    "quest-board": dict(count=3, target="quest-board"),
    "archive": dict(count=3, target="archive"),
    "workshop": dict(count=3, target="workshop"),
    "hall-of-legends": dict(count=3, target="hall-of-legends"),
    "workshop-hover": dict(count=3, target="workshop", spot="hover", open=False),
    "workshop-idle-hover": dict(count=0, hover=["workshop"]),
    "workshop-distant-hover": dict(count=3, hover=["workshop"], args=["--zoom", "0.18"]),
    "beacon-hover": dict(count=0, hover=["beacon"]),
    "beacon-awakened-hover": dict(count=1, hover=["beacon"]),
    "beacon-radiant-hover": dict(count=3, hover=["beacon"]),
    "beacon-ascendant-hover": dict(count=6, hover=["beacon"]),
    "beacon-transcendent-hover": dict(count=15, hover=["beacon"]),
    "beacon-silhouette": dict(count=0, hover=["beacon@gap-left", "beacon@stem", "beacon@gap-right", "beacon@base"], seconds=5.5),
    "beacon-silhouette-distant": dict(count=0, hover=["beacon@gap-left", "beacon@stem", "beacon@gap-right", "beacon@base"],
                                      args=["--zoom", "0.18"], seconds=5.5),
    # The layered Beacon recedes stage by stage (2.2 s time constant, 0.45 s per mix): give it time.
    "beacon-stage-shrink": dict(count=15, change="removed", expected=0, seconds=14,
                                hover=["beacon@extension", "stay", "stay"], hover_expected=["beacon", "none", "none"]),
    "beacon-gap-click": dict(count=0, target="beacon", spot="gap-left", open=False),
    "beacon-stem-click": dict(count=0, target="beacon", spot="stem"),
    "beacon-cross-strip-click": dict(count=0, target="beacon", spot="stem>stem-lower"),
    "hover-tour": dict(count=0, hover=["workshop", "workshop@roof", "workshop@base", "workshop@padding",
                                     "beacon", "beacon@padding", "workshop", "workshop@label"],
                             hover_expected=["workshop", "none", "workshop", "none", "beacon", "none", "workshop", "none"], seconds=8.2),
    "hover-tour-small": dict(count=3, reduced=True, hover=["beacon", "workshop", "workshop@padding", "beacon"],
                            args=["--window", "600x620"], seconds=5.5),
    "workshop-padding": dict(count=3, target="workshop", spot="padding", open=False),
    "workshop-label": dict(count=3, target="workshop", spot="label", open=False),
    "workshop-distant": dict(count=3, target="workshop", args=["--zoom", "0.18"]),
    "beacon": dict(count=3, target="beacon"),
    "beacon-padding": dict(count=0, target="beacon", spot="padding", open=False),
    "keyboard": dict(count=3, target="beacon", spot="focus", args=["--press-later", "enter"]),
    "keyboard-tab": dict(count=3, target="tavern", spot="focus", args=["--press-later", "tab enter"], open=False, window="panel:quest-board"),
    # These two wait for the Beacon to settle after the change: they end when it has, within `seconds`.
    "live-change": dict(count=6, change="idle", expected=1, target="beacon", seconds=20, until=["hearth_busy=1", "hearth_stage=1", "beacon_visual_stage=1"]),
    "removed": dict(count=3, change="removed", expected=0, seconds=20, until=["hearth_busy=0", "hearth_stage=0", "beacon_visual_stage=0"]),
    "party-replaced": dict(count=3, change="replaced", expected=3, hearth=False),
    "legacy-quests": dict(count=0, legacy=True, args=["--panel", "quests"]),
    "chat-vitals": dict(count=1, vitals="current", args=["--terminal", "tH0"], resources="health: Some(0.0), mana: Some(14.0)"),
    "tab-vitals": dict(count=1, vitals="current", args=["--terminal", "tH0", "--tab", "chat"], resources="health: Some(0.0), mana: Some(14.0)"),
    "chat-vitals-old": dict(count=1, vitals="old", args=["--terminal", "tH0"], resources="health: Some(0.0), mana: Some(14.0), stale: true"),
    "chat-vitals-respawn": dict(count=1, vitals="other-spawn", args=["--terminal", "tH0"], resources="health: None, mana: None"),
    "chat-vitals-refresh": dict(count=1, vitals="refresh", args=["--terminal", "tH0"], seconds=7.0, resources="health: Some(0.0), mana: Some(55.0)"),
}

for fixture, panel in {"library":"library", "dispatch-hall":"needs-you", "journal":"quests",
                       "signal-bell":"broadcast", "reliquary":"key-items", "guide-plaque":"key-items"}.items():
    CASES[f"hearth-{fixture}"] = dict(count=3, target=fixture, window=f"panel:{panel}")
    CASES[f"hearth-{fixture}-padding"] = dict(count=3, target=fixture, spot="padding", open=False)
CASES["hearth-waymarker"] = dict(count=3, target="waymarker", window="windows=[]", args=["--zoom", "0.65"])
CASES["hearth-overview"] = dict(count=6, lighting={"preset":"dusk", "frozen":True})
CASES["hearth-keyboard-library"] = dict(count=3, target="hall-of-legends", spot="focus", open=False, args=["--press-later", "tab enter"], window="panel:library")

for target in ("tavern", "quest-board", "archive", "workshop", "beacon"):
    CASES[f"{target}-control-leave"] = dict(count=0, target=target, button="control-right", open=False,
        hover=[target, "stay", f"{target}@padding"], hover_expected=[target, target, "none"])
    CASES[f"{target}-panel-leave"] = dict(count=0, target=target,
        hover=[target, f"{target}@padding"])
for name, pair in [("workshop-dispatch", ["workshop", "dispatch-hall"]), ("tavern-quest", ["tavern", "quest-board"])]:
    for zoom in (1, 0.38):
        CASES[f"hearth-transition-{name}-{zoom}"] = dict(count=0,hover=pair+pair[::-1]+pair,seconds=8,
            args=["--zoom",str(zoom)])

CASES["journal"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--window", "1440x960"], journal_expect='tab=Active', window="panel:quests")
# The Quest journal from the keyboard: Down from the search goes to the first quest, Right to the one beside
# it, Enter opens it.
CASES["journal-keys"] = dict(count=3, journal="mixed", seconds=6, args=["--panel", "quests", "--window", "1440x960","--steps","3.5 press down; 3.9 press right; 4.3 press enter"],
    window="quest:journal-22")
# Up from the top quest goes to the search, Up again to the tabs, where Right chooses the next tab.
CASES["journal-keys-tabs"] = dict(count=3, journal="mixed", seconds=6, args=["--panel", "quests", "--window", "1440x960","--steps","3.5 press down; 3.9 press up; 4.3 press up; 4.7 press right"],
    journal_expect="tab=In progress")
CASES["journal-compact"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--window", "768x800"], journal_expect='columns=2')
CASES["journal-phone"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--window", "360x740"], journal_expect='columns=1')
CASES["journal-completed"] = dict(count=3, journal="completed", args=["--panel", "quests"], journal_expect='tab=Completed')
CASES["journal-empty"] = dict(count=0, journal="empty", args=["--panel", "quests"], journal_expect='results=0')
CASES["journal-search"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--press", "c r y s t a l"], journal_expect='results=1')
CASES["journal-search-empty"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--press", "z z z"], journal_expect='results=0')
CASES["journal-open"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--press", "c r y s t a l enter"], window='quest:journal-0')
CASES["journal-tabs"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--press", "shift-tab right right"], journal_expect='tab=Completed')
# The tab between Active and Completed lists what someone is working on.
CASES["journal-in-progress"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--press", "shift-tab right"], journal_expect='tab=In progress query="" scope=All sort=Updated results=12')
CASES["journal-sort"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--press", "tab enter down enter"], journal_expect='sort=Created')
CASES["journal-workspace"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--window", "768x800", "--press", "tab tab enter down enter"], journal_expect='scope=Project("/hearth-smoke/project-0")')
CASES["journal-scroll"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--window", "1440x960", "--scroll-at", "700,550,-600"], journal_scroll=True)
CASES["journal-card-click"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--window", "1440x960", "--click-at", "480,430"], window='quest:journal-26')
CASES["journal-detail-escape"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--press", "c r y s t a l enter", "--press-later", "escape"], window='windows=["panel:quests"]')
CASES["journal-escape"] = dict(count=3, journal="mixed", args=["--panel", "quests", "--press", "escape"], window='windows=[]')
# Hall fixtures use the observer's authoritative completion sums, including retained
# credit for dismissed cards. Unknown character IDs exercise large future rosters.
for total in (0, 1, 2, 3, 10, 101):
    CASES[f"hall-{total}"] = dict(count=3, hall=total, args=["--panel", "leaderboard", "--window", "1440x960"], hall_expect=f"rows={total}", window="panel:leaderboard")
# The Hall of Legends from the keyboard: Down from the search to the first card, Right to the next, Down to its
# View contributions, Enter opens them, Down goes on into them.
CASES["hall-keys"] = dict(count=3, hall=10, seconds=7, args=["--panel", "leaderboard", "--window", "1440x960","--steps","3.5 press down; 4.0 press right; 4.5 press down; 5.0 press enter; 5.5 press down"],
    hall_expect='selected=Some("miso")', stdout_expect=['keyboard=Some("hall-chat-tH1")'])
CASES["hall-compact"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--window", "768x800"], hall_expect="podium=false sidebar=false")
CASES["hall-phone"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--window", "360x740"], hall_expect="podium=false sidebar=false")
CASES["hall-detail"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--window", "600x740", "--press", "m i s o enter"], hall_expect='selected=Some("miso")', hall_detail=True)
CASES["hall-detail-back"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--window", "600x740", "--press", "m i s o enter", "--press-later", "escape"], hall_expect="detail=false", window="panel:leaderboard")
CASES["hall-escape"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--press", "escape"], window="windows=[]")
CASES["hall-search"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--press", "m i s o"], hall_expect="results=1")
CASES["hall-search-empty"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--press", "z z z"], hall_expect="results=0")
CASES["hall-project"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--press", "tab enter down enter"], hall_expect='project=Some("/hearth-smoke/project-0")')
CASES["hall-scroll"] = dict(count=3, hall=101, args=["--panel", "leaderboard", "--window", "1440x960", "--scroll-at", "700,550,-700"], hall_scroll=True)
CASES["hall-select"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--window", "1440x960", "--steps", "3.1 click hall-rank-miso-open"], hall_detail=True, hall_expect='selected=Some("miso")')
CASES["hall-detail-scroll"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--window", "1440x960", "--scroll-at", "1180,650,-500"], window="panel:leaderboard")
CASES["hall-chat"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--press", "m i n a enter", "--press-later", "tab enter"], window="chat:tH0")
CASES["hall-locate"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--press", "m i n a enter", "--press-later", "tab tab enter"], window="windows=[]")
CASES["hall-quest"] = dict(count=3, hall=10, args=["--panel", "leaderboard", "--press", "j o s e p h enter", "--press-later", "tab enter"], window="quest:hall-3-0")
CASES["hall-pages"] = dict(count=3, hall=101, args=["--panel", "leaderboard", "--press", "tab "*32+"enter"], hall_expect="shown=60")
CASES["hall-live"] = dict(count=3, hall=10, hall_live=True, args=["--panel", "leaderboard", "--press", "m i s o enter"], seconds=8, hall_expect='selected=Some("miso")')
CASES["wayfinder-outside"] = dict(count=3, palette="closed", args=["--press","cmd-k","--click-at","4,100"], window="windows=[]")
CASES["wayfinder-click"] = dict(count=3, palette="closed", args=["--press","cmd-k m i n a","--click-at","590,190"], window="chat:tH0")
# "Add waifu to …" from the Wayfinder: the Hub comes to the front, and the new waifu's chat opens when she arrives.
CASES["wayfinder-add"] = dict(count=3, expected=4, fake_add=True, change="arrive", change_after=5.0, seconds=9, palette="closed", args=["--press","cmd-k a d d space w a i f u enter"], window="chat:tH3")
CASES["wayfinder"] = dict(count=6, palette='query="mina"', args=["--press","cmd-k m i n a"])
CASES["wayfinder-small"] = dict(count=3, palette='query=""', args=["--press","cmd-k","--window","600x620"])
CASES["wayfinder-open-chat"] = dict(count=3, palette="closed", args=["--press","cmd-k m i n a enter"], window="chat:tH0")
CASES["wayfinder-arrows"] = dict(count=3, palette="closed", args=["--press","cmd-k down down enter"], window="panel:quests")
CASES["wayfinder-escape"] = dict(count=3, palette="closed", args=["--terminal","tH0","--type","Keep my unsent draft","--press","cmd-k escape"], window="chat:tH0")
CASES["wayfinder-tab"] = dict(count=3, palette='query=""', args=["--terminal","tH0","--tab","chat","--press","cmd-k"])
CASES["chat-vitals-hover"] = dict(count=1,vitals="current",args=["--terminal","tH0","--click-at","120,188"],resources="health: Some(0.0), mana: Some(14.0)")
CASES["waifudex"] = dict(count=2,args=["--panel","waifudex","--window","1440x960"],window="panel:waifudex")
CASES["waifudex-card-controls"] = dict(CASES["waifudex"],args=CASES["waifudex"]["args"]+["--scroll-at","250,700,-220"])
# The Waifudex opens with the keyboard on its first card; Right goes to the next, Enter opens her profile.
CASES["waifudex-keys"] = dict(count=2,seconds=7,args=["--panel","waifudex","--window","1440x960","--steps","4.5 press right; 5.0 press enter"],preview="character=atlantic-ocean")
CASES["waifudex-preview"] = dict(count=0,args=["--panel","waifudex","--window","1440x960","--click-at","180,350"],preview="character=amor")
CASES["waifudex-preview-next"] = dict(CASES["waifudex-preview"],args=CASES["waifudex-preview"]["args"]+["--press-later","right"],preview="character=atlantic-ocean")
CASES["waifudex-preview-previous"] = dict(CASES["waifudex-preview"],args=CASES["waifudex-preview"]["args"]+["--press-later","left"],preview="character=amor")
CASES["waifudex-preview-next-button"] = dict(CASES["waifudex-preview"],args=CASES["waifudex-preview"]["args"]+["--click-later","1130,795"],preview="character=atlantic-ocean")
CASES["waifudex-preview-close"] = dict(CASES["waifudex-preview"],args=CASES["waifudex-preview"]["args"]+["--press-later","escape"],preview="closed")
CASES["waifudex-preview-loop"] = dict(CASES["waifudex-preview"],seconds=20,preview="character=amor")
CASES["waifudex-preview-small"] = dict(CASES["waifudex-preview"],args=["--panel","waifudex","--window","430x800","--click-at","180,350"])
CASES["waifudex-toolbar"] = dict(count=0,args=["--window","1440x960","--click-at","1232,930"],window="panel:waifudex")
CASES["waifudex-small"] = dict(count=0,args=["--panel","waifudex","--window","430x800","--scroll-at","200,450,-420"],window="panel:waifudex")
CASES["waifudex-memories"] = dict(count=0,args=CASES["waifudex-preview"]["args"]+["--click-later","650,795"],window="panel:memories")
CASES["waifudex-dispatch"] = dict(CASES["waifudex-preview"],args=CASES["waifudex-preview"]["args"]+["--click-later","730,795"],dex_dispatch="character=amor destinations=3",fake_dispatch=True)
CASES["waifudex-dispatch-empty"] = dict(CASES["waifudex-dispatch"],dex_dispatch="character=amor destinations=0",fake_dispatch="empty")
CASES["waifudex-favorite"] = dict(count=0,args=["--panel","waifudex","--window","1440x960","--click-at","82,757"],saved_settings={"favorite_characters":["amor"]})
CASES["waifudex-dispatch-submit"] = dict(CASES["waifudex-dispatch"],seconds=6,dex_dispatch="closed",args=CASES["waifudex-dispatch"]["args"]+["--steps","4.6 click dex-dispatch-submit"])
CASES["waifudex-dispatch-cancel"] = dict(CASES["waifudex-dispatch"],seconds=6,dex_dispatch="closed",args=CASES["waifudex-dispatch"]["args"]+["--steps","4.6 click dex-dispatch-cancel"])
CASES["waifudex-random"] = dict(count=0,args=["--panel","waifudex","--window","1440x960","--click-at","91,788"],saved_settings={"disabled_characters":["amor"]})
CASES["waifudex-reduced"] = dict(CASES["waifudex-preview"],reduced=True,args=CASES["waifudex-preview"]["args"]+["--click-later","980,550"])
CASES["party-long-names"] = dict(count=2,characters=["mythical-tiger-chicken","boggi"],same_project=True,vitals="current",args=["--panel","party"],window="panel:party")
# ⌘J goes to the waifu waiting longest: tH2's reply has waited ten minutes, tH1's one, and tH0 asks since now.
CASES["jump-waiting"] = dict(count=3, idle=True, expected=0, seconds=5, pending_input=True, unread_ages={"tH1": 60, "tH2": 600},
    args=["--steps","3.0 press cmd-j"], window="chat:tH2")
# Back after two hours: a card says what each waifu did meanwhile, the one who asks first; a line opens that chat.
CASES["away-card"] = dict(count=3, idle=True, expected=0, seconds=6, pending_input=True, unread_ages={"tH1": 60},
    args=["--away","120"], window="windows=[]", stdout_expect=['away=Some(["Mina: asks for you: Read README.md?", "Miso: finished; the reply is unread"])'])
CASES["away-open"] = dict(CASES["away-card"], seconds=7, args=["--away","120","--steps","5.2 click away-line-1"], window="chat:tH1", stdout_expect=["away=None"])
# The card has the keyboard: typing while it is open goes to no chat under it.
CASES["away-typing"] = dict(CASES["away-card"], seconds=6.5, args=["--terminal","tH0","--tab","chat","--away","120","--steps","5.2 press h i"],
    window="windows=[]", stdout_expect=['draft=""', 'away=Some('])
CASES["away-short"] = dict(CASES["away-card"], args=["--away","10"], stdout_expect=["away=None"])
# Waifus picked on the Hub (as Shift+click would): rings, and a bar to message, rest or dismiss them all.
CASES["hub-pick"] = dict(count=3, idle=True, expected=0, seconds=4.5, args=["--pick","tH0,tH1"], window="windows=[]", stdout_expect=["picked=2"])
CASES["hub-pick-rings"] = dict(count=3, idle=True, expected=0, seconds=4.5, same_project=True, args=["--pick","tH0,tH1","--focus-project","project-0","--zoom","1.6"], window="windows=[]", stdout_expect=["picked=2"])
CASES["hub-pick-send"] = dict(CASES["hub-pick"], accept_send=True, seconds=6, expected_sends=["hi there", "hi there"],
    args=["--pick","tH0,tH1","--steps","3.4 click bulk-message; 3.8 press h i space t h e r e; 4.6 click bulk-send"])
CASES["hub-pick-dismiss"] = dict(CASES["hub-pick"], seconds=5, args=["--pick","tH0,tH1","--steps","3.5 click bulk-dismiss"])
CASES["hub-pick-escape"] = dict(CASES["hub-pick"], seconds=5, args=["--pick","tH0,tH1","--steps","3.6 press escape"], stdout_expect=["picked=0"])
# With nobody waiting, ⌘J says so.
CASES["jump-nobody"] = dict(count=1, idle=True, expected=0, seconds=4, args=["--steps","2.5 press cmd-j"], window="windows=[]")
# Her reply is read once her chat shows, so the next press goes on to the next longest wait.
CASES["jump-waiting-again"] = dict(CASES["jump-waiting"], seconds=7, args=["--steps","3.0 press cmd-j; 5.0 press cmd-j"], window="chat:tH1")
# A chat tab whose waifu asks for you has a dot on her face.
CASES["tab-waiting-dot"] = dict(count=1, idle=True, expected=0, seconds=4, pending_input=True, args=["--terminal","tH0","--tab","chat"])
CASES["party-cards-unread"] = dict(CASES["party-long-names"],idle=True,expected=0,unread_card=True)
CASES["party-cards-small"] = dict(CASES["party-long-names"],args=["--panel","party","--window","430x800"])
CASES["party-cards-gallery"] = dict(count=4,characters=["cthuga","boggi","miso","phrongo"],same_project=True,vitals="current",uber=4,args=["--panel","party","--window","1440x960"],window="panel:party")
CASES["card-fx-normal"] = dict(CASES["party-cards-gallery"],uber=0,fx=True)
CASES["card-fx-uber"] = dict(CASES["party-cards-gallery"],fx=True)
CASES["card-fx-hover"] = dict(CASES["party-cards-gallery"],uber=0,fx=True,fx_hover=True,args=["--panel","party","--window","1440x960","--scroll-at","180,360,0"])
CASES["card-fx-combined"] = dict(CASES["card-fx-hover"],uber=4)
# The Party from the keyboard: it opens on the first waifu's card, Down goes to her Memories button, Up back,
# and Enter opens her chat.
CASES["party-keys"] = dict(count=3,seconds=6,args=["--panel","party","--window","1440x960","--steps","3.5 press down; 4.0 press up; 4.4 press enter"],
    stdout_expect=['windows=["panel:party", "chat:tH0"]'])
CASES["party-keys-down"] = dict(count=3,seconds=6,args=["--panel","party","--window","1440x960","--steps","3.5 press down"],
    stdout_expect=['panel_keyboard=[("party", "party-tH0:hearth-smoke-memories")]'])
CASES["card-fx-keyboard"] = dict(CASES["party-cards-gallery"],fx=True,fx_hover=True,args=["--panel","party","--window","1440x960","--click-at","180,580","--scroll-at","1300,850,0","--press-later","tab"])
CASES["card-fx-reduced"] = dict(CASES["card-fx-combined"],reduced=True)
CASES["card-fx-many"] = dict(CASES["party-cards-gallery"],count=20,uber=20,fx=True)
CASES["card-fx-scroll"] = dict(CASES["party-cards-gallery"],count=12,uber=12,fx=True,args=["--panel","party","--window","600x800","--scroll-at","200,450,-420"])
# Locate the delegator across worktrees. Three chains should be visible, with two unrelated bystanders.
CASES["lineage-hub"] = dict(count=6, same_project=True, worktrees_per_project=6, children=3, idle=True, expected=0,
    characters=["boggi","honse","virgin","deadliest-cat","mina","soleil"], hearth=False, seconds=8,
    args=["--window","1600x1000","--terminal","tH0","--tab","chat","--jump-to"], stdout_expect=["jump-to: tH0 ", "links=3"])
# Her tab shows the waifus she spawned beside her chat, joined by the lineage lines; a row opens that waifu's chat there.
CASES["lineage-tab-rows"] = dict(count=4, children=3, chat_history=2, window="windows=[]", args=["--window","1800x1000","--terminal","tH0","--tab","chat"], stdout_expect=['beside_child=None'])
CASES["lineage-tab-child"] = dict(CASES["lineage-tab-rows"], args=["--window","1800x1000","--terminal","tH0","--tab","chat","--steps","3.2 click lineage-row-tH2"], stdout_expect=['beside_child=Some("tH0>tH2")'])
CASES["lineage-tab-back"] = dict(CASES["lineage-tab-child"], seconds=6, args=["--window","1800x1000","--terminal","tH0","--tab","chat","--steps","3.2 click lineage-row-tH2; 4.3 click lineage-back"], stdout_expect=['beside_child=None'])
# In her own tab, her memories open beside her chat, and the Hub stays where it is.
CASES["memories-tab-beside"] = dict(count=1, memories=True, chat_history=2, window="windows=[]", args=["--window","1800x1000","--terminal","tH0","--tab","chat","--steps","3.1 click chat-memories"], stdout_expect=['active=1 pinned=0 beside_hall=None beside_board=None beside_chat=Some("tH0:memories")'])
# The Key Items take the memories' place beside her chat.
CASES["key-items-tab-beside"] = dict(CASES["memories-tab-beside"], args=["--window","1800x1000","--terminal","tH0","--tab","chat","--steps","3.1 click chat-memories; 4.0 click chat-key-items"], stdout_expect=['beside_chat=Some("tH0:key-items")'])
CASES["key-items-chat-scoped"] = dict(count=1,scoped_library=True,chat_history=2,chat_expect='key_titles=["Global reference", "This project"]',args=["--terminal","tH0","--tab","chat"])
# From her chat window on the Hub, the Key Items open as a window of their own, scoped to her project.
CASES["key-items-panel-scoped"] = dict(CASES["key-items-chat-scoped"],chat_expect=None,args=["--terminal","tH0","--steps","3.1 click chat-key-items"],window="panel:key-items",scoped_panel=True)
# From her tab, beside her chat, scoped the same.
CASES["key-items-tab-scoped"] = dict(CASES["key-items-chat-scoped"],chat_expect=None,args=["--window","1800x1000","--terminal","tH0","--tab","chat","--steps","3.1 click chat-key-items"],window="windows=[]",scoped_panel=True,stdout_expect=['beside_chat=Some("tH0:key-items")'])
CASES["party-cards-scroll"] = dict(CASES["party-cards-small"],args=["--panel","party","--window","430x800","--scroll-at","200,450,-420"])
CASES["party-cards-chat"] = dict(CASES["party-long-names"],args=["--panel","party","--click-at","200,350"],window="chat:tH0")
CASES["party-cards-beacon"] = dict(count=3,args=["--panel","beacon"],window="panel:beacon")
CASES["party-cards-partial"] = dict(CASES["party-cards-gallery"],vitals="partial")
CASES["party-cards-rest"] = dict(count=1,inn=True,args=["--panel","party","--window","1440x960","--steps","3.1 click party-*-rest"],window="panel:inn")
CASES["inn"] = dict(count=1, inn=True, args=["--panel","inn"], window="panel:inn")
CASES["inn-handoff"] = dict(count=1, inn="handoff", args=["--panel","inn","--window","600x620"], window="panel:inn")
CASES["inn-rich-handoff"] = dict(count=1, inn="rich", args=["--panel","inn","--window","1440x1100"], window="panel:inn")
# The Inn opens with the keyboard on Rest once the preview is read; Right goes on to Refresh.
CASES["inn-keys"] = dict(count=1, inn=True, seconds=6, args=["--panel","inn","--steps","4.5 press right"], window="panel:inn")
CASES["inn-escape"] = dict(count=1, inn=True, args=["--panel","inn","--press","escape"], window="windows=[]")
# Each toolbar item opens its panel. Clicked by its place in the bar's order, not by position on screen.
for toolbar_id, toolbar_index, toolbar_panel in [
    ("board",1,"quest-board"), ("journal",2,"quests"), ("hall",3,"leaderboard"), ("party",4,"party"), ("broadcast",5,"broadcast"),
    ("dispatch",6,"needs-you"), ("keys",7,"key-items"), ("memories",8,"memories"), ("machine",9,"machine"), ("waifudex",10,"waifudex"), ("bestiary",11,"bestiary"),
    ("library",12,"library"), ("settings",13,"settings")]:
    CASES["toolbar-"+toolbar_id] = dict(count=3,args=["--steps",f"3.1 click toolbar-{toolbar_index}"],window="panel:"+toolbar_panel)
# The Machine reads the real process table (the test's sessions have no processes of their own): two samples
# give the processor's use, and the rows can be put together by project.
CASES["machine"] = dict(count=3, seconds=7.5, args=["--panel","machine","--steps","5.6 click machine-group-projects; 6.2 click machine-sort-memory"], window="panel:machine",
    stdout_expect=["machine: rows=3 sampled=true measured=true sort=memory group=projects"])
# The memory and processor allocations: in use against them, and the heavy commands the gate runs and holds back.
# A project's clearings: a pull request with failing checks on a waifu's pill, and two merged worktrees
# nobody works in, offered for cleanup by the project's title.
CLEARINGS = [dict(project="/hearth-smoke/project-0", base="origin/main", clearings=[
    dict(path="/hearth-smoke/.project-0-companions/old-fix", name="old fix", branch="companion/old-fix", head="a1", subject="Fix the cursor",
         merged="pr", candidate=True, why="Merged in pull request #41.", pr=dict(number=41, url="", state="MERGED", ci="none")),
    dict(path="/hearth-smoke/.project-0-companions/spike", name="spike", branch="companion/spike", head="b2", subject="Try a thing",
         merged="base", candidate=True, why="Everything in it is on origin/main."),
    dict(path="/hearth-smoke/.project-0-companions/wip", name="wip", branch="companion/wip", head="c3", why="Pull request #44 is still open.",
         pr=dict(number=44, url="", state="OPEN", ci="pending")),
    dict(path="/hearth-smoke/project-0", name="project-0", branch="main", head="d4", why="A waifu works here.",
         waifus=[dict(terminal="tH0", character="mina")], pr=dict(number=42, url="", state="OPEN", ci="fail"))])]
CASES["clearings-pills"] = dict(count=1, seconds=5, clearings=CLEARINGS, args=["--focus-project","project-0","--zoom","1.2"])
CASES["clearings-cleanup"] = dict(CASES["clearings-pills"], seconds=6.5,
    args=["--focus-project","project-0","--zoom","1.2","--steps","3.0 click battle-project-cleanup-/hearth-smoke/project-0"], window='windows=["cleanup"]')
# A failed + on a project's pill says why in a toast: the Hub shows nothing else.
CASES["project-add-error"] = dict(count=1, seconds=6.5, project_add_error=True,
    args=["--focus-project","project-0","--zoom","1.2","--steps","3.0 click battle-project-title-/hearth-smoke/project-0; 3.6 click battle-project-add-/hearth-smoke/project-0"])
CASES["machine-allocation"] = dict(count=3, seconds=6, memory_percent=40, cpu_percent=50, memory_jobs=[
        ("running", "tH0", "next typegen && NODE_OPTIONS=--max-old-space-size=8192 tsc -p tsconfig.tests-lib.json --noEmit", 8_589_934_592, 6),
        ("waiting", "tH1", "pnpm exec vitest run tests/components", 3_221_225_472, 4)],
    args=["--panel","machine"], window="panel:machine")
CASES["settings-allocation"] = dict(count=0, seconds=5, args=["--panel","settings","--steps","3.1 click menu-section-allocation"], menu_expect="section=allocation")
CASES["settings-allocation-fixed"] = dict(CASES["settings-allocation"], memory_gb=24, cpu_cores=6)
# From the keyboard: Down to the share's slider, Left a step: saved at once.
CASES["settings-allocation-keys"] = dict(count=0, seconds=6, args=["--panel","settings","--steps","3.1 click menu-section-allocation; 3.8 press down; 4.3 press left"],
    saved_settings={"memory_percent":55}, stdout_expect=['keyboard=Some("slider-Memory allocation")'])
# It samples while it is closed too: opened late, it has its two samples already. Its rows can stand for quests.
# The Machine opens with the keyboard on its first row: Up goes to the choice above its middle (Tokens / min),
# Right to the next (Tokens), Enter chooses it.
CASES["machine-keys"] = dict(count=3, seconds=7.5, args=["--panel","machine","--steps","5.6 press up; 6.0 press right; 6.4 press enter"], window="panel:machine",
    stdout_expect=["sort=tokens group=waifus"])
CASES["machine-background"] = dict(count=3, seconds=17, args=["--steps","12.4 click toolbar-10; 13.0 click machine-group-quests"], window="panel:machine",
    stdout_expect=["machine: rows=3 sampled=true measured=true sort=processor group=quests"])
# The Dispatch Hall and The Machine can each fill a tab: the title bar's button moves the panel there and its
# window closes; asked for again from the toolbar, the tab comes to the front and no second window opens.
CASES["panel-tabs"] = dict(count=3, seconds=8, args=["--panel","machine","--steps","2.6 click tab-panel-machine; 3.4 click tab-0; 4.0 click toolbar-6; 4.8 click tab-panel-needs-you; 5.6 click tab-0; 6.2 click toolbar-10"], window="windows=[]",
    stdout_expect=['tabs=["hub", "panel:machine", "panel:needs-you"] active=1'])
# The Hall's tab keeps the window's right side for a chat. Choosing a row shows that waifu's chat there at once:
# the tab stays in front and no window opens.
CASES["panel-tab-chat"] = dict(count=3, seconds=9, pending_input=True, expected=2, args=["--window","1800x1000","--panel","needs-you","--steps","6.0 click tab-panel-needs-you; 7.0 click signal-mina"], window="windows=[]",
    stdout_expect=['tabs=["hub", "panel:needs-you"] active=1 pinned=0 beside_hall=Some("tH0")'])
# The Quest Board in a tab shows a chosen quest beside it, not in a window over the Hub.
CASES["board-tab-quest"] = dict(count=3, seconds=8, journal="mixed", args=["--window","1800x1000","--panel","quest-board","--steps","5.0 click tab-panel-quest-board; 6.2 click board-journal-0"], window="windows=[]",
    stdout_expect=['active=1 pinned=0 beside_hall=None beside_board=Some("journal-0")'])
# Its choices narrow the quests by impact and effort and order them by payoff.
CASES["board-tab-choices"] = dict(CASES["board-tab-quest"], args=["--window","1800x1000","--panel","quest-board","--steps","5.0 click tab-panel-quest-board; 5.8 click board-impact; 6.2 click board-impact; 6.6 click board-sort"],
    stdout_expect=['active=1 pinned=0 beside_hall=None beside_board=None'])
# Before a row is chosen, that side is empty and the Hall is as wide as it will stay.
CASES["panel-tab-empty"] = dict(CASES["panel-tab-chat"], args=["--window","1800x1000","--panel","needs-you","--steps","6.0 click tab-panel-needs-you"], stdout_expect=['tabs=["hub", "panel:needs-you"] active=1 pinned=0 beside_hall=None'])
# A tab is pinned with the pin on it: it moves in front of the others, and stays the tab in front.
CASES["tabs-pin"] = dict(count=3, seconds=8, args=["--panel","machine","--steps","2.6 click tab-panel-machine; 3.4 click tab-0; 4.0 click toolbar-6; 4.8 click tab-panel-needs-you; 5.6 click tab-pin-2"], window="windows=[]",
    stdout_expect=['tabs=["hub", "panel:needs-you", "panel:machine"] active=1 pinned=1'])
# Asking for a chat puts the keyboard in its message field: what is typed next is written there. From the Hall's
# window ("Open chat"), and in the Hall's tab by clicking a row.
CASES["focus-hall-chat"] = dict(count=3, seconds=7, pending_input=True, expected=2, args=["--panel","needs-you","--press","enter","--steps","4.0 click signal-chat; 5.0 press h i"], window="chat:tH0",
    stdout_expect=['menu-chat:tH0 draft="hi"'])
CASES["focus-hall-tab-row"] = dict(count=3, seconds=10, pending_input=True, expected=2, args=["--window","1800x1000","--panel","needs-you","--steps","6.0 click tab-panel-needs-you; 7.0 click signal-mina; 8.0 press h i"], window="windows=[]",
    stdout_expect=['hall-chat:tH0 draft="hi"'])
# "Answer in terminal" opens her terminal with the keyboard in it: what is typed next does not land in the message field.
CASES["focus-answer-terminal"] = dict(count=1, expected=0, seconds=7, pending_input=True, args=["--terminal","tH0","--tab","chat","--steps","3.6 click ask-terminal; 4.8 press h i"],
    answer_expect="terminal", stdout_expect=['state: draft="" ', "term_open=true"])
# In the open terminal a plain Escape is the session's (its menus go back with it); Shift+Escape folds the terminal.
CASES["terminal-escape-stays"] = dict(CASES["focus-answer-terminal"], args=["--terminal","tH0","--tab","chat","--steps","3.6 click ask-terminal; 4.8 press escape"],
    stdout_expect=["term_open=true"])
CASES["terminal-shift-escape-folds"] = dict(CASES["focus-answer-terminal"], args=["--terminal","tH0","--tab","chat","--steps","3.6 click ask-terminal; 4.8 press shift-escape"],
    stdout_expect=["term_open=false"])
# A notification that was shown is kept: the bell counts it until its inbox is opened, where it can be read.
CASES["notifications-inbox"] = dict(count=3, seconds=5, args=["--toast-demo","--steps","3.4 click notifications-bell"], window="windows=[]",
    stdout_expect=["notifications=2 unseen=0 inbox_open=true"])
CASES["notifications-count"] = dict(count=3, seconds=4, args=["--toast-demo"], window="windows=[]", stdout_expect=["notifications=2 unseen=2 inbox_open=false"])
CASES["toolbar-narrow-keys"] = dict(count=3,args=["--window","430x620","--click-at","40,590","--press-later","right right right right right right right enter"],window="panel:key-items")
CASES["toolbar-narrow-focus"] = dict(toolbar_focus=9,count=3,args=["--window","430x620","--click-at","40,590","--press-later","right right right right right right right right right"],window="windows=[]")
CASES["toolbar-narrow-tab"] = dict(toolbar_focus=9,count=3,args=["--window","430x620","--click-at","40,590","--press-later","tab tab tab tab tab tab tab tab tab"],window="windows=[]")
CASES["toolbar-narrow-back"] = dict(toolbar_focus=0,count=3,args=["--window","430x620","--click-at","40,590","--press-later","tab tab tab tab tab tab tab tab tab shift-tab shift-tab shift-tab shift-tab shift-tab shift-tab shift-tab shift-tab shift-tab"],window="windows=[]")
CASES["toolbar-day"] = dict(count=15,lighting={"preset":"day","frozen":True},args=["--click-at","40,830"],window="windows=[]")
CASES["toolbar-escape"] = dict(count=0,args=["--click-at","40,830","--press-later","escape"],menu_collapsed=True)
CASES["toolbar-tab"] = dict(count=0,args=["--click-at","40,830","--press-later","tab enter"],window="panel:quest-board")
# Memories from the keyboard: after a waifu is chosen, Down goes on through the waifus below her.
CASES["memories-keys"] = dict(CASES["memories"],seconds=6,args=["--panel","memories","--click-at","180,360","--steps","4.0 press down; 4.5 press down"],
    stdout_expect=['keyboard=Some("memory-actor-azathoth")'])
CASES["memories-actor"] = dict(CASES["memories"],args=["--panel","memories","--click-at","180,360"])
CASES["memories-detail"] = dict(CASES["memories-actor"],args=CASES["memories-actor"]["args"]+["--click-later","600,355"])
CASES["memories-global-search"] = dict(CASES["memories"],memories_multi=True,args=["--panel","memories","--click-at","200,145","--press-later","a n c h o r s"])
CASES["memories-detail"]["memory_ui"] = 'selected=Some(("atlantic-ocean", "fixture-0"))'
CASES["memories-next"] = dict(CASES["memories-detail"], args=CASES["memories-detail"]["args"]+["--steps","4.6 click memory-nav-Next*"],memory_ui='selected=Some(("atlantic-ocean", "fixture-1"))')
CASES["memories-global-detail"] = dict(CASES["memories-global-search"],args=CASES["memories-global-search"]["args"]+["--click-final","600,380"],memory_ui='selected=Some(("boggi", "other-owner"))',memory_global=True)
# Clicked by name: Reject stands at the row's end, apart from the others.
for name, button in [("approve","memory-approve"),("reject","memory-delete"),("edit","memory-edit")]:
    CASES["memories-"+name] = dict(CASES["memories-detail"],args=CASES["memories-detail"]["args"]+["--steps",f"4.6 click {button}-*"])
    if name != "edit": CASES["memories-"+name]["memory_expect"] = "approved" if name=="approve" else "removed"
CASES["memories-edit-save"] = dict(CASES["memories-edit"], args=CASES["memories-edit"]["args"]+["--click-tail", "140,530"], memory_expect="approved")
CASES["memories-promote"] = dict(CASES["memories-actor"],args=CASES["memories-actor"]["args"]+["--click-later","600,430","--steps","4.6 click memory-promote-*"],memory_expect="draft",window="panel:key-items")
CASES["memories-new"] = dict(CASES["memories-actor"], args=CASES["memories-actor"]["args"]+["--click-later", "475,288"])
CASES["memories-verification-detail"] = dict(CASES["memories-actor"], seconds=8, args=CASES["memories-actor"]["args"]+["--click-tail", "600,370"],memory_ui='selected=Some(("atlantic-ocean", "fixture-0"))')
CASES["settings-auto-verify"] = dict(count=0,seconds=6,args=["--panel","settings","--steps","3.1 click menu-section-memories","--click-final","330,255"],saved_settings={"auto_verify_memories":True})
CASES["rootmind-keyboard"] = dict(count=0,target="rootmind",spot="focus",args=["--press-later","enter"],window="panel:memories")
CASES["rootmind-offscreen"] = dict(count=3,hearth=False,args=["--focus-project","project-1","--zoom","2"])
CASES["rootmind-idle"] = dict(count=0,args=["--zoom","1"])
CASES["rootmind-reduced"] = dict(count=0,reduced=True,args=["--zoom","1"])
CASES["rootmind-click"] = dict(count=0,target="rootmind",args=[],window="panel:memories")
CASES["rootmind-space"] = dict(CASES["rootmind-keyboard"], args=["--press-later", "space"])
CASES["rootmind-hover"] = dict(count=0, hover=["rootmind"], args=["--zoom", "1.33"])
CASES["rootmind-distant"] = dict(count=0, args=["--zoom", "0.33"])
CASES["memories-back"] = dict(CASES["memories-detail"], args=CASES["memories-detail"]["args"]+["--click-final", "520,300"], memory_ui='selected=None')
CASES["memories-undated"] = dict(CASES["memories-actor"], memories_undated=True)
CASES["memories-empty"] = dict(CASES["memories-actor"], memories=False, memory_ui='entries=0')
CASES["memories-failed"] = dict(CASES["memories-actor"], memories_corrupt=True)
CASES["memories-small"] = dict(CASES["memories"],args=["--panel","memories","--window","600x620"])
# Final interactions occur at 4.6 s; leave time to render and assert their result.
for memory_name, memory_case in CASES.items():
    if memory_name.startswith("memories-"):
        memory_case["seconds"] = 6
CASES["memories-small-actor"] = dict(CASES["memories-actor"], args=CASES["memories-actor"]["args"]+["--window", "600x620"])
CASES["memories-small-detail"] = dict(CASES["memories-small-actor"], args=CASES["memories-small-actor"]["args"]+["--click-later", "300,410"], memory_ui='selected=Some(("atlantic-ocean", "fixture-0"))')
CASES["memories-keyboard-actor"] = dict(CASES["memories-actor"], args=CASES["memories-actor"]["args"]+["--press-later", "space"], memory_ui="actor=atlantic-ocean")
CASES["bestiary"] = dict(bestiary_expect="biome=forest tier=0 undefeated=false shown=30 revealed=0",count=0,args=["--panel","bestiary","--window","1440x960"],window="panel:bestiary")
CASES["bestiary-volcano"] = dict(CASES["bestiary"],args=CASES["bestiary"]["args"]+["--click-at","150,325"],bestiary_expect="biome=volcano tier=0 undefeated=false shown=30 revealed=0")
CASES["bestiary-small"] = dict(count=0,args=["--panel","bestiary","--window","600x620"],window="panel:bestiary")
CASES["bestiary-detail"] = dict(CASES["bestiary"],args=CASES["bestiary"]["args"]+["--click-at","330,350"])
CASES["waifudex-long-name"] = dict(count=0,args=["--panel","waifudex","--window","1440x960","--click-at","180,175","--press-later","g i o r n o"])
CASES["bestiary-reset-settings"] = dict(count=0,args=["--panel","settings","--steps","3.1 click menu-section-metaprogression"],menu_expect="section=metaprogression")
CASES["bestiary-reset-confirm"] = dict(CASES["bestiary-reset-settings"],progress_seed=True,progress_expected=0,seconds=6,args=["--panel","settings","--steps","3.1 click menu-section-metaprogression","--click-later","400,275","--click-final","400,310"])
CASES["bestiary-reset-cancel"] = dict(CASES["bestiary-reset-confirm"],progress_expected=9,args=["--panel","settings","--steps","3.1 click menu-section-metaprogression","--click-later","400,275","--click-final","400,350"])
CASES["bestiary-populated"] = dict(CASES["bestiary"],progress_seed=True,progress_expected=9,bestiary_expect="biome=forest tier=0 undefeated=false shown=30 revealed=1")
CASES["bestiary-undefeated"] = dict(CASES["bestiary-populated"],args=CASES["bestiary"]["args"]+["--click-at","560,228"],bestiary_expect="biome=forest tier=0 undefeated=true shown=29 revealed=0")
CASES["bestiary-skulls"] = dict(CASES["bestiary"],args=CASES["bestiary"]["args"]+["--click-at","465,225"],bestiary_expect="biome=forest tier=5 undefeated=false shown=6 revealed=0")
CASES["bestiary-combined"] = dict(CASES["bestiary-volcano"],seconds=6,args=CASES["bestiary-volcano"]["args"]+["--click-later","255,225","--click-final","560,228"],bestiary_expect="biome=volcano tier=3 undefeated=true shown=6 revealed=0")
# The Bestiary opens with the keyboard on its first creature (once they are read); Right and Enter open the next.
CASES["bestiary-keys"] = dict(CASES["bestiary-populated"],seconds=7,args=CASES["bestiary"]["args"]+["--steps","4.5 press right; 5.0 press enter"],stdout_expect=["detail=true"])
# From an open creature, Down goes into its own buttons, not back to the grid.
CASES["bestiary-keys-detail"] = dict(CASES["bestiary-keys"],args=CASES["bestiary"]["args"]+["--steps","4.5 press right; 5.0 press enter; 5.6 press down"],
    stdout_expect=["detail=true",'("bestiary", "bestiary-'])
CASES["bestiary-revealed-detail"] = dict(CASES["bestiary-populated"],args=CASES["bestiary"]["args"]+["--click-at","510,350"],detail_expect="acorn_shieldling")
CASES["bestiary-small-detail"] = dict(CASES["bestiary-small"],args=CASES["bestiary-small"]["args"]+["--click-at","270,380"],progress_seed=True,detail_expect="acorn_shieldling")
CASES["bestiary-search-hidden"] = dict(CASES["bestiary"],args=CASES["bestiary"]["args"]+["--click-at","450,175","--press-later","a c o r n"],detail_expect="None",bestiary_expect="biome=forest tier=0 undefeated=false shown=0 revealed=0")
CASES["bestiary-hit"] = dict(CASES["bestiary-revealed-detail"],args=CASES["bestiary-revealed-detail"]["args"]+["--click-later","940,605"],detail_expect="hit_cached=true")
CASES["bestiary-hit-reduced"] = dict(CASES["bestiary-hit"],reduced=True)
CASES["bestiary-back"] = dict(CASES["bestiary-revealed-detail"],args=CASES["bestiary-revealed-detail"]["args"]+["--press-later","escape"],detail_expect="selected=None")
CASES["bestiary-keyboard"] = dict(CASES["bestiary-revealed-detail"],args=CASES["bestiary-revealed-detail"]["args"]+["--press-later","escape tab enter"],detail_expect="thornseed_snapper")
CASES["bestiary-keyboard-return"] = dict(CASES["bestiary-keyboard"],args=CASES["bestiary-revealed-detail"]["args"]+["--press-later","escape"],detail_expect="selected=None")
CASES["bestiary-keyboard-tab"] = dict(CASES["bestiary-keyboard"],args=CASES["bestiary-revealed-detail"]["args"]+["--press-later","escape tab"],detail_expect="selected=None")
CASES["bestiary-detail-scroll"] = dict(CASES["bestiary-revealed-detail"],args=CASES["bestiary-revealed-detail"]["args"]+["--scroll-at","1000,700,-350"])
CASES["bestiary-search-revealed"] = dict(CASES["bestiary-search-hidden"],progress_seed=True,bestiary_expect="biome=forest tier=0 undefeated=false shown=1 revealed=1")
CASES["bestiary-all-discovered"] = dict(CASES["bestiary"],progress_all=True,bestiary_expect="biome=forest tier=0 undefeated=false shown=30 revealed=30",progress_expected=420)
CASES["bestiary-load-error"] = dict(count=0,progress_error=True,args=CASES["bestiary"]["args"],window="panel:bestiary")


CASES["key-items"] = dict(count=3, inventory=True, args=["--panel", "key-items", "--focus-project", "/hearth-smoke/project-0"], window="panel:key-items")
for count in [100,150]:
    CASES[f"key-artifacts-{count}"] = dict(count=3,inventory_count=count,args=["--panel","key-items"],window="panel:key-items")
# Key Items from the keyboard: Down from the search goes to the chosen item, Down to the next, Enter shows it.
CASES["key-items-keys"] = dict(CASES["key-artifacts-150"],seconds=6,args=["--panel","key-items","--click-at","180,160","--steps","3.8 press down; 4.2 press down; 4.6 press enter"],stdout_expect=["keyboard=Some(\"key-row-"])
CASES["key-artifacts-search"] = dict(CASES["key-artifacts-150"],args=["--panel","key-items","--click-at","180,160","--press-later","n e e d l e"])
CASES["key-artifacts-empty"] = dict(CASES["key-artifacts-150"],args=["--panel","key-items","--click-at","180,160","--press-later","z z z z z"])
CASES["key-artifacts-picker"] = dict(CASES["key-artifacts-150"],args=["--panel","key-items","--steps","2.6 click key-edit; 3.6 click draft-art"])
CASES["key-artifacts-picker-escape"] = dict(CASES["key-artifacts-picker"],args=CASES["key-artifacts-picker"]["args"]+["--press-later","escape"])
CASES["key-artifacts-picker-save"] = dict(CASES["key-artifacts-picker"],args=["--panel","key-items","--steps","2.6 click key-edit; 3.6 click draft-art; 4.6 click choose-artifact_086; 5.4 click key-save"],seconds=7)
CASES["key-artifacts-new-cancel"] = dict(CASES["key-artifacts-150"],args=["--panel","key-items","--click-at","895,160","--press-later","escape"])
CASES["key-artifacts-global"] = dict(CASES["key-artifacts-150"],args=["--panel","key-items","--click-at","750,160","--press-later","down enter"])
CASES["key-artifacts-new"] = dict(CASES["key-artifacts-150"],args=["--panel","key-items","--click-at","895,160"])
CASES["key-items-small"] = dict(count=3, inventory=True, args=["--panel", "key-items", "--focus-project", "/hearth-smoke/project-0", "--window", "600x620"], window="panel:key-items")
CASES["key-items-footer"] = dict(count=3, inventory=True, args=["--panel", "key-items", "--scroll-at", "600,550,-900"], window="panel:key-items")
CASES["key-items-global"] = dict(count=3, inventory=True, inventory_global=True, args=["--panel", "key-items"], window="panel:key-items")
CASES["key-items-file-editor"] = dict(count=3, inventory=True, args=["--panel","key-items","--steps","2.6 click key-add-file"], window="panel:key-items", stdout_expect=["editing=true"])
CASES["key-items-edit"] = dict(count=3, inventory=True, args=["--panel", "key-items", "--click-at", "94,360"], window="panel:key-items")
CASES["key-items-broadcast"] = dict(count=3, inventory=True, inventory_broadcast="success", args=["--panel", "key-items", "--steps", "2.6 click key-edit; 3.4 click key-save; 4.4 click key-broadcast"], seconds=6.5, window="panel:key-items")
CASES["key-items-broadcast-partial"] = dict(count=3, inventory=True, inventory_global=True, inventory_broadcast="partial", args=["--panel", "key-items", "--steps", "2.6 click key-edit; 3.4 click key-save; 4.4 click key-broadcast"], seconds=6.5, window="panel:key-items")

CASES["key-items-broadcast-global"]=dict(CASES["key-items-broadcast"],inventory_global=True)
CASES["key-items-broadcast-scopes"]=dict(CASES["key-items-broadcast"],inventory_pending={"global":0,"projects":{"/hearth-smoke/project-0":3,"/hearth-smoke/project-1":3}},inventory_expected=["tH0","tH1"])
CASES["key-items-broadcast-removed-global"]=dict(CASES["key-items-broadcast"],inventory_pending={"global":3,"projects":{}},inventory_expected=["tH0","tH1","tH2"])
CASES["key-items-broadcast-dormant"]=dict(CASES["key-items-broadcast"],inventory_pending={"global":0,"projects":{}},inventory_expected=[])

CASES["workshop-control-left-leave"] = dict(count=0, target="workshop", button="control-left",
    hover=["workshop", "workshop@padding"])
for name in ("combat-click", "combat-drag", "combat-drag-edge"):
    CASES[name]["args"] += ["--pointer-companion", "tH0"]
for biome in ("forest", "cave", "ancient_ruins", "cyberpunk_city", "volcano", "crypt", "poison_swamp", "flesh_garden", "clockwork_garden", "abyssal_seafloor", "dreamscape", "ashen_cathedral"):
    CASES[f"wildlife-{biome}"] = dict(count=1, idle=True, expected=0, ambient=True, ambient_min=2, hearth=False,
        biomes={"/hearth-smoke/project-0": biome}, args=["--focus-project", "project-0", "--zoom", "1"])


for biome in ("forest", "desert", "volcano", "cave", "crypt", "crystal_cavern", "poison_swamp", "ancient_ruins", "cyberpunk_city", "clockwork_garden", "abyssal_seafloor", "ashen_cathedral", "dreamscape", "flesh_garden"):
    CASES["enemy-roster-"+biome] = dict(count=1,combat="working",hearth=False,enemy_hits=True,
        biomes={"/hearth-smoke/project-0":biome},args=["--focus-project","project-0","--zoom","1.5"])
CASES["enemy-v2-landmark-volcano"] = dict(CASES["enemy-roster-volcano"],combat_episode="roster-v2-653") # pyrohydra
CASES["enemy-v2-landmark-desert"] = dict(CASES["enemy-roster-desert"],combat_episode="roster-v2-828") # the_below
CASES["enemy-v2-landmark-abyssal_seafloor"] = dict(CASES["enemy-roster-abyssal_seafloor"],combat_episode="roster-v2-68") # trench_maw
CASES["enemy-v2-landmark-dreamscape"] = dict(CASES["enemy-roster-dreamscape"],combat_episode="roster-v2-828") # the_unremembered
CASES["enemy-v2-landmark-cyberpunk_city"] = dict(CASES["enemy-roster-cyberpunk_city"],combat_episode="roster-v2-73") # district_warlord
CASES["combat-choreography-recoil"] = dict(CASES["enemy-roster-desert"], seconds=16, record_world=True, counter="rush")
CASES["combat-choreography-absorb"] = dict(CASES["enemy-v2-landmark-dreamscape"], seconds=16, record_world=True, counter="block")
CASES["combat-choreography-crowded"] = dict(CASES["combat-worm-crowded"], seconds=16)
CASES["chat-failure-reason"] = dict(count=1, expected=0, chat_history=3, args=["--terminal","tH0","--tab","chat","--window","960x700"],
    chat_failure={"kind": "rate_limit", "text": "You've hit your Fable limit · resets 4am (Europe/Berlin)"})
CASES["chat-overhaul-wide"] = dict(count=1, chat_history=6, args=["--terminal","tH0","--tab","chat","--window","960x900"])
CASES["chat-paste-large"] = dict(count=1, idle=True, expected=0, paste_text="Pasted row 🦍\r\n"*100000, paste_file=True,
    args=["--terminal","tH0","--tab","chat","--window","960x900","--type","Please review:"],
    stdout_expect=['draft="Read pasted text (100000 lines)'])
CASES["chat-paste-send"] = dict(CASES["chat-paste-large"], accept_send=True, paste_send=True,
    args=CASES["chat-paste-large"]["args"]+["--send"], stdout_expect=['state: draft=""'])
CASES["chat-paste-queued"] = dict(CASES["chat-paste-large"], idle=False, expected=1, paste_queue=True,
    args=CASES["chat-paste-large"]["args"]+["--send"], stdout_expect=['queued=1'])
CASES["chat-paste-small"] = dict(count=1, idle=True, expected=0, paste_text=" short snippet", paste_file=False,
    args=["--terminal","tH0","--tab","chat","--type","Review"], saved_chat_draft=" short snippetReview")
CASES["chat-paste-save-error"] = dict(CASES["chat-paste-large"], paste_file=False, paste_save_error=True,
    stdout_expect=['Could not save pasted text:', 'draft="Please review:"'], saved_chat_draft="Please review:")
CASES["chat-file-drop"] = dict(count=1, args=["--terminal","tH0","--type","Review","--steps",f"3.2 drop 460,370 {REPO}/README.md|{REPO}/app/assets/portraits/mina/idle.png|{REPO}/AGENTS.md"], stdout_expect=[f'draft="Review\\n{REPO}/README.md\\n[Image #1]\\n{REPO}/AGENTS.md"'])
CASES["chat-overhaul-narrow"] = dict(CASES["chat-overhaul-wide"],args=["--terminal","tH0","--tab","chat","--window","460x900"])
CASES["chat-overhaul-minimum"] = dict(CASES["chat-overhaul-wide"],args=["--terminal","tH0","--tab","chat","--window","320x800"])
CASES["chat-overhaul-uber"] = dict(CASES["chat-overhaul-wide"],uber=1)
CASES["chat-overhaul-reduced"] = dict(CASES["chat-overhaul-uber"],reduced=True)
CASES["chat-overhaul-floating"] = dict(CASES["chat-overhaul-wide"],args=["--terminal","tH0","--window","1180x900"])
# A prompt was sent and no reply has come: the row under it says so, with its words in a wave and an emitter round the portrait.
# A broadcast that went out is shown on its way: a letter from the Signal Bell to each receiver.
CASES["broadcast-letters"] = dict(count=3, accept_send=True, seconds=3.9, args=["--panel","broadcast","--steps","2.0 click broadcast-text; 2.5 press h i; 3.0 click broadcast-send"], window="panel:broadcast", stdout_expect=["mail_active=3"])
for draft in ("/mod", "/model"):
    CASES[f"chat-submit-{draft[1:]}"] = dict(count=1,idle=True,expected=0,accept_send=True,expected_sends=["/model"],seconds=6,args=["--terminal","tH0","--type",draft,"--steps","3.6 press enter"],window="chat:tH0",chat_expect="term_open=true")
CASES["chat-thinking"] = dict(count=1, idle=True, expected=0, accept_send=True, args=["--terminal","tH0","--type","What is in this folder?","--send"], window="chat:tH0", stdout_expect=["moving=true"])
# Control-Tab goes to the next tab (here round to the Hub). Option-Left belongs to the text field: the chat's tab stays in front.
CASES["tab-keys-switch"] = dict(count=1, args=["--terminal","tH0","--tab","chat","--press","ctrl-tab"], stdout_expect=["active=0"])
CASES["tab-keys-word"] = dict(count=1, args=["--terminal","tH0","--tab","chat","--type","one two","--press","alt-left"], stdout_expect=["active=1"])
# A message written while a reply is due waits in the queue: it is not sent, and not refused.
CASES["chat-queue"] = dict(count=1, idle=True, expected=0, accept_send=True, seconds=6, args=["--terminal","tH0","--type","What is in this folder?","--send","--steps","4.0 press a n d space t h e n enter"], window="chat:tH0", stdout_expect=["queued=1"])
# Written while the waifu works: it waits, and the heading says for how long the turn has run.
CASES["chat-queue-working"] = dict(CASES["chat-queue"], idle=False, expected=1, seconds=5, args=["--terminal","tH0","--type","What is in this folder?","--send"], stdout_expect=["queued=1"])
# A queued message can be sent at once ("Send now"), for a turn that will not end by itself.
# Escape in an empty chat window with nothing to stop closes it; with words in the field it stays.
CASES["chat-escape-closes"] = dict(count=1, idle=True, expected=0, seconds=4.5, args=["--terminal","tH0","--steps","3.0 press escape"], window="windows=[]")
CASES["chat-escape-keeps-draft"] = dict(count=1, idle=True, expected=0, seconds=4.5, args=["--terminal","tH0","--type","Not sent yet","--steps","3.0 press escape"], window="chat:tH0")
# Snippets: /name words fills the blanks and sends; from the list, Tab goes blank to blank.
REVIEW_SNIPPET = [{"name": "review-pr", "description": "Review a pull request", "text": "Review PR {pr} against {base}"}]
CASES["chat-snippet-typed"] = dict(count=1, idle=True, expected=0, accept_send=True, seconds=5, snippets=REVIEW_SNIPPET,
    expected_sends=["Review PR 3214 against main"], args=["--terminal","tH0","--type","/review-pr 3214 main","--steps","3.6 press enter"])
CASES["chat-snippet-blanks"] = dict(count=1, idle=True, expected=0, accept_send=True, seconds=6.5, snippets=REVIEW_SNIPPET,
    expected_sends=["Review PR 42 against main"],
    args=["--terminal","tH0","--type","/rev","--steps","3.6 press tab; 4.0 press 4 2; 4.4 press tab; 4.8 press m a i n; 5.4 press enter"])
# A harness command typed in full is sent as it is, though a snippet's name begins the same way.
CASES["chat-snippet-exact"] = dict(CASES["chat-snippet-typed"], expected_sends=["/review"], args=["--terminal","tH0","--type","/review","--steps","3.6 press enter"])
CASES["chat-snippet-list"] = dict(count=1, idle=True, expected=0, seconds=4.5, snippets=REVIEW_SNIPPET, args=["--terminal","tH0","--type","/r"])
# Save as snippet beside a message of yours: the Workshop's Snippets open with its text, for a name.
CASES["chat-save-snippet"] = dict(count=1, chat_history=2, seconds=6, args=["--terminal","tH0","--tab","chat","--window","1500x900","--steps","3.6 click snippet-perf-0"],
    window="windows=", stdout_expect=["page=Workshop section=snippets"])
CASES["settings-snippets"] = dict(count=0, seconds=5, snippets=REVIEW_SNIPPET, args=["--panel","settings","--steps","3.1 click menu-section-snippets"], menu_expect="section=snippets")
# A queue outlasts its chat: closed with a message waiting, the chat still sends it once the waifu is at rest
# (here: once the first message's turn was not seen to start within the grace).
CASES["chat-queue-closed"] = dict(count=1, idle=True, expected=0, accept_send=True, seconds=27, expected_sends=["What is in this folder?", "and then"],
    args=["--terminal","tH0","--type","What is in this folder?","--send","--steps","4.0 press a n d space t h e n enter; 4.8 click chat-close"], window="windows=[]")
# And the app: a queue saved when it last quit is sent on the next start, with no chat open.
# Inspect the same failed launch while its notification is visible and after it expires.
CASES["routine-launch-error"] = dict(count=1, idle=True, expected=0, seconds=15, routine_launch_error=True,
    routines=[dict(name="Check build", text="Check the build", spawn_new=True, **{"in": -1})],
    stdout_expect=["notifications=1 unseen=1 inbox_open=false"])
CASES["routine-launch-expired"] = dict(CASES["routine-launch-error"], seconds=20)
# A routine that came due a minute ago is queued in its waifu's chat and sent, the waifu being at rest.
CASES["routine-runs"] = dict(count=1, idle=True, expected=0, accept_send=True, seconds=16,
    routines=[dict(name="CI on main", text="Check CI on main", **{"in": -1})], expected_sends=[], routine_history_expect="delivered", window="windows=[]")
# Its chat says when the next run is, with a pause for the rest of today; the Workshop lists it.
CASES["routine-chat-line"] = dict(count=1, idle=True, expected=0, seconds=5,
    routines=[dict(name="CI on main", text="Check CI on main", **{"in": 120})], args=["--terminal","tH0","--tab","chat"], window="windows=[]")
CASES["routine-hub-clock"] = dict(CASES["routine-chat-line"], seconds=15, args=["--focus-project","project-0","--zoom","1.6"])
CASES["routine-panel"] = dict(count=1, seconds=5, routines=[dict(name="CI on main", text="Check CI on main", **{"in": 120}),
    dict(name="Standup notes", text="Write what you did yesterday", **{"in": 600})], args=["--panel","routines"], window="panel:routines")
# Opened from its place on the bottom bar, after the Dispatch Hall.
CASES["routine-toolbar"] = dict(CASES["routine-panel"], args=["--steps","3.0 click toolbar-7"])
CASES["routine-new-cron"] = dict(CASES["routine-panel"], args=["--panel","routines","--window","1500x1000","--steps","3.0 click routine-mode-true; 3.2 click routine-cron-true; 3.5 click routine-schedule; 3.8 press cmd-a; 4.0 press * / 1 5 space 9 - 1 7 space * space * space m o n - f r i"], seconds=6)
CASES["routine-project-picker"] = dict(CASES["routine-panel"], args=["--panel","routines","--window","1500x1000","--steps","3.0 click routine-mode-true; 3.5 click routine-project"], seconds=5)
CASES["routine-character-picker"] = dict(CASES["routine-panel"], args=["--panel","routines","--window","1500x1000","--steps","3.0 click routine-mode-true; 3.5 click routine-character"], seconds=5)
CASES["routine-simple-schedule"] = dict(CASES["routine-panel"], args=["--panel","routines","--window","1500x1000","--steps","3.0 click routine-cron-true; 3.5 click routine-cron-false; 4.0 click routine-hour"], seconds=6)
_routine_form_steps = "2.5 click routine-mode-true; 2.8 click routine-project; 3.1 press down enter; 3.4 click routine-character; 3.7 press m i n a; 4.0 press down enter; 4.3 click routine-name; 4.6 press T e s t; 4.9 click routine-text; 5.2 press H e l l o; 5.5 click routine-hour; 5.8 press 1 4; 6.1 press down enter; 6.4 click routine-minute; 6.7 press 3 0; 7.0 press down enter"
CASES["routine-save-simple"] = dict(count=1, seconds=10, args=["--panel","routines","--window","1500x1000","--steps",_routine_form_steps + "; 7.3 click routine-cron-true; 7.6 click routine-cron-false; 8.0 click routine-save"], window="panel:routines", routine_form_expect=dict(name="Test", text="Hello", character="mina", project="/hearth-smoke/project-0", spawn_new=True, at="14:30", days=31, cron=""))
CASES["routine-save-cron"] = dict(CASES["routine-save-simple"], args=["--panel","routines","--window","1500x1000","--steps",_routine_form_steps + "; 7.3 click routine-cron-true; 7.6 click routine-schedule; 7.9 press cmd-a; 8.2 press @ h o u r l y; 8.6 click routine-save"], seconds=11, routine_form_expect=dict(name="Test", text="Hello", character="mina", project="/hearth-smoke/project-0", spawn_new=True, at="14:30", days=31, cron="@hourly"))
CASES["routine-history"] = dict(CASES["routine-runs"], args=["--panel","routines","--window","1500x1000","--steps","14.0 click routine-history-0"], window="panel:routines", seconds=17)
CASES["chat-queue-restored"] = dict(count=1, idle=True, expected=0, accept_send=True, seconds=5, saved_queue=["Saved before the app quit"], expected_sends=["Saved before the app quit"], window="windows=[]")
CASES["chat-queue-send-now"] = dict(CASES["chat-queue"], seconds=7, args=["--terminal","tH0","--type","What is in this folder?","--send","--steps","4.0 press a n d space t h e n enter; 5.2 click queue-send-0"], stdout_expect=["queued=0"])
CASES["chat-overhaul-draft-close"] = dict(CASES["chat-overhaul-wide"],args=CASES["chat-overhaul-wide"]["args"]+["--type","Keep this draft","--click-at","916,90"],saved_chat_draft="Keep this draft")
# Words with an effect move: a reply that has some keeps the chat drawing while it is in view.
# A chat's window folded: its bar is as wide as the open chat, with the buttons where the open chat has them.
CASES["chat-floating-folded"] = dict(CASES["chat-overhaul-wide"],args=["--terminal","tH0","--window","1180x900","--steps","3.0 click chat-minimize"])
CASES["chat-fx"] = dict(CASES["chat-overhaul-wide"],idle=True,expected=0,chat_fx=True,chat_expect="moving=true")
CASES["chat-fx-still"] = dict(CASES["chat-overhaul-wide"],idle=True,expected=0,chat_expect="moving=false")
CASES["chat-relayed"] = dict(CASES["chat-overhaul-wide"],chat_relayed="vera",chat_expect="sender_faces=1/1")
CASES["chat-relayed-narrow"] = dict(CASES["chat-overhaul-minimum"],chat_relayed="vera",chat_expect="sender_faces=0/1")
CASES["chat-overhaul-rich"] = dict(CASES["chat-overhaul-minimum"],chat_rich=True)
# A message with twelve images shows them in rows of four, and its bubble is as tall as the rows.
CASES["chat-images-twelve"] = dict(CASES["chat-overhaul-wide"],chat_rich=True,chat_images=12)
# The row under a working waifu's chat escalates with the turn: its text every few minutes, its motion every two texts.
for _name, _ago in [("chat-busy-early", 70), ("chat-busy-middle", 400), ("chat-busy-late", 1000), ("chat-busy-beyond", 3700)]:
    CASES[_name] = dict(count=1, chat_history=2, turn_ago_s=_ago, args=["--terminal","tH0","--tab","chat","--window","960x700"])
# An image taller than it is wide stays inside its row and does not cover the text below it.
CASES["chat-image-tall"] = dict(count=1, chat_history=2, chat_rich=True, chat_image_tall=True, seconds=7, args=["--terminal","tH0","--tab","chat","--window","960x900","--chat-scroll-top"])
# A code line longer than its block scrolls sideways under the pointer.
# A right-click on a link copies where it goes, and opens nothing.
CASES["chat-link-copy"] = dict(CASES["chat-overhaul-wide"],chat_link=True,seconds=8,args=CASES["chat-overhaul-wide"]["args"]+["--right-click-link"],
    stdout_expect=['copied: "https://github.com/example/repo/pull/3323"'])
# A relative, percent-encoded app link uses the session helper, which reveals bundles in Finder.
CASES["chat-link-app"] = dict(CASES["chat-overhaul-wide"], chat_app=True, seconds=8,
    args=CASES["chat-overhaul-wide"]["args"]+["--click-link"], stdout_expect=["examine: dist/Example Studio.app open"])
# Copy on a code block says Copied in its place: the chat does not move for it.
CASES["chat-code-copy"] = dict(CASES["chat-overhaul-wide"],chat_rich=True,seconds=5.5,args=CASES["chat-overhaul-wide"]["args"]+["--steps","4.0 click code-copy"],
    stdout_expect=['copied: "let path'])
# Text in a saved session is marked with the mouse and copied as the button comes up, as in a chat.
CASES["archive-select"] = dict(count=1,archive_log=True,seconds=12,args=["--archive-pick","0","--select-demo"],
    stdout_expect=["copied: ","marked=true"])
# The Archive from the keyboard: the list's buttons, a session opened with Enter, the log stepped through
# with the arrows and an entry copied with Cmd-C, and Escape back to the session in the list.
CASES["archive-keys"] = dict(count=1,archive_log=True,seconds=12,
    args=["--archive-pick","0","--steps","9.0 press down enter; 9.8 press up up; 10.4 press cmd-c; 10.8 press escape"],
    stdout_expect=['copied: "Please summarise what changed in the release."','keyboard=Some("session:','cursor=Some(0)'])
# A two-entry log that fits: stepping through it scrolls nothing, and "Jump to latest" does not show.
CASES["archive-keys-short"] = dict(CASES["archive-keys"],args=["--archive-pick","0","--steps","9.0 press down enter; 9.8 press up up"],stdout_expect=["cursor=Some(0)","at_end=true"])
# A long log, opened at its end: Up steps back through what shows and scrolls to what does not; Home goes
# to the first entry.
CASES["archive-keys-long"] = dict(CASES["archive-keys"],archive_long=30,
    args=["--archive-pick","0","--steps","9.0 press down enter; 9.6 press up up up up up up up up; 10.2 press home"],
    stdout_expect=["cursor=Some(0)","at_end=false","following=false",'keyboard=Some("log")'])
# A reply far taller than the log, in the middle of it: Down from the first entry reads through it (the
# log scrolls a third of its height a step) and goes on to the newest entry, at the log's end.
CASES["archive-keys-tall"] = dict(CASES["archive-keys"],archive_long=3,archive_tall=1,seconds=13,
    args=["--archive-pick","0","--steps","9.0 press down enter; 9.6 press home; 10.0 press "+" ".join(["down"]*24)],
    stdout_expect=["cursor=Some(7)","at_end=true",'keyboard=Some("log")'])
CASES["chat-code-scroll"] = dict(CASES["chat-overhaul-wide"],chat_rich=True,args=CASES["chat-overhaul-wide"]["args"]+["--scroll-at","500,593,40,-400"])
CASES["chat-overhaul-breakpoint"] = dict(CASES["chat-overhaul-wide"],args=["--terminal","tH0","--tab","chat","--window","720x620"])
CASES["chat-header-long-name"] = dict(CASES["chat-overhaul-breakpoint"],characters=["mythical-tiger-chicken"])
# A chat folded to its bar keeps Lock and Dismiss; locked, Dismiss waits there too.
CASES["chat-folded-locked"] = dict(CASES["chat-floating-folded"],locked=True)
# The Party's filters: Locked shows only tH0 (locked); Ubermode only tH0 and tH1.
CASES["party-filter-locked"] = dict(count=3,locked=True,uber=2,args=["--panel","party","--window","1440x960","--steps","3.0 click party-only-locked"],window="panel:party",stdout_expect=["party_only=(true,false)"])
# Wayfinder's "Find all …": the Party opens with that filter alone, or, open already, has its filters replaced.
CASES["wayfinder-find-locked"] = dict(count=3,locked=True,uber=2,palette="closed",args=["--window","1440x960","--press","cmd-k f i n d space a l l space l o c k e d enter"],window="panel:party",stdout_expect=["party_only=(true,false)"])
CASES["wayfinder-find-uber"] = dict(count=3,locked=True,uber=2,palette="closed",args=["--panel","party","--window","1440x960","--steps","3.0 click party-only-locked","--press-later","cmd-k f i n d space a l l space u b e r enter"],window="panel:party",stdout_expect=["party_only=(false,true)"])
# A locked waifu: her chat's lock is on and its Dismiss waits; her Party card says the same.
CASES["chat-locked"] = dict(CASES["chat-overhaul-wide"],locked=True)
CASES["party-locked"] = dict(count=3,locked=True,args=["--panel","party","--window","1440x960"],window="panel:party")
CASES["chat-history"] = dict(count=1, chat_history=1000, chat_expect="at_bottom=true", args=["--terminal", "tH0", "--tab", "chat"])
CASES["chat-portrait-bottom"] = dict(count=1, chat_history=2, chat_reply_repeat=15,
    args=["--terminal","tH0","--tab","chat","--window","900x700"])
CASES["chat-portrait-scroll"] = dict(CASES["chat-portrait-bottom"],
    args=["--terminal","tH0","--tab","chat","--window","900x700","--scroll-at","400,400,350"])
CASES["chat-portrait-top"] = dict(CASES["chat-portrait-bottom"],seconds=7,chat_expect="at_bottom=false",
    args=["--terminal","tH0","--tab","chat","--window","900x700","--chat-scroll-top"])
CASES["chat-history-top"] = dict(count=1, chat_history=1000, chat_expect="at_bottom=false", seconds=7,
    args=["--terminal", "tH0", "--tab", "chat", "--chat-scroll-top"])
CASES["chat-history-select"] = dict(count=1, chat_history=1000, chat_expect="at_bottom=false", seconds=7.5, chat_copy=True,
    args=["--terminal", "tH0", "--tab", "chat", "--chat-scroll-top", "--select-demo"])
CASES["chat-history-small"] = dict(count=1, chat_history=1000, chat_expect="at_bottom=true",
    args=["--terminal", "tH0", "--tab", "chat", "--window", "600x620", "--type", "Still editing my draft"])
CASES["chat-history-stream"] = dict(count=1, chat_history=1000, chat_append=3, chat_expect="at_bottom=true", seconds=6,
    args=["--terminal", "tH0", "--tab", "chat"])
CASES["chat-history-reader"] = dict(count=1, chat_history=1000, chat_append=5.8, chat_expect="at_bottom=false", seconds=8,
    args=["--terminal", "tH0", "--tab", "chat", "--chat-scroll-top"])
# Retention measures settled scenery, not the intentional materialization/terrain growth redraws.
CASES["scenery-retained"] = dict(count=2, hearth=False, scenery=True, world_retained=True, args=["--established", "--focus-project", "project-0", "--zoom", "1"])


# Completion Pack V3: native projections of the existing stores.
for name, panel in [("board", "quest-board"), ("dispatch", "needs-you"), ("library", "library"), ("workshop", "settings")]:
    for suffix, size in [("", "1440x960"), ("-compact", "600x620"), ("-phone", "430x620")]:
        CASES["ui-"+name+suffix] = dict(count=3, journal="mixed", args=["--panel",panel,"--window",size], window="panel:"+panel)


CASES["light-board-empty"] = dict(count=0,args=["--panel","quest-board"],window="panel:quest-board")
CASES["light-board-selected"] = dict(count=3,journal="mixed",args=["--panel","quest-board","--click-at","160,258"],menu_expect='page=Board section=failed')
CASES["light-board-focus"] = dict(count=3,journal="mixed",args=["--panel","quest-board","--press","tab"])
CASES["ui-board-search"] = dict(count=3,journal="mixed",args=["--panel","quest-board","--press","c r y s t a l enter"],window="quest:journal-0")
CASES["ui-board-scroll"] = dict(count=3,journal="mixed",args=["--panel","quest-board","--window","1440x960","--scroll-at","700,550,-600"],menu_scroll="Board")
# The Quest Board from the keyboard: Down from the search goes to the first quest, Right to the one beside it,
# Enter opens it.
CASES["ui-board-keys"] = dict(count=3,journal="mixed",seconds=6,args=["--panel","quest-board","--steps","3.5 press down; 4.0 press right; 4.5 press enter"],
    window="quest:journal-10")
# The Workshop from the keyboard: Down goes to the first setting, Space turns it over, Down goes on to a
# slider and Left moves it a step.
CASES["ui-workshop-keys"] = dict(count=3,seconds=6,args=["--panel","settings","--steps","3.5 press down; 3.9 press space; 4.3 press down; 4.7 press left"],
    saved_settings={"weather":False,"weather_intensity":95},stdout_expect=['keyboard=Some("slider-Weather intensity")'])
CASES["ui-library-search"] = dict(count=3,args=["--panel","library","--press","c o m b a t"],menu_expect='page=Library section=0 query="combat"')
CASES["ui-library-escape"] = dict(count=3,args=["--panel","library","--press","escape"],window="windows=[]")
CASES["ui-library-drawer"] = dict(count=3,args=["--panel","library","--window","430x620","--click-at","80,140"],window="panel:library")
# A switch on the page that opens first: clicked by its setting's key, and the setting is saved.
CASES["ui-workshop-toggle"] = dict(count=3,args=["--panel","settings","--steps","3.1 click setting-weather"],saved_settings={"weather":False})
# A switch clicked and then turned over with Space turns over once each time: back to how it was.
CASES["ui-workshop-click-space"] = dict(count=3,seconds=6,args=["--panel","settings","--steps","3.1 click setting-weather; 3.8 press space"],saved_settings={"weather":True})
CASES["ui-workshop-accessibility"] = dict(count=3,args=["--panel","settings","--steps","3.1 click menu-section-accessibility"],menu_expect='page=Workshop section=accessibility')
CASES["usability-particles"] = dict(count=3,args=["--panel","settings","--click-at","350,140","--press-later","p a r t i c l e"],menu_expect='query="particle"')
CASES["usability-lighting"] = dict(count=3,args=["--panel","settings","--click-at","350,140","--press-later","a m b i e n t space b r i g h t n e s s"],menu_expect='query="ambient brightness"')
CASES["usability-harnesses"] = dict(count=3,harness_catalog=True,args=["--panel","settings","--steps","3.1 click menu-section-companions"],menu_expect='section=companions')
CASES["usability-harness-toggle"] = dict(count=3,harness_catalog=True,args=["--panel","settings","--press","tab enter","--click-at","330,239"],saved_settings={"harnesses":{"claude":{"enabled":False,"model":"","efforts":{}}}})
CASES["usability-biomes"] = dict(count=3,args=["--panel","settings","--steps","3.1 click menu-section-projects"],menu_expect='section=projects')
CASES["usability-model-select"] = dict(count=3,harness_catalog=True,args=["--panel","settings","--press","tab enter","--click-at","600,239","--press-later","down enter"],saved_settings={"harnesses":{"claude":{"enabled":True,"model":"sonnet","efforts":{"sonnet":""}}}})
CASES["usability-biome-select"] = dict(count=3,args=["--panel","settings","--press","tab tab tab tab tab enter","--click-at","500,295","--press-later","down enter"])
# The pill and its buttons are clicked by name (`--steps`, app/crates/companions/src/probe.rs), not by pixel:
# a click on the pill's name shows its buttons, the first of which opens its waifus' portraits.
PILL = "worktree-members-*project-0"
PORTRAITS = ["--focus-project","project-0","--zoom","1","--steps",f"3.1 click {PILL}; 3.9 click battle-members-*project-0"]
CASES["usability-worktree-popup"] = dict(count=3,hearth=False,seconds=5.5,args=PORTRAITS,stdout_expect=["worktree_popup=project-0"])
CASES["party-cards-worktree-many"] = dict(CASES["usability-worktree-popup"],same_project=True)
CASES["usability-worktree-escape"] = dict(CASES["usability-worktree-popup"],args=PORTRAITS[:-1]+[PORTRAITS[-1]+"; 4.6 press escape"],stdout_expect=["worktree_popup=none"])
CASES["usability-worktree-chat"] = dict(CASES["usability-worktree-popup"],window="chat:tH0",args=PORTRAITS[:-1]+[PORTRAITS[-1]+"; 4.6 click worktree-tH0:*-open"],stdout_expect=["worktree_popup=none"])
CASES["usability-density-change"] = dict(CASES["usability-particles"],args=CASES["usability-particles"]["args"]+["--click-later","1115,339"],saved_settings={"particle_density":400})
CASES["usability-brightness-change"] = dict(CASES["usability-lighting"],args=CASES["usability-lighting"]["args"]+["--click-later","1115,334"],lighting_saved={"brightness":160})
CASES["usability-effort-select"] = dict(count=3,harness_catalog=True,harnesses={"claude":{"enabled":True,"model":"sonnet","efforts":{}}},args=["--panel","settings","--press","tab enter","--click-at","1040,239","--press-later","down enter"],saved_settings={"harnesses":{"claude":{"enabled":True,"model":"sonnet","efforts":{"sonnet":"low"}}}})
CASES["usability-worktree"] = dict(count=3,hearth=False,args=["--focus-project","project-0","--zoom","1"])
RENAME = f"3.1 click {PILL}; 3.9 click battle-rename-*project-0"
def rename(more="", **spec): return dict(CASES["usability-worktree"],seconds=spec.pop("seconds",6),args=CASES["usability-worktree"]["args"]+["--steps",RENAME+more],**spec)
CASES["worktree-inline-rename"] = rename(editor_expect='inline=true value="project-0"')
CASES["worktree-inline-replace"] = rename("; 4.5 press x y z",editor_expect='inline=true value="xyz"')
CASES["worktree-inline-cancel"] = rename("; 4.5 press escape",editor_expect='inline=false')
CASES["worktree-inline-outside"] = rename("; 4.5 press x y z; 5.1 click 100,100",editor_expect='inline=false')
# The click outside folded the pill's buttons away with the editor: it is opened again to rename again.
CASES["worktree-inline-reset"] = rename(f"; 4.5 press x y z; 5.1 click 100,100; 5.7 click {PILL}; 6.3 click battle-rename-*project-0",seconds=7.5,editor_expect='inline=true value="project-0"')



CASES["ui-dispatch-request"] = dict(seconds=8,count=3,pending_input=True,expected=2,args=["--panel","needs-you","--press","enter"],menu_expect='selected=Some("request:tH0:hearth-smoke:ui-request")')
# The Hall is a review queue: what the user acts on (a failed and a completed quest) is in it, plain reports are in the Log.
CASES["ui-dispatch-rows"] = dict(seconds=8,count=3,notices=True,args=["--panel","needs-you","--steps","4.2 click signal-soleil"],menu_expect='selected=Some("notice:n2")',stdout_expect=["rows=2"])
# Reports show their age, and the Log is cleared in one click: only the queue's notices are left in the inbox.
CASES["ui-dispatch-log"] = dict(seconds=8,count=3,notices=True,args=["--panel","needs-you","--steps","3.1 click menu-section-log"],menu_expect="section=log",stdout_expect=["rows=2"])
CASES["ui-dispatch-clear-all"] = dict(CASES["ui-dispatch-log"],args=["--panel","needs-you","--steps","3.1 click menu-section-log; 4.2 click signals-clear-all"],stdout_expect=["rows=0"],notices_left=2)
# A waifu in Ubermode keeps its red frame and embers on its row.
CASES["ui-dispatch-uber"] = dict(seconds=8,count=3,uber=1,notices=True,fx=True,args=["--panel","needs-you"],menu_expect="section=queue",stdout_expect=["rows=2"])
# One notice is cleared from its row: the other three stay.
CASES["ui-dispatch-clear-one"] = dict(CASES["ui-dispatch-rows"],args=["--panel","needs-you","--steps","4.2 click signal-clear-n2"],menu_expect="section=queue",stdout_expect=["rows=1"],notices_left=3)
# The Hall answers a request itself: the whole request shows, and a click on Allow writes that answer and no other.
# A locked waifu's Dismiss in the Hall is greyed, says so, and does nothing when clicked.
CASES["ui-dispatch-locked"] = dict(CASES["ui-dispatch-request"],locked=True,args=["--panel","needs-you","--press","enter","--steps","4.0 click signal-dismiss-waifu"])
CASES["ui-dispatch-allow"] = dict(CASES["ui-dispatch-request"],args=["--panel","needs-you","--press","enter","--steps","4.0 click signal-allow"],answer_expect="allow",stdout_expect=["answered=1"])
CASES["ui-dispatch-deny"] = dict(CASES["ui-dispatch-request"],args=["--panel","needs-you","--press","enter","--steps","4.0 click signal-deny"],answer_expect="deny")
# A request too long to show whole offers no Allow: the click finds nothing, and no answer is written.
CASES["ui-dispatch-partial"] = dict(CASES["ui-dispatch-request"],request_partial=True,args=["--panel","needs-you","--press","enter","--steps","4.0 click signal-answer-terminal"],answer_expect="terminal",stdout_expect=["allow_offered=false"])
# By keyboard, the answers come before the ways to the session: six tabs reach "Open terminal" (two reach Allow; Chat comes before it), and no answer is written on the way.
# A question without choices wraps inside the chat and is answered with what is written in the message field:
# the first press on Answer, with nothing written, only puts the cursor there.
CASES["chat-question-written"] = dict(seconds=6,count=1,expected=0,pending_input=True,ask_question="Can you arrange an approving GitHub review for the four pull requests? All four have green CI, two review rounds each, and nothing else is waiting on them, so the approval is the last step before they merge.",
    args=["--terminal","tH0","--tab","chat","--steps","2.6 click ask-confirm; 3.2 press o k; 4.0 click ask-confirm"])
CASES["chat-question-written"]["answer_expect"]={"answers":{CASES["chat-question-written"]["ask_question"]:"ok"}}
CASES["chat-question-wraps"] = dict(CASES["chat-question-written"],answer_expect=None,args=["--terminal","tH0","--tab","chat"])
CASES["ui-dispatch-terminal"] = dict(count=3,pending_input=True,expected=2,args=["--panel","needs-you","--press","enter","--press-later","down right enter"],window="chat:tH0",menu_terminal=True)
# The keyboard alone: the Hall opens on its first signal, Enter opens it with the keyboard on what confirms it (here
# Clear), and Enter there clears it and opens the next one the same way.
CASES["ui-dispatch-keys"] = dict(seconds=8,count=3,notices=True,args=["--panel","needs-you","--press","enter","--steps","4.0 press enter"],
    menu_expect='selected=Some("notice:n2")',stdout_expect=["rows=1",'keyboard=Some("signal-dismiss")'],notices_left=3)
# Down goes to the second signal, Enter opens it, Esc closes it and the keyboard is back on its row.
CASES["ui-dispatch-keys-esc"] = dict(seconds=8,count=3,notices=True,args=["--panel","needs-you","--press","down enter","--steps","4.0 press escape"],
    menu_expect="selected=None",stdout_expect=["rows=2",'keyboard=Some("signal-notice:n2")'])

# Spires are native Rust scenery, with episode-driven, best-effort ceremonies.
for biome in ("forest", "cave", "crystal_cavern", "desert", "ancient_ruins", "cyberpunk_city", "volcano", "crypt",
              "poison_swamp", "flesh_garden", "clockwork_garden", "abyssal_seafloor", "dreamscape", "ashen_cathedral"):
    CASES["spire-"+biome] = dict(count=1, combat="working", hearth=False,
        biomes={"/hearth-smoke/project-0":biome}, spires=(1,0,0,0), args=["--focus-project","project-0","--zoom","1.25"])
for mode in ("succeeded", "failed", "cancelled", "historical", "waiting"):
    success = int(mode == "succeeded")
    CASES["spire-"+mode] = dict(count=1, combat=mode, victories=success, hearth=False,
        spires=(1,success,success,success), args=["--focus-project","project-0","--zoom","1"])
CASES["spire-idle"] = dict(count=1,idle=True,expected=0,hearth=False,spires=(1,0,0,0),args=["--focus-project","project-0","--zoom","1"])
CASES["spire-transfer"] = dict(count=1,combat="succeeded",victories=1,hearth=False,seconds=3.85,spires=(1,1,1,1),stdout_expect=["sky_flares=1"])
CASES["spire-reduced"] = dict(count=1,combat="succeeded",victories=1,hearth=False,reduced=True,seconds=3.7,
    spires=(1,1,1,0),args=["--focus-project","project-0","--zoom","1.5"])
CASES["spire-combat-off"] = dict(count=1,combat="succeeded",combat_visuals=False,victories=1,hearth=False,
    spires=(1,1,1,1),args=["--focus-project","project-0","--zoom","1"])
CASES["spire-burst"] = dict(count=6,combat="succeeded",success_all=True,same_project=True,victories=6,hearth=False,
    spires=(1,6,1,1),args=["--focus-project","project-0","--zoom","0.7"])

# Real Metal-lightmap acceptance scenes. Pictures compare actual lit surfaces.
for preset in ("morning", "day", "dusk", "night"):
    CASES["lighting-"+preset] = dict(count=0, idle=True, expected=0, lighting={"preset":preset,"frozen":True}, args=["--zoom","1","--lighting-scene"])
# Frozen restoration comparisons share geometry, camera and exposure.
for preset in ("morning", "day", "dusk", "night"):
    CASES["restoration-"+preset] = dict(count=1, idle=True, expected=0, reduced=True,
        biomes={"/hearth-smoke/project-0":"poison_swamp"},
        lighting={"preset":preset,"frozen":True}, args=["--zoom","0.45"])
for emitter in ("beacon", "archive", "guide"):
    selected = "beacon" if emitter == "beacon" else "sanctuary:"+("guide-plaque" if emitter == "guide" else emitter)
    for state in ("on", "off"):
        CASES[f"restoration-{emitter}-{state}"] = dict(count=0, idle=True, expected=0, reduced=True,
            lighting={"preset":"night","frozen":True}, args=["--zoom","1"],
            env={"WAIFU_LIGHTING_EMITTER":selected if state == "on" else "none"})
for render_pass in ("base", "ambient", "spill", "emission", "final"):
    CASES["restoration-pass-"+render_pass] = dict(CASES["restoration-night"], env={"WAIFU_LIGHTING_PASS":render_pass})
for biome in ("poison_swamp", "ashen_cathedral", "dreamscape", "abyssal_seafloor", "clockwork_garden", "flesh_garden", "crypt", "volcano", "cyberpunk_city", "ancient_ruins", "desert", "crystal_cavern", "cave", "forest"):
    for preset in ("day", "night"):
        CASES[f"restoration-{biome}-{preset}"] = dict(count=1, idle=True, expected=0, reduced=True, hearth=False,
            biomes={"/hearth-smoke/project-0":biome}, lighting={"preset":preset,"frozen":True},
            args=["--focus-project","project-0","--zoom","1"])
for state in ("on", "off"):
    CASES["restoration-spire-"+state] = dict(CASES["restoration-poison_swamp-night"],
        env={"WAIFU_LIGHTING_EMITTER":"spire:/hearth-smoke/project-0" if state == "on" else "none"})
CASES["lighting-off"] = dict(CASES["lighting-dusk"], lighting={"enabled":False})
CASES["lighting-ambient"] = dict(CASES["lighting-dusk"], lighting={"preset":"dusk","frozen":True,"ambient_only":True})
CASES["lighting-debug"] = dict(CASES["lighting-dusk"], lighting={"preset":"dusk","debug":True,"test_light":True,"frozen":True})
CASES["lighting-three-biomes"] = dict(count=2, hearth=False, lighting={"preset":"night","frozen":True})
CASES["lighting-wisp"] = dict(CASES["spire-transfer"], lighting={"preset":"night"})
CASES["lighting-load"] = dict(count=24, combat="succeeded",success_all=True,victories=24,hearth=False,seconds=7,lighting={"preset":"night","max_lights":32},scenery=True)
CASES["lighting-small"] = dict(count=3,lighting={"preset":"night"},args=["--window","600x620"])
CASES["lighting-quarter"] = dict(CASES["lighting-three-biomes"], lighting={"preset":"night","resolution":25})
CASES["lighting-reduced"] = dict(count=2,hearth=False,combat="succeeded",reduced=True,victories=1,lighting={"preset":"night"},spires=(2,1,1,0))
CASES["lighting-lab-panel"] = dict(count=0,args=["--panel","settings","--steps","3.1 click menu-section-lighting"],menu_expect='page=Workshop section=lighting')
# Each control is clicked by name on the lighting page: the page's order and the rail's have both changed before.
for label, control, values in (
    ("toggle", "setting-lighting", {"enabled":False}),
    ("preset", "lighting-night", {"preset":"night"}),
    ("steady", "setting-animated-lighting", {"frozen":True}),
):
    CASES["lighting-ui-"+label] = dict(CASES["lighting-lab-panel"],seconds=6,
        args=["--panel","settings","--steps",f"3.1 click menu-section-lighting; 4.0 click {control}"], lighting_saved=values)
CASES["lighting-record"] = dict(CASES["lighting-dusk"], seconds=6.5)

CASES["hearth-settings"] = dict(count=3, args=["--window","1440x960","--panel","settings"], menu_expect="page=Workshop section=graphics")

# Every waifu of the base cast gets a chat/portrait check, and her walking sprite one in a group of five.
roster_cast = list(json.loads((REPO / "app/assets/roster.json").read_text())["characters"])
for character in roster_cast:
    CASES["roster-"+character] = dict(count=1, characters=[character], idle=True, expected=0, hearth=False,
        chat_history=2, window="chat:tH0", args=["--focus-project", "project-0", "--zoom", "1", "--terminal", "tH0"])
for start in range(0, len(roster_cast), 5):
    cast = roster_cast[start:start+5]
    CASES[f"roster-walks-{start//5}"] = dict(count=len(cast), characters=cast, same_project=True, idle=True, expected=0,
        hearth=False, args=["--window", "1600x1000", "--focus-project", "project-0", "--zoom", "0.9"])
# Small, regular and 128px waifus side by side, and a large one arriving and leaving.
CASES["roster-scale"] = dict(count=4, characters=["miso", "maurice", "nyalathotep", "azathoth"], same_project=True,
    idle=True, expected=0, hearth=False, args=["--window", "1600x1000", "--focus-project", "project-0", "--zoom", "1"])
CASES["roster-live-size"] = dict(count=1, characters=["miso", "azathoth"], same_project=True,
    idle=True, expected=0, hearth=False, record_world=True, population_cycle=[(2., 2), (9., 1)], seconds=24,
    args=["--focus-project", "project-0", "--zoom", "0.8"])
CASES["roster-waifudex"] = dict(count=0,args=["--panel","waifudex","--window","1440x960","--click-at","180,175","--press-later","p e a c h y"])
CASES["dispatch-lower-left"] = dict(count=0,target="dispatch-hall",spot="lower-left",window="panel:needs-you")
CASES["dispatch-lower-left-small"] = dict(CASES["dispatch-lower-left"],args=["--zoom","0.38"])

# Registering a sprite must update its real pointer target as well as its art.
# Exercise a small, regular and large body; use the live target, never old coordinates.
for character in ("miso", "maurice", "stonksworth", "azathoth", "thug-duo", "big-cheese"):
    base = dict(count=1, characters=[character], idle=True, expected=0, hearth=False)
    aim = ["--focus-project", "project-0", "--zoom", "1", "--pointer-companion", "tH0"]
    CASES["walk-alignment-click-"+character] = dict(base, window="chat:tH0", args=aim+["--click-at", "591,428"])
    CASES["walk-alignment-drag-"+character] = dict(base, window="windows=[]", sprite_drag=True,
        args=aim+["--drag-at", "591,428,630,460"])
CASES["walk-alignment-miso"] = dict(count=1, characters=["miso"], idle=True, expected=0, hearth=False,
    record=True, seconds=6.5, args=["--focus-project", "project-0", "--zoom", "1"])

# V2 fixed foundation, reversible layered Beacon, and the existing destinations.
for label, count in (("dormant",0),("stirring",1),("gathering",3),("resonant",6),("ascendant",15)):
    CASES["sanctuary-"+label] = dict(count=count, world_retained=True)
CASES["sanctuary-small"] = dict(CASES["sanctuary-resonant"], args=["--window","600x620"])
CASES["sanctuary-distant"] = dict(CASES["sanctuary-ascendant"], args=["--zoom","0.3"])
CASES["sanctuary-overview"] = dict(CASES["sanctuary-gathering"], hearth=False)
CASES["sanctuary-reduced"] = dict(CASES["sanctuary-ascendant"], reduced=True)
CASES["sanctuary-success"] = dict(CASES["sanctuary-gathering"], record=True, seconds=6.5)
CASES["sanctuary-grow"] = dict(CASES["sanctuary-ascendant"], idle=True, change="working", expected=15, record=True, seconds=9)
CASES["sanctuary-recede"] = dict(CASES["sanctuary-ascendant"], change="idle-all", expected=0, record=True, seconds=11)
CASES["sanctuary-hover"] = dict(count=0, hover=["workshop","workshop@padding","beacon@stem","beacon@padding"], seconds=5.5)
for target in ("tavern","quest-board","archive","workshop","hall-of-legends","library","dispatch-hall", "journal","signal-bell","reliquary","guide-plaque","waymarker","beacon"):
    CASES["sanctuary-"+target] = dict(count=3, target=target)
    # The reading slates sit close together; leave into the Beacon's empty
    # clearing rather than assuming every target has empty space on its left.
    CASES["sanctuary-"+target+"-hover"] = dict(count=3, hover=[target, "beacon@padding"])
CASES["sanctuary-library-hover"] = dict(count=3,
    hover=["library", "library@padding", "beacon@padding"], hover_expected=["library", "guide-plaque", "none"])

CASES["satellite-motes"] = dict(count=3, idle=True, same_project=True, expected=0, hearth=False,
    particles=True, particle_density=200, record=True, seconds=6,
    args=["--focus-project", "project-0", "--zoom", "1"])

CASES["satellite-cycle"] = dict(count=8, idle=True, same_project=True, expected=0, hearth=False,
    record_world=True, seconds=45, population_cycle=[(3,1),(10,8),(17,1),(19,8),(25,1)],
    args=["--focus-project","project-0","--zoom","0.8"])
CASES["satellite-disconnect"] = dict(count=2,idle=True,expected=0,hearth=False,record_world=True,seconds=9,
    disconnect_after=4,args=["--focus-project","project-0","--zoom","0.85"])
CASES["satellite-held"] = dict(count=8,same_project=True,expected=1,hearth=False,record_world=True,
    seconds=8,population_cycle=[(3,1)],combat="waiting",held_resize=True,
    args=["--focus-project","project-0","--zoom","0.8"])
CASES["satellite-reduced"] = dict(CASES["satellite-cycle"], reduced=True, record_world=False, seconds=12,
    population_cycle=[(2,5),(6,1)])
CASES["satellite-swamp"] = dict(count=3, idle=True, expected=0, hearth=False,
    biomes={"/hearth-smoke/project-0":"desert", "/hearth-smoke/project-1":"crystal_cavern", "/hearth-smoke/project-2":"poison_swamp"},
    args=["--focus-project","project-2","--zoom","1"])
for label,count in (("small",1),("medium",6),("large",20)):
    CASES["swamp-"+label]=dict(count=count,same_project=True,idle=True,expected=0,hearth=False,
        record_world=True,seconds=6,biomes={"/hearth-smoke/project-0":"poison_swamp"},
        args=["--focus-project","project-0","--zoom","0.85"])
CASES["swamp-cycle"]=dict(CASES["satellite-cycle"],biomes={"/hearth-smoke/project-0":"poison_swamp"})
CASES["swamp-waiting"]=dict(CASES["satellite-held"],biomes={"/hearth-smoke/project-0":"poison_swamp"})
CASES["swamp-reduced"]=dict(CASES["swamp-medium"],reduced=True)
CASES["swamp-combat"]=dict(CASES["swamp-small"],idle=False,expected=1,combat="working")
CASES["swamp-wide-combat"]=dict(CASES["swamp-combat"],characters=["gilgamesh"],compact_combat_cue=True)
CASES["swamp-disconnect"]=dict(CASES["satellite-disconnect"],biomes={f"/hearth-smoke/project-{i}":"poison_swamp" for i in range(2)})
IDENTITIES = ["ashen_cathedral", "dreamscape", "abyssal_seafloor", "clockwork_garden", "flesh_garden", "crypt", "volcano", "cyberpunk_city", "ancient_ruins", "desert", "crystal_cavern", "cave", "forest"]
# Ecological maturity follows requested extent; samples are cosmetic, isolated scenes.
for biome in ["poison_swamp", *IDENTITIES]:
    for label,count in [("small",1),("medium",6),("large",20)]:
        CASES[f"ecology-{biome}-{label}"] = dict(count=count,same_project=True,idle=True,expected=0,hearth=False,reduced=True,
            biomes={"/hearth-smoke/project-0":biome},lighting={"preset":"day","frozen":True},seconds=5,
            args=["--focus-project","project-0","--zoom","0.85"])
for biome in ["poison_swamp", *IDENTITIES]:
    CASES[f"flora-{biome}"] = dict(CASES[f"ecology-{biome}-large"],record_world=True,seconds=30,
        lighting={"preset":"dusk","frozen":True},args=["--focus-project","project-0","--zoom","0.85"])
CASES["flora-forest-night"] = dict(CASES["flora-forest"],lighting={"preset":"night","frozen":True})
CASES["flora-desert-zoom"] = dict(CASES["flora-desert"],args=["--focus-project","project-0","--zoom","2"])
CASES["ecology-forest-cycle"] = dict(CASES["satellite-cycle"],count=1,biomes={"/hearth-smoke/project-0":"forest"},seconds=95,
    population_cycle=[(3,20),(25,1)],record_world=True)
CASES["ecology-swamp-held"] = dict(CASES["swamp-waiting"],seconds=15)
CASES["ecology-forest-night"] = dict(CASES["ecology-forest-medium"],lighting={"preset":"night","frozen":True})
CASES["ecosystem-forest-landmark"] = dict(CASES["ecology-forest-large"],count=60,seconds=10,env={"WAIFU_ECOLOGY_SEED":"probe-3"},args=["--focus-project","project-0","--zoom","0.55"])
CASES["ecosystem-swamp-landmark"] = dict(CASES["ecology-poison_swamp-large"],count=60,seconds=10,env={"WAIFU_ECOLOGY_SEED":"probe-19"},args=["--focus-project","project-0","--zoom","0.55"])
CASES["ecosystem-large-actors"] = dict(CASES["ecology-forest-medium"],characters=["gilgamesh"],seconds=7,record_world=True)
CASES["ecosystem-night"] = dict(CASES["ecology-cave-medium"],lighting={"preset":"night","frozen":True},seconds=7)

for biome in ["poison_swamp", *IDENTITIES]:
    CASES["weather-"+biome] = dict(count=6,same_project=True,idle=True,expected=0,hearth=False,seconds=6,
        biomes={"/hearth-smoke/project-0":biome},lighting={"preset":"dusk","frozen":True},
        env={"WAIFU_TEST_WEATHER":"event"},args=["--focus-project","project-0","--zoom","1"])
# The README's pictures (docs/media/readme): base waifus only, real project names, 1400x977.
# `python3 scripts/smoke-hearth.py readme --output DIR` takes them all; readme-beacon-gif leaves frames for a GIF.
README = dict(real_projects=["moonwell", "lantern-api", "starmap", "tidepool"])
README_CAST = ["mina","miso","soleil","vera","phrongo","maurice","the-archivist","roxie","marina","mimi","rosalie","goose-medusa"]
CASES["readme-island"] = dict(CASES["weather-forest"],**README,characters=["miso","phrongo","soleil","mina","vera","maurice"],args=["--window","1400x977","--focus-project","project-0","--zoom","1"])
CASES["readme-party"] = dict(CASES["party-cards-gallery"],**README,count=3,characters=["soleil","phrongo","miso"],uber=0,args=["--panel","party","--window","1400x977"])
CASES["readme-hub"] = dict(count=12,**README,characters=README_CAST,project_count=3,
    biomes={"/hearth-smoke/project-0":"forest","/hearth-smoke/project-1":"crystal_cavern","/hearth-smoke/project-2":"volcano"},
    seconds=8,args=["--established","--window","1400x977","--zoom","0.34"])
CASES["readme-chat"] = dict(CASES["chat-relayed"],**README,readme_chat=True,args=["--terminal","tH0","--tab","chat","--window","1400x977"])
CASES["readme-beacon"] = dict(count=24,**README,characters=README_CAST,project_count=4,seconds=8,
    biomes={"/hearth-smoke/project-0":"forest","/hearth-smoke/project-1":"crystal_cavern","/hearth-smoke/project-2":"volcano","/hearth-smoke/project-3":"abyssal_seafloor"},
    args=["--established","--window","1400x977","--zoom","1"])
CASES["readme-uber"] = dict(CASES["readme-beacon"],uber=3)
CASES["readme-beacon-gif"] = dict(CASES["readme-beacon"],count=48,record_world=True,seconds=14,env={"WAIFU_WORLD_RECORD_INTERVAL":"0.1"})
CASES["readme-quests"] = dict(count=3,**README,journal="readme",args=["--panel","quests","--window","1400x977"],window="panel:quests")
CASES["core-outdated"] = dict(count=1,core_version="0.1.19",args=["--window","1400x977"])
CASES["readme-dispatch"] = dict(count=3,**README,seconds=8,pending_input=True,expected=2,characters=["soleil","mina","miso"],args=["--panel","needs-you","--press","enter","--window","1400x977"])
CASES["readme-bestiary"] = dict(CASES["bestiary-all-discovered"],**README,count=3,args=["--panel","bestiary","--window","1400x977"])
CASES["weather-small-event"] = dict(CASES["weather-forest"],count=1,weather_frequency=100,args=["--focus-project","project-0","--zoom","0.25"])
for percent in [100,150]:
    CASES[f"growth-world-{percent}"] = dict(count=6,same_project=True,idle=True,expected=0,hearth=False,record_world=True,seconds=8,island_growth=percent,args=["--focus-project","project-0","--zoom","0.8"])
CASES["growth-settings"] = dict(count=3,args=["--panel","settings","--click-at","350,140","--press-later","i s l a n d space g r o w t h"],menu_expect='query="island growth"')
CASES["growth-change"] = dict(CASES["growth-settings"],args=CASES["growth-settings"]["args"]+["--click-later","1110,244"],saved_settings={"island_growth":300})
CASES["weather-settings"] = dict(count=3,args=["--panel","settings","--click-at","350,140","--press-later","w e a t h e r"],menu_expect='query="weather"')
CASES["frequency-calm"] = dict(CASES["weather-forest"],env={},weather_frequency=0)
CASES["frequency-settings"] = dict(count=3,args=["--panel","settings","--click-at","350,140","--press-later","f r e q u e n c y"],menu_expect='query="frequency"')
CASES["settings-additive-graphics"] = dict(count=3,reduced=True,pause_unfocused=True,args=["--panel","settings","--steps","3.1 click menu-section-graphics"],menu_expect="section=graphics")
CASES["settings-additive-lighting"] = dict(count=3,reduced=True,args=["--panel","settings","--steps","3.1 click menu-section-lighting"],menu_expect="section=lighting")
CASES["settings-additive-normal"] = dict(CASES["settings-additive-graphics"],reduced=False,pause_unfocused=False)
for label, saved in [("sky cycles", {"sky_cycles":False}), ("background motion", {"static_background":True}), ("local light sources", {"lighting":{"ambient_only":True}}), ("animated lighting", {"lighting":{"frozen":True}})]:
    keys=" ".join("space" if c==" " else c for c in label)
    CASES["settings-toggle-"+label.replace(" ","-")]=dict(count=0,args=["--panel","settings","--click-at","350,140","--press-later",keys,"--click-later","330,200"],saved_settings={k:v for k,v in saved.items() if k!="lighting"},saved_lighting=saved.get("lighting",{}))
CASES["reseed-settings"] = dict(count=3,args=["--panel","settings","--steps","3.1 click menu-section-projects"],menu_expect='section=projects')
CASES["frequency-change"] = dict(CASES["frequency-settings"],args=CASES["frequency-settings"]["args"]+["--click-later","1110,244"],saved_settings={"weather_frequency":100})
CASES["sky-visitors-off"] = dict(count=0,args=["--panel","settings","--click-at","350,140","--press-later","s k y space v i s i t o r s","--click-later","332,250"],saved_settings={"sky_visits_per_hour":0})
CASES["sky-visitors-shoal"] = dict(count=0,weather=False,env={"WAIFU_TEST_VISITOR":"shoal"},args=["--window","1400x940","--zoom","0.67"])
for biome in ["poison_swamp", *IDENTITIES]:
    # Spread the party over clearings like a large debug island. Check both wings of the cliff.
    CASES["underside-"+biome] = dict(CASES[f"ecology-{biome}-large"], count=32, worktrees_per_project=6, weather=False,
        reduced=False, record_world=biome in ("forest","cyberpunk_city"), seconds=6,
        args=["--established","--window","1480x960","--focus-project","project-0","--zoom","0.45"])
CASES["sky-duration-change"] = dict(count=0,args=["--panel","settings","--click-at","350,140","--press-later","s k y space c y c l e space d u r a t i o n","--click-later","1110,244"],saved_settings={"sky_cycle_minutes":58})
CASES["weather-duration-change"] = dict(count=0,args=["--panel","settings","--click-at","350,140","--press-later","w e a t h e r space c y c l e space d u r a t i o n","--click-later","1110,244"],saved_settings={"weather_cycle_minutes":58})
CASES["reseed-click"] = dict(CASES["reseed-settings"],seconds=7,args=["--panel","settings","--steps","3.1 click menu-section-projects; 4.0 click reseed-*project-0"])
for biome in ["forest","crystal_cavern"]:
    CASES["lifecycle-"+biome]=dict(count=3,idle=True,expected=0,same_project=True,hearth=False,record_world=True,seconds=34,
        population_cycle=[(10,0),(14,3),(22,0)],env={"WAIFU_WORLD_RECORD_INTERVAL":"0.5"},
        biomes={"/hearth-smoke/project-0":biome},args=["--focus-project","project-0","--zoom","0.85"])
CASES["lifecycle-reduced"]=dict(CASES["lifecycle-forest"],reduced=True)
CASES["lifecycle-off"]=dict(CASES["lifecycle-forest"],lifecycle_effects=False)
CASES["lifecycle-growth"]=dict(CASES["lifecycle-forest"],count=1,seconds=95,population_cycle=[(2,20),(35,1)])
CASES["materialization-landmark"]=dict(count=60,same_project=True,idle=True,expected=0,hearth=False,record_world=True,seconds=110,
    population_cycle=[(13,1)],env={"WAIFU_ECOLOGY_SEED":"probe-3","WAIFU_WORLD_RECORD_INTERVAL":"0.7"},
    biomes={"/hearth-smoke/project-0":"forest"},args=["--focus-project","project-0","--zoom","0.55"])
CASES["weather-off"] = dict(CASES["weather-forest"],weather=False)
CASES["weather-reduced"] = dict(CASES["weather-forest"], reduced=True)
CASES["weather-veil"] = dict(CASES["weather-forest"],env={"WAIFU_TEST_WEATHER":"veil"})
CASES["weather-calm"] = dict(CASES["weather-forest"],env={"WAIFU_TEST_WEATHER":"calm"})
CASES["weather-many"] = dict(count=20,idle=True,expected=0,hearth=False,seconds=8,env={"WAIFU_TEST_WEATHER":"event"},args=["--window","1600x1000","--zoom","0.35"])

for phase,seconds in [("clear",0),("gathering",25),("shadow",38),("clearing",64)]:
    CASES["sky-"+phase] = dict(count=4,idle=True,expected=0,record_world=True,seconds=6,
        env={"WAIFU_TEST_SKY":str(seconds),"WAIFU_TEST_WEATHER":"event"},args=["--window","1600x1000","--zoom","0.55"])
for hour in [0,7,12,19]:
    CASES[f"clock-{hour}"]=dict(CASES["sky-clear"], lighting={"system_clock":True},
        env={"WAIFU_TEST_CLOCK_HOUR":str(hour)},clock_hour=hour)
CASES["clock-settings"]=dict(count=0,args=["--panel","settings","--click-at","350,140","--press-later","s y s t e m space c l o c k"],menu_expect='query="system clock"')
CASES["clock-toggle"]=dict(CASES["clock-settings"],args=CASES["clock-settings"]["args"]+["--click-later","330,250"],saved_lighting={"system_clock":True})
CASES["clock-manual"]=dict(CASES["clock-settings"],lighting={"system_clock":True},args=CASES["clock-settings"]["args"]+["--click-later","570,325"],saved_lighting={"system_clock":False,"preset":"night"})
CASES["sky-night"] = dict(CASES["sky-shadow"],lighting={"preset":"night","frozen":True})
CASES["sky-off"] = dict(CASES["sky-shadow"],sky_cycles=False)
CASES["sky-reduced"] = dict(CASES["sky-shadow"],reduced=True,env={"WAIFU_TEST_WEATHER":"event"})
CASES["sky-motion"] = dict(CASES["sky-shadow"],env={"WAIFU_TEST_WEATHER":"event"},sky_cycle_minutes=3,seconds=12)
for event in ["moon", "silver", "aurora"]:
    CASES["sky-event-"+event] = dict(CASES["sky-clearing"], lighting={"preset":"night","frozen":True},
        env={"WAIFU_TEST_SKY":"52","WAIFU_TEST_SKY_EVENT":event+":52","WAIFU_TEST_WEATHER":"event"})
CASES["sky-event-off"] = dict(CASES["sky-event-moon"],sky_cycles=False)
CASES["sky-event-no-scenery"] = dict(CASES["sky-event-moon"],background_depth=False)
CASES["sky-event-reduced"] = dict(CASES["sky-event-aurora"],reduced=True)
for seconds in [12,48,70]:
    CASES[f"sky-depth-{seconds}"]=dict(CASES["sky-clearing"],env={"WAIFU_TEST_SKY":str(seconds)})
CASES["weather-many"].update(record_world=True, project_count=20, count=60, seconds=10)

for biome in IDENTITIES:
    settings={"/hearth-smoke/project-0":biome}
    CASES["identity-"+biome]=dict(CASES["swamp-medium"],record_world=False,biomes=settings)
    CASES["identity-"+biome+"-cycle"]=dict(CASES["satellite-cycle"],biomes=settings)
    CASES["identity-"+biome+"-combat"]=dict(CASES["swamp-combat"],biomes=settings)
CASES["identity-volcano-waiting"] = dict(CASES["satellite-held"],biomes={"/hearth-smoke/project-0":"volcano"})
CASES["identity-volcano-reduced"] = dict(CASES["identity-volcano"],reduced=True,record_world=True)
CASES["identity-volcano-crowded"] = dict(CASES["identity-volcano-combat"],count=20,expected=20,ambient=True,particles=True)
CASES["identity-archipelago"]=dict(count=18,combat="working",hearth=False,ambient=True,particles=True,particle_density=200,
    biomes={"/hearth-smoke/project-0":"desert","/hearth-smoke/project-1":"volcano","/hearth-smoke/project-2":"clockwork_garden"},
    record_world=True,seconds=8,args=["--window","1600x1000","--zoom","0.35"])
CASES["identity-archipelago-reduced"]=dict(CASES["identity-archipelago"],reduced=True)
for axis in ("x","y"):
    CASES["identity-archipelago-pan-"+axis]=dict(CASES["identity-archipelago"],
        args=["--window","1600x1000","--zoom","0.6","--pan-demo",axis])
CASES["identity-disconnect"]=dict(CASES["satellite-disconnect"],
    biomes={"/hearth-smoke/project-0":"volcano","/hearth-smoke/project-1":"dreamscape"})
for zoom in ("0.65","1.25"):
    CASES["swamp-drag-"+zoom]=dict(CASES["swamp-small"],window="windows=[]",characters=["miso"],
        args=["--focus-project","project-0","--zoom",zoom,"--pointer-companion","tH0","--drag-at","591,428,850,310"])
for character in ("miso","maurice","stonksworth"):
    for zoom in ("0.65","1.25"):
        aim=["--focus-project","project-0","--zoom",zoom,"--pointer-companion","tH0"]
        CASES[f"satellite-click-{character}-{zoom}"]=dict(count=1,characters=[character],idle=True,expected=0,
            hearth=False,window="chat:tH0",args=aim+["--click-at","591,428"])


for name,count,idle,reduced in [("zero",3,True,False),("low",1,False,False),("high",12,False,False),("reduced",12,False,True)]:
    CASES["flow-"+name]=dict(count=count,idle=idle,reduced=reduced,expected=0 if idle else count,hearth=False,record_world=True,seconds=14,lighting={"preset":"dusk","frozen":True},env={"WAIFU_WORLD_RECORD_INTERVAL":"0.4"},args=["--zoom","0.38"])
CASES["flow-twenty"]=dict(CASES["flow-high"],count=20,project_count=20,expected=20,args=["--zoom","0.18"],seconds=20)
CASES["flow-stop"]=dict(CASES["flow-high"],change="idle-all",change_after=8,expected=0,seconds=16)
CASES["flow-remove"]=dict(CASES["flow-high"],change="removed",change_after=6,expected=0,seconds=12)
CASES["flow-disconnect"]=dict(CASES["flow-high"],disconnect_after=6,expected=12,seconds=12)
CASES["flow-off"]=dict(CASES["flow-high"],resonance_flow=False)

# Pillar stages are seeded through the same persisted state used by normal reloads.
for biome in [*IDENTITIES, "poison_swamp"]:
    for stage in range(3):
        CASES[f"pillar-{biome}-{stage}"] = dict(count=1, idle=True, expected=0, same_project=True,
            hearth=False, record_world=True, seconds=4, pillar_stage=stage, pillar_expected=stage,
            biomes={"/hearth-smoke/project-0":biome}, weather=False,
            lighting={"preset":"dusk","frozen":True},
            args=["--established","--focus-project","project-0","--zoom","2"])
CASES["pillar-native"] = dict(CASES["pillar-forest-2"],args=["--established","--focus-project","project-0","--zoom","1"])
CASES["pillar-growth"] = dict(count=4, same_project=True, hearth=False, record_world=True, seconds=23,
    pillar_expected=2, biomes={"/hearth-smoke/project-0":"forest"}, weather=False,
    lighting={"preset":"dusk","frozen":True}, args=["--focus-project","project-0","--zoom","2"])
CASES["pillar-reduced"] = dict(CASES["pillar-growth"], reduced=True)
CASES["pillar-contraction"] = dict(CASES["pillar-forest-2"],seconds=30,pillar_expected=0)
CASES["pillar-moderate"] = dict(CASES["pillar-growth"],count=2,seconds=25,pillar_expected=1)
CASES["pillar-disconnect"] = dict(CASES["pillar-growth"],disconnect_after=11,seconds=38,pillar_expected=0)
CASES["pillar-many"] = dict(CASES["pillar-growth"],count=32,project_count=8,same_project=False,
    pillar_expected=None,args=["--window","1600x1000","--zoom","0.18"])
for preset in ("day","night"):
    CASES["pillar-"+preset] = dict(CASES["pillar-forest-2"],lighting={"preset":preset,"frozen":True})

CASES["chat-width-wide"] = dict(count=1,chat_history=12,chat_expect="width=1768",args=["--terminal","tH0","--tab","chat","--window","1800x900"])
CASES["chat-width-small"] = dict(count=1,chat_history=12,chat_expect="width=568",args=["--terminal","tH0","--tab","chat","--window","600x620"])

CASES["shortcut-terminal"] = dict(count=0,plain_terminal=True,seconds=6,args=["--press","cmd-t","--press-later","p w d enter"])
# Tab reaches the shell (for its completion) instead of moving the focus out of the terminal.
CASES["shortcut-terminal-tab"] = dict(CASES["shortcut-terminal"],args=["--press","cmd-t","--press-later","p tab enter"],stdout_expect=["Shell completed with tab"])
# A waifu from a pack (docs/PACKS.md) walks on her island and has her face and name in her chat.
CASES["pack-waifu"] = dict(count=1, characters=["pack-waifu"], pack=True, idle=True, expected=0, hearth=False, chat_history=2,
    window="chat:tH0", args=["--focus-project", "project-0", "--zoom", "1.4", "--terminal", "tH0"])
CASES["pack-waifu-walk"] = dict(count=1, characters=["pack-waifu"], pack=True, same_project=True, idle=True, expected=0, hearth=False,
    args=["--window", "1600x1000", "--focus-project", "project-0", "--zoom", "2"])
# A waifu dismissed outside the app (her terminal goes from the core) takes her open chat with her;
# one whose state only changes keeps it.
CASES["chat-dismissed-outside"] = dict(count=2, change="removed", change_after=3, expected=0, seconds=6,
    args=["--terminal","tH0","--tab","chat"], stdout_expect=['tabs=["hub"]'])
CASES["chat-kept-on-change"] = dict(CASES["chat-dismissed-outside"], change="working", expected=2,
    stdout_expect=['tabs=["hub", "tH0"]'])
CASES["shortcut-close-terminal"] = dict(count=0,plain_terminal=True,shell_closed=True,seconds=6,args=["--press","cmd-t","--press-later","cmd-w"])
CASES["shortcut-close-hub"] = dict(count=0,args=["--press","cmd-w"])
_character_pin = {"stonksworth":{"harness":"codex","model":"test-model","efforts":{"test-model":"medium"}}}
for suffix, overrides, harnesses in [("default",{},{}),("pinned",_character_pin,{}),("disabled",_character_pin,{"codex":{"enabled":False}})]:
    CASES["character-"+suffix] = dict(count=3,harness_catalog=True,character_harnesses=overrides,harnesses=harnesses,
        args=["--panel","settings","--click-at","350,140","--press-later","s t o n k s w o r t h"],menu_expect='query="stonksworth"')
CASES["character-small"] = dict(CASES["character-disabled"],args=["--panel","settings","--window","600x620","--click-at","350,140","--press-later","s t o n k s w o r t h"])
# Scroll the roster into view below the harness cards before targeting a character.
_character_args = ["--panel","settings","--scroll-at","800,510,-285","--steps"]
CASES["character-select"] = dict(count=3,harness_catalog=True,seconds=7,args=_character_args+["3.1 click menu-section-companions; 3.9 click select:Amor*harness; 4.6 press down down enter"],saved_settings={"character_harnesses":{"amor":{"harness":"codex","model":"","efforts":{}}}})
CASES["character-reset"] = dict(count=3,harness_catalog=True,character_harnesses={"amor":{"harness":"codex","model":"test-model","efforts":{"test-model":"medium"}}},seconds=7,args=_character_args+["3.1 click menu-section-companions; 3.9 click select:Amor*harness; 4.6 press up up enter"],saved_settings={"character_harnesses":{}})
CASES["character-model"] = dict(count=3,harness_catalog=True,character_harnesses={"amor":{"harness":"codex","model":"","efforts":{}}},seconds=7,args=_character_args+["3.1 click menu-section-companions; 3.9 click select:Amor*model; 4.6 press down enter"],saved_settings={"character_harnesses":{"amor":{"harness":"codex","model":"test-model","efforts":{"test-model":""}}}})
CASES["character-effort"] = dict(count=3,harness_catalog=True,character_harnesses={"amor":{"harness":"codex","model":"test-model","efforts":{}}},seconds=7,args=_character_args+["3.1 click menu-section-companions; 3.9 click select:Amor*effort; 4.6 press down down enter"],saved_settings={"character_harnesses":{"amor":{"harness":"codex","model":"test-model","efforts":{"test-model":"medium"}}}})
# Typing into a selector narrows its list: Enter takes the one that matches, not the first.
CASES["character-antigravity"] = dict(count=3,harness_catalog=True,seconds=7,args=_character_args+["3.1 click menu-section-companions; 3.9 click select:Amor*harness; 4.6 press a n t i; 5.2 press enter"],saved_settings={"character_harnesses":{"amor":{"harness":"antigravity","model":"","efforts":{}}}})
CASES["character-select-search"] = dict(count=3,harness_catalog=True,seconds=7,args=_character_args+["3.1 click menu-section-companions; 3.9 click select:Amor*harness; 4.6 press o p e n; 5.2 press enter"],saved_settings={"character_harnesses":{"amor":{"harness":"opencode","model":"","efforts":{}}}})

CASES["roster-toggle"] = dict(count=3,args=["--panel","settings","--click-at","350,140","--press-later","r o s t e r","--click-later","330,266"],saved_settings={"disabled_characters":["amor"]})
CASES["roster-settings"] = dict(count=3,args=["--panel","settings","--click-at","350,140","--press-later","r o s t e r"],menu_expect='query="roster"')
# Waifus a restart stopped are offered for resuming; nothing restarts until the user says so.
CASES["stranded-offer"] = dict(count=2, stranded=2, seconds=5)
CASES["stranded-dismiss-ask"] = dict(count=2, stranded=2, seconds=5, args=["--steps", "3.1 click stranded-dismiss"])
CASES["stranded-dismiss-locked"] = dict(count=2, stranded=2, stranded_locked=True, seconds=5, args=["--steps", "3.1 click stranded-dismiss"])
CASES["plain-terminal"] = dict(count=0,plain_terminal=True,seconds=6,args=["--click-at","98,20","--press-later","p w d enter"])

# With `real_projects=[names]`, project-N is a real Git repository named names[N] (run() fills this),
# so islands, pills and panels show real names and branches instead of "gone · project-0".
PROJECT_MAP = {}
README_CHAT = {
    "you": "Can you look at the pagination on the search page? The second page repeats results for me.",
    "say": "Fixed. The next page now starts after the last result shown instead of at a page number, so page two picks up where page one ends.\n"
           "I added a test with 45 results over three pages and ran the search suite: all green.\n"
           "Next I'll check that keyboard focus lands on the first new result.",
}
README_QUESTS = [
    ("Cache tile lookups during pans", "Profiling shows the map recomputing tile bounds every frame while panning. Cache them per zoom level and drop the cache on resize."),
    ("Retry webhook deliveries with backoff", "Failed deliveries are dropped after one attempt. Queue them with exponential backoff and surface permanent failures in the admin view."),
    ("Write a migration for the new user flags", "The settings screen reads two flags the schema does not have yet. Add the columns with safe defaults and a rollback."),
    ("Keyboard navigation for the search results", "Arrow keys should move through results and Enter should open one. Keep focus visible and return it after closing a result."),
    ("Flaky upload test on CI", "The large-file upload test times out about once in ten runs. Find the race or give the fixture a deterministic clock."),
    ("Document the release checklist", "Releases depend on steps only one person remembers. Write them down next to the scripts they run."),
    ("Dark mode contrast in the settings page", "Secondary labels fall below 4.5:1 in dark mode. Adjust the tokens rather than the individual labels."),
]


def P(path):
    for fake, real in PROJECT_MAP.items():
        if path == fake or path.startswith(fake + "/"):
            return real + path[len(fake):]
    return path


def terminal(i, idle=False, same_project=False, characters=None, project_count=3):
    cast = characters or ["mina", "miso", "soleil", "boggi", "phrongo"]
    character = cast[i % len(cast)]
    project = P(f"/hearth-smoke/project-{0 if same_project else i % project_count}")
    return {"address": f"tH{i}", "state": "live", "created_ms": i, "cwd": project,
            "status": {"state": "idle" if idle else "working", "app": "codex"},
            "labels": {"companion.character": character, "companion.spawn": "hearth-smoke",
                       "companion.agent": "codex", "companion.project": project,
                       "companion.worktree": project}}


def stranded(i, spec=None):
    """A waifu the Mac's restart stopped, still labelled as her, with her spawn record (written in run_case).
    With `stranded_locked=True` the first one is locked."""
    t = terminal(100 + i, idle=True)
    t.update(address=f"tS{i}", state="finished", reason="stopped_by_restart", status=None)
    t["labels"].update({"companion.character": ["amor", "boggi", "mina"][i % 3], "companion.spawn": f"stranded-{i}"})
    if i == 0 and spec and spec.get("stranded_locked"):
        t["labels"]["companion.locked"] = "1"
    return t


def lineage(t, i, spec):
    """With `children=N`, the N terminals after tH0 were spawned by it. With `locked=True`, tH0 is locked."""
    if tree := i % spec.get("worktrees_per_project", 1):
        t["cwd"] = t["labels"]["companion.worktree"] = t["labels"]["companion.project"] + f"/worktree-{tree}"
    if spec.get("chat_failure") and t["address"] == "tH0":
        t["status"]["state"] = "error"
    if spec.get("chat_app_root"):
        t["cwd"] = spec["chat_app_root"]
    if spec.get("routine_form_project"):
        t["cwd"] = spec["routine_form_project"]
        t["labels"]["companion.project"] = spec["routine_form_project"]
        t["labels"]["companion.worktree"] = spec["routine_form_project"]
    if 0 < i <= spec.get("children", 0):
        t["labels"]["companion.parent"] = "tH0:hearth-smoke"
    if i == 0 and spec.get("locked"):
        t["labels"]["companion.locked"] = "1"
    return t


def serve(listener, spec, errors):
    try:
        conn, _ = listener.accept()
        with conn:
            line = bytearray()
            while not line.endswith(b"\n"):
                chunk = conn.recv(1)
                if not chunk:
                    return
                line.extend(chunk)
            hello = json.loads(line)
            conn.sendall((json.dumps({"jsonrpc": "2.0", "id": hello["id"], "result": {
                "generation": 1, "version": spec.get("core_version", "0.1.23-hearth-smoke"), "framed": True,
                "methods": [], "features": ["framed", "events"], "core": {}}})+"\n").encode())

            def frame(channel, value):
                data = json.dumps(value).encode() + (b"\n" if channel else b"")
                conn.sendall(struct.pack("<IBI", channel, 0, len(data)) + data)

            pending = bytearray()
            subscribed = None
            changed = False
            seq = 1
            shell = None
            live_count=spec["count"]
            cycle=iter(spec.get("population_cycle",[]))
            next_population=next(cycle,None)
            while True:
                if select.select([conn], [], [], 0.1)[0]:
                    data = conn.recv(65536)
                    if not data:
                        return
                    pending.extend(data)
                while len(pending) >= 9:
                    channel, kind, length = struct.unpack("<IBI", pending[:9])
                    if len(pending) < 9 + length:
                        break
                    data = bytes(pending[9:9+length])
                    del pending[:9+length]
                    if spec.get("plain_terminal") and channel == 2 and kind == 0:
                        if b"\t" in data:
                            reply=b"\r\nShell completed with tab"
                            conn.sendall(struct.pack("<IBI",2,0,len(reply))+reply)
                        if b"\r" in data:
                            reply=b"\r\nShell received keyboard input\r\n$ "
                            conn.sendall(struct.pack("<IBI",2,0,len(reply))+reply)
                    if channel or kind:
                        continue
                    msg = json.loads(data)
                    if (spec.get("palette") or spec.get("pending_input")) and msg["method"] in ("terminal.send", "terminal.interrupt", "terminal.keys"):
                        errors.append("Navigation leaked input to companion: " + msg["method"])
                    if msg["method"] == "events.subscribe":
                        if spec.get("snapshot_delay"):
                            time.sleep(spec["snapshot_delay"])
                        frame(0, {"jsonrpc": "2.0", "id": msg["id"], "result": {
                            "seq": seq, "channel": 1,
                            "terminals": [lineage(terminal(i, spec.get("idle", False), spec.get("same_project",False), spec.get("characters"), spec.get("project_count",3)), i, spec) for i in range(spec["count"])]
                                         + [stranded(i, spec) for i in range(spec.get("stranded", 0))]}})
                        subscribed = time.monotonic()
                    elif spec.get("inventory_broadcast") and msg["method"] == "terminal.send":
                        params = msg["params"]
                        assert "waifu inventory list" in params["text"] and "relevant" in params["text"], params
                        spec.setdefault("inventory_sent", []).append(params["terminal"])
                        if spec["inventory_broadcast"] == "partial" and params["terminal"] == "tH1":
                            frame(0, {"jsonrpc":"2.0", "id":msg["id"], "error":{"code":-32000,"message":"blocked fixture"}})
                        else:
                            frame(0, {"jsonrpc":"2.0", "id":msg["id"], "result":{}})
                    elif spec.get("plain_terminal") and msg["method"] == "terminal.run":
                        params = msg["params"]
                        home = Path.home(); expected = home/"Developer" if (home/"Developer").is_dir() else home
                        assert params["cwd"] == str(expected), params
                        assert params["no_parent"] and params["no_notify"] and params["wait"] is False, params
                        assert not params.get("argv") and not params.get("line") and not params.get("labels"), params
                        shell = dict(address="tShell",cwd=str(expected),created_ms=42,state="live",cols=80,rows=24,labels={})
                        frame(0,{"jsonrpc":"2.0","id":msg["id"],"result":shell})
                    elif spec.get("accept_send") and msg["method"] == "terminal.send":
                        if "expected_sends" in spec or "paste_text" in spec:
                            spec.setdefault("sent_texts", []).append(msg["params"]["text"])
                        # The prompt is taken and nothing answers: the chat waits for a reply.
                        frame(0,{"jsonrpc":"2.0","id":msg["id"],"result":{}})
                    elif spec.get("plain_terminal") and msg["method"] == "terminal.attach":
                        assert shell and msg["params"]["terminal"] == "tShell"
                        assert msg["params"]["observe"] is False
                        frame(0,{"jsonrpc":"2.0","id":msg["id"],"result":{"terminal":shell,"channel":2,"resize_notifications":True,"automatic_input":True}})
                        data=b"Plain shell ready\r\n$ "
                        conn.sendall(struct.pack("<IBI",2,0,len(data))+data)
                    else:
                        frame(0, {"jsonrpc": "2.0", "id": msg["id"], "error": {
                            "code": -32601, "message": "Read-only Hearth fixture"}})
                if subscribed and spec.get("disconnect_after") and time.monotonic()-subscribed > spec["disconnect_after"]:
                    return
                if subscribed and next_population and time.monotonic()-subscribed > next_population[0]:
                    count=next_population[1]
                    for i in range(min(live_count,count),max(live_count,count)):
                        seq+=1
                        kind="created" if count>live_count else "removed"
                        data=terminal(i,spec.get("idle",False),spec.get("same_project",False),spec.get("characters"), spec.get("project_count",3)) if kind=="created" else {}
                        frame(1,{"jsonrpc":"2.0","method":"event","params":{"seq":seq,"type":kind,"terminal":f"tH{i}","data":data}})
                    live_count=count
                    next_population=next(cycle,None)
                if subscribed and spec.get("change") == "arrive" and not changed and time.monotonic()-subscribed > spec.get("change_after",3.0):
                    # A new waifu's terminal shows up, as after `companion-add`.
                    changed = True
                    seq += 1
                    frame(1, {"jsonrpc": "2.0", "method": "event", "params": {
                        "seq": seq, "type": "created", "terminal": f"tH{spec['count']}", "data": terminal(spec["count"])}})
                if subscribed and spec.get("change") and spec["change"] != "arrive" and not changed and time.monotonic()-subscribed > spec.get("change_after",3.0):
                    changed = True
                    for i in range(0 if spec["change"] in ("removed", "replaced", "idle-all", "working") else 1, spec["count"]):
                        seq += 1
                        kind = "removed" if spec["change"] == "removed" else "status"
                        data = {} if kind == "removed" else {"status": {"state": "idle", "app": "codex"}, "records": {}, "reported": True}
                        if spec["change"] == "working":
                            data["status"]["state"] = "working"
                        if spec["change"] == "replaced":
                            kind, data = "restarted", terminal(i)
                            data["labels"].update({"companion.spawn":"hearth-replacement", "companion.character":"boggi"})
                        frame(1, {"jsonrpc": "2.0", "method": "event", "params": {
                            "seq": seq, "type": kind, "terminal": f"tH{i}", "data": data}})
    except (BrokenPipeError, ConnectionResetError):
        pass
    except Exception as error:
        errors.append(str(error))


# Paired captures use a frozen clock/camera; drift runs at real time, not preview speed.
for preset in ("day", "night"):
    base = dict(count=0, reduced=True, lighting={"preset":preset,"frozen":True}, seconds=5)
    for mode in ("before", "depth", "combined"):
        CASES[f"background-{preset}-{mode}"] = dict(base, background_depth=mode != "before", atmospheric_veils=mode == "combined")
for mode, count, reduced, extra in [
    ("single",1,False,[]),("multi",3,False,[]),("crowded",18,False,["--zoom","0.4"]),
    ("reduced",3,True,[]),("small",1,False,["--window","600x620"]),
    ("collapsed",1,False,["--menu-toggle-at","2"]),("offscreen",1,False,["--hearth"]),
    ("cycle",3,False,["--click-at","120,735","--click-later","120,735"]),
]:
    CASES["uber-"+mode]=dict(count=count,uber=count,reduced=reduced,idle=True,expected=0,hearth=False,record_world=True,seconds=6,
        args=["--focus-project","project-0","--zoom","1"]+extra)
CASES["uber-release"]=dict(count=1,idle=True,expected=0,hearth=False,record_world=True,seconds=11,args=["--focus-project","project-0","--zoom","1","--terminal","tH0","--uber-demo"])

CASES["uber-offscreen"]=dict(CASES["uber-single"],args=["--hearth","--zoom","1"])
CASES["uber-keyboard"]=dict(CASES["uber-multi"],args=["--focus-project","project-0","--zoom","1","--click-at","120,735","--press-later","space"])
CASES["uber-pan"]=dict(CASES["uber-single"],args=["--focus-project","project-0","--zoom","1","--pan-demo","x"])
CASES["uber-remove-one"]=dict(CASES["uber-multi"],population_cycle=[(3,1)],uber_expected=1)
CASES["uber-disconnected"]=dict(CASES["uber-single"],disconnect_after=3)
CASES["uber-long-name"]=dict(CASES["uber-small"],characters=["mythical-tiger-chicken"])
CASES["uber-cthuga"]=dict(CASES["uber-single"],characters=["cthuga"])
CASES["uber-tiny"]=dict(CASES["uber-small"],args=["--focus-project","project-0","--zoom","0.7","--window","430x620"])
CASES["uber-reentry"]=dict(CASES["uber-single"],seconds=7,args=["--focus-project","project-0","--zoom","1","--terminal","tH0","--uber-toggle-at","2,2.7"])
for power in ["pending","unavailable"]:
    CASES["uber-"+power]=dict(CASES["uber-single"],env={"WAIFU_UBER_POWER":power})

CASES["background-overlap"] = dict(CASES["background-day-combined"], count=3, record_world=True, seconds=6, hearth=False, args=["--focus-project","project-0","--zoom","1"])
CASES["background-crowded"] = dict(CASES["background-day-combined"], count=18, hearth=False, args=["--zoom","0.18"])
CASES["background-largest"] = dict(CASES["background-day-combined"], count=20, same_project=True, hearth=False, args=["--focus-project","project-0","--zoom","0.6"])
CASES["background-narrow"] = dict(CASES["background-day-combined"], count=3, args=["--window","600x620"])
CASES["background-wide"] = dict(CASES["background-day-combined"], count=3, args=["--window","1800x700","--zoom","0.35"])
CASES["background-frozen"] = dict(CASES["background-day-combined"], record_world=True, seconds=6)
CASES["background-static"] = dict(CASES["background-frozen"], reduced=False, static_background=True)
for axis in ("x", "y", "zoom"):
    CASES["background-pan-"+axis] = dict(CASES["background-day-combined"], reduced=False, record_world=True, seconds=6, args=["--pan-demo",axis])
CASES["background-drift"] = dict(CASES["background-day-combined"], reduced=False, record_world=True, seconds=265, env={"WAIFU_WORLD_RECORD_INTERVAL":"1"})

# Every panel scrolls when its content outgrows a small window: each pair is shot as it opens and after one
# wheel turn over its middle. `scroll-audit` compares the two shots; identical ones mean nothing moved.
SCROLL_AUDIT = dict(count=12, journal="mixed", hall=101, inventory_count=60, memories=True, progress_all=True,
    routines=[dict(name=f"Routine {i}", text="Check CI on main", **{"in": 60 + i}) for i in range(14)])
for _panel in ["bestiary","waifudex","party","quests","leaderboard","key-items","memories","quest-board","needs-you",
               "library","settings","routines","machine","projects","broadcast","beacon"]:
    _args = ["--panel", _panel, "--panel-tall", "--window", "900x620"]
    CASES[f"scroll-audit-{_panel}-still"] = dict(SCROLL_AUDIT, args=_args, window=f"panel:{_panel}")
    CASES[f"scroll-audit-{_panel}-moved"] = dict(SCROLL_AUDIT, args=_args + ["--scroll-at", "450,380,-500"], window=f"panel:{_panel}")
# Where the middle of the window has nothing to scroll: the list or table itself, and the wide Bestiary.
for _name, _panel, _extra, _at, _window in [
        ("machine-rows", "machine", {}, "450,470", "900x620"),
        ("memories-list", "memories", {}, "130,450", "900x620"),
        ("key-items-list", "key-items", {}, "160,330", "900x620"),
        ("bestiary-wide", "bestiary", {}, "700,600", "1440x977")]:
    _args = ["--panel", _panel, "--panel-tall", "--window", _window]
    CASES[f"scroll-audit-{_name}-still"] = dict(SCROLL_AUDIT, **_extra, args=_args, window=f"panel:{_panel}")
    CASES[f"scroll-audit-{_name}-moved"] = dict(SCROLL_AUDIT, **_extra, args=_args + ["--scroll-at", f"{_at},-500"], window=f"panel:{_panel}")

for biome in ("forest","desert","crystal_cavern","cave","ancient_ruins","poison_swamp","volcano","crypt","cyberpunk_city","ashen_cathedral","dreamscape","abyssal_seafloor","clockwork_garden","flesh_garden"):
    for preset in ("day","dusk","night"):
        for enabled in (False,True):
            CASES[f"idle-{biome}-{preset}-{'on' if enabled else 'off'}"] = dict(count=1,idle=True,expected=0,reduced=True,hearth=False,idle_illumination=enabled,biomes={"/hearth-smoke/project-0":biome},lighting={"preset":preset,"frozen":True},seconds=4,args=["--focus-project","project-0","--zoom","1.5"])
for preset in ("day","dusk","night"):
    for enabled in (False,True):
        CASES[f"idle-hearth-{preset}-{'on' if enabled else 'off'}"] = dict(count=0,reduced=True,idle_illumination=enabled,lighting={"preset":preset,"frozen":True},seconds=4)
for mode in ("emission","spill","base","ambient"):
    CASES["idle-hearth-"+mode]=dict(CASES["idle-hearth-night-on"],env={"WAIFU_LIGHTING_PASS":mode})

def run(name, spec, output, binary=None):
    with tempfile.TemporaryDirectory(prefix="hearth-smoke-", dir="/tmp") as temporary:
        root = Path(temporary)
        home = root / "home"
        home.mkdir()
        PROJECT_MAP.clear()
        for i, project_name in enumerate(spec.get("real_projects", [])):
            project = root / "projects" / project_name
            project.mkdir(parents=True)
            git_env = dict(os.environ, GIT_AUTHOR_NAME="smoke", GIT_AUTHOR_EMAIL="smoke@example.invalid",
                           GIT_COMMITTER_NAME="smoke", GIT_COMMITTER_EMAIL="smoke@example.invalid")
            subprocess.run(["git", "init", "-q", "-b", "main"], cwd=project, check=True)
            subprocess.run(["git", "commit", "-q", "--allow-empty", "-m", "start"], cwd=project, check=True, env=git_env)
            PROJECT_MAP[f"/hearth-smoke/project-{i}"] = str(project)
        if PROJECT_MAP:
            names = {f"project-{i}": n for i, n in enumerate(spec["real_projects"])}
            spec = dict(spec, args=[names.get(a, a) for a in spec.get("args", [])],
                        biomes={P(k): v for k, v in spec.get("biomes", {"/hearth-smoke/project-0": "desert", "/hearth-smoke/project-1": "crystal_cavern"}).items()})
        if "paste_text" in spec:
            paste = root / "paste.txt"
            paste.write_bytes(spec["paste_text"].encode())
            spec = dict(spec, args=spec.get("args", [])+["--paste-file", str(paste)])
            if spec.get("paste_save_error"):
                (home / "attachments").write_text("not a directory")
        if spec.get("routine_form_expect"):
            project = root / "project-0"
            project.mkdir()
            spec = dict(spec, routine_form_project=str(project))
        if spec.get("chat_app"):
            (root / "dist" / "Example Studio.app").mkdir(parents=True)
            spec = dict(spec, chat_app_root=str(root))
        (root / "state").mkdir()
        if spec.get("stranded"):
            (root / "state" / "spawns").mkdir()
            for i in range(spec["stranded"]):
                t = stranded(i)
                (root / "state" / "spawns" / f"{t['address']}.json").write_text(json.dumps(dict(
                    terminal=t["address"], character=t["labels"]["companion.character"], agent="codex",
                    spawn=t["labels"]["companion.spawn"], cwd=t["cwd"], ts=1)))
        if spec.get("fake_add"):
            # `companion-add`: says which terminal the new waifu has (the fake core shows her a little later).
            helper = home / "helpers/companion-add"
            helper.parent.mkdir(exist_ok=True)
            helper.write_text("#!/bin/sh\necho '" + json.dumps({"terminal": f"tH{spec['count']}", "character": "phrongo", "warnings": []}) + "'\n")
            helper.chmod(0o700)
        if spec.get("fake_dispatch"):
            helper = home / "helpers/companion-waifudex-dispatch"
            helper.parent.mkdir(exist_ok=True)
            destinations = [] if spec["fake_dispatch"] == "empty" else [dict(project="/tmp/project-one",projectName="Project One",workspace="/tmp/project-one",branch="main"), dict(project="/tmp/project-one",projectName="Project One",workspace="/tmp/project-one-feature",branch="feature"), dict(project="/tmp/project-two",projectName="Project Two",workspace="/tmp/project-two",branch="main")]
            helper.write_text("#!/usr/bin/env python3\nimport json,sys\nfrom pathlib import Path\nif sys.argv[1]=='create': Path(" + repr(str(root / "dispatch-request.json")) + ").write_text(sys.argv[2])\nprint(json.dumps(" + repr({"destinations":destinations}) + " if sys.argv[1]=='destinations' else {'status':'created','terminal':'fake-dispatch','project':'/tmp/project-one','branch':'main'}))\n")
            helper.chmod(0o700)
        if spec.get("saved_queue"):
            # `saved_queue`: messages queued for tH0's session when the app last quit, as the chat saves them.
            import sqlite3
            home.mkdir(parents=True, exist_ok=True)
            db = sqlite3.connect(home / "chat-pins.sqlite3")
            db.execute("CREATE TABLE IF NOT EXISTS drafts(actor TEXT NOT NULL, session TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(actor,session))")
            saved = dict(terminal="tH0", spawn="hearth-smoke", draft="", queue=[dict(text=t, attachments=[]) for t in spec["saved_queue"]], queue_paused=False)
            db.execute("INSERT OR REPLACE INTO drafts VALUES (?,?,?)", ("mina", "tH0:hearth-smoke", json.dumps(saved)))
            db.commit(); db.close()
        if spec.get("unread_ages"):
            # `unread_ages`: {terminal: seconds}: that waifu finished a turn so long ago, and nobody has read it.
            status = root / "state/status"; status.mkdir(exist_ok=True)
            for t, age in spec["unread_ages"].items():
                (status / f"{t}.json").write_text(json.dumps(dict(status="done",ts=round(time.time()*1000)-age*1000,spawn="hearth-smoke")))
        if spec.get("unread_card"):
            status = root / "state/status"; status.mkdir()
            (status / "tH0.json").write_text(json.dumps(dict(status="done",ts=round(time.time()*1000),spawn="hearth-smoke")))
        if spec.get("notices"):
            # Reports in the inbox, as `waifu notify` stores them (the table of src/inbox.ts `SCHEMA`): one from each age the rows tell apart.
            import sqlite3
            (root / "state/inbox").mkdir(parents=True, exist_ok=True)
            db = sqlite3.connect(root / "state/inbox/inbox.sqlite")
            db.execute("CREATE TABLE notices (id TEXT PRIMARY KEY, ts INTEGER NOT NULL, updated INTEGER NOT NULL, terminal TEXT NOT NULL, spawn TEXT NOT NULL, character TEXT NOT NULL, agent TEXT NOT NULL, project TEXT NOT NULL, worktree TEXT NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL, url TEXT NOT NULL, key TEXT NOT NULL, state TEXT NOT NULL)")
            now = round(time.time()*1000)
            # Two quest results (one from the live session of tH0) and two plain reports.
            for n,(who,minutes,title,kind,key,terminal,spawn) in enumerate([("mina",0,"Quest failed: Repair search pagination","needs-you","quest:a","tH0","hearth-smoke"),("miso",12,"Tests pass on the import branch","done","","gone1","old"),
                    ("soleil",200,"Quest completed: Tidy the settings page, with a long title that has to be cut","done","quest:b","gone2","old"),("vera",3000,"Release notes drafted","info","","gone3","old")]):
                db.execute("INSERT INTO notices VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",(f"n{n}",now-minutes*60000,now-minutes*60000,terminal,spawn,who,"claude",str(root / "project-0"),str(root / f"trees/quest-{n}"),kind,title,"What changed and how it was verified.","",key,"unread"))
            db.commit(); db.close()
        if spec.get("pending_input"):
            asks = root / "state/asks"; asks.mkdir()
            (asks / "tH0.json").write_text(json.dumps({"id":"ui-request","ts":round(time.time()*1000),"spawn":"hearth-smoke","tool":"Read","summary":"Read README.md?","detail":"Inspect the project overview before planning the change.","canAlways":False,
                "request":"File:\n    README.md","partial":bool(spec.get("request_partial")),"rules":[],**({"tool":"AskUserQuestion","questions":[{"question":spec["ask_question"],"options":[]}]} if spec.get("ask_question") else {})}))
        chat_timer = None
        if spec.get("chat_history"):
            messages = root / "state/messages"
            messages.mkdir()
            records = []
            for i in range(spec["chat_history"]):
                kind = "you" if i % 2 == 0 else "say"
                text = f"Message {i:04d}. " + (
                    "Please check the island layout, keep the sprite anchors intact, and describe the result."
                    if kind == "you" else
                    "The island layout is ready. Trees keep their ground anchors, paths stay clear, and the settlement remains readable.\n"
                    "I checked horizontal panning, vertical panning, and zooming. The camera preserves the original world positions.\n"
                    "Next we can verify the other biomes and run the interaction checks."
                )
                if spec.get("readme_chat"):
                    text = README_CHAT[kind]
                if kind != "you":
                    text *= spec.get("chat_reply_repeat", 1)
                # `turn_ago_s`: the conversation is that recent, so a working waifu's busy row shows that step.
                base = int(time.time()*1000) - spec["turn_ago_s"]*1000 if spec.get("turn_ago_s") else 1700000000000
                records.append(dict(v=2, id=f"perf-{i}", kind=kind, spawn="hearth-smoke", ts=base+i*1000,
                                    text=text, parts=[dict(t="say", s=text)]))
            if spec.get("chat_rich"):
                records[-1]["blocks"]=[dict(t="p",spans=[dict(s="A long code line stays inside this message:")]),dict(t="code",language="rust",text='let path = "'+"a_very_long_component/"*12+'";\nprintln!("{}", path);'),dict(t="p",spans=[dict(s="Text after the code remains readable.")])]
                faces = ["idle","blink","blocked","done","error"]
                records[-2]["attachments"]=[dict(path=str(REPO/f"app/assets/portraits/mina/{faces[n % len(faces)]}.png"),preview="fixture-image",width=128,height=128)
                                            for n in range(spec.get("chat_images", 1))]
                if spec.get("chat_image_tall"):
                    records[-2]["attachments"]=[dict(path=str(REPO/"app/assets/ecosystem/ancient_ruins/landmark_colossus_fragment.png"),preview="fixture-image",width=142,height=280)]
            if spec.get("chat_app"):
                text = "The updated Example Studio app is built and signed."
                records[-1].update(text=text, raw="The [updated Example Studio app](dist/Example%20Studio.app) is built and signed.",
                    parts=[dict(t="say", s=text)], blocks=[dict(t="p",spans=[dict(s="The "),dict(s="updated Example Studio app",k="link"),dict(s=" is built and signed.")])])
            if spec.get("chat_link"):
                text = "See [#3323](https://github.com/example/repo/pull/3323) for the change."
                records[-1]["text"] = text
                records[-1]["parts"] = [dict(t="say", s=text)]
                records[-1]["blocks"]=[dict(t="p",spans=[dict(s="See "),dict(s="#3323",k="link"),dict(s=" for the change.")])]
            if spec.get("chat_fx"):
                records[-1]["blocks"]=[dict(t="p",spans=[dict(s="They look good. I'll "),dict(s="forgive product",k="fx",fx="wave"),dict(s=".")])]
            if spec.get("chat_relayed"):
                # The last prompt came from another waifu, as the observer records it (`promptContent`).
                you = [r for r in records if r["kind"] == "you"][-1]
                you["sender"] = dict(terminal="tH1", character=spec["chat_relayed"], spawn="hearth-smoke")
            (messages / "tH0.jsonl").write_text("\n".join(map(json.dumps, records)) + "\n")
            if spec.get("chat_failure"):
                # The newest prompt's turn failed (Claude Code's StopFailure), as the hook records it.
                (root / "state/status").mkdir(exist_ok=True)
                (root / "state/status/tH0.json").write_text(json.dumps({"status": "error", "ts": records[-1]["ts"] + 500,
                    "spawn": "hearth-smoke", "failure": spec["chat_failure"]}))
            if spec.get("chat_append"):
                def append_reply():
                    text = "New reply arrived. Your reading position should stay where you left it."
                    record = dict(v=2, id="perf-new", kind="say", spawn="hearth-smoke", ts=round(time.time()*1000),
                                  text=text, parts=[dict(t="say", s=text)])
                    with (messages / "tH0.jsonl").open("a") as log:
                        log.write(json.dumps(record) + "\n")
                chat_timer = threading.Timer(spec["chat_append"], append_reply)
        combat_timer = None
        if spec.get("combat"):
            episodes = root / "state" / "episodes"; episodes.mkdir()
            began = round(time.time()*1000)-10_000
            def combat_record(i, phase, at, cue=None, started=None):
                path=episodes / f"tH{i}.json"
                tmp=path.with_suffix(".tmp")
                tmp.write_text(json.dumps({"spawn":"hearth-smoke","episodes":[{"id":spec.get("combat_episode", f"turn-{i}"),"started":started if started is not None else began,"updated":at,"state":phase,**({"cue":cue} if cue else {})}]}))
                tmp.replace(path)
            mode=spec["combat"]
            for i in range(spec["count"]):
                phase="unknown" if mode=="start" else "succeeded" if mode=="historical" else mode if mode in ("waiting","needs_input","blocked") else "working"
                combat_record(i,phase,began)
            if mode in ("succeeded","cancelled","failed"):
                combat_timer=threading.Timer(2.8,lambda:[combat_record(i,mode,round(time.time()*1000)) for i in range(spec["count"] if spec.get("success_all") else 1)])
            elif mode in ("tool-error","start"):
                def activity_event():
                    now=round(time.time()*1000)
                    combat_record(0,"working",now, {"id":"tool-error-a","kind":"tool_error","ts":now} if mode=="tool-error" else None, now if mode=="start" else None)
                combat_timer=threading.Timer(3.6,activity_event)
        if spec.get("routines"):
            # Routines in the app's folder; `at` as minutes from now, in local time.
            home.mkdir(parents=True, exist_ok=True)
            def clock(minutes):
                t = time.localtime(time.time() + minutes * 60)
                return f"{t.tm_hour:02d}:{t.tm_min:02d}"
            (home / "routines.json").write_text(json.dumps({"routines": [dict(id=f"r{i}", name=r["name"], character=r.get("character","mina"),
                project="/hearth-smoke/project-0", spawn_new=r.get("spawn_new", False), text=r["text"], at=clock(r["in"]), days=127, enabled=True, created=1, last_run=None,
                paused_until=None, note=None) for i, r in enumerate(spec["routines"])]}))
        if spec.get("routine_launch_error"):
            helper = home / "helpers/companion-routine"
            helper.parent.mkdir(parents=True, exist_ok=True)
            helper.write_text('#!/bin/sh\nif [ "$1" = launch ]; then echo "waifu: test launch failed" >&2; exit 1; fi\n')
            helper.chmod(0o700)
        if spec.get("snippets"):
            home.mkdir(parents=True, exist_ok=True)
            (home / "snippets.json").write_text(json.dumps({"snippets": spec["snippets"]}))
        if spec.get("memory_jobs"):
            # The footprint helper, and heavy commands the gate runs or holds back, tied to this runner's own
            # process so that they count as alive: what the Machine shows of the memory allocation.
            helpers = home / "helpers"; helpers.mkdir(parents=True, exist_ok=True)
            subprocess.run(["/usr/bin/swiftc", "-O", str(REPO / "native/process-memory.swift"), "-o", str(helpers / "companion-process-memory")], check=True)
            jobs = root / "state/memory/jobs"; jobs.mkdir(parents=True, exist_ok=True)
            now = round(time.time()*1000)
            for n, (state, terminal, command, reserve, cores) in enumerate(spec["memory_jobs"]):
                (jobs / f"{os.getpid()}-{n}.json").write_text(json.dumps(dict(pid=os.getpid(), pgid=os.getpgid(0) if state != "waiting" else 0,
                    command=command, cwd="/hearth-smoke/project-0", key="k", reserve=reserve, peak=0, current=0, cores=cores, state=state,
                    queued_at=now - 60000 + n, started_at=now - 50000 if state != "waiting" else 0, terminal=terminal)))
        if "pillar_stage" in spec:
            (home / "biome-pillars.json").write_text(json.dumps({"/hearth-smoke/project-0":{"stage":spec["pillar_stage"]}}))
        (home / "app-settings.json").write_text(json.dumps({
            # A test window can lose focus to the user's editor. Continue the
            # simulated workload so movement/retreat assertions exercise it.
            "uber": [f"tH{i}:hearth-smoke" for i in range(spec.get("uber",0))],
            "harnesses": spec.get("harnesses", {}),
            "character_harnesses": spec.get("character_harnesses", {}),
            "pause_unfocused": spec.get("pause_unfocused",False),
            "memory_percent": spec.get("memory_percent", 60),
            "memory_gb": spec.get("memory_gb", 0),
            "cpu_percent": spec.get("cpu_percent", 60),
            "cpu_cores": spec.get("cpu_cores", 0),
            "reduced_motion": spec.get("reduced", False),
            "background_depth": spec.get("background_depth", True),
            "idle_illumination": spec.get("idle_illumination", True),
            "resonance_flow": spec.get("resonance_flow", True),
            "weather": spec.get("weather", True),
            "sky_cycles": spec.get("sky_cycles", True),
            "sky_cycle_minutes": spec.get("sky_cycle_minutes", 12),
            "lifecycle_effects": spec.get("lifecycle_effects", True),
            "weather_frequency": spec.get("weather_frequency", 40),
            "island_growth": spec.get("island_growth", 100),
            "atmospheric_veils": spec.get("atmospheric_veils", True),
            "static_background": spec.get("static_background", False),
            "combat_visuals": spec.get("combat_visuals",True),
            "particles": spec.get("particles",False),
            "particle_density": spec.get("particle_density",100),
            "lighting": spec.get("lighting", {}),
            "menu_collapsed": spec.get("initial_menu_collapsed", False),
            "biomes": spec.get("biomes", {"/hearth-smoke/project-0": "desert", "/hearth-smoke/project-1": "crystal_cavern"})}))
        if spec.get("project_add_error"):
            # The project's + fails as it did without git-lfs on the app's PATH.
            helpers = home / "helpers"; helpers.mkdir(exist_ok=True)
            helper = helpers / "companion-project-add"
            helper.write_text("#!/bin/sh\necho 'waifu: git-lfs filter-process: git-lfs: command not found' >&2\nexit 1\n"); helper.chmod(0o755)
        if spec.get("harness_catalog"):
            helpers = home / "helpers"; helpers.mkdir(exist_ok=True)
            catalog = [{"id": "claude", "installed": True, "models": [{"id":"sonnet","efforts":["low","medium","high"]}]}, {"id":"codex","installed":True,"models":[{"id":"test-model","efforts":["low","medium","high"]}]}, {"id":"opencode","installed":False,"models":[]}, {"id":"antigravity","installed":True,"models":[{"id":"gemini-test-low","efforts":[]}]}]
            helper = helpers / "companion-harnesses"
            helper.write_text("#!/bin/sh\nprintf '%s\\n' '" + json.dumps(catalog) + "'\n"); helper.chmod(0o755)
        if spec.get("inn"):
            helpers = home / "helpers"; helpers.mkdir()
            preview = {"ready": True, "session": None if spec["inn"] in ("handoff", "rich") else "conversation-12345678", "token":"test", "agent":"codex", "quests":1,
                       "brief":"Continue the rendering pass. Preserve sprite anchors, keep terrain low-contrast, and run the native viewport checks before committing."}
            if spec["inn"] == "rich":
                preview["brief"] = "Handoff for Mina\nWorktree: /hearth-smoke/project-0\n\n## Objective and task criteria\nFinish the pagination fix; verify the second page does not repeat results.\n\n## Remaining work, decisions, and unresolved questions\nVerify keyboard navigation after the latest edit.\n\n## Captured repository facts\nBranch: companion/pagination\nHEAD: abc123\n M src/search.ts\n\n## Recorded validation evidence\nEarlier tests returned successfully, but their commit is unverified. Re-run after changes.\n\n## Unsent context\nQueue paused. These are NOT delivered instructions.\n1. Check empty states too."
            helper = helpers / "companion-rest"
            helper.write_text("#!/usr/bin/env python3\nimport json\nprint(json.dumps(" + repr(preview) + "))\n")
            helper.chmod(0o700)
        if spec.get("memories"):
            folder=home/"memories/atlantic-ocean"
            folder.mkdir(parents=True)
            for i,status in enumerate(["proposed","approved"]):
                record=dict(version=1,id=f"fixture-{i}",character="atlantic-ocean",revision=1,title=["Preserve frame anchors","Feature work on terrain"][i],body="Keep sprite feet anchored when swapping frames. Verified the normal and hit poses against the arena bounds.",project="/tmp/demo-project" if i==0 else None,status=status,author="agent",created=1700000000000,updated=1700000000000,source=dict(terminal="tH0",spawn="spawn-0",project="/tmp/demo-project"))
                (folder/f"fixture-{i}.json").write_text(json.dumps(record))
        if spec.get("memories_undated"):
            for path in (home/"memories/atlantic-ocean").glob("*.json"):
                record = json.loads(path.read_text())
                for field in ["title", "created", "updated"]: record.pop(field, None)
                path.write_text(json.dumps(record))
        if spec.get("memories_corrupt"):
            (home/"memories/atlantic-ocean/fixture-0.json").write_text("invalid JSON")
        if spec.get("memories_multi"):
            folder=home/"memories/boggi";folder.mkdir(parents=True)
            record=dict(version=1,id="other-owner",character="boggi",revision=1,title="Preserve anchors in a different project",body="This memory belongs to Boggi.",project=None,status="approved",author="user",created=0,updated=0,source=None)
            (folder/"other-owner.json").write_text(json.dumps(record))
        if spec.get("progress_seed") or spec.get("progress_all"):
            import sqlite3
            with sqlite3.connect(home / "metaprogression.sqlite3") as db:
                db.executescript("CREATE TABLE progression_meta(id INTEGER PRIMARY KEY,version INTEGER NOT NULL,reset_at INTEGER NOT NULL); INSERT INTO progression_meta VALUES(1,1,0); CREATE TABLE enemy_kills(biome TEXT,enemy TEXT,kills INTEGER,PRIMARY KEY(biome,enemy)); CREATE TABLE combat_receipts(receipt TEXT PRIMARY KEY); INSERT INTO enemy_kills VALUES('forest','acorn_mite',9);")
        if spec.get("progress_all"):
            with sqlite3.connect(home / "metaprogression.sqlite3") as db:
                db.execute("DELETE FROM enemy_kills")
                catalog=json.loads((REPO / "app/assets/combat/roster_revision_2_map.json").read_text())
                db.executemany("INSERT INTO enemy_kills VALUES(?,?,1)", [(b,old) for b,aliases in catalog.items() for old in aliases])
        if spec.get("progress_error"):
            (home / "metaprogression.sqlite3").write_text("invalid database fixture")
        if spec.get("inventory_count"):
            folder=home/"key-items";folder.mkdir(exist_ok=True)
            items=[dict(id=f"library-{i}",title=f"Reference {i}: "+("A long descriptive title that should wrap without squeezing the artifact" if i%9==0 else "Working agreement"),body=("needle " if i==42 else "")+"Keep a careful record of important decisions.\n\n"+"Detailed user text. "*20,kind="note",projects=[] if i%3==0 else ["/hearth-smoke/project-0"],source=None,**{"global":i%3==0}) for i in range(spec["inventory_count"])]
            (folder/"library.json").write_text(json.dumps(dict(version=2,revision=1,broadcast_revision=1,items=items,pending_scopes={"global":0,"projects":{}})))
        if spec.get("scoped_library"):
            folder=home/"key-items";folder.mkdir()
            items=[]
            for i,(title,global_,projects) in enumerate([("Global reference",True,[]),("This project",False,["/hearth-smoke/project-0"]),("Unrelated project",False,["/hearth-smoke/project-1"]),("Dormant",False,[])]):
                items.append(dict(id=f"scope-{i}",title=title,body="Reference",kind="note",global_=global_,projects=projects,source=None))
                items[-1]["global"]=items[-1].pop("global_")
            (folder/"library.json").write_text(json.dumps(dict(version=2,revision=1,broadcast_revision=1,items=items,pending_scopes={"global":0,"projects":{}})))
        if spec.get("inventory"):
            import hashlib
            p = "/hearth-smoke/project-0"
            (home / "key-items").mkdir()
            (home / "key-items" / (hashlib.sha256(p.encode()).hexdigest() + ".json")).write_text(json.dumps({
                "project": p, "revision": 1, "items": [
                    {"id": "plan", "title": "Ship the native app first", "body": "Keep the Rust client our focus. Commit each significant work item and preserve the user's worktrees.", "kind": "note", "shared": True, "source": None},
                    {"id": "file", "title": "Rendering brief", "body": "docs/ART_DIRECTION.md — pixel terrain, crisp high-resolution buildings.", "kind": "file", "shared": False, "source": None}]}))
        if "inventory_pending" in spec:
            legacy=json.loads(next((home/"key-items").glob("*.json")).read_text())
            items=[{**{k:v for k,v in i.items() if k!="shared"},"global":False,"projects":["/hearth-smoke/project-1"] if i["shared"] else []} for i in legacy["items"]]
            (home/"key-items/library.json").write_text(json.dumps({"version":2,"revision":3,"broadcast_revision":2,"items":items,"pending_scopes":spec["inventory_pending"]}))
        if spec.get("inventory_global"):
            (home / "instructions.md").write_text("Shared reference for all projects.")
        if spec.get("journal"):
            titles = ["Crystal lighting leaks into the journal", "Restore a companion after the connection drops", "Make search preserve accents: lumière & naïve", "Reduce idle CPU use in the Interstice", "Keep workspace names readable", "Investigate averylongtechnicalidentifier_without_word_boundaries_while_resizing"]
            quests = []
            for i in range(28 if spec["journal"] != "empty" else 0):
                state = "completed" if spec["journal"] == "completed" else ["open", "starting", "active", "completed", "failed"][i % 5]
                project = P("/hearth-smoke/project-" + str(i % 2))
                title = titles[i % len(titles)] if i < 6 else "A follow-up worth exploring " + str(i)
                summary = "A subtle shader artifact appears when the camera pans." if i == 0 else "Keep the interface clear while companions work. Verify the narrow layout and preserve the draft when switching between projects. This description is deliberately long enough to exercise truncation."
                if spec["journal"] == "readme":
                    title, summary = README_QUESTS[i % len(README_QUESTS)]
                q = dict(id="journal-" + str(i), revision=1, title=title, summary=summary,
                         details="Check the render pipeline.\n\n```rust\nlet viewport = camera.world_to_screen(point);\n```\n\nPreserve native text and keyboard controls.",
                         state=state, project=project, author=["sir-wilt", "mina", "miso"][i % 3], ts=1794000000000 + i * 1000,
                         updated=1794000100000 + i * 1000, agent="codex")
                if i % 3:
                    q.update(effort=1+i%5, impact=5-i%5)
                if state != "open":
                    q["attempt"] = dict(id="a"+str(i), spawn="s-hearth-0", character=["maurice", "soleil", "boggi"][i % 3],
                                        worktree=project + "/quest-" + str(i%3), name="quest-" + str(i%3), ts=q["ts"], terminal="tH0")
                    q["canJump"] = True
                quests.append(q)
            helpers = home / "helpers"; helpers.mkdir(exist_ok=True)
            helper = helpers / "companion-observe"
            helper.write_text("#!/usr/bin/env python3\nimport json\nprint(json.dumps(" + repr({"quests":{"quests":quests,"preferences":{},"completed":[]}}) + "))\n")
            helper.chmod(0o700)
        if "hall" in spec:
            characters=["mina", "miso", "soleil", "marina", "roxie", "vera", "maurice", "phrongo", "mimi", "the-archivist"]
            groups=[]; quests=[]
            for i in range(spec["hall"]):
                character=characters[i] if i<len(characters) else f"legend-{i:03}"
                project=f"/hearth-smoke/project-{i % 2}"
                count=max(1, 7-i)
                missing=i % 4 == 3
                groups.append(dict(character=character,project=project,count=count,effort=[0,0] if missing else [3*count,count],impact=[0,0] if missing else [4*count,count]))
                for j in range(min(2,count)):
                    quests.append(dict(id=f"hall-{i}-{j}",revision=1,title=["Restore crisp rendering across every island", "Keep companion drafts safe during reconnect"][j],summary="A recorded contribution to the project.",details="Completed and verified. This fixture never runs a live agent.",state="completed",project=project,author=character,ts=1794000000000+i,updated=1794001000000+i,effort="unknown" if missing else 3,impact="unknown" if missing else 4,attempt=dict(id=f"hall-a-{i}-{j}",spawn="hearth-smoke",character=character,worktree=project,name="main",ts=1794000000000+i,terminal=f"tH{i}")))
            helpers=home/"helpers";helpers.mkdir(exist_ok=True)
            helper=helpers/"companion-observe"
            payload={"quests":{"quests":quests,"preferences":{},"completed":groups}}
            extra=""
            if spec.get("hall_live"):
                extra="\nimport time\nif time.time() > " + str(time.time()+3.5) + ": payload['quests']['completed'][2]['count'] = 20\n"
            helper.write_text("#!/usr/bin/env python3\nimport json\npayload="+repr(payload)+extra+"\nprint(json.dumps(payload))\n")
            helper.chmod(0o700)
        if spec.get("legacy"):
            board = json.loads((REPO / "app/fixtures/expected/board.json").read_text())
            for quest in board["quests"]:
                quest.pop("effort", None)
                quest.pop("impact", None)
            (root / "state/quest-board").mkdir()
            with sqlite3.connect(root / "state/quest-board/board.sqlite") as db:
                db.execute("CREATE TABLE board (id INTEGER PRIMARY KEY, data TEXT NOT NULL)")
                db.execute("INSERT INTO board VALUES (1, ?)", (json.dumps(board),))
        if spec.get("vitals"):
            # Shared observer output, not a special injection into ChatView.
            helper = home / "helpers/companion-observe"
            helper.parent.mkdir()
            helper.write_text(f'''#!/usr/bin/env python3
import json, time
mode = {spec['vitals']!r}
now = round(time.time() * 1000)
mp = 55 if mode == "refresh" and time.time() > {time.time() + 3.0} else 14
print(json.dumps({{"children": [{{"terminal": "tH0", "spawn": "old-spawn" if mode == "other-spawn" else "hearth-smoke",
    "agent": "codex", "available": True, "children": [], "quests": [], "vitals": {{"ts": now - (3600000 if mode == "old" else 0),
    "health": {{"remaining": 73 if mode == "partial" else 100 if mode == "full" else 0, "windowMinutes": 300, "resetsAt": now + 3600000}},
    "mana": {{"remaining": mp, "capacity": 100000}}}}}}]}}))
''')
            helper.chmod(0o755)
        errors = []
        with socket.socket(socket.AF_UNIX) as listener:
            endpoint = root / "core.sock"
            listener.bind(str(endpoint))
            listener.listen(1)
            listener.settimeout(30)
            server = threading.Thread(target=serve, args=(listener, spec, errors), daemon=True)
            server.start()
            env = dict(os.environ)
            env.pop("HC_TERMINAL_ID", None)
            env.update(spec.get("env", {}))
            if spec.get("archive_log"):
                # One saved Claude session of its own, so that the Archive reads no real transcripts.
                project = root / "claude/projects/-tmp-archive-smoke"
                project.mkdir(parents=True, exist_ok=True)
                stamp = "2026-11-20T10:00:00.000Z"
                lines = [dict(type="user", sessionId="archive-smoke", cwd="/tmp/archive-smoke", timestamp=stamp,
                              message=dict(role="user", content="Please summarise what changed in the release.")),
                         dict(type="assistant", sessionId="archive-smoke", timestamp=stamp,
                              message=dict(id="m1", role="assistant", content=[dict(type="text", text="The release adds keyboard navigation to the Dispatch Hall.\nIt also keeps the chat still while copying.")]))]
                # A longer log before them, to scroll through: replies of several lines each.
                earlier = []
                for i in range(spec.get("archive_long", 0)):
                    earlier += [dict(type="user", sessionId="archive-smoke", cwd="/tmp/archive-smoke", timestamp=stamp,
                                     message=dict(role="user", content=f"Question {i}: what does step {i} do?")),
                                dict(type="assistant", sessionId="archive-smoke", timestamp=stamp,
                                     message=dict(id=f"e{i}", role="assistant", content=[dict(type="text", text="\n".join(f"Step {i}, line {j}." for j in range(60 if i == spec.get("archive_tall") else 6)))]))]
                lines = earlier + lines
                (project / "archive-smoke.jsonl").write_text("\n".join(map(json.dumps, lines)) + "\n")
                env.update(CLAUDE_CONFIG_DIR=str(root / "claude"), CODEX_HOME=str(root / "codex"))
            if spec.get("pack"):
                # A built pack with one waifu of its own: Mina's art under a new id and name.
                build = home / "packs" / "smoke-pack" / "build"
                assets = REPO / "app/assets"
                for kind in ("portraits", "walks"):
                    shutil.copytree(assets / kind / "mina", build / kind / "pack-waifu")
                mina = json.loads((assets / "roster.json").read_text())["characters"]["mina"]
                (build / "roster.json").write_text(json.dumps(dict(portraitPx=384, smallPx=192, characters={"pack-waifu": dict(mina, name="Packed Waifu")})))
                (build / "walk-bounds.json").write_text(json.dumps({"pack-waifu": json.loads((assets / "walk-bounds.json").read_text())["mina"]}))
                (build / "characters.json").write_text(json.dumps(dict(name="Smoke pack", characters=[])))
            env.update(HC_SOCKET=str(endpoint), WAIFU_HOME=str(home), COMPANION_STATE_DIR=str(root / "state"))
            if name == "lighting-record" or spec.get("record") or spec.get("record_world"):
                frames = output / ("wisp-frames" if name == "lighting-record" else name+"-frames")
                frames.mkdir(exist_ok=True)
                for previous in frames.glob("[0-9][0-9][0-9].*"):
                    previous.unlink()
                spec = dict(spec, args=spec.get("args", [])+["--record-world" if spec.get("record_world") else "--record-lighting",str(frames)])
            # A screenshot from an earlier run must not pass for this one's.
            (output / f"{name}.png").unlink(missing_ok=True)
            args = [str(binary or REPO / "app/target/release/waifu-ade"), "--selftest", "--no-heartbeat",
                    "--shot", str(output / f"{name}.png"), "--exit-after", str(spec.get("seconds", 4.5))]
            if spec.get("hearth", True):
                args += ["--hearth"]
            if spec.get("target"):
                args += ["--hearth-click", spec["target"] + ("@" + spec["spot"] if spec.get("spot") else "")]
            if spec.get("button"):
                args += ["--hearth-button", spec["button"]]
            if spec.get("hover"):
                args += ["--hearth-hover", ",".join(spec["hover"])]
            if spec.get("until"):
                # The app waits until the state has been lacking and then lasts, so a state that also
                # holds at launch does not end the case. The floor only keeps timed steps (a click
                # at 2.5 s) inside the run.
                args += ["--exit-when", ",".join(spec["until"]), "--exit-when-after", str(spec.get("until_after", 3.0))]
            args += spec.get("args", [])
            if spec.get("clearings"):
                # The projects' clearings as the CLI would report them: pull requests, and what may be cleaned up.
                (root / "clearings.json").write_text(json.dumps(spec["clearings"]))
                args += ["--clearings", str(root / "clearings.json")]
            if spec.get("profile"):
                args = ["/usr/bin/time", "-lp", *args]
            if combat_timer: combat_timer.start()
            if chat_timer: chat_timer.start()
            if spec.get("sample"):
                # Keep sampling separate from timed runs: profiling has its own overhead.
                with subprocess.Popen(args, env=env, cwd=REPO, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
                    samples = []
                    def sample():
                        samples.append(subprocess.run(
                            ["/usr/bin/sample", str(process.pid), "5", "1", "-file", str(output / f"{name}.sample.txt")],
                            capture_output=True, timeout=15))
                    sampler = threading.Timer(4, sample)
                    sampler.start()
                    try:
                        stdout, stderr = process.communicate(timeout=30)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.communicate()
                        raise
                    finally:
                        sampler.cancel()
                        sampler.join(timeout=15)
                    assert samples and samples[0].returncode == 0, f"CPU sampling failed for {name}"
                    result = subprocess.CompletedProcess(args, process.returncode, stdout, stderr)
            else:
                result = subprocess.run(args, env=env, cwd=REPO, text=True, capture_output=True, timeout=max(30, spec.get("seconds", 4.5)+15))
            if spec.get("until"):
                # Before every other check: a state that was never reached explains what fails later.
                waited = [line for line in result.stdout.splitlines() if line.startswith("exit-when: ")]
                assert waited and waited[0].startswith("exit-when: met"), (name, waited, result.stderr[-400:])
            if combat_timer: combat_timer.join(timeout=1)
            if chat_timer: chat_timer.join(timeout=1)
            (output / f"{name}.log").write_text(result.stdout + result.stderr)
            if spec.get("change") == "replaced":
                for i in range(spec["count"]):
                    assert f'tH{i}:hearth-replacement' in result.stdout, (name, "cached layout retained an old session", result.stdout)
                    assert f'tH{i}:hearth-smoke' not in result.stdout, (name, "old session remained in the world", result.stdout)
            if (name.startswith("weather-") and name != "weather-settings") or name == "frequency-calm":
                counts = re.search(r"weather_particles=(\d+) weather_impacts=(\d+) weather_veils=(\d+)", result.stdout)
                assert counts, (name, "missing weather diagnostics")
                particles, impacts, veils = map(int, counts.groups())
                assert particles <= 768 and impacts <= 96 and veils <= 16, (name, counts.groups())
                if name in ("weather-off", "weather-reduced", "weather-veil"):
                    assert particles == 0 and impacts == 0, (name, counts.groups())
                if name == "weather-off": assert veils == 0
                if name == "frequency-calm": assert particles <= 6 and impacts == 0
                if name in ("weather-cave", "weather-clockwork_garden", "weather-flesh_garden"):
                    assert particles == 0, (name, "event emitted without authored sockets")
                if name in ("weather-forest", "weather-desert", "weather-abyssal_seafloor", "weather-small-event"):
                    assert particles > 0, (name, "event missing")
            if name == "reseed-click":
                islands=json.loads((home / "satellite-terrain.json").read_text())["islands"]
                def initial_seed(project):
                    value=2166136261
                    for c in "satellite-shape-v1:"+project: value=((value^ord(c))*16777619)&0xffffffff
                    return value
                for project, island in islands.items():
                    if project.endswith("project-0"):
                        assert island["shape"]["seed"] != initial_seed(project), "Re-seed button did not change the persisted seed"
                    else:
                        assert island["shape"]["seed"] == initial_seed(project), "Re-seed changed another island"
                assert 'members=3' in result.stdout, "Re-seed lost companion sessions"
            if spec.get("world_retained"):
                preparations = re.search(r"world_preparations=(\d+)", result.stdout)
                assert preparations and int(preparations[1]) < 12, (name, "unchanged world was rebuilt while animating", result.stdout)
            if spec.get("record_world"):
                samples=[json.loads(f.read_text()) for f in sorted(frames.glob("*.json"))]
                assert len(samples)>8,(name,"not enough native frames")
                if "clock_hour" in spec:
                    presets=json.loads((REPO/"app/assets/lighting.json").read_text())["presets"]
                    expected=presets[{0:"night",7:"morning",12:"day",19:"dusk"}[spec["clock_hour"]]]
                    assert all(abs(a-b)<0.001 for a,b in zip(samples[-1]["lighting"]["ambient"],expected))
                if name.startswith("sky-"):
                    if name=="sky-motion":
                        persisted=json.loads((home/"sky-cycle-v1.json").read_text())
                        assert 0<persisted["phase"]<1
                        event_checkpoint=json.loads((home/"exceptional-skies-v1.json").read_text())
                        assert abs(event_checkpoint["previous_phase"]-persisted["phase"])<1e-9
                    sky=[sample["sky"] for sample in samples]
                    assert all(0 <= x["phase"] < 1 for x in sky)
                    if name=="sky-off": assert all(not x["enabled"] for x in sky)
                    if name=="sky-reduced": assert len({x["phase"] for x in sky})==1
                    if name=="sky-motion": assert sky[-1]["phase"]>sky[0]["phase"]
                    if name.startswith("sky-event-"):
                        if name=="sky-event-off":
                            assert all(x["event"] is None for x in sky)
                        else:
                            assert all(x["event"] and x["event"][2]>0.99 for x in sky)
                            expected={"moon":"sky/moon","silver":"sky/silver","aurora":"sky/white","reduced":"sky/white","no-scenery":"sky/moon-open"}[name.removeprefix("sky-event-")]
                            assert any(i["file"]==expected for sample in samples for i in sample["background"]["instances"])
                            if name=="sky-event-reduced": assert len({str(x["event"]) for x in sky})==1

                if name=="weather-many":
                    assert len(samples[-1]["projects"])==20
                    assert all(sample["weather"]["particles"]<=768 and sample["weather"]["impacts"]<=96 and sample["weather"]["veils"]<=16 for sample in samples)
                if name.startswith("flora-"):
                    revised=[p for sample in samples for island in sample["projects"] for p in island["plants"] if p.get("asset", "").startswith("flora_readability/")]
                    assert revised,(name,"no readability flora rendered")
                    assert all(p["scale"] == 1 for p in revised),(name,"flora art was rescaled")
                if name == "materialization-landmark":
                    established={}
                    for sample in samples:
                        for island in sample["projects"]:
                            landmarks={p["id"]:p for p in island["plants"] if p.get("role")=="landmark"}
                            if established:
                                assert set(established)<=set(landmarks),(name,"landmark disappeared during contraction")
                            for key,p in landmarks.items():
                                if key in established: assert (p["at"],p["scale"])==established[key],(name,"landmark moved or scaled")
                                established[key]=(p["at"],p["scale"])
                    assert established,(name,"fixture did not expose a landmark")
                    radii=[i["r"] for sample in samples for i in sample["projects"]]
                    assert radii[-1]<max(radii)-30,(name,"landmark test did not contract")
                if name.startswith("lifecycle-"):
                    for sample in samples:
                        assert sample["lifecycle_fragments"]<=48,(name,"fragment budget exceeded")
                        if spec.get("reduced") or spec.get("lifecycle_effects") is False: assert sample["lifecycle_fragments"]==0
                        for island in sample["projects"]:
                            p=island["lifecycle"]
                            assert 0<=p["props"]<=p["ground"]<=1,(name,p)
                    if name != "lifecycle-growth":
                        assert any(not i["lifecycle"]["present"] and i["lifecycle"]["coverage"]>0 for s in samples for i in s["projects"]),(name,"no retirement")
                        assert not samples[-1]["projects"],(name,"retired island never released")
                        seeds={i["seed"] for s in samples for i in s["projects"]};assert len(seeds)==1,(name,"identity changed")
                        phases=[i["lifecycle"] for s in samples for i in s["projects"]]
                        reversals=[(a,b) for a,b in zip(phases,phases[1:]) if not a["present"] and b["present"]]
                        assert reversals,(name,"return did not reverse retirement")
                        assert all(abs(a["coverage"]-b["coverage"])<0.15 and b["coverage"]>0 for a,b in reversals),(name,"presence restarted rather than reversing",reversals)
                    else:
                        radii=[i["r"] for s in samples for i in s["projects"]]
                        assert max(radii)>min(radii)+30,(name,"no growth")
                        assert radii[-1]<max(radii)-15,(name,"no contraction")
                if name.startswith("uber-"):
                    for sample in samples:
                        u=sample["uber"]
                        assert 0 <= u["gain"] <= 1 and u["local_groups"]<=8 and u["particles"]<=36,(name,u)
                        if spec.get("reduced"): assert u["lightning"]==0 and u["particles"]==0,(name,u)
                    if name in ("uber-cycle","uber-keyboard"):
                        assert samples[-1]["uber"]["target"]=="tH1:hearth-smoke",(name,"plaque did not cycle",samples[-1]["uber"])
                    if name=="uber-offscreen":
                        assert samples[-1]["uber"]["local_groups"]==0,(name,"offscreen aura rendered",samples[-1]["uber"])
                    if name=="uber-release":
                        assert any(x["uber"]["held"] for x in samples),(name,"never held power assertion")
                        assert not samples[-1]["uber"]["sources"] and not samples[-1]["uber"]["held"],(name,samples[-1]["uber"])
                    else:
                        assert len(samples[-1]["uber"]["sources"])==spec.get("uber_expected",spec["uber"]),(name,samples[-1]["uber"])
                        assert samples[-1]["uber"]["held"] == (name not in ("uber-pending","uber-unavailable")) and samples[-1]["uber"]["gain"]==1,(name,samples[-1]["uber"])
                if name.startswith("background-"):
                    backgrounds=[sample["background"] for sample in samples]
                    for bg in backgrounds:
                        assert bg["masks"] == [], (name, "background must not be cut out by foreground bounds")
                        # Sky cells share textures. The depth layer alone uses each file once.
                        instances = bg["instances"]
                        depth = [i for i in instances if not i["id"].startswith("sky-")]
                        assert len(depth) <= 10 and len(instances) - len(depth) <= 48, (name, "background budget exceeded")
                        assert len({i["file"] for i in depth}) == len(depth)
                        assert len({i["id"] for i in instances}) == len(instances)
                    if name in ("background-frozen", "background-static"):
                        assert all(bg["seconds"] == 0 for bg in backgrounds)
                        assert all(bg["instances"] == backgrounds[0]["instances"] for bg in backgrounds)
                    if name == "background-drift":
                        assert backgrounds[-1]["seconds"] > 240, (name, "clock failed to advance")
                        first={i["id"]:i for i in backgrounds[0]["instances"]}
                        assert any(i["bounds"] != first[i["id"]]["bounds"] for i in backgrounds[-1]["instances"] if i["id"] in first)
                        for previous, current in zip(backgrounds, backgrounds[1:]):
                            # The harness returns to the Hearth at 1.5 s; allow its camera settle.
                            if previous["seconds"] < 3: continue
                            prior={i["id"]:i for i in previous["instances"]}
                            for i in current["instances"]:
                                if i["id"] in prior:
                                    assert max(abs(a-b) for a,b in zip(i["bounds"],prior[i["id"]]["bounds"])) < 3, (name, "drift jumped")
                known={}
                families={}
                for sample in samples:
                    assert sample["pending"]<=len(sample["projects"]),(name,"unbounded terrain queue",sample)
                    for island in sample["projects"]:
                        for camp in island["camps"]:
                            for worker in camp["workers"]:
                                assert worker["outside"]<0.5,(name,"unsupported worker",worker)
                                assert not worker.get("in_obstacle",worker.get("in_water",False)),(name,"worker standing in a terrain exclusion",worker)
                        blends = sum(1 for p in island["plants"] if p.get("weights") and sum(w > 0 for w in p["weights"]) > 1)
                        assert blends <= 4, (name, "too many ecological blends", blends)
                        for plant in island["plants"]:
                            key=(island["project"],plant["id"])
                            if key in known:
                                assert all(abs(a-b)<0.001 for a,b in zip(plant["at"],known[key])),(name,"plant slid",plant)
                            known[key]=plant["at"]
                            if plant.get("family"):
                                assert families.setdefault(key, plant["family"]) == plant["family"], (name, "plant changed species", plant)
                                assert sum(plant["weights"]) == 32, (name, "invalid premultiplied mixture", plant)
                if spec.get("disconnect_after"):
                    expected_projects = min(spec["count"], 1 if spec.get("same_project") else spec.get("project_count", 3))
                    assert len(samples[-1]["projects"]) == expected_projects, (name,"disconnect removed islands")
                if spec.get("population_cycle") and not name.startswith(("uber-", "lifecycle-", "materialization-")):
                    radii=[i["r"] for sample in samples for i in sample["projects"]]
                    if spec.get("held_resize"):
                        assert max(radii)-min(radii)<0.001,(name,"waiting encounter lost its support",radii)
                        assert samples[-1]["moving"],(name,"pending resize was discarded")
                    else:
                        assert max(radii)>min(radii)+30,(name,"extent never grew",radii)
                        assert radii[-1]<max(radii)-15,(name,"extent never shrank",radii)
                        assert not samples[-1]["moving"],(name,"resize never settled",samples[-1])
            if spec.get("enemy_hits"):
                hits = re.search(r"combat_hit_draws=(\d+)", result.stdout)
                assert hits and int(hits.group(1)) > 0, (name, "no hit pose was rendered", result.stdout)
            if spec.get("counter"):
                draws = re.search(r"combat_" + spec["counter"] + r"_draws=(\d+)", result.stdout)
                assert draws and int(draws.group(1)) > 0, (name, "no counter was rendered", result.stdout)
            server.join(timeout=2)
            if "menu_collapsed" in spec:
                saved = json.loads((home / "app-settings.json").read_text())
                assert saved["menu_collapsed"] == spec["menu_collapsed"], (name, "menu choice was not saved", result.stdout)
            if spec.get("fx"):
                match=re.search(r"card-fx: visible=(\d+) uber=(\d+) slots=(\d+) particles=(\d+) hover=(\d+) reduced=(\w+) frames=(\d+)",result.stdout)
                assert match,(name,result.stdout)
                visible,uber,slots,particles,hover=map(int,match.groups()[:5])
                assert visible>0 and slots<=104 and particles<=104,(name,match.group(0))
                if spec.get("reduced"): assert particles==0,(name,match.group(0))
                elif uber: assert particles>0,(name,match.group(0))
                if spec.get("fx_hover"): assert hover>0,(name,match.group(0))
            if spec.get("scoped_panel"):
                assert 'key-items-scope: Some("/hearth-smoke/project-0") titles=["Global reference", "This project"]' in result.stdout,(name,result.stdout)
            if name.startswith("rootmind-"):
                state = re.search(r"rootmind: active=(true|false) reduced=(true|false) time=([0-9.]+) pulse=([0-9.]+) particles=(\d+) hover=([0-9.]+)", result.stdout)
                assert state, (name, result.stdout)
                assert int(state[5]) <= 4, (name, state.groups())
                if name == "rootmind-hover": assert float(state[6]) > .95, state.groups()
                if name == "rootmind-offscreen": assert state[1] == "false", state.groups()
                if name == "rootmind-reduced": assert state[2] == "true" and state[4] == "0.190" and state[5] == "0", state.groups()
            if spec.get("memory_ui"): assert spec["memory_ui"] in result.stdout,(name,result.stdout)
            if spec.get("memory_global"): assert "global_detail=true" in result.stdout,(name,result.stdout)
            if spec.get("memory_expect"):
                entry=home/"memories/atlantic-ocean/fixture-0.json"
                if spec["memory_expect"]=="approved":
                    record=json.loads(entry.read_text()); assert record["status"]=="approved" and record["revision"]==2,(name,record)
                elif spec["memory_expect"]=="removed": assert not entry.exists(),name
                elif spec["memory_expect"]=="draft":
                    library=home/"key-items/library.json"
                    assert not library.exists() or not json.loads(library.read_text())["items"],"Promotion must not publish automatically"
            if spec.get("inventory_broadcast"):
                saved = json.loads((home / "key-items/library.json").read_text())
                assert sorted(spec.get("inventory_sent", [])) == spec.get("inventory_expected",["tH0", "tH1", "tH2"] if spec.get("inventory_global") else ["tH0"]), (name, spec.get("inventory_sent"))
                assert (saved["revision"] == saved["broadcast_revision"]) == (spec["inventory_broadcast"] == "success"), (name,saved)
            if spec.get("saved_settings"):
                saved = json.loads((home / "app-settings.json").read_text())
                for key,value in spec["saved_settings"].items(): assert saved.get(key) == value,(name,key,saved)
            if spec.get("saved_lighting"):
                saved = json.loads((home / "app-settings.json").read_text())
                for key,value in spec["saved_lighting"].items(): assert saved["lighting"].get(key) == value,(name,key,saved)
            if spec.get("lighting_saved"):
                saved = json.loads((home / "app-settings.json").read_text())["lighting"]
                for key,value in spec["lighting_saved"].items(): assert saved.get(key) == value,(name,key,saved)
            if "notices_left" in spec:
                import sqlite3
                db = sqlite3.connect(root / "state/inbox/inbox.sqlite")
                left = db.execute("SELECT COUNT(*) FROM notices WHERE state!='dismissed'").fetchone()[0]; db.close()
                assert left == spec["notices_left"], (name, left)
            if spec.get("pending_input"):
                assert json.loads((root / "state/asks/tH0.json").read_text())["id"] == "ui-request", "Opening Dispatch must not answer an approval"
                answers = {p.stem: json.loads(p.read_text())["answer"] for p in (root / "state").glob("answers/*.json")}
                # Only a click on an answer writes one, and only the answer clicked.
                assert answers == ({"ui-request": spec["answer_expect"]} if spec.get("answer_expect") else {}), (name, answers)
        assert result.returncode == 0, (name, result.stderr)
        if name == "chat-file-drop":
            assert len(list((home / "attachments/companion").glob("*.png"))) == 1, "Mixed drop must also attach its image"
        if spec.get("sprite_drag"):
            assert "companion-grabbed=true" in result.stdout, (name, "registered sprite must be draggable", result.stdout)
            assert "hub_dragging=false" in result.stdout, (name, "sprite stuck to pointer", result.stdout)
        if "hearth_layout=" in result.stdout:
            expected_layout = "sanctuary_v2"
            assert f"hearth_layout={expected_layout} " in result.stdout,(name,"wrong rendered Hearth layout",result.stdout)
        if spec.get("world_retained"):
            for field in ("hearth_renders", "hearth_ground_renders"):
                value = re.search(rf"\b{field}=(\d+)",result.stdout)
                assert value and int(value[1]) < 20,(name,"Beacon animation invalidated static scenery",field,result.stdout)
        assert not errors, (name, errors)
        if spec.get("ambient"):
            ambient=re.search(r"ambient_population=(\d+) ambient_drawn=(\d+) ambient_moves=(\d+)", result.stdout)
            assert ambient, (name, result.stdout)
            population,drawn,moves=map(int,ambient.groups())
            # Life.debug totals the three Hearth residents and every project colony.
            # Colony.new allows up to four critters on each large island.
            islands = int(re.search(r"hub: members=\d+ islands=(\d+)", result.stdout)[1])
            assert 1 <= population <= 3 + 4 * islands, (name, "unbounded or absent population", result.stdout)
            assert drawn <= population, (name, "ambient creature drawn more than once", result.stdout)
            if name == "ambient-distant":
                assert drawn == 0, (name, "tiny creatures must disappear at distant zoom", result.stdout)
            else:
                assert drawn >= spec.get("ambient_min", 2 if name in ("ambient-desert","ambient-crystal") else 1), (name, result.stdout)
            if spec.get("reduced"):
                assert moves == 0, (name, "reduced motion must pause translation", result.stdout)
            if spec.get("seconds", 0) >= 11 and name in ("ambient-desert", "ambient-crystal"):
                assert moves > 0, (name, "idle islands must still have ambient life", result.stdout)
        if name.startswith(("combat-drag", "swamp-drag")):
            assert "companion-grabbed=true" in result.stdout,(name,"pointer must grab the painted sprite",result.stdout)
            assert "hub_dragging=false" in result.stdout,(name,"sprite stuck to pointer",result.stdout)
            assert "scroll-world-stable=true" in result.stdout,(name,"drag panned the camera",result.stdout)
        if spec.get("combat"):
            if spec.get("all_foes"):
                assert f"combat_foes={spec['count']}" in result.stdout and "combat_crowded=0" in result.stdout,(name,result.stdout)
            import sqlite3
            progress_db = home / "metaprogression.sqlite3"
            kills = 0
            if progress_db.exists():
                with sqlite3.connect(progress_db) as db:
                    kills = db.execute("SELECT COALESCE(SUM(kills),0) FROM enemy_kills").fetchone()[0]
            assert kills == spec.get("victories",0),(name,"persistent kill count mismatch",kills)
            expected_victories=spec.get("victories",0)
            assert f"combat_victories={expected_victories}" in result.stdout,(name,result.stdout)
            if spec.get("combat_visuals",True) and spec["combat"] not in ("historical","succeeded","failed","cancelled"):
                match=re.search(r"combat_drawn=(\d+) combat_fx=(\d+)",result.stdout)
                assert match and int(match[1])>0,(name,"no encounters drawn",result.stdout)
                if spec.get("held_resize") or spec.get("compact_combat_cue"):
                    assert int(match[2])>0,(name,"waiting indicator disappeared",result.stdout)
                elif not spec.get("window"):
                    # A compact clearing can leave no room for a foe beside the sprite and its
                    # label; the encounter then shows its marker alone. Where there is room, a foe.
                    crowded=re.search(r"combat_crowded=(\d+)",result.stdout)
                    assert not "combat_foes=0" in result.stdout or (crowded and int(crowded[1])==int(match[1])),(name,"no enemy drawn",result.stdout)
        if spec.get("spires"):
            actual = re.search(r"spires_drawn=(\d+) spire_successes=(\d+) spire_releases=(\d+) spire_flights=(\d+)",result.stdout)
            assert actual and tuple(map(int,actual.groups())) == spec["spires"],(name,result.stdout)
        expected = spec.get("expected", spec["count"])
        band = max(i for i, n in enumerate([0, 1, 3, 6, 10]) if expected >= n)
        assert f"hearth_busy={expected} hearth_stage={band}" in result.stdout, (name, result.stdout)
        assert f"beacon_visual_stage={band}" in result.stdout,(name,"Beacon did not settle at the workload's appearance",result.stdout)
        if "menu_collapsed" in spec:
            want = spec["menu_collapsed"]
            assert f"menu-dock: collapsed={str(want).lower()} hidden={float(want):.3f}" in result.stdout, (name, result.stdout)
            assert "camera_stable=true" in result.stdout, (name, "sliding the menu changed the camera", result.stdout)
        if spec.get("target"):
            opened = str(spec.get("open", True)).lower()
            assert f"hearth-click-result: {spec['target']} open={opened}" in result.stdout, (name, result.stdout)
            if spec.get("spot") == "hover":
                assert f"hearth-hover: hovered={spec['target']} outlined={spec['target']}" in result.stdout, (name, result.stdout)
            if spec.get("spot") in ("gap-left", "gap-right"):
                assert "hearth-hover: hovered=none outlined=none" in result.stdout, (name, "a gap must not acquire keyboard focus", result.stdout)
        if spec.get("hover"):
            for i, move in enumerate(spec["hover"]):
                target, _, spot = move.partition("@")
                expected_hover = "none" if spot in ("padding", "label", "gap-left", "gap-right") else target
                if spec.get("hover_expected"):
                    expected_hover = spec["hover_expected"][i]
                # Rootmind uses the supplied root-path glow, not the building silhouette outline.
                outline = "none" if expected_hover == "rootmind" else expected_hover
                report = f"hearth-hover-result: step={i} input={move} hovered={expected_hover} outlined={outline}"
                assert report in result.stdout, (name, "hover and rendered outline must agree after each move", report, result.stdout)
            if not (spec.get("target") and spec.get("open", True)):
                assert "windows=[]" in result.stdout, (name, "hover must not open a panel", result.stdout)
        if "hall" in spec:
            report=re.search(r"hall:.*",result.stdout)
            assert report,(name,result.stdout)
            if spec.get("hall_expect"): assert spec["hall_expect"] in report[0],(name,report[0])
            if spec.get("hall_detail"): assert "detail=true" in report[0],(name,report[0])
            if spec.get("hall_live"): assert 'first=Some("soleil") selected_rank=Some(3)' in report[0],(name,report[0])
            if spec.get("hall_scroll"):
                assert "scroll-world-stable=true" in result.stdout,(name,result.stdout)
                assert re.search(r"scroll=Point \{ x: 0px, y: -[1-9]",report[0]),(name,report[0])
        if spec.get("journal_scroll"):
            assert "scroll-world-stable=true" in result.stdout, (name, result.stdout)
            assert re.search(r'journal:.*scroll=Point \{ x: 0px, y: -[1-9]', result.stdout), (name, result.stdout)
        if spec.get("journal_expect"):
            assert spec["journal_expect"] in result.stdout, (name,result.stdout)
        if spec.get("palette"):
            assert "wayfinder: " in result.stdout and spec["palette"] in result.stdout, (name,result.stdout)
        if name == "waifudex-dispatch-submit":
            request = json.loads((root / "dispatch-request.json").read_text())
            # The waifu whose preview the case opened (the first card), sent to the first worktree offered.
            assert (request["character"], request["workspace"], request["another"]) == ("amor", "/tmp/project-one", False), request
        if spec.get("dex_dispatch"):
            assert "waifudex-dispatch: " + spec["dex_dispatch"] in result.stdout, (name, result.stdout)
        if spec.get("preview"):
            assert "waifudex-preview: " + spec["preview"] in result.stdout, (name, result.stdout)
        if spec.get("window"):
            assert spec["window"] in result.stdout, (name, result.stdout)
        if spec.get("shell_closed"):
            assert 'tabs=["hub"] active=0' in result.stdout, (name,result.stdout)
        elif spec.get("plain_terminal"):
            assert "shell:tShell" in result.stdout and "Shell received keyboard input" in result.stdout and "active=true" in result.stdout, (name,result.stdout)
        if spec.get("resources"):
            assert spec["resources"] in result.stdout, (name, result.stdout)
        if spec.get("legacy"):
            shown = sum(not q.get("dismissed", False) for q in board["quests"])
            assert f"quests={shown} observed=" in result.stdout, (name, result.stdout)
        renders = re.search(r"hearth_redraws=(\d+) field_renders=(\d+)", result.stdout)
        assert renders, (name, result.stdout)
        if name.startswith("lighting-") and not name.startswith("lighting-ui-") and name != "lighting-lab-panel":
            diagnostic = re.search(r"lights=(\d+) lightmap=(\d+)x(\d+).*light_gpu_us=(\d+).*light_allocs=(\d+)", result.stdout)
            assert diagnostic,(name,result.stdout)
            if spec.get("lighting",{}).get("enabled",True):
                assert int(diagnostic[2])>0 and int(diagnostic[3])>0,(name,result.stdout)
                assert int(diagnostic[5])<=6,(name,"lightmap reallocated each frame",result.stdout)
            else: assert int(diagnostic[1])==0
            if name == "lighting-three-biomes":
                reused = re.search(r"light_reused=(\d+)", result.stdout)
                assert reused and int(reused[1]) > 2,(name,"steady lightmap did not survive actor redraws",result.stdout)
        if spec.get("scenery"):
            scenery = re.search(r"scenery_renders=(\d+) hearth_renders=(\d+)", result.stdout)
            assert scenery and int(scenery[1]) < int(renders[2]) / 3, (name, "static islands redraw with actors", result.stdout)
            assert int(scenery[2]) < int(renders[2]) / 3, (name, "Hearth redraws with actors", result.stdout)
        if name.startswith("pillar-"):
            samples = [json.loads(p.read_text())["pillars"] for p in sorted(frames.glob("*.json"))]
            assert samples and samples[-1]["islands"], (name,"missing pillar diagnostics")
            assert samples[-1]["drawn"] > 0, (name,"pillar layer not drawn")
            assert all(p["particles"] <= 120 and p["budget"] <= 120 for p in samples), (name,"global particle budget")
            assert all(i["requested_particles"] <= 20 for p in samples for i in p["islands"]), (name,"island particle budget")
            if spec.get("pillar_expected") is not None:
                assert samples[-1]["islands"][0]["stage"] == spec["pillar_expected"], (name,samples[-1])
            if spec.get("idle") or spec.get("reduced"):
                assert all(p["particles"] == 0 for p in samples), (name,"idle or reduced motion particles")
            elif name != "pillar-disconnect":
                assert max(p["particles"] for p in samples) > 0, (name,"no orbit particles")
            if name in ("pillar-growth","pillar-reduced"):
                stages = {i["stage"] for p in samples for i in p["islands"]}
                assert stages == {0,1,2}, (name,stages)
                assert any(i["transition"] for p in samples for i in p["islands"]), (name,"no anchored dissolve")
                saved = json.loads((home / "biome-pillars.json").read_text())
                assert saved["/hearth-smoke/project-0"]["stage"] == 2, (name,"stage did not persist")
            if name == "pillar-moderate":
                assert all(i["density"] == 0 for p in samples for i in p["islands"]), (name,"moderate work enabled high orbit")
        if name.startswith("flow-") and spec.get("record_world"):
            from collections import Counter
            samples = [json.loads(p.read_text())["resonance_flow"] for p in sorted(frames.glob("*.json"))]
            assert samples, (name, "missing flow samples")
            for flow in samples:
                assert len(flow["packets"]) <= 6 and flow["pending"] <= 64, (name, flow)
                assert 0 <= flow["envelope"] <= 1, (name, flow)
                assert max(Counter(p["source"] for p in flow["packets"]).values(), default=0) <= 2, (name, flow)
                assert all(p["history"] <= 24 for p in flow["packets"]), (name, flow)
            if spec.get("idle") or spec.get("reduced") or spec.get("resonance_flow") is False:
                assert samples[-1]["births"] == 0, (name, "unexpected emission")
            else:
                assert samples[-1]["births"] > 0, (name, "no flow emitted")
            if spec.get("change") or spec.get("disconnect_after"):
                assert not samples[-1]["packets"], (name, "flow did not settle")
        if spec.get("chat_history"):
            rows = re.search(r"rows=(\d+) visible_rows=(\d+)", result.stdout)
            if rows:  # baseline builds predate windowing counters
                assert int(rows[2]) < 40, (name, "offscreen history is rendered", result.stdout)
            if spec.get("chat_expect"):
                assert spec["chat_expect"] in result.stdout, (name, result.stdout)
            if spec.get("chat_append"):
                assert f"items={spec['chat_history']+1} " in result.stdout, (name, "new reply was lost", result.stdout)
            if spec.get("chat_copy"):
                assert "copied:" in result.stdout, (name, "visible text selection no longer copies", result.stdout)
                assert "history-selection-complete=true" in result.stdout, (name, "copy lost unmounted history", result.stdout)
        if "paste_text" in spec:
            files = list((home / "attachments/companion").glob("paste-*.txt"))
            assert len(files) == int(spec["paste_file"]), (name, files)
            if files:
                attachment = files[0]
                assert attachment.read_bytes() == spec["paste_text"].encode(), (name, "pasted content changed")
                assert attachment.stat().st_mode & 0o777 == 0o600, (name, "paste is not private")
                import sqlite3
                with sqlite3.connect(home / "chat-pins.sqlite3") as connection:
                    saved = [json.loads(row[0]) for row in connection.execute("SELECT payload FROM drafts")]
                if spec.get("paste_send"):
                    texts = spec.get("sent_texts", [])
                    assert len(texts) == 1, (name, texts)
                elif spec.get("paste_queue"):
                    texts = [entry["text"] for draft in saved for entry in draft["queue"]]
                    assert len(texts) == 1 and not spec.get("sent_texts"), (name, texts)
                else:
                    texts = [draft["draft"] for draft in saved]
                assert any(str(attachment) in text and "Please review:" in text for text in texts), (name, texts)
                assert all(len(text) < 500 and "Pasted row" not in text for text in texts), (name, "paste was sent inline")
        if "saved_chat_draft" in spec:
            import sqlite3
            with sqlite3.connect(home / "chat-pins.sqlite3") as db:
                drafts=[json.loads(r[0])["draft"] for r in db.execute("SELECT payload FROM drafts")]
                assert spec["saved_chat_draft"] in drafts,(name,drafts)
        if spec.get("menu_expect"): assert spec["menu_expect"] in result.stdout,(name,result.stdout)
        if "toolbar_focus" in spec: assert f"toolbar: focused=Some({spec["toolbar_focus"]}) visible=true" in result.stdout, (name, result.stdout)
        if spec.get("menu_terminal"): assert "menu-chat:tH0" in result.stdout and "term_open=true" in result.stdout,(name,result.stdout)
        if spec.get("menu_scroll"):
            report = next(line for line in result.stdout.splitlines() if "menu: page="+spec["menu_scroll"] in line)
            assert "scroll=Point { x: 0px, y: 0px }" not in report and "scroll-world-stable=true" in result.stdout,(name,report)
        if name.startswith("ecology-"):
            ready = re.search(r"terrain_cached=(\d+)", result.stdout)
            assert ready and int(ready[1]) > 0, (name, "ecology capture preceded terrain upload")
        if spec.get("terrain"):
            generated = re.search(r"terrain_generated=(\d+) terrain_cached=(\d+)", result.stdout)
            assert generated and int(generated[2]) == 2, (name, "both satellite materials must be generated", result.stdout)
            # Panning, continuous zoom and walking never regenerate static terrain.
            assert int(generated[1]) <= 4, (name, "camera/animation regenerated terrain", result.stdout)
        # Navigation cases check input behavior; measure cache reuse separately
        # with the world exposed rather than covered by panels.
        if spec["count"] and not spec.get("change") and not spec.get("target"):
            assert int(renders[1]) < int(renders[2]), "Walking must not continuously redraw the Hearth"
        if spec.get("editor_expect"):
            assert "worktree-editor: "+spec["editor_expect"] in result.stdout, (name,result.stdout[-3000:])
        if spec.get("swirl"):
            # Motes painted: all but those just starting or ending their climb.
            painted = int(re.search(r"sky_swirl=(\d+)", result.stdout)[1]); low, high = spec["swirl"]
            assert low <= painted <= high, (name, painted)
        if spec.get("routine_form_expect"):
            saved_routines = json.loads((home / "routines.json").read_text())["routines"]
            assert len(saved_routines) == 1, (name, saved_routines)
            for field, expected_value in spec["routine_form_expect"].items():
                if field == "project":
                    expected_value = spec["routine_form_project"]
                assert saved_routines[0][field] == expected_value, (name, field, saved_routines[0])
        if "expected_sends" in spec:
            if spec.get("routine_history_expect"):
                import sqlite3
                with sqlite3.connect(home / "routine-history.sqlite3") as connection:
                    runs = [json.loads(row[0]) for row in connection.execute("SELECT payload FROM runs")]
                assert len(runs) == 1, (name, runs)
                record = runs[0]
                assert record["status"] == spec["routine_history_expect"], (name, record)
                sent = spec.get("sent_texts", [])
                assert len(sent) == 1 and sent[0].startswith("Check CI on main\n\nRoutine run: " + record["id"]), (name, sent)
                assert "waifu routine complete " + record["id"] in sent[0], (name, sent)
            else:
                assert spec.get("sent_texts", []) == spec["expected_sends"], (name, spec.get("sent_texts"))
        if spec.get("routine_launch_error"):
            import sqlite3
            with sqlite3.connect(home / "routine-history.sqlite3") as connection:
                rows = [json.loads(row[0]) for row in connection.execute("SELECT payload FROM runs")]
            assert [(r["status"], r["note"]) for r in rows] == [("failed", "waifu: test launch failed")], rows
        for text in spec.get("stdout_expect", []):
            # On a miss, the lines that speak of the same thing as well as the output's end.
            assert text in result.stdout, (name, text, [l for l in result.stdout.splitlines() if text.split("=")[0] in l][:4], result.stdout[-3000:])
        # A step that could not find what it names says so; the case must not pass for another reason.
        assert "step: click failed" not in result.stdout, (name, [l for l in result.stdout.splitlines() if l.startswith("step:")])
        if spec.get("detail_expect"):
            line = next(line for line in result.stdout.splitlines() if line.startswith("bestiary:"))
            assert spec["detail_expect"] in line, (name,line)
        if spec.get("bestiary_expect"):
            assert "bestiary: "+spec["bestiary_expect"] in result.stdout,(name,result.stdout[-2000:])
        if name == "combat-success":
            import sqlite3
            with sqlite3.connect(home / "metaprogression.sqlite3") as db:
                events=db.execute("SELECT event,instance,actor,occurred_at FROM defeat_events WHERE counted=1").fetchall()
                assert len(events)==1 and events[0][0]==events[0][1] and events[0][2]=="mina" and events[0][3]>0, (name,events)
        if "progress_expected" in spec:
            import sqlite3
            with sqlite3.connect(home / "metaprogression.sqlite3") as db:
                kills=db.execute("SELECT COALESCE(SUM(kills),0) FROM enemy_kills").fetchone()[0]
            assert kills==spec["progress_expected"],(name,kills,spec["progress_expected"])
        if spec.get("inventory_count"):
            data=json.loads((home/"key-items/library.json").read_text())
            art=[i.get("artifactId") for i in data["items"]]
            if name != "key-artifacts-picker-save":
                assert len(set(art))==min(128,spec["inventory_count"]),(name,"unbalanced artifact assignment")
            assert None not in art,(name,"missing artifact identity")
            expected_visible={"key-artifacts-search":1,"key-artifacts-empty":0,"key-artifacts-global":50}.get(name)
            if expected_visible is not None: assert f"visible={expected_visible} " in result.stdout,(name,"incorrect filter",result.stdout[-2000:])
            if name=="key-artifacts-picker": assert "picker=true" in result.stdout,(name,result.stdout[-1000:])
            if name=="key-artifacts-picker-escape": assert "picker=false" in result.stdout,(name,result.stdout[-1000:])
            if name=="key-artifacts-picker-save":
                assert data["revision"]==2 and sum(i.get("artifactAssignment")=="manual" for i in data["items"])==1,(name,data)
            if name=="key-artifacts-new-cancel":
                assert data["revision"]==1 and "editing=false" in result.stdout,(name,result.stdout[-1000:])
            if name=="key-artifacts-new": assert "editing=true" in result.stdout,(name,result.stdout[-1000:])
        assert (output / f"{name}.png").is_file(), "Build with --features selftest for screenshot checks"
        print(f"PASS {name}: {expected} busy, stage {band}, Hearth/field redraws {renders[1]}/{renders[2]}", flush=True)
        return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", nargs="*")
    parser.add_argument("--list", action="store_true", help="Print the names of the cases whose name has every word given, and stop")
    parser.add_argument("--output", type=Path, default=Path("/tmp/hearth-smoke-shots"))
    parser.add_argument("--binary", type=Path, help="Use an existing selftest build (for before/after comparisons)")
    options = parser.parse_args()
    # Every option a case sets is one this file reads somewhere.
    source = Path(__file__).read_text()
    read = set(re.findall(r"""spec(?:\.get|\.pop)?[\[(]["'](\w+)["']""", source)) | set(re.findall(r"""["'](\w+)["'] (?:not )?in spec\b""", source))
    unread = {(name, key) for name, spec in CASES.items() for key in spec if key not in read}
    assert not unread, f"Options no code reads: {sorted(unread)[:10]}"
    if options.list:
        print("\n".join(name for name in CASES if all(word in name for word in options.cases)))
        raise SystemExit(0)
    options.output.mkdir(parents=True, exist_ok=True)
    cases = options.cases or CASES
    for case in cases:
        if case not in CASES:
            parser.error(f"Unknown case {case}; choose from {', '.join(CASES)}")
    for case in cases:
        run(case, CASES[case], options.output, options.binary)
