import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { proposeMemory, readMemories, memoryPrompt, memoryCLI } from "../src/memories.ts";
test("character memory scopes, approval, provenance and append-only agent tools", () => {
  const old = process.env.WAIFU_HOME,
    home = mkdtempSync(join(tmpdir(), "waifu-memory-"));
  process.env.WAIFU_HOME = home;
  try {
    const context = { character: "miso", project: "/projects/a", terminal: "t1", spawn: "s1" };
    // A memories folder made with the default mode (before it was tightened) is the user's alone after a write.
    mkdirSync(join(home, "memories", "miso"), { recursive: true, mode: 0o755 });
    const a = proposeMemory(context, { title: "Renderer", body: "Implemented lighting." });
    for (const dir of ["memories", "memories/miso"]) assert.equal(statSync(join(home, dir)).mode & 0o777, 0o700, dir);
    const general = proposeMemory(context, { title: "Technique", body: "Measure before optimizing.", general: true });
    proposeMemory({ ...context, project: "/projects/b" }, { title: "Other project", body: "Private project detail." });
    proposeMemory({ ...context, character: "boggi" }, { title: "Other character", body: "Different history." });
    assert.equal(a.source?.terminal, "t1");
    assert.equal(a.status, "proposed");
    assert.equal(proposeMemory(context, { title: a.title, body: a.body }).id, a.id);
    assert.equal(readMemories("miso").length, 3);
    assert(!memoryPrompt("miso", "/projects/a").includes("Implemented lighting."));
    for (const m of [a, general]) {
      const path = join(home, "memories", "miso", m.id + ".json");
      const saved = JSON.parse(readFileSync(path, "utf8"));
      saved.status = "approved";
      saved.author = "user";
      writeFileSync(path, JSON.stringify(saved));
    }
    assert(memoryPrompt("miso", "/projects/a").includes("Implemented lighting."));
    assert(!memoryPrompt("miso", "/projects/b").includes("Implemented lighting."));
    assert(memoryPrompt("miso", "/projects/b").includes("Measure before optimizing."));
    assert.throws(() => memoryCLI(["get", a.id], { ...context, project: "/projects/b" }));
    assert.throws(() => memoryCLI(["edit", a.id, "{}"], context));
    assert.throws(() => proposeMemory(context, { title: "Bad", body: "x", status: "approved" }));
    assert.throws(() => readMemories("../outside"));
  } finally {
    if (old === undefined) delete process.env.WAIFU_HOME;
    else process.env.WAIFU_HOME = old;
    rmSync(home, { recursive: true, force: true });
  }
});
test("startup digest is bounded and malformed records are surfaced", () => {
  const old = process.env.WAIFU_HOME,
    home = mkdtempSync(join(tmpdir(), "waifu-memory-"));
  process.env.WAIFU_HOME = home;
  try {
    const context = { character: "miso", project: "/projects/a", terminal: "t1", spawn: "s1" };
    for (let i = 0; i < 20; i++) {
      const m = proposeMemory(context, { title: `Learning ${i}`, body: "x".repeat(1000) });
      m.status = "approved";
      m.author = "user";
      writeFileSync(join(home, "memories", "miso", m.id + ".json"), JSON.stringify(m));
    }
    const prompt = memoryPrompt("miso", "/projects/a");
    const digest = JSON.parse(prompt.slice(prompt.indexOf("{")));
    assert.equal(digest.approved_relevant_count, 20);
    assert.equal(digest.entries.length, 12);
    assert(digest.entries.reduce((n: number, m: any) => n + (m.body?.length ?? 0), 0) <= 6000);
    assert(digest.entries.some((m: any) => m.retrieve));
    assert.deepEqual(memoryCLI(["search", "Learning 19"], context) instanceof Array, true);
    const first = readMemories("miso")[0];
    writeFileSync(join(home, "memories", "miso", first.id + ".json"), "{broken");
    assert.throws(() => readMemories("miso"));
  } finally {
    if (old === undefined) delete process.env.WAIFU_HOME;
    else process.env.WAIFU_HOME = old;
    rmSync(home, { recursive: true, force: true });
  }
});
test("auto-verify follows the live setting without approving old proposals or forging user authorship", () => {
  const old = process.env.WAIFU_HOME,
    home = mkdtempSync(join(tmpdir(), "waifu-memory-"));
  process.env.WAIFU_HOME = home;
  try {
    const context = { character: "miso", project: "/projects/a", terminal: "t1", spawn: "s1" };
    const pending = proposeMemory(context, { title: "Pending", body: "Needs review." });
    const path = join(home, "app-settings.json");
    writeFileSync(path, JSON.stringify({ auto_verify_memories: true }));
    assert.equal((memoryCLI(["policy"]) as any).auto_verify, true);
    const accepted = proposeMemory(context, { title: "New lesson", body: "Tested a new feature." });
    assert.equal(accepted.status, "approved");
    assert.equal(accepted.author, "agent");
    assert.equal(accepted.source?.terminal, "t1");
    assert(memoryPrompt("miso", "/projects/a").includes(accepted.body));
    assert(!memoryPrompt("miso", "/projects/a").includes(pending.body));
    assert.equal(proposeMemory(context, { title: pending.title, body: pending.body }).status, "proposed");
    assert.equal(proposeMemory(context, { title: accepted.title, body: accepted.body }).id, accepted.id);
    writeFileSync(path, JSON.stringify({ auto_verify_memories: false }));
    assert.equal((memoryCLI(["list"], context) as any).policy.auto_verify, false);
    assert.equal(proposeMemory(context, { title: "Manual again", body: "Review me." }).status, "proposed");
    for (const settings of ["{broken", JSON.stringify({ auto_verify_memories: "true" })]) {
      writeFileSync(path, settings);
      assert.equal((memoryCLI(["policy"]) as any).auto_verify, false);
    }
    assert.equal(readMemories("miso").find((m) => m.id === accepted.id)?.status, "approved");
  } finally {
    if (old === undefined) delete process.env.WAIFU_HOME;
    else process.env.WAIFU_HOME = old;
    rmSync(home, { recursive: true, force: true });
  }
});
test("an unverified proposal asks for review once; an auto-verified one does not", () => {
  const old = process.env.WAIFU_HOME,
    home = mkdtempSync(join(tmpdir(), "waifu-memory-"));
  process.env.WAIFU_HOME = home;
  try {
    const context = { character: "miso", project: "/projects/a", terminal: "t1", spawn: "s1" },
      asked: string[] = [];
    const notify = (key: string, title: string, body: string) => {
      asked.push(`${key}|${title}|${body}`);
    };
    const m = proposeMemory(context, { title: "Renderer", body: "Implemented lighting." }, notify);
    assert.equal(asked.length, 1);
    assert.ok(asked[0].startsWith(`review:memory:${m.id}|Memory to review: Renderer|`));
    // The notice says that something waits, not what: the review reads the memory itself.
    assert.doesNotMatch(asked[0], /Implemented lighting/);
    // The same proposal again is the one already waiting: no second request.
    proposeMemory(context, { title: "Renderer", body: "Implemented lighting." }, notify);
    assert.equal(asked.length, 1);
    // A notifier that fails does not lose the proposal.
    const kept = proposeMemory(context, { title: "Other", body: "Still saved." }, () => {
      throw Error("no inbox");
    });
    assert.ok(readMemories("miso").some((e) => e.id === kept.id));
    writeFileSync(join(home, "app-settings.json"), JSON.stringify({ auto_verify_memories: true }));
    const auto = proposeMemory(context, { title: "Auto", body: "Approved at once." }, notify);
    assert.equal(auto.status, "approved");
    assert.equal(asked.length, 1);
  } finally {
    if (old === undefined) delete process.env.WAIFU_HOME;
    else process.env.WAIFU_HOME = old;
    rmSync(home, { recursive: true, force: true });
  }
});
