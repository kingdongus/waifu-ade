# Installation

This preview supports macOS on Apple Silicon. Install Node 24+, Git, and
Xcode Command Line Tools (`xcode-select --install`) if needed. The installer
compiles a small Swift clipboard helper.

Install [Herdr](https://herdr.dev) and herdr-core:

```sh
curl -fsSL https://releases.herdr.dev/app/install.sh | sh
```

Install [Claude Code](https://claude.com/claude-code) or
[Codex CLI](https://github.com/openai/codex), then authenticate it in a terminal.
See [tested versions and limitations](RELEASE.md). Provider usage costs are separate.

Clone and install the mod (private-repository access is currently required):

```sh
git clone https://github.com/kingdongus/herdr-companions.git
cd herdr-companions
./install.sh
```

Keep the checkout on disk: the launcher and helper scripts refer to it. Ensure
`~/.local/bin` is on your PATH, restart Herdr to load fonts, then run:

```sh
waifu doctor
waifu spawn claude --cwd ~/code/your-project
# Or: waifu spawn codex --cwd ~/code/your-project
```

Click a companion in the Hub to chat. Closing a chat leaves its agent running;
dismiss the companion to stop it. These are real agents: review permissions and
changes as usual. Installation adds a Claude usage-status dispatcher, preserving
your existing status-line command. See [the guide](GUIDE.md) for retained data
and uninstall details.

To update, run `git pull` and `./install.sh` from the checkout. Run `waifu doctor`
for setup diagnostics, `waifu ls` for active companions, and `waifu roster` for
the full cast.
