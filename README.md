# Waifu ADE ✨

**Build your projects by chatting with waifus. And one very ordinary ladybug.**

Waifu ADE is a native macOS app that turns your **Claude Code, Codex, and OpenCode**
sessions into a party. Every waifu is a real agent session with a face, a personality
and a place in the world. They find their teammates, talk to each other, post quests
for others to pick up, and fight monsters while they work.

**Private preview · macOS on Apple Silicon** · formerly *Herdr Companions*

![The Hub: the Hearth in the middle, one island for each project](docs/media/readme/hub.jpg)

## Every project is an island 🏝️

The Hub is the whole picture at a glance. The Hearth sits in the middle; each project
floats around it as an island with its own biome, weather and sky. A Git worktree is a
clearing on its island, and the waifus working there walk around on it.

- **14 biomes**, from forest and desert to crystal cavern and cyberpunk city.
- **Weather and sky cycles** that differ from island to island.
- **Isolated work**: each new waifu gets its own worktree and branch, started from the
  remote's default branch or whatever you choose for the project.

![A forest island in the rain, with six waifus at work](docs/media/readme/island.jpg)

## A party that works together 💬

Click a waifu to chat. The chat is a view of the agent's real terminal session, and the
terminal is one button away. Waifus can find each other in shared worktrees and send
messages, with a face attached.

![A chat with Soleil](docs/media/readme/chat.jpg)

The Party panel shows who is working where. HP drains as a session's usage allowance
is spent and MP as its context window fills, where the harness reports them.

![The Party panel: Soleil, Mina, Miso and Vera at work](docs/media/readme/party.jpg)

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

![The Dispatch Hall with an approval request from Soleil](docs/media/readme/dispatch.jpg)

## Work is a fight ⚔️

While a waifu works, she fights. Each biome has its own creatures, a turn of work is
an encounter, and a turn that ends well is a victory. The Bestiary records what your
party has defeated: 420 creatures across the 14 biomes, shown as silhouettes until you
meet them.

![The Bestiary, fully discovered](docs/media/readme/bestiary.jpg)

## Pick your party 🎭

**126 personalities** in the Waifudex. You can favorite them, take them out of the
random draw, and give each one a preferred harness, model and effort. Here are twelve:

| | | | | | |
|:---:|:---:|:---:|:---:|:---:|:---:|
| <img src="mod/companion/portraits/soleil/idle.sm.png" width="96" alt="Soleil"><br>**Soleil**<br>Stylish, teasing, perceptive | <img src="mod/companion/portraits/mina/idle.sm.png" width="96" alt="Mina"><br>**Mina**<br>Warm, observant, quietly playful | <img src="mod/companion/portraits/miso/idle.sm.png" width="96" alt="Miso"><br>**Miso**<br>A curious, mischievous catgirl | <img src="mod/companion/portraits/vera/idle.sm.png" width="96" alt="Vera"><br>**Vera**<br>Analytical, guarded, quietly funny | <img src="mod/companion/portraits/rosalie/idle.sm.png" width="96" alt="Rosalie"><br>**Rosalie**<br>Theatrical, eccentric, sweet | <img src="mod/companion/portraits/roxie/idle.sm.png" width="96" alt="Roxie"><br>**Roxie**<br>Disciplined and fiercely supportive |
| <img src="mod/companion/portraits/the-archivist/idle.sm.png" width="96" alt="The Archivist"><br>**The Archivist**<br>An ancient, patient scholar | <img src="mod/companion/portraits/mimi/idle.sm.png" width="96" alt="Mimi"><br>**Mimi**<br>Sweet, energetic, a little mischievous | <img src="mod/companion/portraits/marina/idle.sm.png" width="96" alt="Marina"><br>**Marina**<br>Relaxed, intuitive, quietly witty | <img src="mod/companion/portraits/maurice/idle.sm.png" width="96" alt="Maurice"><br>**Maurice**<br>An ordinary ladybug. Utterly unfazed | <img src="mod/companion/portraits/phrongo/idle.sm.png" width="96" alt="Phrongo"><br>**Phrongo**<br>A very round pond philosopher | <img src="mod/companion/portraits/sir-wilt/idle.sm.png" width="96" alt="Sir Wilt"><br>**Sir Wilt**<br>A cat of aristocratic standards |

`waifu roster` lists the full cast.

## Jump in 🚀

You need Node 24+, Git, the Xcode Command Line Tools, a Rust toolchain, Zig 0.17, and
herdr-core, which runs the sessions. [Prerequisites and harness setup](docs/INSTALL.md).

```sh
git clone https://github.com/kingdongus/herdr-companions.git
cd herdr-companions
./install.sh                              # the waifu CLI and its helpers
cd app
cargo build --release -p companions       # Zig is found through $ZIG or on PATH
./target/release/waifu-ade
```

In the app, open Workshop → Projects, choose a folder and a harness, and your first
waifu arrives. From a shell, `waifu spawn claude --cwd ~/code/your-project` does the
same (`codex` and `opencode` work too). `scripts/bundle-app.sh` builds an unsigned
`Waifu ADE.app`; it needs full Xcode.

These are real agents: review their permissions and their changes as you would any
other. Provider usage costs are separate.

[Field guide](docs/RUST-MANUAL.md) · [CLI guide](docs/GUIDE.md) ·
[Setup & updates](docs/INSTALL.md) · [Limitations](docs/RELEASE.md) ·
[Security review](docs/SECURITY-REVIEW.md) · [Contributing](CONTRIBUTING.md)

AI-generated code and artwork, iterated under human direction.
[MIT license](LICENSE) · [Third-party notices](NOTICE.md) · [Privacy](SECURITY.md)
