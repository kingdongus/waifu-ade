import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { relayMessage } from "../src/rich.ts";
import { promptContent, resolveCrossSession, writeSpawn } from "../src/store.ts";
import { Herdr } from "../src/herdr.ts";

const source = 'uds:/tmp/cc-socks/90556.sock';
const raw = `<cross-session-message from="${source}" from-name="herdr-companions-69" from-mode="prompting">\nHello everyone.\nSecond line.\n</cross-session-message>`;

test('hc envelopes accept base-36 and remote terminal IDs, preserving content and sender', () => {
  const body = "Message from Biscuit.\n\nTequila J, you're cool. No reply needed!";
  for (const terminal of ['t10', 't1h', 'tzz', 'studio-mac/t1h']) {
    const wrapped = `<hc from="${terminal}">${body}</hc>`;
    assert.deepEqual(relayMessage(wrapped), {text:body,terminal});
    assert.deepEqual(relayMessage(`<hc from="${terminal}">${wrapped}</hc>`), {text:body,terminal});
    assert.equal(relayMessage(`Example: ${wrapped}`).text, `Example: ${wrapped}`);
    assert.equal(relayMessage(wrapped + wrapped).text, wrapped + wrapped);
  }
  for (const terminal of ['../t1h','t1h/../../secret','not a terminal']) {
    const wrapped=`<hc from="${terminal}">${body}</hc>`;
    assert.equal(relayMessage(wrapped).text, wrapped);
  }
});

test('Claude and Codex snapshot the companion behind an alphanumeric sender ID', () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), 'companion-hc-relay-'));
  writeSpawn({terminal:'t1h',character:'biscuit',agent:'claude',spawn:'biscuit-session',cwd:'/',ts:100});
  for(const agent of ['claude','codex']){
    const content=promptContent('<hc from="t1h">Hello, Tequila J.\n\nNo reply needed!</hc>',agent);
    assert.equal(content.raw,'Hello, Tequila J.\n\nNo reply needed!');
    assert.deepEqual(content.sender,{terminal:'t1h',character:'biscuit',spawn:'biscuit-session'});
    assert.deepEqual(promptContent(content.raw,agent,content.sender),content,'normalization is idempotent');
  }
});

test("cross-session envelopes strip transport metadata, preserve lines, and leave examples untouched", () => {
  assert.deepEqual(relayMessage(raw), {text:'Hello everyone.\nSecond line.',source,sourceName:'herdr-companions-69'});
  assert.equal(relayMessage(`Example: ${raw}`).text, `Example: ${raw}`);
  assert.equal(relayMessage(raw + raw).text, raw + raw);
  assert.equal(relayMessage(raw.replace('from-mode=', 'from=')).text, raw.replace('from-mode=', 'from='));
  assert.equal(relayMessage(`<cross-session-message from-name="Vera">Hello</cross-session-message>`).source, undefined);
  assert.equal(relayMessage(`<cross-session-message from-mode='prompting' from='${source}'>\n Hello \n</cross-session-message>`).text, ' Hello ');
});

test("cross-session identity uses live local PID and spawn labels, never a name or recycled PID", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), 'companion-cross-'));
  writeSpawn({terminal:'t16',character:'the-archivist',agent:'claude',spawn:'archive',cwd:'/',ts:100});
  const terminal: any = {address:'t16',state:'live',foreground:{pid:90556},labels:{'companion.spawn':'archive','companion.character':'the-archivist'}};
  const h = new Herdr(() => ({code:0,stdout:JSON.stringify({terminals:[terminal]}),stderr:''}));
  const resolve = (endpoint: string, at = 200) => resolveCrossSession(endpoint, at, h);
  const content = promptContent(raw, 'claude', undefined, {at:200,resolve});
  assert.deepEqual(content.sender, {terminal:'t16',character:'the-archivist',spawn:'archive',source});
  assert.equal(content.raw,'Hello everyone.\nSecond line.');
  terminal.state = 'finished';
  assert.deepEqual(promptContent(content.raw, 'claude', content.sender, {resolve}).sender, content.sender, 'saved identity survives source exit');
  assert.equal(resolve(source), undefined);
  terminal.state = 'live';
  assert.equal(resolve(source, 99), undefined, 'new spawn cannot adopt old message');
  terminal.labels['companion.spawn'] = 'changed';
  assert.equal(resolve(source), undefined);
  assert.equal(resolve('uds:/tmp/cc-socks/not-a-pid.sock'), undefined);
  const unknown = promptContent(raw, 'claude', undefined, {resolve});
  assert.equal(unknown.sender?.character, undefined);
  assert.equal(unknown.sender?.name, 'herdr-companions-69');
  assert.equal(unknown.raw, 'Hello everyone.\nSecond line.');
});
