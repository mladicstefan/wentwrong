// A small app without any framework, made to be hard on the recorder.
import { type Server, createServer } from "node:http";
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
const inner = at("component").attachShadow({ mode: "open" });
inner.append(Object.assign(document.createElement("input"), { type: "password", id: "inner" }));
// Chromium keeps a page for going back only if nothing is still loading.
if (location.pathname !== "/quiet") new EventSource("/live");
`;

export type App = { url: string; close: () => void };

export const startApp = async (): Promise<App> => {
  const server: Server = createServer((request, response) => {
    const path = request.url ?? "";
    if (path === "/app.js") {
      response.setHeader("content-type", "text/javascript").end(CODE);
    } else if (path.startsWith("/data")) {
      response.setHeader("content-type", "application/json").end('{"answer":"ANSWER-TEXT"}');
    } else if (path === "/live") {
      response.setHeader("content-type", "text/event-stream").write("data: LIVE-TEXT\n\n");
    } else {
      // The strictest policy that still runs the app itself. The popup must work under it.
      const policy =
        "default-src 'none'; script-src 'self'; connect-src 'self'; frame-src 'self'; style-src-attr 'unsafe-inline'";
      response.setHeader("content-security-policy", policy);
      response.setHeader("content-type", "text/html").end(PAGE);
    }
  });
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
