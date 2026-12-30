// Prueba del protocolo con una app de mentira: node server.mjs, y luego node test.mjs
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import WebSocket from "ws";
const base = process.env.URL ?? "http://localhost:8787";
const newKey = () => randomBytes(20).toString("hex");
let n = 0;
const post = (key, method, params, headers = {}) => fetch(`${base}/mcp/${key}`, { method: "POST", headers: { "Content-Type": "application/json", ...headers }, body: JSON.stringify({ jsonrpc: "2.0", id: ++n, method, params }) });
const call = async (key, name, args = {}, headers) => (await (await post(key, "tools/call", { name, arguments: args }, headers)).json()).result;
const app = (key, onAsk) => new Promise((ok, no) => { const w = new WebSocket(`${base.replace("http", "ws")}/app`, { headers: { Authorization: `Bearer ${key}` } }); w.on("open", () => ok(w)); w.on("error", no); w.on("message", (m) => onAsk(String(m) === "pong" ? "pong" : JSON.parse(m), w)); });
const echo = (q, w) => q.id && w.send(JSON.stringify({ id: q.id, ok: true, text: `${q.tool}:${JSON.stringify(q.args)}`, image: q.tool === "screenshot" ? "AAAA" : null }));

const key = newKey();
assert.ok((await (await post(key, "tools/list")).json()).result.tools.length >= 19);
assert.ok((await call(key, "how_to", { topic: "vehicle" })).content[0].text.includes("wheelbase"));
assert.ok((await call(key, "how_to", { topic: "constructor" })).isError);
let r = await call(key, "get_scene");
assert.ok(r.isError && r.content[0].text.includes("isn't connected"));
const w = await app(key, echo);
r = await call(key, "build", { steps: [{ op: "add" }] });
assert.equal(r.content[0].text, 'build:{"steps":[{"op":"add"}]}');
assert.equal((await call(key, "screenshot")).content[0].type, "image");
{ // ping de la app
	const k = newKey(); let got; const p = new Promise((ok) => (got = ok));
	const a = await app(k, (q) => q === "pong" && got()); a.send("ping"); await p;
}
{ // un archivo llega entero y antes de su pedido
	const k = newKey(), pic = randomBytes(1_500_000); let buf = Buffer.alloc(0);
	await app(k, (q, s) => { if (q.part) buf = Buffer.concat([buf, Buffer.from(q.part, "base64")]); else if (q.tool) s.send(JSON.stringify({ id: q.id, ok: buf.equals(pic), text: q.args.name })); });
	r = await call(k, "add_reference", { data: `data:image/png;base64,${pic.toString("base64")}`, name: "Zorro" });
	assert.ok(!r.isError && r.content[0].text === "Zorro");
	for (const url of ["http://example.com/a.png", "https://127.0.0.1/a.png", "https://localhost/a.png", "https://x.railway.internal/a.png", "https://example.com:8443/a.png", "no"]) assert.ok((await call(k, "add_reference", { url })).isError, url);
}
{ // la app sabe quién pide
	const k = newKey(), seen = [];
	await app(k, (q, s) => { seen.push([q.tool, q.from]); s.send(JSON.stringify({ id: q.id, ok: true, text: "" })); });
	const h = await post(k, "initialize", { protocolVersion: "2025-06-18", clientInfo: { name: "Claude é" } });
	await call(k, "undo", {}, { "Mcp-Session-Id": h.headers.get("mcp-session-id") });
	assert.deepEqual(seen, [["connect", "Claude é"], ["undo", "Claude é"]]);
}
assert.ok((await call(newKey(), "get_scene")).isError); // otra clave, otra sala
const closed = new Promise((ok) => w.on("close", ok));
await app(key, (_, s) => s.close());
await closed;
r = await call(key, "get_scene");
assert.ok(r.content[0].text.includes("lost its connection"));
const late = call(key, "get_scene"); // el celular vuelve de segundo plano
await new Promise((ok) => setTimeout(ok, 1000));
await app(key, (q, s) => q.id && s.send(JSON.stringify({ id: q.id, ok: true, text: "volvió" })));
assert.equal((await late).content[0].text, "volvió");
for (const [path, init, want] of [["/mcp/corta", { method: "POST" }, 404], [`/mcp/${key}`, {}, 405], [`/mcp/${key}`, { method: "POST", body: "{" }, 400], ["/", {}, 200]]) assert.equal((await fetch(base + path, init)).status, want, path);
console.log("Todo el MCP pasó");
process.exit(0);
