// A small app without any framework, made to be hard on the recorder.
import { type Server, createServer } from "node:http";
import { createHash } from "node:crypto";
import { once } from "node:events";

const PAGE = `<!doctype html><html lang="en"><title>Test app</title>
<h1>Orders of PAGE-TEXT</h1>
<label>Password <input id="password" type="password" size="4"></label>
<button id="show">Show password</button>
<label>Shown before typing <input id="early" type="password"></label>
<label>Code <input id="code" autocomplete="one-time-code"></label>
<label>Card <input id="card" autocomplete="section-a cc-number"></label>
<hidden-field id="hidden-field" tabindex="0"></hidden-field>
<div id="hidden-div"></div>
<div id="component"></div>
<label>Note <textarea id="note" data-name="note.text"></textarea></label>
<button id="fail" data-name="order.fail">Fail</button>
<button id="ask">Ask the server</button>
<button id="login">Log in</button>
<form method="post" action="/form"><input name="user"><input name="password" type="password"><button id="submit">Log in on a new page</button></form>
<dialog id="dialog"><button id="inside">In the dialog</button></dialog>
<div style="height:3000px"></div>
<script src="/app.js"></script></html>`;

const CODE = `
const at = (id) => document.getElementById(id);
globalThis.seen = [];
const names = Object.keys(HTMLElement.prototype.__proto__).concat(Object.keys(window), Object.keys(HTMLElement.prototype))
  .filter((name) => name.startsWith("on") && !name.startsWith("ondevice")).map((name) => name.slice(2));
const more = ["focusin", "focusout", "textInput", "DOMActivate", "compositionstart", "compositionend"];
for (const name of new Set([...names, ...more]))
  for (const target of [window, document]) target.addEventListener(name, (e) => seen.push(name + " " + (e.key ?? "")), true);
at("show").onclick = () => { at("password").type = "text"; };
at("early").type = "text";
for (const id of ["hidden-field", "hidden-div"])
  at(id).attachShadow({ mode: "closed" }).append(Object.assign(document.createElement("input"), { type: "password" }));
async function save() { await new Promise((done) => setTimeout(done, 20)); throw new RangeError("ERROR-TEXT"); }
at("fail").onclick = function pressed() { save(); };
at("ask").onclick = async () => { console.log("CONSOLE-TEXT", { a: 1 }); await fetch("/data?QUERY-TEXT"); };
const at2 = (id) => at(id).value;
const socket = new WebSocket(location.origin.replace("http", "ws") + "/socket");
const worker = new Worker("/worker.js");
const post = (body, headers = {}) => fetch("/data", { method: "POST", headers, body });
at("ask").addEventListener("click", () => {
  post(JSON.stringify({ text: "SENT-TEXT" }), { "x-test": "GONE-header", "content-language": "HEADER-TEXT" });
  socket.send("SOCKET-TEXT");
  worker.postMessage("WORKER-TEXT");
  new SharedWorker("/shared.js");
  navigator.serviceWorker.register("/service.js");
});
// Every way in which an app could send what was typed in a secret field.
at("login").onclick = () => {
  const [password, code] = [at2("password"), at2("code")];
  at("password").value = "";
  post(JSON.stringify({ a: password }));
  post(new URLSearchParams({ a: password, b: code }));
  post(JSON.stringify({ a: btoa(password) }));
  post(new Blob([password]));
  const form = new FormData();
  form.append("a", password);
  post(form);
  post(JSON.stringify({ password: "GONE-by-name", token: "GONE-token" }), { authorization: "Bearer GONE-bearer" });
  socket.send(password);
  worker.postMessage(password);
  navigator.sendBeacon("/data", password);
};
const inner = at("component").attachShadow({ mode: "open" });
inner.append(Object.assign(document.createElement("input"), { type: "password", id: "inner" }));
// Chromium keeps a page for going back only if nothing is still loading.
if (location.pathname !== "/quiet") new EventSource("/live");
`;

const WORKER = `
onmessage = async ({ data }) => {
  console.log("CONSOLE-IN-WORKER");
  await fetch("/data", { method: "POST", body: JSON.stringify({ a: data }) });
};
`;

/** The answer to a request for a WebSocket. Every message gets the same reply. */
const acceptSocket = (server: Server): void => {
  server.on("upgrade", (request, socket) => {
    const key = `${request.headers["sec-websocket-key"]}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`;
    const accept = createHash("sha1").update(key).digest("base64");
    socket.write(
      `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`,
    );
    const reply = Buffer.from("REPLY-TEXT");
    socket.on("data", () => {
      socket.write(Buffer.concat([Buffer.from([0x81, reply.length]), reply]));
    });
    socket.on("error", () => {
      socket.destroy();
    });
  });
};

export type App = { url: string; close: () => void };

export const startApp = async (): Promise<App> => {
  const server: Server = createServer((request, response) => {
    const path = request.url ?? "";
    if (path === "/app.js") {
      response.setHeader("content-type", "text/javascript").end(CODE);
    } else if (path === "/worker.js") {
      response.setHeader("content-type", "text/javascript").end(WORKER);
    } else if (path === "/shared.js" || path === "/service.js") {
      const text = `${path.slice(1, -3).toUpperCase()}-TEXT`;
      response
        .setHeader("content-type", "text/javascript")
        .end(`console.log(${JSON.stringify(text)})`);
    } else if (path.startsWith("/data")) {
      response.setHeader("set-cookie", "session=GONE-cookie");
      response.setHeader("content-type", "application/json").end('{"answer":"ANSWER-TEXT"}');
    } else if (path === "/live") {
      response.setHeader("content-type", "text/event-stream").write("data: LIVE-TEXT\n\n");
    } else {
      // The strictest policy that still runs the app itself. The popup must work under it.
      const policy =
        "default-src 'none'; script-src 'self'; connect-src 'self'; frame-src *; worker-src 'self'; style-src-attr 'unsafe-inline'";
      response.setHeader("content-security-policy", policy);
      response.setHeader("content-type", "text/html").end(PAGE);
    }
  });
  acceptSocket(server);
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const address = server.address();
  if (address === null || typeof address === "string") {
    throw new Error("the test app has no port");
  }
  return {
    url: `http://127.0.0.1:${address.port}`,
    close: () => {
      server.close();
      server.closeAllConnections();
    },
  };
};
