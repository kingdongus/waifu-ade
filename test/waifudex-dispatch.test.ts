import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { dispatch, type DispatchDeps, type DispatchRequest } from "../src/waifudex-dispatch.ts";
import { LABEL } from "../src/paths.ts";
import type { HcTerminal } from "../src/herdr.ts";
function fixture(t: any) {
  const home = mkdtempSync(join(tmpdir(), "waifudex-dispatch-"));
  t.after(() => rmSync(home, { recursive: true, force: true }));
  const request: DispatchRequest = {
    request: "request-one",
    character: "mina",
    project: "/project",
    workspace: "/project/work",
    branch: "main",
    another: false,
  };
  let terminals: HcTerminal[] = [];
  let calls = 0;
  const deps: DispatchDeps = {
    terminals: () => terminals,
    destinations: () => [{ project: "/project", projectName: "project", workspace: "/project/work", branch: "main" }],
    launch: () => {
      calls++;
      return { terminal: "t-new", branch: "main" };
    },
  };
  const terminal = (spawn: string, workspace = "/project/work") =>
    ({
      address: "t-existing",
      state: "live",
      labels: { [LABEL.character]: "mina", [LABEL.project]: "/project", [LABEL.worktree]: workspace, [LABEL.spawn]: spawn },
    }) as HcTerminal;
  return {
    home,
    request,
    deps,
    terminal,
    get calls() {
      return calls;
    },
    set terminals(v: HcTerminal[]) {
      terminals = v;
    },
  };
}
test("same request replays confirmed result without another launch", (t) => {
  const f = fixture(t);
  const first = dispatch(f.request, f.deps, f.home);
  assert.deepEqual(dispatch(f.request, f.deps, f.home), first);
  assert.equal(f.calls, 1);
});
test("stale branch is rejected before side effects", (t) => {
  const f = fixture(t);
  assert.equal((dispatch({ ...f.request, branch: "deleted" }, f.deps, f.home) as any).status, "stale");
  assert.equal(f.calls, 0);
});
test("exact destination conflict requires explicit another-session intent", (t) => {
  const f = fixture(t);
  f.terminals = [f.terminal("old")];
  assert.equal((dispatch(f.request, f.deps, f.home) as any).status, "conflict");
  assert.equal(f.calls, 0);
  assert.equal((dispatch({ ...f.request, another: true }, f.deps, f.home) as any).status, "created");
  assert.equal(f.calls, 1);
});
test("a different workspace does not block deliberate dispatch", (t) => {
  const f = fixture(t);
  f.terminals = [f.terminal("old", "/project/other")];
  assert.equal((dispatch(f.request, f.deps, f.home) as any).status, "created");
});
test("uncertain launches reconcile by planned identity and never launch twice", (t) => {
  const f = fixture(t);
  let planned = "";
  let calls = 0;
  f.deps.launch = (_, id) => {
    calls++;
    planned = id;
    throw Error("lost response");
  };
  assert.equal((dispatch(f.request, f.deps, f.home) as any).status, "uncertain");
  assert.equal((dispatch(f.request, f.deps, f.home) as any).status, "uncertain");
  assert.equal((dispatch({ ...f.request, request: "request-two", another: true }, f.deps, f.home) as any).status, "uncertain");
  assert.equal(calls, 1);
  f.terminals = [f.terminal(planned)];
  assert.equal((dispatch(f.request, f.deps, f.home) as any).status, "created");
  assert.equal(calls, 1);
});
test("request identity cannot be reused with a changed intent", (t) => {
  const f = fixture(t);
  dispatch(f.request, f.deps, f.home);
  assert.throws(() => dispatch({ ...f.request, another: true }, f.deps, f.home), /different destination/);
  assert.equal(f.calls, 1);
});
test("known pre-launch failures can safely retry the same request", (t) => {
  const f = fixture(t);
  let calls = 0;
  f.deps.launch = () => {
    if (calls++ === 0) throw Object.assign(Error("harness unavailable"), { notStarted: true });
    return { terminal: "t-retry" };
  };
  assert.equal((dispatch(f.request, f.deps, f.home) as any).status, "retryable");
  assert.equal((dispatch(f.request, f.deps, f.home) as any).status, "created");
  assert.equal(calls, 2);
});
test("an overlapping request sees durable pending intent before the first launch returns", (t) => {
  const f = fixture(t);
  let other: any;
  f.deps.launch = () => {
    other = dispatch({ ...f.request, request: "request-two", another: true }, f.deps, f.home);
    return { terminal: "t-new" };
  };
  assert.equal((dispatch(f.request, f.deps, f.home) as any).status, "created");
  assert.equal(other.status, "uncertain");
});
