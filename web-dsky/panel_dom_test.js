// Headless DOM-stub check for index.html (node web-dsky/panel_dom_test.js web-dsky/index.html).
// construction, render() JSON handling, keyboard mapping, WS send names.
const fs = require("fs");
const html = fs.readFileSync(process.argv[2], "utf8");
const js = html.match(/<script>([\s\S]*)<\/script>/)[1];

function El(id) {
  const e = { id, innerHTML: "", textContent: "", className: "", dataset: {},
           children: [], appendChild(c){ this.children.push(c); },
           addEventListener(ev, f){ this["on_"+ev] = f; } };
  e.classList = {
    toggle(name, on) { const c = e.className.split(" ").filter(x=>x&&x!==name);
                       if (on) c.push(name); e.className = c.join(" "); },
  };
  return e;
}
const els = {};
for (const id of ["lamps","verb","noun","opcode","s0","s1","s2","r0","r1","r2","keys","status"])
  els[id] = El(id);
const created = [];
global.document = {
  getElementById: (id) => els[id] || (els[id] = El(id)),
  createElement: (t) => { const e = El("dyn"); e.tag = t; created.push(e); return e; },
};
global.addEventListener = (ev, f) => { global["win_" + ev] = f; };
let sent = [];
global.WebSocket = function (url) {
  this.readyState = 1; this.send = (m) => sent.push(m);
  setTimeout(() => this.onopen && this.onopen(), 0);
  global._ws = this;
};
global.location = { protocol: "http:", host: "x" };
global.setTimeout = (f, ms) => null;

eval(js);

console.log("lamps built:", els.lamps.children.length);
console.log("keys built:", els.keys.children.length);

// Simulate a telemetry snapshot.
global._ws.onmessage({ data: JSON.stringify({
  r: ["+12345", " -6789", " 00000"], verb: "37", noun: "06", opcode: "77",
  flash: false, comp: false, lamps: ["OPER ERR", "PROG"] }) });
console.log("verb glyphs svg:", els.verb.innerHTML.includes("<svg") && els.verb.innerHTML.includes("on"));
console.log("R1 sign:", els.s0.textContent, "R2 sign:", els.s1.textContent);
console.log("lamp OPER ERR on:", els.lamps.children.find(c=>c.textContent==="OPER ERR").className.includes("on"));
console.log("lamp PROG on:", els.lamps.children.find(c=>c.textContent==="PROG").className.includes("on"));
console.log("lamp STBY exists:", !!els.lamps.children.find(c=>c.textContent==="STBY"));
global._ws.onmessage({ data: JSON.stringify({
  r: ["      ","      ","      "], verb: "  ", noun: "  ", opcode: "  ",
  flash: true, comp: false, lamps: [] }) });
console.log("VERB lamp flashes:", els.lamps.children.find(c=>c.textContent==="VERB").className.includes("on"));

// Keyboard mapping + PRO release.
sent = [];
global.win_keydown({ key: "v", repeat: false, preventDefault(){} });
global.win_keydown({ key: "Enter", repeat: false, preventDefault(){} });
global.win_keyup({ key: "Enter" });
global.win_keydown({ key: "5", repeat: false, preventDefault(){} });
global.win_keydown({ key: "5", repeat: true, preventDefault(){} });  // repeat ignored
console.log("sent keys:", JSON.stringify(sent));

// Click on a key button.
sent = [];
const verbBtn = els.keys.children.find(c => c.dataset.k === "verb");
verbBtn.on_mousedown({ preventDefault(){} });
console.log("click sends:", JSON.stringify(sent));
