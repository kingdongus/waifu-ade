// Render the actual Hub with synthetic sessions and completed, deterministic scenery.
// The fake toolkit is used only to compute layout/asset plans outside render.
import { cpSync, mkdtempSync, readFileSync, writeFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { spawnSync } from "node:child_process";
const root = resolve(import.meta.dirname, ".."),
  scratch = mkdtempSync(join(tmpdir(), "companion-hub-check-"));
const fixture = join(scratch, "mod"),
  planning = join(scratch, "planning");
function patch(file: string, from: string, to: string) {
  const s = readFileSync(file, "utf8");
  if (!s.includes(from)) throw Error(`Fixture marker missing in ${file}: ${from}`);
  writeFileSync(file, s.replace(from, to));
}
try {
  cpSync(join(root, "mod/companion"), fixture, { recursive: true });
  cpSync(join(root, "test/fake"), planning, { recursive: true });
  for (const name of readdirSync(join(root, "mod/companion")).filter((n) => n.endsWith(".js"))) {
    writeFileSync(
      join(planning, name),
      readFileSync(join(root, "mod/companion", name), "utf8")
        .replaceAll('from "gpui-kit"', 'from "./gpui-kit.js"')
        .replaceAll('from "gpui-base"', 'from "./gpui-base.js"')
        .replaceAll('from "herdr"', 'from "./herdr.js"'),
    );
  }
  const { battlefieldLayout, groupBattlefields } = await import(pathToFileURL(join(planning, "battlefield.js")).href);
  const { islandPlan, biomeFor } = await import(pathToFileURL(join(planning, "islands.js")).href);
  const terrainOnly = process.argv.includes("--terrain-only");
  const selectedBiomes = terrainOnly
    ? { "/demo/Forest": "forest", "/demo/Desert": "desert", "/demo/Crystal cavern": "crystal_cavern" }
    : {};
  const members = terrainOnly
    ? Object.keys(selectedBiomes).map((project, i) => ({
        character: ["soleil", "miso", "maurice"][i],
        terminal: `t${i + 1}`,
        spawn: "demo",
        project,
        worktree: project + "/main",
        name: "Main",
        state: "idle",
      }))
    : ["soleil", "mina", "joseph", "miso", "maurice", "gilgamesh"].map((character, i) => ({
        character,
        terminal: `t${i + 1}`,
        spawn: "demo",
        project: i < 3 ? "/demo/Atlas" : "/demo/Garden",
        worktree: i < 3 ? `/demo/Atlas/${i === 2 ? "docs" : "main"}` : "/demo/Garden/main",
        name: i === 2 ? "Documentation" : "Main",
        state: i % 3 === 0 ? "working" : i % 3 === 1 ? "blocked" : "idle",
        reason: i % 3 === 1 ? "Review requested" : "",
        current: i === 0,
      }));
  const layout = battlefieldLayout(groupBattlefields(members), 1500);
  const plans = Object.fromEntries(
    layout.projects.map((p: any) => [
      p.project,
      islandPlan(p, biomeFor(p.project, selectedBiomes[p.project as keyof typeof selectedBiomes])),
    ]),
  );
  if (terrainOnly) for (const plan of Object.values(plans) as any[]) plan.decorations = [];
  writeFileSync(
    join(fixture, "demo-plans.js"),
    `export const plans=${JSON.stringify(plans)};\nexport const selectedBiomes=${JSON.stringify(selectedBiomes)};\n`,
  );
  patch(join(fixture, "main.js"), "import { props, terminals,", "import { props as realProps, terminals,");
  patch(join(fixture, "main.js"), "const fileKey =", "const props=()=>({hub:true,mode:'battlefield'});\nconst fileKey =");
  patch(
    join(fixture, "party.js"),
    "partyMembers(terminalRows = terminals(), live = agents()) {",
    `partyMembers(terminalRows = terminals(), live = agents()) { return ${JSON.stringify(members)};`,
  );
  patch(
    join(fixture, "battlefield.js"),
    "const C =",
    "import {plans as demoPlans,selectedBiomes} from './demo-plans.js';\nimport {prepareGround} from './ground.js';\nfor(const plan of Object.values(demoPlans))prepareGround(plan.ground);\nconst C =",
  );
  patch(
    join(fixture, "battlefield.js"),
    "biomeFor(group.project,shared('companion.biomes')?.[group.project])",
    "biomeFor(group.project,selectedBiomes[group.project]||shared('companion.biomes')?.[group.project])",
  );
  patch(
    join(fixture, "battlefield.js"),
    "biomeFor(terrain.project,shared('companion.biomes')?.[terrain.project])",
    "biomeFor(terrain.project,selectedBiomes[terrain.project]||shared('companion.biomes')?.[terrain.project])",
  );
  patch(
    join(fixture, "battlefield.js"),
    "biomeFor(project,shared('companion.biomes')?.[project])",
    "biomeFor(project,selectedBiomes[project]||shared('companion.biomes')?.[project])",
  );
  patch(join(fixture, "battlefield.js"), "root.child(owner.battleScene);", "root.child(battlefieldFields(owner,cx,Companion));");
  const check = (phase: string) => {
    const result = spawnSync(process.argv[2] || process.env.HERDR_APP || "herdr-app", ["check", fixture], {
      encoding: "utf8",
      timeout: 90000,
    }); // a loaded machine renders slowly; a hang still fails
    process.stdout.write(`${phase}: ${result.stdout || ""}`);
    process.stderr.write(result.stderr || "");
    if (result.status !== 0) throw Error(`Populated Hub ${phase} check failed: ${result.error || result.status}`);
  };
  check("initial terrain");
  // Create the same retained scenery children as the live planner before the
  // second check's first frame, validating their actual native lifecycle.
  patch(
    join(fixture, "battlefield.js"),
    "owner.battleScene=cx.new(BattlefieldScene,{key:owner.battleSceneKey});",
    `owner.battleScene=cx.new(BattlefieldScene,{key:owner.battleSceneKey});
    owner.battleLayout=battlefieldLayout(groupBattlefields(owner.partyMembers()),owner.battleW);
    owner.battleIslandPlans=new Map(owner.battleLayout.projects.map(p=>[p.project,{plan:demoPlans[p.project],job:null}]));
    syncIslandViews(owner,cx);`,
  );
  patch(
    join(fixture, "battlefield.js"),
    "plan:islandBase(terrain),job:islandPlanSteps(terrain,biome)",
    "plan:demoPlans[terrain.project],job:null",
  );
  check("retained scenery");
  // Exercise native percentage paths, offscreen culling, and the backdrop's
  // independent zoom at the same camera positions used during visual QA.
  let camera = "{x:-16,y:-16,zoom:1}";
  for (const [phase, next] of [
    ["horizontal pan", "{x:580,y:80,zoom:1}"],
    ["vertical empty space", "{x:-240,y:1600,zoom:1}"],
    ["world overview", "{x:-16,y:-16,zoom:.4}"],
    ["character closeup", "{x:500,y:460,zoom:2}"],
  ]) {
    patch(join(fixture, "battlefield.js"), `owner.battleCamera=${camera}`, `owner.battleCamera=${next}`);
    camera = next;
    check(phase);
  }
  patch(join(fixture, "battlefield.js"), `owner.battleCamera=${camera}`, "owner.battleCamera={x:-16,y:-16,zoom:1}");
  if (!terrainOnly) {
    const event = { id: "native-mail", ts: 1000, from: members[0], to: members[3] };
    patch(
      join(fixture, "battlefield.js"),
      "import {initMail,closeMail} from './mail.js';",
      `import {initMail,closeMail,mailArt,mailAnchor} from './mail.js';\nconst mailSample=${JSON.stringify(event)};let mailAge=40;`,
    );
    patch(
      join(fixture, "battlefield.js"),
      "map.children(lineageLinks(members,anchors,u,Date.now(),s)).child(owner.battleMailView).children(labels);",
      `const mailSource=mailAnchor(owner,mailSample.from);
      map.children(lineageLinks(members,anchors,u,Date.now(),s)).child(mailArt({active:[{event:mailSample,from:mailSource,at:1000,duration:1000,arc:100}]},owner,1000+mailAge)).children(labels);`,
    );
    check("mail departure glow");
    patch(join(fixture, "battlefield.js"), "mailAge=40", "mailAge=640");
    check("mail midflight");
    patch(join(fixture, "battlefield.js"), "mailAge=640", "mailAge=1200");
    check("mail arrival glow");
    // The Party and Hub share the same anchored editor. Exercise its native
    // content with local synthetic sessions, without launching any agents.
    const terminalRows = members.map((m) => ({
      address: m.terminal,
      state: "live",
      labels: { "companion.character": m.character, "companion.agent": "codex", "companion.spawn": m.spawn },
    }));
    patch(join(fixture, "party.js"), "import { terminals, agents,", "import { terminals as realTerminals, agents,");
    patch(join(fixture, "party.js"), "const fileKey =", `const terminals=()=>${JSON.stringify(terminalRows)};\nconst fileKey =`);
    patch(join(fixture, "battlefield.js"), "run, panes, terminals, hc,", "run, panes, terminals as realTerminals, hc,");
    patch(join(fixture, "battlefield.js"), "const C =", `const terminals=()=>${JSON.stringify(terminalRows)};\nconst C =`);
    patch(
      join(fixture, "battlefield.js"),
      "owner.battlePanels=[];",
      "owner.battlePanels=[{key:'panel-party',kind:'party',x:36,y:36,w:760,h:560,z:1}];",
    );
    check("Party portraits and pencil controls");
    const member = members[0];
    patch(
      join(fixture, "battlefield.js"),
      "owner.battleContext=cx;",
      `owner.battleContext=cx;owner.worktreeEditor=${JSON.stringify({ mode: "rename", terminal: member.terminal, spawn: member.spawn, path: member.worktree, name: member.name, busy: false, inline: true, inlineId: `party-rename-${member.worktree}` })};`,
    );
    check("Party rename popover");
  }
} finally {
  if (process.argv.includes("--keep")) console.log(`Preview fixture: ${fixture}`);
  else rmSync(scratch, { recursive: true, force: true });
}
