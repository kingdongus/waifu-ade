# Installation

This preview supports macOS on Apple Silicon. Install Node 24+, Git, and
Xcode Command Line Tools (`xcode-select --install`) if needed. The installer
compiles a small Swift clipboard helper.

Install [herdr-core](https://github.com/herdrdev/herdr-core) (`hc`, Apache-2.0), which runs the agents' terminals:

```sh
curl -fsSL https://releases.herdr.dev/core/install.sh | sh
```

Waifu ADE needs herdr-core 0.1.22 or newer: older releases stop saving terminals after one failed
write, and every change then fails with "cannot save terminals: registry writer stopped". `hc update`
updates it; running terminals keep running. `waifu doctor` and the app's tab bar say when it is too old.

Install [Claude Code](https://claude.com/claude-code) or
[Codex CLI](https://github.com/openai/codex), then authenticate it in a terminal.
The app also supports [OpenCode 1.x](https://opencode.ai/v1/docs/). Install it with `npm install -g opencode-ai@1` and use `/connect` to configure a provider, then `waifu spawn opencode --cwd ~/code/your-project`.
For [Antigravity CLI](GUIDE.md#antigravity-cli), install `agy` and sign in. After installing Waifu ADE, run `waifu antigravity setup` from your own terminal.
See [tested versions and limitations](RELEASE.md). Provider usage costs are separate.

To build the app you also need a Rust toolchain (1.95 or newer, from
[rustup](https://rustup.rs)) and [Zig 0.17](https://ziglang.org/download/), which the
terminal emulator is built with. Put `zig` on your PATH or set `ZIG` to its path.

Clone, install the CLI and build the app:

```sh
git clone https://github.com/kingdongus/waifu-ade.git
cd waifu-ade
./install.sh                          # the waifu CLI and the helpers the app calls
cd app
cargo build --release -p companions   # the first build takes several minutes
./target/release/waifu-ade
```

Keep the checkout on disk: the launcher and helper scripts refer to it. Ensure
`~/.local/bin` is on your PATH; `waifu doctor` checks the setup.
`scripts/bundle-app.sh` builds an unsigned `Waifu ADE.app` and needs full Xcode.
To package the release binary built above without full Xcode, run these from the
checkout root. Launching the bundle gives macOS the app's name and icon:

```sh
BUNDLE_NO_BUILD=1 scripts/bundle-app.sh
open "app/target/bundle/Waifu ADE.app"
```

In the app, open Workshop → Projects & biomes → Manage projects…, choose a folder and a harness,
and the first waifu arrives. From a shell, `waifu spawn claude --cwd ~/code/your-project` does the
same (`codex`, `opencode`, `antigravity` after `waifu antigravity setup`, or `random`).

Click a waifu in the Hub to chat. Closing a chat leaves its agent running;
dismiss the waifu to stop it. These are real agents: review permissions and
changes as usual. Installation adds a Claude usage-status dispatcher, preserving
your existing status-line command. See [the guide](GUIDE.md) for retained data
and uninstall details.

To update, run `git pull` and `./install.sh` from the checkout, build the app again and restart it. Run `waifu doctor`
for setup diagnostics, `waifu ls` for active waifus, and `waifu roster` for
the full cast.
