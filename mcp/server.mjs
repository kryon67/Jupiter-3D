// Para correrlo solo: node mcp/server.mjs (usa PORT, 8787 si no hay)
import { createServer } from "node:http";
import { attach, handle, owns } from "./relay.mjs";

const server = createServer((req, res) => (owns(req.url) ? handle(req, res) : res.end("Servidor MCP de Jupiter 3D activo\n")));
attach(server);
server.on("upgrade", (req, socket) => {
	if (!owns(req.url)) socket.destroy();
});
server.listen(process.env.PORT || 8787, () => console.log("Jupiter 3D MCP listo"));
