import { test } from "node:test";
import assert from "node:assert/strict";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";

// No test reads the settings or state of whoever runs it.
const home = mkdtempSync(join(tmpdir(), "clearings-"));
process.env.WAIFU_HOME = join(home, "waifu");
process.env.COMPANION_STATE_DIR = join(home, "state");
const c = await import("../src/clearings.ts");

function git(cwd: string, ...args: string[]) {
  const r = spawnSync("git", ["-C", cwd, ...args], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  return r.stdout.trim();
}

test("a pull request's checks are one word: failed, else running, else passed; a re-run counts by its latest", () => {
  const run = (name: string, status: string, conclusion: string, startedAt: string) => ({
    __typename: "CheckRun",
    workflowName: "ci",
    name,
    status,
    conclusion,
    startedAt,
  });
  assert.equal(c.ciOf([]), "none");
  assert.equal(c.ciOf(null), "none");
  assert.equal(c.ciOf([run("test", "COMPLETED", "SUCCESS", "1"), run("lint", "COMPLETED", "SKIPPED", "1")]), "pass");
  assert.equal(c.ciOf([run("test", "COMPLETED", "SUCCESS", "1"), run("lint", "IN_PROGRESS", "", "1")]), "pending");
  assert.equal(c.ciOf([run("test", "IN_PROGRESS", "", "1"), run("lint", "COMPLETED", "FAILURE", "1")]), "fail");
  assert.equal(c.ciOf([run("test", "COMPLETED", "FAILURE", "1"), run("test", "COMPLETED", "SUCCESS", "2")]), "pass", "re-run green");
  assert.equal(c.ciOf([{ __typename: "StatusContext", context: "deploy", state: "PENDING" }]), "pending");
  assert.equal(c.ciOf([{ __typename: "StatusContext", context: "deploy", state: "ERROR" }]), "fail");
  const prs = c.parsePullRequests([
    { number: 9, headRefName: "x", state: "CLOSED", url: "u9", headRefOid: "a" },
    { number: 5, headRefName: "x", state: "OPEN", url: "u5", headRefOid: "b" },
    { number: 3, headRefName: "x", state: "MERGED", url: "u3", headRefOid: "c" },
  ]);
  assert.equal(prs.get("x")?.number, 5, "an open one before the others");
});

test("the clearings: which may go, which stay and why; removal checks again and keeps what is not safe to lose", () => {
  const root = join(home, "project");
  mkdirSync(root, { recursive: true });
  git(root, "init", "-b", "main");
  git(root, "config", "user.email", "test@example.com");
  git(root, "config", "user.name", "Test");
  writeFileSync(join(root, "file"), "one");
  git(root, "add", ".");
  git(root, "commit", "-m", "Initial");
  const project = realpathSync(root);
  const camp = join(home, ".project-companions");
  const add = (name: string, commit?: string) => {
    git(project, "worktree", "add", "-b", `companion/${name}`, join(camp, name), "main");
    if (commit) {
      writeFileSync(join(camp, name, "file"), commit);
      git(join(camp, name), "commit", "-am", commit);
    }
    return realpathSync(join(camp, name));
  };
  const fresh = add("fresh"); // nothing beyond main
  const merged = add("merged", "Squash-merged on GitHub");
  const open = add("open", "Still in review");
  const busy = add("busy");
  const dirty = add("dirty");
  writeFileSync(join(dirty, "notes.txt"), "not committed");
  const locked = add("locked");
  git(project, "worktree", "lock", locked);
  // Work that only its history holds: a commit, then a reset back to main.
  const reset = add("reset", "Undone, but not lost yet");
  git(reset, "reset", "--hard", "main");
  // Merged, but into another branch than main.
  const stacked = add("stacked", "On top of a feature");
  // main itself, checked out in a waifu's folder while the main checkout is on another branch.
  git(project, "switch", "-c", "other");
  git(project, "worktree", "add", join(camp, "mainline"), "main");
  git(project, "worktree", "add", "-b", "elsewhere", join(home, "elsewhere"), "main"); // not a waifu's: never listed
  // GitHub's CLI, as far as these branches go.
  const all = [
    {
      number: 7,
      url: "https://x/7",
      state: "MERGED",
      isDraft: false,
      headRefName: "companion/merged",
      headRefOid: git(merged, "rev-parse", "HEAD"),
      baseRefName: "main",
    },
    {
      number: 9,
      url: "https://x/9",
      state: "MERGED",
      isDraft: false,
      headRefName: "companion/stacked",
      headRefOid: git(stacked, "rev-parse", "HEAD"),
      baseRefName: "feature",
    },
    {
      number: 8,
      url: "https://x/8",
      state: "OPEN",
      isDraft: false,
      headRefName: "companion/open",
      headRefOid: git(open, "rev-parse", "HEAD"),
    },
  ];
  const checks = [{ number: 8, statusCheckRollup: [{ __typename: "CheckRun", name: "test", status: "COMPLETED", conclusion: "FAILURE" }] }];
  const gh = join(home, "gh");
  writeFileSync(
    gh,
    `#!${process.execPath}\nconst open = process.argv.includes("open");\nconsole.log(JSON.stringify(open ? ${JSON.stringify(checks)} : ${JSON.stringify(all)}));\n`,
  );
  chmodSync(gh, 0o755);
  process.env.WAIFU_GH = gh;
  const h: any = {
    terminals: () => [
      { address: "t1", state: "live", cwd: busy, name: "Monke", labels: { "companion.spawn": "s1", "companion.character": "monke" } },
    ],
  };

  const report = c.clearings(project, h);
  const by = (path: string) => report.clearings.find((x) => x.path === path)!;
  assert.deepEqual(
    report.clearings.map((x) => x.name),
    ["fresh", "merged", "busy", "dirty", "locked", "mainline", "open", "reset", "stacked"],
    "the ones that may go first; nothing outside the companions folder",
  );
  assert.deepEqual([by(fresh).candidate, by(fresh).merged], [true, "base"]);
  assert.deepEqual([by(merged).candidate, by(merged).merged, by(merged).why], [true, "pr", "Merged in pull request #7."]);
  assert.equal(by(merged).subject, "Squash-merged on GitHub");
  assert.deepEqual([by(open).candidate, by(open).pr?.ci, by(open).why], [false, "fail", "Pull request #8 is still open."]);
  assert.deepEqual([by(busy).candidate, by(busy).waifus.map((w) => w.character)], [false, ["monke"]], "a waifu's worktree stays");
  assert.deepEqual([by(dirty).candidate, by(dirty).why], [false, "1 file is changed or not committed."]);
  assert.deepEqual([by(locked).candidate, by(locked).why], [false, "It is locked in Git."]);
  assert.deepEqual([by(reset).candidate, by(reset).why], [false, "1 commit in its history is on no branch."]);
  assert.deepEqual([by(stacked).candidate, by(stacked).why], [false, "Pull request #9 was merged into feature, not main."]);
  const mainline = realpathSync(join(camp, "mainline"));
  assert.deepEqual([by(mainline).candidate, by(mainline).why], [false, "It has main checked out."]);

  // Removal: only what was reviewed, only while it is safe to lose.
  assert.throws(() => c.removeClearing(project, merged, "0".repeat(40), h), /different commit/);
  assert.throws(() => c.removeClearing(project, dirty, by(dirty).head, h), /Kept: 1 file/);
  assert.throws(() => c.removeClearing(project, busy, by(busy).head, h), /Kept: A waifu works here/);
  const removed = c.removeClearing(project, merged, by(merged).head, h);
  assert.deepEqual(removed.warnings, []);
  assert.equal(existsSync(merged), false, "the folder is gone");
  assert.equal(
    spawnSync("git", ["-C", project, "rev-parse", "--verify", "--quiet", "refs/heads/companion/merged"]).status,
    1,
    "and its branch",
  );
  assert.ok(existsSync(dirty) && existsSync(busy) && existsSync(open));
});
