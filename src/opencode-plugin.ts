// Loaded by OpenCode (Bun), not by the companion CLI. Keep this module independent
// of the Node-only backend. Completed events cross an argv/stdin bridge; token
// deltas and reasoning never start processes or enter the companion transcript.
import { execFile } from "node:child_process";
import { appendFile, mkdir, readFile, rename, rm, stat, writeFile } from "node:fs/promises";
import { join, dirname, resolve } from "node:path";
import { randomUUID } from "node:crypto";
import { gated } from "./heavy.ts";

interface Options {
  tap: string[];
  spawn: string;
  character: string;
  stateDir: string;
  imagesDir?: string;
  prompt: string;
  /** The `waifu` launcher that heavy shell commands are gated with; empty: they are not. */
  gate?: string;
}
interface Request {
  id: string;
  sessionID: string;
  permission?: string;
  patterns?: string[];
  always?: string[];
  metadata?: any;
  questions?: any[];
}
const clip = (s: unknown, n: number) => String(s ?? "").slice(0, n);
const safe = (s: string) => s.replace(/[^A-Za-z0-9_-]/g, "_");

export default async function companionPlugin({ client }: { client: any }, options: Options) {
  const terminal = process.env.HC_TERMINAL_ID;
  if (!terminal || !/^[A-Za-z0-9_-]+$/.test(terminal) || !options?.spawn) return {};
  const { spawn, character, stateDir } = options;
  const file = (dir: string, id = terminal) => join(stateDir, dir, `${safe(id)}.json`);
  const read = async (path: string) => {
    try {
      return JSON.parse(await readFile(path, "utf8"));
    } catch {
      return null;
    }
  };
  const live = async () => (await read(file("spawns")))?.spawn === spawn;
  const write = async (path: string, value: unknown) => {
    await mkdir(dirname(path), { recursive: true, mode: 0o700 });
    const tmp = `${path}.${randomUUID()}.tmp`;
    await writeFile(tmp, JSON.stringify(value), { mode: 0o600 });
    await rename(tmp, path);
  };
  const log = async (e: unknown) => {
    try {
      await appendFile(join(stateDir, "tap.log"), `${new Date().toISOString()} opencode: ${String(e)}\n`, { mode: 0o600 });
    } catch {}
  };
  const tap = async (event: string, data: unknown = {}) => {
    const [program, ...prefix] = options.tap;
    // execFile has no stdin option; write it explicitly. Never interpolate into a shell.
    return await new Promise<string>((resolve, reject) => {
      const child = execFile(
        program,
        [...prefix, "opencode", event, "--character", character, "--spawn", spawn],
        { timeout: 10_000, maxBuffer: 1024 * 1024, env: { ...process.env, COMPANION_STATE_DIR: stateDir } },
        (error, stdout) => (error ? reject(error) : resolve(stdout)),
      );
      child.stdin?.on("error", () => {});
      child.stdin?.end(JSON.stringify(data));
    });
  };
  let queue = Promise.resolve();
  const serial = (job: () => Promise<void>) => {
    queue = queue.then(job).catch(log);
    return queue;
  };
  let root = "",
    turn = "",
    failed = false,
    stopped = false,
    capacity = 0,
    disposed = false;
  const archive = async (row: unknown) => {
    const folder = join(stateDir, "transcripts", "opencode");
    await mkdir(folder, { recursive: true, mode: 0o700 });
    await appendFile(join(folder, `${safe(root)}.jsonl`), JSON.stringify(row) + "\n", { mode: 0o600 });
  };
  const children = new Map<string, string>();
  const activity = new Map<string, any>();
  // What each of the session's replies cost, by message: a reply is reported again as it grows.
  const spent = new Map<string, { input: number; cached: number; cacheWrite: number; output: number; cost?: number }>();
  // Whether the replies made before this plugin started (a resumed session) have been added.
  const seeded = new Set<string>();
  let lastMana: { capacity: number; used: number; remaining: number } | null = null;
  const count = (v: unknown) => (typeof v === "number" && Number.isFinite(v) && v >= 0 ? v : 0);
  const spend = (info: any) => {
    if (info?.role !== "assistant" || !info.tokens || typeof info.id !== "string") return;
    spent.set(info.id, {
      input: count(info.tokens.input),
      cached: count(info.tokens.cache?.read),
      cacheWrite: count(info.tokens.cache?.write),
      output: count(info.tokens.output) + count(info.tokens.reasoning),
      cost: Number.isFinite(info.cost) && info.cost >= 0 ? info.cost : undefined,
    });
  };
  const emitted = new Set<string>();
  const requests = new Map<string, Request>();
  const handedOff = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const askId = (id: string) => `opencode-${safe(spawn)}-${safe(id)}`;
  const belongs = (id: string) => id === root || children.has(id);
  const sync = (data: any) => tap("sync", { ...data, ...(data.episode ? { episode: { id: turn, ...data.episode } } : {}) });
  const clearAsk = async (id?: string) => {
    const current = await read(file("asks"));
    if (current?.spawn === spawn && (!id || current.id === askId(id))) await rm(file("asks"), { force: true });
  };
  const present = async () => {
    if (!(await live())) return;
    const req = [...requests.values()].find((r) => !handedOff.has(r.id));
    if (!req) {
      await clearAsk();
      return;
    }
    const questions = req.questions?.map((q) => ({
      question: q.question,
      header: q.header,
      options: q.options,
      multiSelect: !!q.multiple,
    }));
    await write(file("asks"), {
      id: askId(req.id),
      ts: Date.now(),
      spawn,
      tool: questions ? "Question" : req.permission,
      summary: questions
        ? questions.map((q) => q.question).join("\n")
        : clip(req.metadata?.command ?? req.patterns?.join("\n") ?? req.permission, 1000),
      canAlways: !questions && !!req.always?.length,
      ...(questions ? { questions } : {}),
    });
    schedule();
  };
  // The injected SDK client has an in-process transport in `opencode run` and
  // authenticated HTTP in the TUI. Reuse it, never invent a localhost server or
  // drop its auth/directory headers. 1.x's legacy SDK omits the question methods.
  const questionReply = async (req: Request, answers?: string[][]) => {
    if (client.question)
      return answers
        ? client.question.reply({ path: { requestID: req.id }, body: { answers }, throwOnError: true })
        : client.question.reject({ path: { requestID: req.id }, throwOnError: true });
    return client._client.post({
      url: `/question/${encodeURIComponent(req.id)}/${answers ? "reply" : "reject"}`,
      ...(answers ? { body: { answers }, bodySerializer: JSON.stringify, headers: { "Content-Type": "application/json" } } : {}),
      throwOnError: true,
    });
  };
  const poll = async () => {
    if (disposed || !(await live())) {
      requests.clear();
      await clearAsk();
      return;
    }
    for (const req of requests.values()) {
      const path = file("answers", askId(req.id));
      const record = await read(path);
      if (!record) continue;
      const answer = record.answer;
      if (answer === "terminal") {
        handedOff.add(req.id);
        await rm(path, { force: true });
        await clearAsk(req.id);
        await present();
        continue;
      }
      if (req.questions) {
        if (answer === "deny") await questionReply(req);
        else if (
          answer?.answers &&
          req.questions.every((q) => typeof answer.answers[q.question] === "string" && answer.answers[q.question].trim())
        ) {
          await questionReply(
            req,
            req.questions.map((q) => {
              const value = answer.answers[q.question];
              // The chat encodes multi-choice labels as comma-separated text.
              const selected = q.multiple ? q.options.filter((o: any) => value.split(", ").includes(o.label)).map((o: any) => o.label) : [];
              return selected.length ? selected : [value];
            }),
          );
        } else continue; // Never turn an unanswered question into approval.
      } else if (["allow", "always", "deny"].includes(answer) && (answer !== "always" || req.always?.length)) {
        await client.postSessionIdPermissionsPermissionId({
          path: { id: req.sessionID, permissionID: req.id },
          body: { response: answer === "allow" ? "once" : answer === "deny" ? "reject" : "always" },
          throwOnError: true,
        });
      } else continue;
      await rm(path, { force: true });
      requests.delete(req.id);
      handedOff.delete(req.id);
      await clearAsk(req.id);
      await sync({ status: requests.size ? "blocked" : "working" });
      await present();
    }
  };
  function schedule() {
    if (timer || disposed || !requests.size) return;
    timer = setTimeout(() => {
      timer = undefined;
      void serial(poll).finally(schedule);
    }, 250);
    timer.unref?.();
  }
  const say = async (id: string, text: string, ts?: number) => {
    if (!text.trim() || emitted.has(id)) return;
    emitted.add(id);
    // Bounded de-duplication: old turns already live in the durable chat log.
    if (emitted.size > 2048) emitted.delete(emitted.values().next().value!);
    await archive({ type: "reply", id, text, ts: ts ?? Date.now() });
    await sync({ says: [{ id, text, turn, face: "working", ...(ts ? { ts } : {}) }], activity: [...activity.values()].slice(-60) });
  };
  return {
    async dispose() {
      disposed = true;
      if (timer) clearTimeout(timer);
      await queue;
      await clearAsk();
    },
    // A heavy shell command waits for room in the memory and processor allocations (`waifu gate; <command>`).
    async "tool.execute.before"(input: any, output: any) {
      if (input?.tool !== "bash" || typeof output?.args?.command !== "string") return;
      if (!options.gate) return;
      const next = gated(output.args.command, options.gate);
      if (next) output.args.command = next;
    },
    async "chat.message"(input: any, output: any) {
      await serial(async () => {
        const session = (await client.session.get({ path: { id: input.sessionID } }))?.data;
        if (session?.parentID) return;
        // Another session's replies are not this one's spending.
        if (root !== input.sessionID) {
          spent.clear();
          seeded.clear();
          children.clear();
          lastMana = null;
        }
        root = input.sessionID;
        turn = output.message.id;
        failed = false;
        stopped = false;
        activity.clear();
        // Keep known children across turns: OpenCode can resume a task session
        // without publishing another session.created event.
        requests.clear();
        handedOff.clear();
        await clearAsk();
        // TUI paste expansion appends a space after pasted content. Strip only
        // trailing whitespace so attachment markers and pending-chat matching
        // survive, while the user's internal line breaks remain intact.
        const text = output.parts
          .filter((p: any) => p.type === "text" && !p.synthetic && !p.ignored)
          .map((p: any) => p.text)
          .join("\n")
          .replace(/\r\n?/g, "\n")
          .trimEnd();
        await tap("session", { id: root });
        await archive({
          type: "session",
          id: root,
          cwd: session?.directory ?? "",
          companion: { terminal, spawn, character },
          ts: output.message.time.created,
        });
        await archive({ type: "prompt", id: turn, text, ts: output.message.time.created });
        await sync({ status: "working", you: { id: turn, text, ts: output.message.time.created } });
        // Give vision models the actual pasted PNG, not just its Markdown path.
        // Only the application's explicit UUID attachment links are eligible.
        if (options.imagesDir)
          for (const match of text.matchAll(/^!\[Attached image\]\(<([^<>\r\n]+\/([a-f0-9-]{36}\.png))>\)$/gm)) {
            if (resolve(match[1]) !== join(resolve(options.imagesDir), match[2])) continue;
            try {
              if ((await stat(match[1])).size > 20 * 1024 * 1024) continue;
              const bytes = await readFile(match[1]);
              output.parts.push({
                type: "file",
                id: `prt_${randomUUID().replaceAll("-", "")}`,
                sessionID: root,
                messageID: turn,
                mime: "image/png",
                filename: match[2],
                url: `data:image/png;base64,${bytes.toString("base64")}`,
              });
            } catch (e) {
              await log(e);
            }
          }
      });
    },
    async "experimental.chat.system.transform"(input: any, output: any) {
      if (!belongs(input.sessionID)) return;
      if (input.sessionID === root) capacity = input.model?.limit?.context ?? 0;
      output.system.push(options.prompt);
      try {
        const peers = await tap("context");
        if (peers) output.system.push(peers);
      } catch (e) {
        await log(e);
      }
    },
    async "experimental.text.complete"(input: any, output: any) {
      if (input.sessionID !== root) return;
      await serial(async () => {
        if (input.sessionID !== root) return;
        const message = (await client.session.message({ path: { id: root, messageID: input.messageID } }))?.data?.info;
        if (!message?.summary) await say(input.partID, output.text);
      });
    },
    async event({ event }: { event: any }) {
      const p = event.properties;
      if (!p) return;
      // Filter before queueing: a token stream must not enqueue thousands of jobs.
      if (event.type === "message.part.updated" && p.part?.type !== "tool") return;
      if (event.type === "message.updated" && (p.info?.role !== "assistant" || !p.info?.time?.completed)) return;
      if (
        ![
          "session.created",
          "session.status",
          "session.error",
          "message.updated",
          "message.part.updated",
          "permission.asked",
          "permission.replied",
          "question.asked",
          "question.replied",
          "question.rejected",
          "todo.updated",
        ].includes(event.type)
      )
        return;
      await serial(async () => {
        if (event.type === "session.created") {
          const s = p.info;
          if (s?.parentID && belongs(s.parentID)) {
            children.set(s.id, clip(s.title || "Subagent", 60));
            await tap("child", { id: s.id, name: children.get(s.id), running: true });
          }
          return;
        }
        const sid = p.sessionID ?? p.info?.sessionID ?? p.part?.sessionID;
        if (!belongs(sid)) return;
        if (event.type === "permission.asked" || event.type === "question.asked") {
          requests.set(p.id, p);
          await sync({ status: "blocked" });
          await present();
          return;
        }
        if (["permission.replied", "question.replied", "question.rejected"].includes(event.type)) {
          requests.delete(p.requestID);
          handedOff.delete(p.requestID);
          await clearAsk(p.requestID);
          await rm(file("answers", askId(p.requestID)), { force: true });
          await sync({ status: requests.size ? "blocked" : "working" });
          await present();
          return;
        }
        if (event.type === "message.updated") {
          const msg = p.info;
          // Count completed summaries and task sessions without displaying their text
          // or replacing the main conversation's context meter.
          if (!seeded.has(sid)) {
            try {
              for (const m of (await client.session.messages?.({ path: { id: sid } }))?.data ?? []) spend(m?.info);
              seeded.add(sid);
            } catch {}
          }
          spend(msg);
          if (sid === root && !msg.summary && msg.tokens && capacity > 0) {
            const t = msg.tokens;
            const used = count(t.input) + count(t.output) + count(t.cache?.read) + count(t.cache?.write);
            lastMana = { capacity, used, remaining: Math.max(0, Math.min(100, 100 * (1 - used / capacity))) };
          }
          if (msg.tokens) {
            const usage = { input: 0, cached: 0, cacheWrite: 0, output: 0, cost: undefined as number | undefined };
            for (const m of spent.values()) {
              usage.input += m.input;
              usage.cached += m.cached;
              usage.cacheWrite += m.cacheWrite;
              usage.output += m.output;
              if (m.cost !== undefined) usage.cost = (usage.cost ?? 0) + m.cost;
            }
            await tap("vitals", { ts: Date.now(), health: null, mana: lastMana, usage });
          }
          if (msg.summary) return;
        }
        if (sid !== root) {
          if (event.type === "session.status") await tap("child", { id: sid, name: children.get(sid), running: p.status?.type !== "idle" });
          return; // Child text belongs to its own session, not the parent chat.
        }
        if (event.type === "message.part.updated") {
          const part = p.part,
            s = part.state;
          if (!s || !["completed", "error"].includes(s.status)) return;
          const call = {
            id: part.callID,
            tool: clip(part.tool, 80),
            summary: clip(s.input?.command ?? s.input?.filePath ?? s.input?.pattern ?? s.title, 240),
            outcome: s.status === "error" ? "failed" : "returned",
            result: clip(s.error ?? s.output, 1200),
          };
          if (!activity.has(part.callID)) {
            await archive({ type: "tool", ...call, ts: Date.now() });
            if (s.status === "error") await sync({ episode: { state: "working", cue: { id: part.callID, kind: "tool_error" } } });
          }
          activity.set(part.callID, call);
          if (activity.size > 60) activity.delete(activity.keys().next().value!);
        } else if (event.type === "message.updated") {
          const msg = p.info;
          const full = (await client.session.message({ path: { id: root, messageID: msg.id } }))?.data;
          for (const part of full?.parts ?? [])
            if (part.type === "text" && !part.synthetic && !part.ignored) await say(part.id, part.text, msg.time.created);
          if (msg.error) {
            stopped = msg.error.name === "MessageAbortedError";
            failed = !stopped;
            await say(`error-${msg.id}`, stopped ? "Interrupted." : msg.error.data?.message || msg.error.name);
          }
          const tools = full?.parts?.some((part: any) => part.type === "tool" && !part.metadata?.providerExecuted);
          if (msg.error || (!tools && ["stop", "length", "content-filter"].includes(msg.finish)))
            await sync({
              status: stopped ? "idle" : failed ? "error" : "done",
              end: {},
              activity: [...activity.values()].slice(-60),
              episode: { state: stopped ? "cancelled" : failed ? "failed" : msg.finish === "stop" ? "succeeded" : "unknown" },
            });
        } else if (event.type === "todo.updated") {
          await tap("todos", p.todos);
        } else if (event.type === "session.error") {
          stopped = p.error?.name === "MessageAbortedError";
          failed = !stopped;
          await say(
            `error-${event.id ?? Date.now()}`,
            stopped ? "Interrupted." : p.error?.data?.message || p.error?.name || "OpenCode encountered an error.",
          );
          await sync({ status: stopped ? "idle" : "error", end: {}, episode: { state: stopped ? "cancelled" : "failed" } });
        } else if (event.type === "session.status") {
          const idle = p.status?.type === "idle";
          await sync({
            status: requests.size ? "blocked" : idle ? (stopped ? "idle" : failed ? "error" : "done") : "working",
            ...(idle ? { end: {}, activity: [...activity.values()].slice(-60) } : {}),
          });
        }
      });
    },
  };
}
