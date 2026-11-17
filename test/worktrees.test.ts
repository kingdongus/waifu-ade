import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, realpathSync, rmSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { spawnSync } from "node:child_process";
import { workspaceRows } from "../src/commands.ts";
import { baseSetting, prepareWorkspace, resolveBase, validBase } from "../src/worktrees.ts";

// No test reads the settings of whoever runs it.
process.env.WAIFU_HOME = mkdtempSync(join(tmpdir(), "companion-worktrees-home-"));

function git(cwd: string, ...args: string[]) {
  const r = spawnSync("git", ["-C", cwd, ...args], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  return r.stdout.trim();
}
function repo() {
  const root = join(mkdtempSync(join(tmpdir(), "companion-worktrees-")), "project");
  mkdirSync(join(root, "src"), { recursive: true });
  git(root, "init", "-b", "main");
  git(root, "config", "user.email", "test@example.com");
  git(root, "config", "user.name", "Test");
  writeFileSync(join(root, "src/file"), "committed");
  git(root, "add", ".");
  git(root, "commit", "-m", "Initial");
  return realpathSync(root);
}

/** A commit on whatever is checked out in `cwd`; its hash. */
function commitIn(cwd: string, text: string) {
  writeFileSync(join(cwd, "src/file"), text);
  git(cwd, "commit", "-am", text);
  return git(cwd, "rev-parse", "HEAD");
}
/** A project cloned from a remote (so `origin/HEAD` is known), and a second clone to push through. */
function cloned() {
  const seed = repo(),
    dir = dirname(seed),
    remote = join(dir, "remote.git");
  git(dir, "clone", "--bare", "-q", seed, remote);
  const clone = (name: string) => {
    git(dir, "clone", "-q", remote, name);
    const at = realpathSync(join(dir, name));
    git(at, "config", "user.email", "test@example.com");
    git(at, "config", "user.name", "Test");
    return at;
  };
  return { remote, project: clone("mine"), other: clone("theirs") };
}

test("a new worktree starts from the remote's default branch as it is now, whatever is checked out", () => {
  const { project, other } = cloned();
  const pushed = commitIn(other, "pushed by someone else");
  git(other, "push", "-q");
  git(project, "checkout", "-q", "-b", "feature");
  commitIn(project, "local feature work");
  const w = prepareWorkspace(project, "soleil", "a");
  assert.equal(git(w.cwd, "rev-parse", "HEAD"), pushed, "fetched at creation, not the checkout's HEAD");
  assert.deepEqual([w.base, w.warnings], ["origin/main", []]);
  assert.equal(
    spawnSync("git", ["-C", w.cwd, "rev-parse", "--abbrev-ref", "@{upstream}"]).status,
    128,
    "no upstream: a pull must not bring the base in",
  );
  // The checkout itself, when the launch or the project asks for it.
  const here = prepareWorkspace(project, "mina", "b", true, undefined, "head");
  assert.equal(git(here.cwd, "rev-parse", "HEAD"), git(project, "rev-parse", "HEAD"));
  assert.equal(here.base, "HEAD");
});

test("local commits the remote lacks are named; a remote that does not answer leaves the last fetched copy", () => {
  const { project, remote } = cloned(),
    fetched = git(project, "rev-parse", "origin/main");
  commitIn(project, "not pushed");
  commitIn(project, "nor this");
  const w = prepareWorkspace(project, "soleil", "a");
  assert.equal(git(w.cwd, "rev-parse", "HEAD"), fetched);
  assert.match(w.warnings.join("\n"), /Local main has 2 commits that origin\/main does not; the worktree starts without them\./);
  git(project, "remote", "set-url", "origin", `${remote}-gone`);
  const offline = prepareWorkspace(project, "mina", "b");
  assert.equal(git(offline.cwd, "rev-parse", "HEAD"), fetched);
  assert.match(offline.warnings[0], /Could not fetch from origin; the worktree starts at the last fetched origin\/main\./);
});

test("a remote whose default branch the clone does not know is asked, and the answer kept", () => {
  const seed = repo(),
    dir = dirname(seed),
    remote = join(dir, "remote.git");
  git(seed, "branch", "-m", "main", "trunk");
  git(dir, "clone", "--bare", "-q", seed, remote);
  // As after `git init` and `git remote add`: no origin/HEAD, and a stale local main beside the real default.
  git(seed, "remote", "add", "origin", remote);
  git(seed, "branch", "main");
  const trunk = git(seed, "rev-parse", "trunk");
  commitIn(seed, "local only, on trunk");
  assert.deepEqual(resolveBase(seed), {
    commit: trunk,
    label: "origin/trunk",
    warnings: ["Local trunk has 1 commit that origin/trunk does not; the worktree starts without it."],
  });
  assert.equal(git(seed, "symbolic-ref", "--short", "refs/remotes/origin/HEAD"), "origin/trunk");
});

test("a launch from inside a worktree says which of its commits the base lacks", () => {
  const { project } = cloned();
  const first = prepareWorkspace(project, "soleil", "a");
  commitIn(first.cwd, "work in progress");
  const helper = prepareWorkspace(first.cwd, "mina", "b");
  assert.equal(git(helper.cwd, "rev-parse", "HEAD"), git(project, "rev-parse", "origin/main"));
  assert.deepEqual(helper.warnings, [
    "This worktree has 1 commit that origin/main does not; the new worktree starts without it. Pass --base head to start from here.",
  ]);
  assert.deepEqual(prepareWorkspace(first.cwd, "vera", "c", true, undefined, "head").warnings, []);
});

test("without a remote the local main is the base; with neither main nor master, the checkout with a warning", () => {
  const root = repo(),
    main = git(root, "rev-parse", "HEAD");
  git(root, "checkout", "-q", "-b", "feature");
  commitIn(root, "feature work");
  const w = prepareWorkspace(root, "soleil", "a");
  assert.deepEqual([git(w.cwd, "rev-parse", "HEAD"), w.base, w.warnings], [main, "main", []]);
  git(root, "branch", "-m", "main", "trunk");
  const odd = resolveBase(root);
  assert.equal(odd.commit, git(root, "rev-parse", "HEAD"));
  assert.match(odd.warnings[0], /No main or master branch/);
  git(root, "config", "init.defaultBranch", "trunk");
  assert.deepEqual(resolveBase(root), { commit: main, label: "trunk", warnings: [] }, "the repository's own default branch name counts");
});

test("a named base prefers the remote's branch, falls back to the local one, and fails when it is nowhere", () => {
  const { project, other } = cloned();
  git(other, "checkout", "-q", "-b", "release");
  const released = commitIn(other, "release work");
  git(other, "push", "-q", "-u", "origin", "release");
  for (const name of ["release", "origin/release"])
    assert.deepEqual(resolveBase(project, name), { commit: released, label: "origin/release", warnings: [] });
  git(project, "checkout", "-q", "-b", "local-only");
  const mine = commitIn(project, "kept here");
  assert.deepEqual(resolveBase(project, "local-only"), { commit: mine, label: "local-only", warnings: [] });
  assert.deepEqual(resolveBase(project, "refs/heads/main"), {
    commit: git(project, "rev-parse", "main"),
    label: "refs/heads/main",
    warnings: [],
  });
  assert.equal(resolveBase(project, mine).commit, mine, "a commit works too");
  git(project, "tag", "v1", "main");
  assert.deepEqual(resolveBase(project, "v1"), { commit: git(project, "rev-parse", "main"), label: "v1", warnings: [] }, "and a tag");
  assert.throws(() => prepareWorkspace(project, "soleil", "a", true, undefined, "nowhere"), /"nowhere", which was not found/);
  for (const bad of ["-x", "--upload-pack=x", "a b", "main..other", "main~1", "main@{1}", ""]) {
    assert.equal(validBase(bad), false, bad);
    assert.throws(() => resolveBase(project, bad), /not a branch name/);
  }
  assert.throws(() => prepareWorkspace(project, "soleil", "a", false, undefined, "main"), /cannot be combined/);
  assert.equal(git(project, "worktree", "list", "--porcelain").match(/^worktree /gm)?.length, 1, "no failed launch left a worktree");
});

test("the base comes from the app's settings: a project's own choice before the general one", () => {
  const { project } = cloned(),
    settings = join(process.env.WAIFU_HOME!, "app-settings.json");
  try {
    assert.equal(baseSetting(project), "default");
    writeFileSync(
      settings,
      JSON.stringify({ worktree_base: "head", worktree_bases: { "/elsewhere": "release", "/odd": "--upload-pack=x", [project]: "main" } }),
    );
    assert.deepEqual(
      [baseSetting(project), baseSetting("/elsewhere"), baseSetting("/unset"), baseSetting("/odd")],
      ["main", "release", "head", "head"],
    );
    writeFileSync(settings, JSON.stringify({ worktree_base: "release" }));
    assert.equal(baseSetting(project), "default", "the general base is a rule, not a branch, as the app reads it");
    writeFileSync(settings, JSON.stringify({ worktree_base: "head", worktree_bases: { [project]: "" } }));
    git(project, "checkout", "-q", "-b", "feature");
    const feature = commitIn(project, "feature work");
    assert.equal(
      git(prepareWorkspace(project, "soleil", "a").cwd, "rev-parse", "HEAD"),
      feature,
      "an empty choice follows the general one",
    );
    writeFileSync(settings, "{not json");
    assert.equal(baseSetting(project), "default");
  } finally {
    rmSync(settings, { force: true });
  }
});

test("workspaces isolate companions, preserve subfolders and source changes, and branch from the selected checkout", () => {
  const root = repo();
  writeFileSync(join(root, "src/file"), "dirty");
  const a = prepareWorkspace(join(root, "src"), "soleil", "a");
  assert.equal(a.branch, "companion/soleil-a");
  assert.equal(a.warnings.length, 1);
  assert.equal(readFileSync(join(a.cwd, "file"), "utf8"), "committed");
  assert.equal(readFileSync(join(root, "src/file"), "utf8"), "dirty");
  writeFileSync(join(a.cwd, "file"), "soleil");
  git(a.cwd, "commit", "-am", "Soleil change");
  const b = prepareWorkspace(a.cwd, "mina", "b", true, undefined, "head");
  assert.notEqual(a.worktree, b.worktree);
  assert.equal(readFileSync(join(b.cwd, "file"), "utf8"), "soleil");
  assert.equal(git(b.cwd, "rev-parse", "HEAD"), git(a.cwd, "rev-parse", "HEAD"));
  assert.equal(git(root, "worktree", "list", "--porcelain").match(/^worktree /gm)?.length, 3);
  const shared = prepareWorkspace(root, "vera", "c", false);
  assert.equal(shared.cwd, root);
  assert.equal(shared.worktree, root);
});

test("a checkout flagged bare (core.bare) still counts as its project: shared launches stay in place, isolated ones branch beside it", () => {
  const root = repo(),
    branch = git(root, "branch", "--show-current");
  git(root, "config", "core.bare", "true");
  const shared = prepareWorkspace(join(root, "src"), "vera", "d", false);
  assert.deepEqual([shared.cwd, shared.project, shared.worktree, shared.branch], [join(root, "src"), root, root, branch]);
  const a = prepareWorkspace(join(root, "src"), "soleil", "e");
  assert.deepEqual([a.project, a.branch, a.warnings], [root, "companion/soleil-e", []]);
  assert.equal(a.cwd, join(a.worktree!, "src"), "the subfolder is kept");
  assert.equal(readFileSync(join(a.cwd, "file"), "utf8"), "committed");
  assert.equal(dirname(a.worktree!), join(dirname(root), `.${basename(root)}-companions`));
  const mirror = join(dirname(root), "mirror.git");
  git(dirname(root), "clone", "--bare", "-q", root, mirror);
  assert.deepEqual(
    prepareWorkspace(mirror, "mina", "f"),
    { cwd: mirror, warnings: [] },
    "a bare repository without a checkout stays a plain folder",
  );
});

test("non-Git folders remain usable; empty Git repos fail clearly without creating a branch", () => {
  const root = mkdtempSync(join(tmpdir(), "companion-nongit-"));
  assert.deepEqual(prepareWorkspace(root, "mina", "x"), { cwd: root, warnings: [] });
  git(root, "init");
  assert.throws(() => prepareWorkspace(root, "mina", "x"), /initial commit/);
});

test("symlinked source paths cannot escape the new worktree", () => {
  const root = repo();
  const alias = join(mkdtempSync(join(tmpdir(), "companion-alias-")), "alias");
  symlinkSync(root, alias);
  const result = prepareWorkspace(join(alias, "src"), "vera", "alias");
  assert.equal(result.cwd, join(result.worktree!, "src"));
  assert.notEqual(realpathSync(result.cwd), realpathSync(join(alias, "src")));
});

test("custom worktree names set folder and branch, reject collisions, and preserve existing work", () => {
  const root = repo();
  const named = prepareWorkspace(root, "soleil", "a", true, "chat-polish");
  assert.equal(named.branch, "companion/chat-polish");
  assert.ok(named.worktree!.endsWith("/chat-polish"));
  writeFileSync(join(named.cwd, "src/file"), "in progress");
  assert.throws(() => prepareWorkspace(root, "mina", "b", true, "chat-polish"), /already in use/);
  assert.equal(readFileSync(join(named.cwd, "src/file"), "utf8"), "in progress");
  git(root, "branch", "companion/occupied");
  assert.throws(() => prepareWorkspace(root, "mina", "c", true, "occupied"), /already in use/);
});

test("custom names reject unsafe paths, missing values and incompatible launch modes", () => {
  const root = mkdtempSync(join(tmpdir(), "companion-name-"));
  for (const name of ["", "../escape", "a/b", "-option", "has spaces", "x".repeat(64)]) {
    assert.throws(() => prepareWorkspace(root, "soleil", "a", true, name), /Worktree names/);
  }
  assert.throws(() => prepareWorkspace(root, "soleil", "a", false, "polish"), /cannot be combined/);
  assert.throws(() => prepareWorkspace(root, "soleil", "a", true, "polish"), /requires a Git/);
});

test("project identity groups legacy linked worktrees and separates repositories with the same name", () => {
  const root = repo();
  const other = repo();
  const linked = prepareWorkspace(root, "mina", "linked");
  assert.equal(linked.project, root);
  const rows = workspaceRows({
    terminals: () =>
      [root, linked.worktree!, other].map((cwd, i) => ({
        address: `t${i}`,
        cwd,
        state: "live",
        labels: { "companion.character": "mina", "companion.spawn": `s${i}` },
      })),
  } as any);
  assert.equal(rows[0].project, rows[1].project);
  assert.notEqual(rows[0].project, rows[2].project);
  assert.equal(rows[1].worktree, linked.worktree);
  assert.equal(rows[1].spawn, "s1");
  assert.equal(rows[1].branch, linked.branch);
});

test("display names persist independently of folders and branches, reset, and reject stale sessions", async () => {
  const { renameWorktree, worktreeName } = await import("../src/workspace-admin.ts");
  const root = repo(),
    linked = prepareWorkspace(root, "mina", "display");
  process.env.HERDR_APP_HOME = join(root, "app-state");
  process.env.WAIFU_HOME = join(root, "waifu-home");
  const h = {
    terminals: () => [
      { address: "t1", cwd: linked.cwd, state: "live", labels: { "companion.character": "mina", "companion.spawn": "s1" } },
    ],
  } as any;
  const saved = renameWorktree("t1", "s1", "  UI polish ✨  ", h);
  assert.equal(saved.name, "UI polish ✨");
  assert.equal(worktreeName(linked.worktree!), saved.name);
  assert.equal(workspaceRows(h)[0].name, saved.name);
  assert.equal(git(linked.cwd, "branch", "--show-current"), linked.branch);
  assert.throws(() => renameWorktree("t1", "stale", "bad", h), /changed/);
  assert.throws(() => renameWorktree("t1", "s1", "bad\nname", h), /line breaks/);
  assert.throws(() => renameWorktree("t1", "s1", "x".repeat(81), h), /80/);
  renameWorktree("t1", "s1", "", h);
  assert.equal(worktreeName(linked.worktree!), "");
});

async function removalFixture() {
  const admin = await import("../src/workspace-admin.ts");
  const store = await import("../src/store.ts");
  const root = repo(),
    linked = prepareWorkspace(root, "soleil", "nuke");
  process.env.HERDR_APP_HOME = join(root, "app-state");
  process.env.WAIFU_HOME = join(root, "waifu-home");
  process.env.COMPANION_STATE_DIR = join(root, "companion-state");
  const terminals = [
    { address: "t1", cwd: linked.cwd, state: "live", labels: { "companion.character": "soleil", "companion.spawn": "s1" } },
    { address: "t2", cwd: join(linked.cwd, "src"), state: "live", labels: { "companion.character": "mina", "companion.spawn": "s2" } },
    { address: "t3", cwd: root, state: "live", labels: { "companion.character": "vera", "companion.spawn": "s3" } },
  ];
  for (const t of terminals)
    store.writeSpawn({
      terminal: t.address,
      spawn: t.labels["companion.spawn"],
      character: t.labels["companion.character"],
      agent: "claude",
      cwd: t.cwd,
      ts: 1,
      modPane: `chat-${t.address}`,
    });
  const stopped: string[] = [],
    closed: string[] = [];
  const h: any = {
    terminals: () => terminals,
    world: () => ({ spaces: [{ tabs: [{ terminals: terminals.map((t) => ({ terminal: t.address, pane: `pane-${t.address}` })) }] }] }),
    stop: (id: string) => {
      stopped.push(id);
      terminals.find((t) => t.address === id)!.state = "finished";
    },
    do: (_cmd: string, args: any) => closed.push(args.pane),
  };
  return { admin, store, root, linked, terminals, stopped, closed, h };
}

test("nuke removes only the reviewed linked worktree, its branch and companions, including dirty and ignored files", async () => {
  const { admin, store, root, linked, terminals, stopped, closed, h } = await removalFixture();
  writeFileSync(join(linked.cwd, "src/file"), "uncommitted");
  writeFileSync(join(linked.cwd, ".gitignore"), "ignored\n");
  writeFileSync(join(linked.cwd, "ignored"), "cache");
  writeFileSync(join(linked.cwd, "new.txt"), "untracked");
  admin.renameWorktree("t1", "s1", "Disposable", h);
  const plan = admin.nukePreview("t1", "s1", h);
  assert.equal(plan.name, "Disposable");
  assert.ok(plan.changes >= 3);
  assert.equal(plan.terminals.length, 2);
  assert.throws(() => admin.nukeWorktree("t1", "s1", plan.token, "wrong", h), /confirmation/);
  assert.deepEqual(stopped, []);
  const result = admin.nukeWorktree("t1", "s1", plan.token, plan.phrase, h);
  assert.deepEqual(result.warnings, []);
  assert.deepEqual(stopped, ["t1", "t2"]);
  assert.equal(terminals[2].state, "live");
  assert.equal(git(root, "worktree", "list", "--porcelain").includes(linked.worktree!), false);
  assert.equal(git(root, "branch", "--list", linked.branch!), "");
  assert.equal(store.readSpawn("t1"), null);
  assert.ok(store.readSpawn("t3"));
  assert.deepEqual(new Set(closed), new Set(["pane-t1", "pane-t2", "chat-t1", "chat-t2"]));
  assert.equal(readFileSync(join(root, "src/file"), "utf8"), "committed");
  assert.equal(admin.worktreeName(linked.worktree!), "");
});

test("nuke protects main and locked worktrees, and rejects changed previews before stopping anyone", async () => {
  const { admin, root, linked, h, stopped, terminals } = await removalFixture();
  assert.throws(() => admin.nukePreview("t3", "s3", h), /main checkout/);
  git(root, "worktree", "lock", linked.worktree!);
  assert.throws(() => admin.nukePreview("t1", "s1", h), /locked/);
  git(root, "worktree", "unlock", linked.worktree!);
  const plan = admin.nukePreview("t1", "s1", h);
  writeFileSync(join(linked.cwd, "changed.txt"), "new");
  assert.throws(() => admin.nukeWorktree("t1", "s1", plan.token, plan.phrase, h), /changed/);
  const next = admin.nukePreview("t1", "s1", h);
  terminals[1].labels["companion.spawn"] = "replaced";
  assert.throws(() => admin.nukeWorktree("t1", "s1", next.token, next.phrase, h), /changed/);
  assert.deepEqual(stopped, []);
});

test("failed shutdown keeps files and branch, and a stopped source can be reviewed again", async () => {
  const { admin, linked, h, terminals } = await removalFixture();
  const plan = admin.nukePreview("t1", "s1", h);
  h.stop = (id: string) => {
    if (id === "t2") throw new Error("cannot stop");
    terminals[0].state = "finished";
  };
  assert.throws(() => admin.nukeWorktree("t1", "s1", plan.token, plan.phrase, h), /cannot stop/);
  assert.equal(readFileSync(join(linked.cwd, "src/file"), "utf8"), "committed");
  assert.equal(git(linked.cwd, "branch", "--show-current"), linked.branch);
  const retry = admin.nukePreview("t1", "s1", h);
  assert.equal(retry.terminals.length, 1);
});

test("a terminal appearing during shutdown blocks deletion", async () => {
  const { admin, linked, h, terminals } = await removalFixture();
  const plan = admin.nukePreview("t1", "s1", h),
    stop = h.stop;
  h.stop = (id: string) => {
    stop(id);
    if (id === "t2")
      terminals.push({ address: "t4", cwd: linked.cwd, state: "live", labels: { "companion.character": "mimi", "companion.spawn": "s4" } });
  };
  assert.throws(() => admin.nukeWorktree("t1", "s1", plan.token, plan.phrase, h), /still running/);
  assert.equal(readFileSync(join(linked.cwd, "src/file"), "utf8"), "committed");
});

test("background removal job completes with isolated CLI stubs and persists its result", async () => {
  const { admin, root, linked, terminals } = await removalFixture();
  const bins = join(root, "fake-bin");
  mkdirSync(bins);
  const database = join(root, "fake-terminals.json");
  writeFileSync(database, JSON.stringify(terminals));
  const script = `#!${process.execPath}
const fs = require('node:fs');
const file = ${JSON.stringify(database)};
const rows = JSON.parse(fs.readFileSync(file,'utf8'));
const [cmd,id] = process.argv.slice(2);
let result = {};
if (process.argv[1].endsWith('/hc')) {
 if(cmd==='ls') result = rows.filter(t=>t.state==='live');
 else if(cmd==='get') result = rows.find(t=>t.address===id);
 else if(cmd==='keep') result = {};
 else if(cmd==='kill') { rows.find(t=>t.address===id).state='finished'; fs.writeFileSync(file,JSON.stringify(rows)); }
 else throw new Error('Unexpected hc command '+cmd);
} else {
 if(cmd==='ls') result = {spaces:[{tabs:[{terminals:rows.map(t=>({terminal:t.address,pane:'pane-'+t.address}))}]}]};
 else if(cmd!=='do') throw new Error('Unexpected app command '+cmd);
}
console.log(JSON.stringify(result));
`;
  for (const bin of ["hc", "herdr-app"]) writeFileSync(join(bins, bin), script, { mode: 0o700 });
  const oldPath = process.env.PATH;
  process.env.PATH = bins + ":" + oldPath;
  let job: any;
  try {
    const plan = admin.nukePreview("t1", "s1");
    const started = admin.startNuke("t1", "s1", plan.token, plan.phrase);
    for (let i = 0; i < 100; i++) {
      job = admin.readNukeJob(started.id);
      if (job.state !== "running") break;
      await new Promise((r) => setTimeout(r, 50));
    }
    assert.equal(job.state, "done", JSON.stringify(job));
    assert.equal(job.result.path, linked.worktree);
    assert.deepEqual(job.result.warnings, []);
    assert.equal(git(root, "branch", "--list", linked.branch!), "");
  } finally {
    process.env.PATH = oldPath;
  }
});

test("quest fails immediately after its worker stops even if later worktree removal fails", async () => {
  const { admin, linked, h, terminals, root } = await removalFixture();
  const board = await import("../src/quest-board.ts");
  const q = board.postQuest({
    effort: 2,
    impact: 3,
    title: "Task",
    summary: "Fix it",
    details: "",
    project: root,
    agent: "claude",
    author: "soleil",
  });
  const reserved = board.reserveQuest(q.id, q.revision, "soleil"),
    a = board.attempt(reserved)!;
  board.updateAttempt(q.id, a.id, (q, a) => {
    q.state = "active";
    a.terminal = "t1";
    a.spawn = "s1";
    a.worktree = linked.worktree!;
  });
  const plan = admin.nukePreview("t1", "s1", h);
  h.stop = (id: string) => {
    if (id === "t2") throw new Error("cannot stop second worker");
    terminals[0].state = "finished";
  };
  assert.throws(() => admin.nukeWorktree("t1", "s1", plan.token, plan.phrase, h), /cannot stop/);
  assert.equal(board.questById(q.id).state, "failed");
  assert.equal(readFileSync(join(linked.cwd, "src/file"), "utf8"), "committed");
});

test("without a Herdr window, a worktree is still removed with its companions; only the panes are skipped", async () => {
  const { admin, store, root, linked, stopped, h } = await removalFixture();
  const { HerdrError } = await import("../src/herdr.ts");
  const gone = () => {
    throw new HerdrError("herdr-app ls: herdr-app: no Herdr window at /x/herdr-app.sock: Connection refused (os error 61)");
  };
  const noWindow: any = { ...h, world: gone, do: gone };
  const plan = admin.nukePreview("t1", "s1", noWindow);
  const result = admin.nukeWorktree("t1", "s1", plan.token, plan.phrase, noWindow);
  assert.deepEqual(result.warnings, []);
  assert.deepEqual(stopped, ["t1", "t2"]);
  assert.equal(git(root, "worktree", "list", "--porcelain").includes(linked.worktree!), false);
  assert.equal(store.readSpawn("t1"), null);
});
