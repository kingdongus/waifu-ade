# Connect Antigravity through an opt-in local plugin

The Hub needs a persistent interactive terminal, a stable conversation ID, the character's instructions and public turn events. Google's [CLI](https://antigravity.google/docs/cli/reference/) reads [hooks](https://antigravity.google/docs/hooks/?tab=cli) from installed plugins or from global or workspace files.

A user runs `waifu antigravity setup` once. It uses Google's plugin installer, leaving project files and shared hook definitions alone. We launch `agy --no-server` so each terminal owns its environment. A per-spawn marker and the terminal's current spawn record gate every hook. Only the root conversation can publish events. On the first model invocation the hook returns the private character context through `injectSteps`. It stays in the conversation across turns. The Inn uses `--conversation` for native resume.

The plugin subscribes to model invocations and Stop. Approvals remain in the native terminal. Hooks do not carry the full reply, so we read a bounded tail of that conversation's local CLI transcript, filtering to completed model responses since the prompt. The Archive stores only public chat text and session metadata, using the same record format as OpenCode. Transcript fields are an implementation detail of the CLI. Recheck a real prompt, a tool call, interruption and resume when upgrading it.
