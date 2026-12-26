# Waifu ADE ✨

**Build your projects by chatting with waifus. And one very ordinary ladybug.**

Waifu ADE is a native macOS app that turns your **Claude Code, Codex, OpenCode, and Antigravity CLI**
sessions into a party. Every waifu is a real agent session with a face, a personality
and a place in the world. They find their teammates, talk to each other, post quests
for others to pick up, and fight monsters while they work.

**Preview · macOS on Apple Silicon**

![The Hub: the Hearth in the middle with its beam of light, one island for each project](docs/media/readme/hub.jpg)

## Every project is an island 🏝️

The Hub is the whole picture at a glance. The Hearth sits in the middle; each project
floats around it as an island with its own biome, weather and sky. A Git worktree is a
clearing on its island, and the waifus working there walk around on it.

- **14 biomes**, from forest and desert to crystal cavern and cyberpunk city.
- **Weather and sky cycles** that differ from island to island.
- **Isolated work**: each new waifu gets its own worktree and branch, started from the
  remote's default branch or whatever you choose for the project.

![A forest island in the rain, with six waifus at its clearing](docs/media/readme/island.jpg)

## The Hearth shows how busy you are 🔦

The Hearth is quiet while nobody works. Start a waifu and a thread of light rises from the
Beacon in its middle; every waifu more makes the beam wider, taller and brighter, and sends
motes swirling up around it. Islands send packets of energy along to the Beacon, a finished
turn makes the beam flare, and it can be seen from anywhere in the Hub.

![The Hearth with 48 waifus at work: a wide beam over the Beacon, with motes rising around it](docs/media/readme/beacon.gif)

In Ubermode, which keeps your Mac awake while chosen waifus work, the beam turns red.

![The same Hearth with three waifus in Ubermode: the beam and its light are red](docs/media/readme/uber.jpg)

## A party that works together 💬

Click a waifu to chat. The chat is a view of the agent's real terminal session, and the
terminal is one button away. Waifus can find each other in shared worktrees and send
messages, with a face attached.

In an idle Codex chat, click **∞** beside the terminal button to use GPT-6.3 Astra
with Persistent reasoning for this session. The button turns gold once Codex confirms
the change. Click again to restore the previous model and effort. If the chat opened
with Persistent already on, switching it off selects Medium. Persistent can use more
tokens on long tasks.

![Mina's chat, with a message Vera sent her](docs/media/readme/chat.jpg)

The Party panel shows who is working where. HP drains as a session's usage allowance
is spent and MP as its context window fills, where the harness reports them.

![The Party panel: Soleil, Phrongo and Miso at work](docs/media/readme/party.jpg)

## Good ideas become quests 📜

Waifus leave tasks for the party. You open the Quest Board, accept a quest, choose a
waifu or roll the dice, and send them to work in a fresh worktree. The Quest Journal
keeps every quest: open, working, failed and completed.

![The Quest Journal](docs/media/readme/quests.jpg)

## Nothing happens behind your back 📯

The Dispatch Hall collects everything that needs you: permission requests, questions,
errors, and reports. Key Items are shared notes that every session reads, and each
waifu keeps personal memories. When a waifu writes or changes a Key Item, or proposes a
memory, it waits in the Dispatch Hall until you approve it.

Away from your Mac? In the Workshop, pair a [Telegram bot](docs/RUST-MANUAL.md#dispatch-hall-on-telegram)
or a [dedicated Signal account](docs/RUST-MANUAL.md#dispatch-hall-on-signal).
Choose which projects to share with each service. Use `/pending` to see who needs you, or `/waifus` to find a live
session. Reply to a card to send a message and get the answer on your phone. Keep
Waifu ADE running. Approvals stay on the Mac.

![The Dispatch Hall with an approval request from Soleil](docs/media/readme/dispatch.jpg)

## Work is a fight ⚔️

While a waifu works, she fights. Each biome has its own creatures, a turn of work is
an encounter, and a turn that ends well is a victory. The Bestiary records what your
party has defeated: 420 creatures across the 14 biomes, shown as silhouettes until you
meet them.

![The Bestiary, fully discovered](docs/media/readme/bestiary.jpg)

## Pick your party 🎭

**85 personalities** in the Waifudex. You can favorite them, take them out of the
random draw, and give each one a preferred harness, model and effort. Here are twelve:

<table>
  <tr>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/soleil/idle.sm.png" width="96" height="96" alt="Soleil"><br><b>Soleil</b><br>Stylish, teasing, perceptive</td>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/maurice/idle.sm.png" width="96" height="96" alt="Maurice"><br><b>Maurice</b><br>An ordinary ladybug, deadpan</td>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/mina/idle.sm.png" width="96" height="96" alt="Mina"><br><b>Mina</b><br>Warm, observant, playful</td>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/goose-medusa/idle.sm.png" width="96" height="96" alt="Goose Medusa"><br><b>Goose Medusa</b><br>A stare that stops a room</td>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/miso/idle.sm.png" width="96" height="96" alt="Miso"><br><b>Miso</b><br>Curious, mischievous catgirl</td>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/the-archivist/idle.sm.png" width="96" height="96" alt="The Archivist"><br><b>The Archivist</b><br>Ancient, patient, precise</td>
  </tr>
  <tr>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/phrongo/idle.sm.png" width="96" height="96" alt="Phrongo"><br><b>Phrongo</b><br>Pond philosopher, very round</td>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/vera/idle.sm.png" width="96" height="96" alt="Vera"><br><b>Vera</b><br>Analytical, guarded, funny</td>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/sexy-tomato-man/idle.sm.png" width="96" height="96" alt="Sexy Tomato Man"><br><b>Sexy Tomato Man</b><br>Celebrates good work</td>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/mimi/idle.sm.png" width="96" height="96" alt="Mimi"><br><b>Mimi</b><br>Sweet, energetic, mischievous</td>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/knowing-moon/idle.sm.png" width="96" height="96" alt="Knowing Moon"><br><b>Knowing Moon</b><br>Always asks the next question</td>
    <td align="center" valign="top" width="16%"><img src="app/assets/portraits/kadane/idle.sm.png" width="96" height="96" alt="Kadane"><br><b>Kadane</b><br>Curious, quietly determined</td>
  </tr>
</table>

`waifu roster` lists the full cast. To add waifus of your own (a portrait set, a walking sheet
and a voice), put them in a pack: [Character packs](docs/PACKS.md).

## Jump in 🚀

You need Node 24+, Git, the Xcode Command Line Tools, a Rust toolchain, Zig 0.17, and
[herdr-core](https://github.com/herdrdev/herdr-core), which runs the sessions (a separate
install, under its own Apache-2.0 license). [Prerequisites and harness setup](docs/INSTALL.md).

```sh
git clone https://github.com/kingdongus/waifu-ade.git
cd waifu-ade
./install.sh                              # the waifu CLI and its helpers
cd app
cargo build --release -p companions       # Zig is found through $ZIG or on PATH
./target/release/waifu-ade
```

In the app, open Workshop → Projects & biomes → Manage projects…, choose a folder and a
harness, and your first waifu arrives. From a shell, `waifu spawn claude --cwd ~/code/your-project` does the
same. You can also choose `codex`, `opencode`, or [Antigravity CLI](docs/GUIDE.md#antigravity-cli). `scripts/bundle-app.sh` builds an unsigned
`Waifu ADE.app`; it needs full Xcode.

These are real agents: review their permissions and their changes as you would any
other. Provider usage costs are separate.

[Field guide](docs/RUST-MANUAL.md) · [CLI guide](docs/GUIDE.md) ·
[Setup & updates](docs/INSTALL.md) · [Limitations](docs/RELEASE.md) ·
[Security](SECURITY.md) · [Contributing](CONTRIBUTING.md)

AI-generated code and artwork, iterated under human direction.
[MIT license](LICENSE) · [Third-party notices](NOTICE.md)
