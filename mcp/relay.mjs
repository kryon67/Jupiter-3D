// Servidor MCP de Júpiter 3D para Node (sin Cloudflare). Basado en mcp/src/index.ts de RuForma Studio, GPL-3.0.
//
//   App  --WebSocket /app (Bearer <clave>)-->  este servidor  <--HTTPS /mcp/<clave>--  Claude
//
// La clave la crea la app: 160 bits al azar. Quien la tenga puede pedir cosas,
// pero nada corre hasta que la persona aprueba la conexión en la app.
import { WebSocketServer } from "ws";
import { randomUUID } from "node:crypto";
import { lookup } from "node:dns/promises";
import { GUIDES } from "./guides.mjs";
import { INSTRUCTIONS, TOOLS } from "./tools.mjs";

const KEY = /^[0-9a-f]{40}$/;
const VERSIONS = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_BODY = 8_000_000;
const MAX_FILE = 25_000_000;
const MAX_ROOMS = 50;
const MAX_WAITING = 16;
// La app contesta en 40 s como mucho; muchas IA se rinden a los 60.
const WAIT = 50_000;
// En el celular la app se corta al pasar a otra: se le da tiempo de volver.
const BACK = 25_000;
const RECENT = 60 * 60_000;

/** clave -> { ws, waiting, arrivals, left } */
const rooms = new Map();
const fail = (id, code, message) => ({ jsonrpc: "2.0", id: id ?? null, error: { code, message } });
const named = (m) => String(m.params?.clientInfo?.title ?? m.params?.clientInfo?.name ?? "").slice(0, 60);
const online = (room) => (room?.ws?.readyState === 1 ? room.ws : null);

setInterval(() => {
	for (const [key, r] of rooms) if (!r.ws && Date.now() - r.left > RECENT) rooms.delete(key);
}, 60_000).unref();

/** El nombre que dio la IA al iniciar la sesión, o el de su cliente. */
function caller(headers) {
	const hex = String(headers["mcp-session-id"] ?? "").match(/^[0-9a-f-]{36}\.((?:[0-9a-f]{2})+)$/)?.[1];
	return hex ? Buffer.from(hex, "hex").toString() : String(headers["user-agent"] ?? "").slice(0, 60);
}

async function ask(key, tool, args, from, file) {
	const room = rooms.get(key);
	if (room && !online(room) && Date.now() - room.left < RECENT)
		await new Promise((done) => {
			const end = () => {
				clearTimeout(t);
				room.arrivals.delete(end);
				done();
			};
			const t = setTimeout(end, BACK);
			room.arrivals.add(end);
		});
	const now = rooms.get(key);
	const ws = online(now);
	if (!ws) return { ok: false, text: "Jupiter 3D isn't connected. Ask the user to open Jupiter 3D, tap AI and turn the connection on. On a phone it goes on working in the background if Build in the background is on there." };
	if (now.waiting.size >= MAX_WAITING) return { ok: false, text: "Too many requests at once. Wait for the earlier ones." };
	const id = randomUUID();
	return new Promise((done) => {
		const end = (r) => {
			clearTimeout(t);
			now.waiting.delete(id);
			done(r);
		};
		const t = setTimeout(() => end({ ok: false, text: "Jupiter 3D didn't answer in time. It may be busy or in the background. The change may still go through, so check the scene before trying again." }), WAIT);
		now.waiting.set(id, end);
		if (file) for (let i = 0; i < file.length; i += 450_000) ws.send(JSON.stringify({ id, part: file.subarray(i, i + 450_000).toString("base64") }));
		ws.send(JSON.stringify({ id, tool, args, from }));
	});
}

const PRIVATE = /^(?:0\.|10\.|127\.|169\.254\.|172\.(?:1[6-9]|2\d|3[01])\.|192\.168\.|100\.(?:6[4-9]|[7-9]\d|1[01]\d|12[0-7])\.|::1?$|f[cd]|fe80|::ffff:)/i;
async function publicUrl(value) {
	const u = new URL(value);
	if (u.protocol !== "https:" || u.port || u.username || !/\.[a-z][a-z0-9-]*$/i.test(u.hostname) || /\.(?:internal|local)$/i.test(u.hostname)) throw new Error("url must be a public https address.");
	const list = await lookup(u.hostname, { all: true });
	if (!list.length || list.some((a) => PRIVATE.test(a.address))) throw new Error("url must be a public https address.");
	return u;
}

/** Baja aquí la referencia, para que el celular nunca abra una dirección elegida por una IA. */
async function reference(key, a, from) {
	const no = (text) => ({ ok: false, text });
	let name = typeof a?.name === "string" ? a.name : "";
	let file;
	if (typeof a?.data === "string" && a.data) {
		const raw = a.data.slice(a.data.lastIndexOf(",") + 1).replace(/\s/g, "");
		if (!/^[A-Za-z0-9+/]+=*$/.test(raw)) return no("data must be the file in base64.");
		file = Buffer.from(raw, "base64");
	} else {
		try {
			let u = await publicUrl(String(a?.url ?? ""));
			let r;
			for (let hop = 0; ; hop++) {
				r = await fetch(u, { redirect: "manual", headers: { Accept: "image/*,video/*", "User-Agent": "Jupiter3D/1.0" }, signal: AbortSignal.timeout(20_000) });
				if (r.status < 300 || r.status > 399) break;
				if (hop >= 4 || !r.headers.get("location")) return no("That address redirects too many times.");
				u = await publicUrl(new URL(r.headers.get("location"), u).href);
			}
			if (!r.ok || !r.body) return no(`That address answered with error ${r.status}. Try another copy of the file.`);
			if (/html|json|xml|text/.test(r.headers.get("content-type") ?? "")) return no("That address leads to a page, not to a file. Use the address of the picture or video itself.");
			const parts = [];
			let n = 0;
			for await (const p of r.body) {
				n += p.length;
				if (n > MAX_FILE) return no("That file is over 25 MB.");
				parts.push(Buffer.from(p));
			}
			file = Buffer.concat(parts);
			if (!name) name = decodeURIComponent(u.pathname.split("/").pop() ?? "");
		} catch (e) {
			return no(/public https/.test(e.message) ? e.message : "That address didn't answer. Give the https address of a picture or video, or the picture itself as data.");
		}
	}
	return ask(key, "add_reference", { name: name.slice(0, 60) || "Reference" }, from, file);
}

async function rpc(key, m, from) {
	if (!m || typeof m !== "object" || typeof m.method !== "string") return m && typeof m === "object" && ("result" in m || "error" in m) ? null : fail(null, -32600, "Invalid request");
	if (m.id === undefined || m.id === null) return null;
	const ok = (result) => ({ jsonrpc: "2.0", id: m.id, result });
	switch (m.method) {
		case "initialize": {
			const v = m.params?.protocolVersion;
			// La app muestra ya su aviso de aprobar; aquí no se espera la respuesta.
			online(rooms.get(key))?.send(JSON.stringify({ id: randomUUID(), tool: "connect", args: {}, from: named(m) }));
			return ok({ protocolVersion: VERSIONS.includes(v) ? v : VERSIONS[0], capabilities: { tools: {} }, serverInfo: { name: "jupiter-3d", title: "Júpiter 3D", version: "1.0.0" }, instructions: INSTRUCTIONS });
		}
		case "ping":
			return ok({});
		case "tools/list":
			return ok({ tools: TOOLS });
		case "tools/call": {
			const name = m.params?.name;
			if (!TOOLS.some((t) => t.name === name)) return fail(m.id, -32602, `Unknown tool: ${name}`);
			const args = m.params?.arguments ?? {};
			if (name === "how_to") {
				const g = Object.hasOwn(GUIDES, String(args.topic)) ? GUIDES[args.topic] : undefined;
				return ok({ content: [{ type: "text", text: g ?? `There is no guide for that. There are: ${Object.keys(GUIDES).join(", ")}` }], isError: !g });
			}
			const r = name === "add_reference" ? await reference(key, args, from) : await ask(key, name, args, from);
			const content = [{ type: "text", text: r.text }];
			if (r.image) content.unshift({ type: "image", data: r.image, mimeType: "image/jpeg" });
			return ok({ content, isError: !r.ok });
		}
		default:
			return fail(m.id, -32601, `Unknown method: ${m.method}`);
	}
}

/** Direcciones que atiende Júpiter 3D. */
export const owns = (url) => /^\/(?:mcp\/|app(?:$|\?))/.test(url);

export async function handle(req, res) {
	const reply = (status, body, headers = {}) => {
		if (res.headersSent) return;
		res.writeHead(status, { "Cache-Control": "no-store", ...(body === undefined ? {} : { "Content-Type": typeof body === "string" ? "text/plain; charset=utf-8" : "application/json" }), ...headers });
		res.end(body === undefined ? undefined : typeof body === "string" ? body : JSON.stringify(body));
	};
	try {
		const key = /^\/mcp\/([^/?]+)\/?(?:\?.*)?$/.exec(req.url)?.[1] ?? "";
		if (!KEY.test(key)) return reply(404, "Not found\n");
		if (req.method !== "POST") return reply(405, undefined, { Allow: "POST" });
		const chunks = [];
		let size = 0;
		for await (const c of req) {
			size += c.length;
			if (size > MAX_BODY) return reply(413, "Too large\n", { Connection: "close" });
			chunks.push(c);
		}
		let msg;
		try {
			msg = JSON.parse(Buffer.concat(chunks).toString());
		} catch {
			return reply(400, fail(null, -32700, "Invalid JSON"));
		}
		const list = Array.isArray(msg) ? msg.slice(0, 20) : [msg];
		const from = caller(req.headers);
		const out = (await Promise.all(list.map((m) => rpc(key, m, from)))).filter(Boolean);
		if (!out.length) return reply(202);
		const hello = !Array.isArray(msg) && msg?.method === "initialize";
		reply(200, Array.isArray(msg) ? out : out[0], hello ? { "Mcp-Session-Id": `${randomUUID()}.${Buffer.from(named(msg)).toString("hex")}` } : {});
	} catch {
		reply(400, "Bad request\n");
	}
}

export function attach(server) {
	const wss = new WebSocketServer({ noServer: true, maxPayload: 64 * 1024 * 1024, perMessageDeflate: false });
	server.on("upgrade", (req, socket, head) => {
		if (!/^\/app(?:$|\?)/.test(req.url)) return;
		const key = String(req.headers.authorization ?? "").replace(/^Bearer /, "");
		if (req.headers.origin || !KEY.test(key)) return socket.end("HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n");
		if (!rooms.has(key) && rooms.size >= MAX_ROOMS) return socket.end("HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\n\r\n");
		wss.handleUpgrade(req, socket, head, (ws) => {
			const room = rooms.get(key) ?? { ws: null, waiting: new Map(), arrivals: new Set(), left: 0 };
			const old = room.ws;
			room.ws = ws;
			rooms.set(key, room);
			old?.close(4000, "Jupiter 3D connected from another window");
			for (const go of [...room.arrivals]) go();
			let alive = Date.now();
			const watch = setInterval(() => {
				if (Date.now() - alive > 90_000) ws.terminate();
			}, 30_000);
			ws.on("message", (data, binary) => {
				alive = Date.now();
				const text = binary ? "" : String(data);
				if (text === "ping") return ws.send("pong");
				try {
					const r = JSON.parse(text);
					room.waiting.get(r.id)?.({ ok: r.ok === true, text: String(r.text ?? ""), image: typeof r.image === "string" ? r.image : undefined });
				} catch {
					/* no es una respuesta */
				}
			});
			ws.on("error", () => ws.terminate());
			ws.on("close", () => {
				clearInterval(watch);
				if (room.ws !== ws) return;
				room.ws = null;
				room.left = Date.now();
				for (const end of [...room.waiting.values()]) end({ ok: false, text: "Jupiter 3D was closed or lost its connection." });
			});
		});
	});
}
