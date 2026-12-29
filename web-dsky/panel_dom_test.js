// Headless DOM-stub check for index.html (node web-dsky/panel_dom_test.js web-dsky/index.html).
// construction, render() JSON handling, keyboard mapping, WS send names.
const fs = require("fs");
const html = fs.readFileSync(process.argv[2], "utf8");
const js = html.match(/<script>([\s\S]*)<\/script>/)[1];

function El(id) {
  const e = { id, innerHTML: "", textContent: "", className: "", dataset: {}, style: {},
           get options() { return this.children; }, // <select> stub
           children: [], appendChild(c){ this.children.push(c); },
           removeChild(c){ const i = this.children.indexOf(c); if (i >= 0) this.children.splice(i,1); },
           addEventListener(ev, f){ this["on_"+ev] = f; },
           // Canvas stub for the #62 gyro widget: every method/property
           // access is a no-op (the dom test never renders a launch_sim
           // frame, so drawGyro only ever touches this object's surface).
           getContext(){ return new Proxy({}, { get: (t,k) => (k in t ? t[k] : () => {}),
                                                set: () => true }); } }
  e.classList = {
    toggle(name, on) { const c = e.className.split(" ").filter(x=>x&&x!==name);
                       if (on) c.push(name); e.className = c.join(" "); },
  };
  return e;
}
const els = {};
for (const id of ["verb","noun","opcode","s0","s1","s2","r0","r1","r2","keys","status",
                  "lampgrid","ann-comp","ann-verb","ann-noun","ann-prog",
                  "tab-DSKY","tab-CK","dsky","ckwrap"])
  els[id] = El(id);
const created = [];
global.document = {
  getElementById: (id) => els[id] || (els[id] = El(id)),
  createElement: (t) => { const e = El("dyn"); e.tag = t; created.push(e); return e; },
  querySelector: (s) => els[s] || (els[s] = El(s)),
};
// Stub fetch so the checklist/programs wiring is exercised synchronously
// through microtasks (issue #63 item B) instead of hitting real HTTP.
global.fetch = (url) => {
  const j = (data) => Promise.resolve({ json: () => Promise.resolve(data) });
  if (String(url).endsWith("/checklists.json"))
    return j([{ program: "luminary131", title: "Launch", steps: [{ text: "s" }] }]);
  if (String(url).endsWith("/programs"))
    return j([{ name: "luminary131", label: "Luminary 131 (LM)" },
              { name: "validation", label: "MIT Validation ROM" }]);
  return { then() { return this; }, catch() { return this; } }; // /switch etc.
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
// Controllable clock for the COMP ACTY persistence latch in index.html.
let NOW = 1e12;
Date.now = () => NOW;

eval(js);

console.log("lamps built:", els.lampgrid.children.length);
console.log("keys built:", els.keys.children.length);

// Simulate a telemetry snapshot.
global._ws.onmessage({ data: JSON.stringify({
  r: ["+12345", " -6789", " 00000"], verb: "37", noun: "06", opcode: "77",
  flash: false, comp: false, lamps: ["OPER ERR", "PROG"] }) });
console.log("verb glyphs svg:", els.verb.innerHTML.includes("<svg") && els.verb.innerHTML.includes("on"));
console.log("R1 sign:", els.s0.textContent, "R2 sign:", els.s1.textContent);
const lamp = (n) => els.lampgrid.children.find(c => c.dataset.l === n);
console.log("lamp OPER ERR on:", lamp("OPER ERR").className.includes("on"));
console.log("lamp PROG on:", lamp("PROG").className.includes("on"));
console.log("lamp STBY exists:", !!lamp("STBY"));
console.log("physical legend OPR ERR:", els.lampgrid.children.some(c =>
  c.children.some(t => t.textContent === "OPR ERR")));
console.log("ann-prog on:", els["ann-prog"].className.includes("on"));
global._ws.onmessage({ data: JSON.stringify({
  r: ["      ","      ","      "], verb: "  ", noun: "  ", opcode: "  ",
  flash: true, comp: true, lamps: [] }) });
console.log("VERB annunciator flashes:", els["ann-verb"].className.includes("on"));
console.log("COMP ACTY annunciator on:", els["ann-comp"].className.includes("on"));

// Issue #63: COMP ACTY incandescent persistence. A comp:false frame must
// keep the lamp lit inside the 250 ms latch window, and it must decay
// past it (kills the engine-rate strobe without faking lit data).
const frame = (comp) => global._ws.onmessage({ data: JSON.stringify({
  r: ["      ","      ","      "], verb: "  ", noun: "  ", opcode: "  ",
  flash: false, comp, lamps: [] }) });
frame(false);
if (!els["ann-comp"].className.includes("on"))
  throw new Error("COMP ACTY must stay lit within 250ms of a lit frame");
NOW += 300;
frame(false);
if (els["ann-comp"].className.includes("on"))
  throw new Error("COMP ACTY must decay once no lit frame in the last 250ms");
console.log("COMP ACTY persistence latch: ok");

// Issue #63: moonjs keypad positions (names unchanged, coordinates moved).
const kpos = (k) => { const b = els.keys.children.find(c => c.dataset.k === k);
                      return b.style.gridRow + "," + b.style.gridColumn; };
for (const [k, at] of [["rset","2,7"],["keyrel","3,6"],["entr","1,7"],["clr","1,6"],["pro","2,6"]])
  if (kpos(k) !== at) throw new Error(`key ${k} at ${kpos(k)}, expected ${at}`);
if (els.keys.children.some(c => c.style.gridRow === 3 && c.style.gridColumn === 7))
  throw new Error("moonjs layout leaves row 3 col 7 empty");
console.log("moonjs keypad positions: ok");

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

// Launch-sim instrument dashboard: a launch_sim frame must fill the
// velocity/altitude rows (ft/s) and convert ft -> nmi for ALT/DOWNRANGE
// (moonjs parity; checklist step 9/11 units).
global._ws.onmessage({ data: JSON.stringify({
  r: ["      ","      ","      "], verb: "  ", noun: "  ", opcode: "  ",
  flash: false, comp: false, lamps: [],
  launch_sim: true, met: 120, st: 300, imu_on: true, launched: true,
  oga: 10, iga: 20, mga: 30, pitch: 40, roll: 0, yaw: 74.05,
  stage: "S-IC", shut_down: false,
  vx: 1234.5, vy: 67.8, vz: 910.2, alt_rate: 910.2,
  alt_ft: 60761.2, downrange_ft: 121522.4 }) });
for (const [id, want] of [["vx","1234.5"],["vy","67.8"],["vz","910.2"],
                          ["altrate","910.2"],["alt","10.00"],["drange","20.00"]])
  if (els[id].textContent !== want)
    throw new Error(`instrument ${id}: got ${els[id].textContent}, want ${want}`);
console.log("launch-sim instrument dashboard: ok");

// ---- Issue #63 item B: checklist required program + one-click switch.
// The stubbed fetch feeds renderChecks through microtasks; setImmediate
// runs after they flush.
setImmediate(() => {
  const need = els.ckwrap.children.find(c => (c.className||"").includes("ckneed"));
  if (!need) throw new Error("CHECKLISTS tab lost the required-program row");
  if (!need.textContent.includes("Luminary 131 (LM)"))
    throw new Error("required program must use the switcher label: " + need.textContent);
  // Engine on a different ROM -> mismatch + Switch button.
  global._ws.onmessage({ data: JSON.stringify({ program: "validation",
    r: ["      ","      ","      "], verb: "  ", noun: "  ", opcode: "  ",
    flash: false, comp: false, lamps: [] }) });
  const btn = need.children.find(c => c.tag === "button");
  if (!btn || !btn.textContent.startsWith("Switch to Luminary 131 (LM)"))
    throw new Error("missing Switch button on program mismatch");
  if (!(need.className||"").includes("mismatch"))
    throw new Error("mismatch class not set");
  // Engine reaches the required ROM -> button gone.
  global._ws.onmessage({ data: JSON.stringify({ program: "luminary131",
    r: ["      ","      ","      "], verb: "  ", noun: "  ", opcode: "  ",
    flash: false, comp: false, lamps: [] }) });
  if (need.children.some(c => c.tag === "button"))
    throw new Error("Switch button must disappear when the program matches");
  console.log("checklist required-program switch: ok");
});
