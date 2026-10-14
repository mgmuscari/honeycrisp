// A mock OpenAI-compatible server for Pythia's browser tests: POST
// /v1/chat/completions answers each call from a script, streamed as
// server-sent events, with CORS for one allowed origin. It records every
// request (headers and body) so a test can check what the page sent.
// It costs nothing and listens on 127.0.0.1 only.
//
// As a module: const m = await mockOpenAI({ origin, script }); m.url, m.requests,
// m.close(). From the shell: node scripts/mock-openai.mjs PORT ORIGIN SCRIPT.json
//
// A script entry is a reply's content (a string), or an object:
//   { content, reasoning, status, delayMs, chunkMs, hold }
// status (not 200): the error body echoes the Authorization header, as a
// careless server might, so redaction can be tested. hold: never answer
// (a model still thinking, for KILL). delayMs: wait before the headers;
// chunkMs: wait between the reply's chunks.
import { createServer } from "node:http";
import { readFileSync } from "node:fs";

export function mockOpenAI({ origin, script = [], port = 0 }) {
  const queue = [...script];
  const requests = [];
  const open = new Set();
  const cors = (res) => {
    res.setHeader("Access-Control-Allow-Origin", origin);
    res.setHeader("Vary", "Origin");
  };
  const server = createServer((req, res) => {
    open.add(res);
    res.on("close", () => open.delete(res));
    if (req.method === "OPTIONS") {
      cors(res);
      res.setHeader("Access-Control-Allow-Methods", "POST");
      res.setHeader("Access-Control-Allow-Headers", "authorization, content-type, accept");
      res.setHeader("Access-Control-Max-Age", "600");
      res.writeHead(204).end();
      return;
    }
    if (req.method !== "POST" || !req.url.endsWith("/chat/completions")) { res.writeHead(404).end(); return; }
    let body = "";
    req.on("data", (c) => { body += c; });
    req.on("end", async () => {
      const entry = queue.shift() ?? { content: JSON.stringify({ thought: "out of script", do: "done", input: ["The mock's script ran out."] }) };
      const e = typeof entry === "string" ? { content: entry } : entry;
      requests.push({ headers: req.headers, body: JSON.parse(body), aborted: false });
      const rec = requests.at(-1);
      req.on("close", () => { if (!res.writableEnded) rec.aborted = true; });
      res.on("close", () => { if (!res.writableEnded) rec.aborted = true; });
      cors(res);
      if (e.hold) return; // never answers: the page must abort
      if (e.delayMs) await sleep(e.delayMs);
      if (e.status && e.status !== 200) {
        res.writeHead(e.status, { "Content-Type": "application/json" });
        res.end(JSON.stringify({ error: { message: `no: you sent ${req.headers.authorization ?? "no key"}` } }));
        return;
      }
      res.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-cache" });
      const send = (delta) => res.write(`data: ${JSON.stringify({ choices: [{ delta }] })}\n\n`);
      res.write(": mock processing\n\n");
      if (e.reasoning) send({ reasoning_content: e.reasoning });
      const text = e.content ?? "";
      const step = Math.max(1, Math.ceil(text.length / 4));
      for (let i = 0; i < text.length; i += step) {
        if (e.chunkMs) await sleep(e.chunkMs);
        if (res.destroyed) return;
        send({ content: text.slice(i, i + step) });
      }
      res.end("data: [DONE]\n\n");
    });
  });
  return new Promise((resolve) => server.listen(port, "127.0.0.1", () => {
    const { port } = server.address();
    resolve({
      url: `http://127.0.0.1:${port}/v1`, port, requests,
      push: (...entries) => queue.push(...entries),
      close: () => { for (const r of open) r.destroy(); return new Promise((r) => server.close(r)); },
    });
  }));
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

if (import.meta.url === `file://${process.argv[1]}`) {
  const [port, origin, file] = process.argv.slice(2);
  const script = file ? JSON.parse(readFileSync(file, "utf8")) : [];
  const m = await mockOpenAI({ origin, script, port: Number(port) || 0 });
  console.log(`mock OpenAI at ${m.url}, CORS for ${origin}`);
}
