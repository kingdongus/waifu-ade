import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, realpathSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { spawnSync } from "node:child_process";
import { workspaceRows } from "../src/commands.ts";
import { prepareWorkspace } from "../src/worktrees.ts";

function git(cwd: string, ...args: string[]) {
  const r = spawnSync("git", ["-C", cwd, ...args], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr); return r.stdout.trim();
}
function repo() {
  const root = join(mkdtempSync(join(tmpdir(), "companion-worktrees-")), "project");
  mkdirSync(join(root, "src"), { recursive: true });
  git(root, "init"); git(root, "config", "user.email", "test@example.com"); git(root, "config", "user.name", "Test");
  writeFileSync(join(root, "src/file"), "committed"); git(root, "add", "."); git(root, "commit", "-m", "Initial");
  return realpathSync(root);
}

test("workspaces isolate companions, preserve subfolders and source changes, and branch from the selected checkout", () => {
  const root = repo(); writeFileSync(join(root, "src/file"), "dirty");
  const a = prepareWorkspace(join(root, "src"), "soleil", "a");
  assert.equal(a.branch, "companion/soleil-a"); assert.equal(a.warnings.length, 1);
  assert.equal(readFileSync(join(a.cwd, "file"), "utf8"), "committed");
  assert.equal(readFileSync(join(root, "src/file"), "utf8"), "dirty");
  writeFileSync(join(a.cwd, "file"), "soleil"); git(a.cwd, "commit", "-am", "Soleil change");
  const b = prepareWorkspace(a.cwd, "mina", "b");
  assert.notEqual(a.worktree, b.worktree);
  assert.equal(readFileSync(join(b.cwd, "file"), "utf8"), "soleil");
  assert.equal(git(b.cwd, "rev-parse", "HEAD"), git(a.cwd, "rev-parse", "HEAD"));
  assert.equal(git(root, "worktree", "list", "--porcelain").match(/^worktree /gm)?.length, 3);
  const shared = prepareWorkspace(root, "vera", "c", false);
  assert.equal(shared.cwd, root); assert.equal(shared.worktree, root);
});

test("a checkout flagged bare (core.bare) still counts as its project: shared launches stay in place, isolated ones branch beside it", () => {
  const root = repo(), branch = git(root, "branch", "--show-current");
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
  assert.deepEqual(prepareWorkspace(mirror, "mina", "f"), { cwd: mirror, warnings: [] }, "a bare repository without a checkout stays a plain folder");
});

test("non-Git folders remain usable; empty Git repos fail clearly without creating a branch", () => {
  const root = mkdtempSync(join(tmpdir(), "companion-nongit-"));
  assert.deepEqual(prepareWorkspace(root, "mina", "x"), { cwd: root, warnings: [] });
  git(root, "init"); assert.throws(() => prepareWorkspace(root, "mina", "x"), /initial commit/);
});

test("symlinked source paths cannot escape the new worktree", () => {
  const root = repo(); const alias = join(mkdtempSync(join(tmpdir(), "companion-alias-")), "alias");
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
  const root = repo(); const other = repo();
  const linked = prepareWorkspace(root, "mina", "linked");
  assert.equal(linked.project, root);
  const rows = workspaceRows({ terminals: () => [root, linked.worktree!, other].map((cwd, i) => ({ address: `t${i}`, cwd, state: "live", labels: { "companion.character": "mina", "companion.spawn": `s${i}` } })) } as any);
  assert.equal(rows[0].project, rows[1].project);
  assert.notEqual(rows[0].project, rows[2].project);
  assert.equal(rows[1].worktree, linked.worktree);
  assert.equal(rows[1].spawn, "s1");
  assert.equal(rows[1].branch, linked.branch);
});

test("display names persist independently of folders and branches, reset, and reject stale sessions", async () => {
  const {renameWorktree,worktreeName} = await import('../src/workspace-admin.ts');
  const root = repo(), linked = prepareWorkspace(root,'mina','display');
  process.env.HERDR_APP_HOME = join(root,'app-state'); process.env.WAIFU_HOME = join(root,'waifu-home');
  const h = {terminals:()=>[{address:'t1',cwd:linked.cwd,state:'live',labels:{'companion.character':'mina','companion.spawn':'s1'}}]} as any;
  const saved = renameWorktree('t1','s1','  UI polish ✨  ',h);
  assert.equal(saved.name,'UI polish ✨');
  assert.equal(worktreeName(linked.worktree!),saved.name);
  assert.equal(workspaceRows(h)[0].name,saved.name);
  assert.equal(git(linked.cwd,'branch','--show-current'),linked.branch);
  assert.throws(()=>renameWorktree('t1','stale','bad',h),/changed/);
  assert.throws(()=>renameWorktree('t1','s1','bad\nname',h),/line breaks/);
  assert.throws(()=>renameWorktree('t1','s1','x'.repeat(81),h),/80/);
  renameWorktree('t1','s1','',h); assert.equal(worktreeName(linked.worktree!),'');
});

async function removalFixture() {
 const admin = await import('../src/workspace-admin.ts');
 const store = await import('../src/store.ts');
 const root = repo(), linked = prepareWorkspace(root,'soleil','nuke');
 process.env.HERDR_APP_HOME = join(root,'app-state'); process.env.WAIFU_HOME = join(root,'waifu-home');
 process.env.COMPANION_STATE_DIR = join(root,'companion-state');
 const terminals = [
  {address:'t1',cwd:linked.cwd,state:'live',labels:{'companion.character':'soleil','companion.spawn':'s1'}},
  {address:'t2',cwd:join(linked.cwd,'src'),state:'live',labels:{'companion.character':'mina','companion.spawn':'s2'}},
  {address:'t3',cwd:root,state:'live',labels:{'companion.character':'vera','companion.spawn':'s3'}},
 ];
 for (const t of terminals) store.writeSpawn({terminal:t.address,spawn:t.labels['companion.spawn'],character:t.labels['companion.character'],agent:'claude',cwd:t.cwd,ts:1,modPane:`chat-${t.address}`});
 const stopped: string[] = [], closed: string[] = [];
 const h:any = {terminals:()=>terminals,world:()=>({spaces:[{tabs:[{terminals:terminals.map(t=>({terminal:t.address,pane:`pane-${t.address}`}))}]}]}),stop:(id:string)=>{stopped.push(id); terminals.find(t=>t.address===id)!.state='finished';},do:(_cmd:string,args:any)=>closed.push(args.pane)};
 return {admin,store,root,linked,terminals,stopped,closed,h};
}

test("nuke removes only the reviewed linked worktree, its branch and companions, including dirty and ignored files", async () => {
 const {admin,store,root,linked,terminals,stopped,closed,h} = await removalFixture();
 writeFileSync(join(linked.cwd,'src/file'),'uncommitted');
 writeFileSync(join(linked.cwd,'.gitignore'),'ignored\n'); writeFileSync(join(linked.cwd,'ignored'),'cache'); writeFileSync(join(linked.cwd,'new.txt'),'untracked');
 admin.renameWorktree('t1','s1','Disposable',h);
 const plan = admin.nukePreview('t1','s1',h);
 assert.equal(plan.name,'Disposable'); assert.ok(plan.changes >= 3); assert.equal(plan.terminals.length,2);
 assert.throws(()=>admin.nukeWorktree('t1','s1',plan.token,'wrong',h),/confirmation/); assert.deepEqual(stopped,[]);
 const result = admin.nukeWorktree('t1','s1',plan.token,plan.phrase,h);
 assert.deepEqual(result.warnings,[]); assert.deepEqual(stopped,['t1','t2']);
 assert.equal(terminals[2].state,'live');
 assert.equal(git(root,'worktree','list','--porcelain').includes(linked.worktree!),false);
 assert.equal(git(root,'branch','--list',linked.branch!), '');
 assert.equal(store.readSpawn('t1'),null); assert.ok(store.readSpawn('t3'));
 assert.deepEqual(new Set(closed),new Set(['pane-t1','pane-t2','chat-t1','chat-t2']));
 assert.equal(readFileSync(join(root,'src/file'),'utf8'),'committed');
 assert.equal(admin.worktreeName(linked.worktree!), '');
});

test("nuke protects main and locked worktrees, and rejects changed previews before stopping anyone", async () => {
 const {admin,root,linked,h,stopped,terminals} = await removalFixture();
 assert.throws(()=>admin.nukePreview('t3','s3',h),/main checkout/);
 git(root,'worktree','lock',linked.worktree!); assert.throws(()=>admin.nukePreview('t1','s1',h),/locked/); git(root,'worktree','unlock',linked.worktree!);
 const plan = admin.nukePreview('t1','s1',h);
 writeFileSync(join(linked.cwd,'changed.txt'),'new');
 assert.throws(()=>admin.nukeWorktree('t1','s1',plan.token,plan.phrase,h),/changed/);
 const next = admin.nukePreview('t1','s1',h);
 terminals[1].labels['companion.spawn']='replaced';
 assert.throws(()=>admin.nukeWorktree('t1','s1',next.token,next.phrase,h),/changed/);
 assert.deepEqual(stopped,[]);
});

test("failed shutdown keeps files and branch, and a stopped source can be reviewed again", async () => {
 const {admin,linked,h,terminals} = await removalFixture();
 const plan = admin.nukePreview('t1','s1',h);
 h.stop = (id:string) => { if(id==='t2') throw new Error('cannot stop'); terminals[0].state='finished'; };
 assert.throws(()=>admin.nukeWorktree('t1','s1',plan.token,plan.phrase,h),/cannot stop/);
 assert.equal(readFileSync(join(linked.cwd,'src/file'),'utf8'),'committed');
 assert.equal(git(linked.cwd,'branch','--show-current'),linked.branch);
 const retry = admin.nukePreview('t1','s1',h); assert.equal(retry.terminals.length,1);
});

test("a terminal appearing during shutdown blocks deletion", async () => {
 const {admin,linked,h,terminals} = await removalFixture();
 const plan = admin.nukePreview('t1','s1',h), stop = h.stop;
 h.stop = (id:string) => { stop(id); if(id==='t2') terminals.push({address:'t4',cwd:linked.cwd,state:'live',labels:{'companion.character':'mimi','companion.spawn':'s4'}}); };
 assert.throws(()=>admin.nukeWorktree('t1','s1',plan.token,plan.phrase,h),/still running/);
 assert.equal(readFileSync(join(linked.cwd,'src/file'),'utf8'),'committed');
});

test("background removal job completes with isolated CLI stubs and persists its result", async () => {
 const {admin,root,linked,terminals} = await removalFixture();
 const bins = join(root,'fake-bin'); mkdirSync(bins);
 const database = join(root,'fake-terminals.json'); writeFileSync(database,JSON.stringify(terminals));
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
 for(const bin of ['hc','herdr-app']) writeFileSync(join(bins,bin),script,{mode:0o700});
 const oldPath = process.env.PATH;
 process.env.PATH = bins + ':' + oldPath;
 let job: any;
 try {
   const plan = admin.nukePreview('t1','s1');
   const started = admin.startNuke('t1','s1',plan.token,plan.phrase);
   for(let i=0;i<100;i++) { job = admin.readNukeJob(started.id); if(job.state!=='running') break; await new Promise(r=>setTimeout(r,50)); }
   assert.equal(job.state,'done',JSON.stringify(job));
   assert.equal(job.result.path,linked.worktree);
   assert.deepEqual(job.result.warnings,[]);
   assert.equal(git(root,'branch','--list',linked.branch!), '');
 } finally { process.env.PATH = oldPath; }
});

test("quest fails immediately after its worker stops even if later worktree removal fails", async () => {
 const {admin,linked,h,terminals,root} = await removalFixture();
 const board=await import('../src/quest-board.ts');
 const q=board.postQuest({effort:2,impact:3,title:'Task',summary:'Fix it',details:'',project:root,agent:'claude',author:'soleil'});
 const reserved=board.reserveQuest(q.id,q.revision,'soleil'),a=board.attempt(reserved)!;
 board.updateAttempt(q.id,a.id,(q,a)=>{q.state='active';a.terminal='t1';a.spawn='s1';a.worktree=linked.worktree!;});
 const plan=admin.nukePreview('t1','s1',h);
 h.stop=(id:string)=>{if(id==='t2')throw new Error('cannot stop second worker');terminals[0].state='finished';};
 assert.throws(()=>admin.nukeWorktree('t1','s1',plan.token,plan.phrase,h),/cannot stop/);
 assert.equal(board.questById(q.id).state,'failed');
 assert.equal(readFileSync(join(linked.cwd,'src/file'),'utf8'),'committed');
});

test("without a Herdr window, a worktree is still removed with its companions; only the panes are skipped", async () => {
 const {admin,store,root,linked,stopped,h} = await removalFixture();
 const { HerdrError } = await import('../src/herdr.ts');
 const gone = () => { throw new HerdrError('herdr-app ls: herdr-app: no Herdr window at /x/herdr-app.sock: Connection refused (os error 61)'); };
 const noWindow:any = {...h, world:gone, do:gone};
 const plan = admin.nukePreview('t1','s1',noWindow);
 const result = admin.nukeWorktree('t1','s1',plan.token,plan.phrase,noWindow);
 assert.deepEqual(result.warnings,[]); assert.deepEqual(stopped,['t1','t2']);
 assert.equal(git(root,'worktree','list','--porcelain').includes(linked.worktree!),false);
 assert.equal(store.readSpawn('t1'),null);
});
