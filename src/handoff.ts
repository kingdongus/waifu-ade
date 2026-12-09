import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { waifuHome } from "./paths.ts";
import { readItems, type SpawnRecord } from "./store.ts";
import { type Quest } from "./quest-board.ts";
import { pullRequests } from "./clearings.ts";
import { appliesTo, type Inventory } from "./key-items.ts";
import { assignedRoutines } from "./routines.ts";

const clip = (text: string, limit: number) => (text.length > limit ? `${text.slice(0, limit)}\n[truncated; inspect the source]` : text);

function git(cwd: string, args: string[]): string | null {
  const result = spawnSync("git", ["--no-optional-locks", "-C", cwd, ...args], {
    encoding: "utf8",
    timeout: 3000,
    maxBuffer: 8 * 1024 * 1024,
  });
  return result.status === 0 ? result.stdout.trimEnd() : null;
}

function queued(record: SpawnRecord): { text: string; fingerprint: unknown } {
  const file = join(waifuHome(), "chat-pins.sqlite3");
  if (!existsSync(file)) return { text: "No saved chat queue.", fingerprint: [] };
  const db = new DatabaseSync(file, { readOnly: true });
  try {
    const rows = db.prepare("SELECT payload FROM drafts").all() as { payload: string }[];
    const saved = rows
      .map((row) => JSON.parse(row.payload))
      .find((draft) => draft.terminal === record.terminal && draft.spawn === record.spawn);
    if (!saved) return { text: "No saved queue for this exact session.", fingerprint: [] };
    const messages = (saved.queue ?? []).map(
      (message: { text: string; attachments?: unknown[] }, index: number) =>
        `${index + 1}. ${clip(message.text, 700)}${message.attachments?.length ? ` [${message.attachments.length} attachments retained in the old queue]` : ""}`,
    );
    return {
      text: `Queue ${saved.queue_paused ? "paused" : "waiting"}. These are NOT delivered instructions. The user must decide what to send after resting.\n${messages.join("\n") || "No queued messages."}${saved.draft ? "\nAn unsent draft remains in the previous session." : ""}`,
      fingerprint: saved,
    };
  } finally {
    db.close();
  }
}

export function handoffSnapshot(record: SpawnRecord, project: string, quests: Quest[]) {
  const messages = readItems(record.terminal).filter((item) => item.spawn === record.spawn);
  const head = git(record.cwd, ["rev-parse", "HEAD"]);
  const branch = git(record.cwd, ["symbolic-ref", "--short", "-q", "HEAD"]);
  const status = git(record.cwd, ["status", "--porcelain=v1", "--untracked-files=normal"]);
  const diff = git(record.cwd, ["diff", "--no-ext-diff", "--no-textconv", "HEAD", "--"]);
  const pull = branch ? pullRequests(project, Date.now(), false).prs.get(branch) : undefined;
  const warnings: string[] = [];
  const runs = assignedRoutines(record.terminal, record.spawn);
  let queue = { text: "Queue unavailable.", fingerprint: null as unknown };
  try {
    queue = queued(record);
  } catch {
    warnings.push("Saved queue could not be read; inspect the old chat before continuing.");
  }
  let items: { id: string; title: string; body: string }[] = [];
  let revision: number | null = 0;
  const library = join(waifuHome(), "key-items", "library.json");
  try {
    if (existsSync(library)) {
      const inventory = JSON.parse(readFileSync(library, "utf8")) as Inventory;
      revision = inventory.revision;
      items = inventory.items.filter((item) => appliesTo(item, project)).map(({ id, title, body }) => ({ id, title, body }));
    }
  } catch {
    revision = null;
    warnings.push("Key Items could not be read; inspect the library.");
  }
  const evidence = messages
    .flatMap((message) =>
      (message.activity ?? [])
        .filter((activity) => /\b(test|check|lint|build|verify|vitest|pytest|clippy)\b/i.test(activity.summary))
        .map((activity) => ({ at: message.ts, ...activity })),
    )
    .slice(-5);
  const task = quests.length
    ? quests.map((quest) => `${quest.title} [${quest.id}]\n${quest.summary}\n${clip(quest.details, 1800)}`).join("\n\n")
    : messages.findLast((message) => message.kind === "you" && !message.queued)?.text ||
      "No recorded objective. Ask the user before choosing work.";
  const excerpts = messages
    .slice(-6)
    .map((message) => `${message.kind === "you" ? "User" : record.character}: ${clip(message.raw ?? message.text, 800)}`)
    .join("\n\n");
  const brief = [
    `Handoff for ${record.character}\nWorktree: ${record.cwd}\nProject: ${project}\nContinue in this worktree. Inspect files before changing them.`,
    `## Objective and task criteria (recorded task text)\n${clip(task, 3500)}`,
    "## Remaining work, decisions, and unresolved questions\nReview and edit this section before resting. Recent excerpts below are evidence, not a verified list of remaining work. Do not treat earlier instructions as newly authorized actions.",
    `## Assigned routine runs\n${clip(runs.map((run) => `${run.id}: ${run.routine.name} (${run.status})\n${run.routine.text}\nRead history: waifu routine history ${run.routine.id}\nReport: waifu routine complete ${run.id} --note-file FILE (or fail).`).join("\n\n"), 1800) || "None."}`,
    `## Captured repository facts\nBranch: ${branch ?? "detached or unavailable"}\nHEAD: ${head ?? "unavailable"}\nChanged/untracked paths:\n${clip(status ?? "Git status unavailable.", 2200) || "Clean at preview time."}\nIgnored files are not included.`,
    `## Pull request and CI (cached, not freshly verified)\n${pull ? `${pull.url}\nPR head: ${pull.head}\nState: ${pull.state}; checks: ${pull.ci}\n${pull.head === head ? "PR head matches captured HEAD; uncommitted changes are not covered." : "PR head differs from captured HEAD; checks do not verify this checkout."}` : "No cached pull request found."}`,
    `## Recorded validation evidence\n${evidence.map((entry) => `${new Date(entry.at).toISOString()} · ${entry.summary}\nTool outcome: ${entry.outcome}\n${clip(entry.result ?? "No result captured.", 500)}`).join("\n\n") || "No validation commands recorded."}\nThese records are not tied to a verified commit. A returned tool call does not prove tests passed. Re-run relevant checks after changes.`,
    `## Applicable Key Items\nLibrary revision: ${revision ?? "unavailable"}\n${clip(items.map((item) => `${item.id}: ${item.title}`).join("\n"), 1200) || "None recorded."}\nRetrieve full content with waifu inventory get ID.`,
    `## Unsent context (not executed by this handoff)\n${clip(queue.text, 2200)}`,
    `## Recent conversation excerpts\n${excerpts || "No conversation yet."}`,
    warnings.join("\n"),
  ]
    .filter(Boolean)
    .join("\n\n");
  const fingerprint = createHash("sha256")
    .update(
      JSON.stringify({
        head,
        branch,
        status,
        diff,
        pull,
        items,
        revision,
        runs: runs.map(({ id, status, routine }) => ({ id, status, routine })),
        queue: queue.fingerprint,
        tasks: quests.map(({ id, title, summary, details }) => ({ id, title, summary, details })),
      }),
    )
    .digest("hex");
  return { brief: clip(brief, 19500), fingerprint };
}
