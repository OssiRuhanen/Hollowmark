import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import worker from "./src/index.js";

test("court and spy orders reach the mailbox from both the site and set_realm", async () => {
  const db = new DatabaseSync(":memory:");
  db.exec(readFileSync(new URL("schema.sql", import.meta.url), "utf8"));
  db.exec(`
    INSERT INTO codes(code,created) VALUES ('player',0);
    INSERT INTO groups VALUES ('player','{"name":"Home"}','accepted',NULL,'["voice"]',0,0);
    INSERT INTO blobs VALUES ('members','{"of":{"voice":{"faction":"home","alive":true}}}',0);
    INSERT INTO blobs VALUES ('fogl:home','{"characters":{"voice":{"faction":"home","alive":true}}}',0);
  `);
  const DB = { prepare(sql) {
    const s = db.prepare(sql);
    return { bind: (...args) => ({ first: () => s.get(...args), all: () => ({ results: s.all(...args) }), run: async () => s.run(...args) }) };
  } };
  const limits = { limit: () => ({ success: true }) };
  const post = (path, body) => worker.fetch(new Request("https://test/" + path, { method: "POST", body: JSON.stringify(body) }), { DB, CODES: limits, AGENTS: limits });
  const rpc = async (method, params) => (await (await post("mcp?code=player", { id: 1, method, params })).json()).result;
  const { tools } = await rpc("tools/list");
  const levers = tools.find(t => t.name === "set_realm").inputSchema.properties.lever.enum;
  assert.ok(levers.includes("build"));
  for (const [kind, text] of [
    ["court", "vel=guarantee"], ["court", "vel=off"], ["court", "vel=embargo pact"], ["court", "vel=embargo off"],
    ["spy", "vel=slander"], ["spy", "vel=poach edda"],
  ]) {
    assert.ok(levers.includes(kind));
    assert.equal((await post("api/messages", { code: "player", to: "voice", kind, text })).status, 200);
    db.exec("UPDATE messages SET created = 0"); // Put the first order outside the per-target cooldown.
    const result = await rpc("tools/call", { name: "set_realm", arguments: { people: "home", lever: kind, set: text } });
    assert.ok(!result.isError, result.content[0].text);
    assert.equal(db.prepare("SELECT count(*) AS n FROM messages WHERE kind=? AND text=? AND target='voice'").get(kind, text).n, 2);
    db.exec("DELETE FROM messages");
  }
  for (const [kind, text] of [["court", "vel=embargo"], ["spy", "vel=poach"]]) {
    assert.equal((await post("api/messages", { code: "player", to: "voice", kind, text })).status, 400);
  }
  db.close();
});
