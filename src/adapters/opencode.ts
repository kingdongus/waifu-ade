// OpenCode 1.x: a per-process plugin streams public messages and approvals.
// User providers, models, tools and permissions keep their normal configuration.
import { pathToFileURL } from "node:url";
import { join, dirname } from "node:path";
import { chmodSync, mkdirSync, writeFileSync } from "node:fs";
import { companionPrompt } from "../instructions.ts";
import { REPO, paths, stateDir, imagesDir } from "../paths.ts";
import type { Adapter, TapResult } from "./types.ts";

export const opencode: Adapter = {
  id: "opencode",
  program: "opencode",
  launch(ctx) {
    let inline: Record<string, any> = {};
    if (process.env.OPENCODE_CONFIG_CONTENT) {
      inline = JSON.parse(process.env.OPENCODE_CONFIG_CONTENT);
      if (!inline || typeof inline !== "object" || Array.isArray(inline)) throw new Error("OPENCODE_CONFIG_CONTENT must be a JSON object.");
    }
    const pluginUrl = pathToFileURL(join(REPO, "src/opencode-plugin.ts")).href;
    const config = {
      // OpenCode's "update available" dialog opens over the prompt a moment after start, and the Enter that
      // sends a waifu her first message confirms the update instead: the message is lost and OpenCode
      // upgrades itself. A companion's session does not check for updates; `opencode` started by hand still
      // does. (`autoupdate` is the name both OpenCode 1 and 2 read.) A setting given for this launch wins.
      autoupdate: false,
      ...inline,
      // A companion can spawn another one: replace the inherited bridge rather
      // than loading its parent's persona and event writer into the new process.
      plugin: [
        ...(inline.plugin ?? []).filter((p: any) => (Array.isArray(p) ? p[0] : p) !== pluginUrl),
        [
          pluginUrl,
          {
            tap: ctx.tap,
            spawn: ctx.spawn,
            character: ctx.character.id,
            stateDir: stateDir(),
            imagesDir: imagesDir(),
            prompt: companionPrompt(ctx.character, ctx.project ?? ctx.cwd),
          },
        ],
      ],
    };
    // Keep private instructions/provider settings out of terminal argv snapshots.
    const settingsFile = paths.settings(ctx.spawn);
    mkdirSync(dirname(settingsFile), { recursive: true, mode: 0o700 });
    writeFileSync(settingsFile, JSON.stringify(config), { mode: 0o600 });
    chmodSync(settingsFile, 0o600);
    return {
      argv: ["opencode", ...ctx.extra, ...(ctx.initialTask ? ["--prompt", ctx.initialTask] : [])],
      prefix: ["/bin/sh", join(REPO, "bin/companion-opencode"), settingsFile],
      settingsFile,
    };
  },
  tap({ event, stdin }): TapResult {
    if (event !== "sync") return {};
    try {
      const p = JSON.parse(stdin);
      return {
        ...(p.episode &&
        ["working", "waiting", "needs_input", "blocked", "succeeded", "failed", "cancelled", "unknown"].includes(p.episode.state) &&
        (!p.episode.id || typeof p.episode.id === "string")
          ? { episode: p.episode }
          : {}),
        ...(["idle", "working", "blocked", "done", "error"].includes(p.status) ? { status: p.status } : {}),
        ...(p.you?.id && typeof p.you.text === "string" ? { you: p.you } : {}),
        ...(Array.isArray(p.says) ? { says: p.says.filter((m: any) => m?.id && typeof m.text === "string") } : {}),
        ...(Array.isArray(p.activity) ? { activity: p.activity } : {}),
        ...(p.end ? { end: {} } : {}),
      };
    } catch {
      return {};
    }
  },
};
