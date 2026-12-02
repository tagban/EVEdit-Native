// EV Edit's window: the open plug-in's resources by type on the left, the chosen one's form on the
// right. Everything goes through one command, `request`, which answers the same JSON requests as
// `evedit json` (crates/evedit-core/src/session.rs).
const { invoke } = window.__TAURI__.core;
const dialog = window.__TAURI__.dialog;

const $ = (id) => document.getElementById(id);

let doc = null; // the open document's number
let summary = null; // its summary: file, parts, resources by type, dirty, undo, redo
let current = null; // the resource shown: {part, index}
let resource = null; // and its form
let pending = Promise.resolve(); // the last change being sent, so Save waits for it
const closed = new Set(); // types folded in the list

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function input(type, cls) {
  const i = el("input", cls);
  i.type = type;
  i.spellcheck = false;
  return i;
}

const hint = (text) => el("span", "hint", text);
const cap = (s) => (s ? s[0].toUpperCase() + s.slice(1) : "");

async function req(r) {
  const a = await invoke("request", { req: r });
  if (!a.ok) throw new Error(a.error);
  return a;
}

function status(text, kind = "") {
  const s = $("status");
  s.textContent = text || "";
  s.className = "status " + kind;
}

const fail = (e) => status(String(e && e.message ? e.message : e), "error");
// anything that goes wrong unseen shows in the status line
window.addEventListener("error", (e) => fail(e.message));
window.addEventListener("unhandledrejection", (e) => fail(e.reason));

// --- the file ----------------------------------------------------------------------------------

function showState(st) {
  if (st) Object.assign(summary, st);
  const open = doc !== null;
  $("save").disabled = !open || !summary.dirty;
  $("saveas").disabled = !open;
  $("undo").disabled = !open || !summary.undo;
  $("redo").disabled = !open || !summary.redo;
  $("copyin").disabled = !open;
  $("spinart").disabled = !open;
  const nova = open && summary.layout === "EV Nova";
  $("addres").disabled = !nova;
  $("startbtn").disabled = !open;
  $("rdup").disabled = !nova;
  $("rrenum").disabled = !nova;
  $("rdel").disabled = !open;
  $("undo").title = summary && summary.undo ? `Undo ${summary.undo} (⌘Z)` : "Nothing to undo";
  $("redo").title = summary && summary.redo ? `Redo ${summary.redo} (⇧⌘Z)` : "Nothing to redo";
  $("dirty").hidden = !open || !summary.dirty;
  document.title = open ? `${summary.dirty ? "• " : ""}${summary.name} — EV Edit` : "EV Edit";
}

function showFile() {
  $("fname").textContent = summary.name;
  $("fname").title = summary.path;
  const bits = [summary.format, summary.layout];
  if (summary.plugin && summary.plugin.name) bits.push(summary.plugin.name);
  $("fmeta").textContent = bits.join(" · ");
  $("side").hidden = false;
  showState();
}

async function refreshSummary() {
  summary = (await req({ cmd: "summary", doc })).summary;
  showFile();
  showTree();
}

async function openPath(path) {
  if (doc !== null && summary.dirty) {
    const ok = await dialog.ask(`Open another plug-in without saving the changes to ${summary.name}?`, {
      title: "Unsaved changes",
      kind: "warning",
    });
    if (!ok) return;
  }
  try {
    await adopt(await req({ cmd: "open", path }));
    const warn = summary.warnings && summary.warnings.length ? ` — ${summary.warnings[0]}` : "";
    status(`Opened ${summary.name}: ${summary.resources} resources in ${summary.types.length} types${warn}`);
    autoBase();
  } catch (e) {
    fail(e);
  }
}

// Makes an opened (or new) document the one shown, closing the one before.
async function adopt(a) {
  if (doc !== null && doc !== a.doc) await req({ cmd: "close", doc, force: true }).catch(() => {});
  doc = a.doc;
  summary = a.summary;
  current = null;
  resource = null;
  $("filter").value = "";
  showFile();
  showTree();
  await showFirst();
}

// The first resource with a form, or, in an empty plug-in, what to do next.
async function showFirst() {
  const first = summary.types.find((g) => g.template) || summary.types[0];
  $("empty").hidden = !!first;
  if (first) return select(first.resources[0].part, first.resources[0].index);
  current = null;
  resource = null;
  $("welcome").hidden = true;
  $("res").hidden = true;
  $("start").hidden = true;
  $("ename").textContent = summary.plugin ? summary.plugin.name : summary.name;
  $("ebase").textContent = base ? `IDs you add stay clear of ${base.game}'s own.` : "Pick its base game (on the left) so the IDs you add stay clear of the game's own.";
}

async function pickAndOpen() {
  const path = await dialog.open({ multiple: false, directory: false, title: "Open a plug-in" });
  if (path) await openPath(path);
}

async function save() {
  if (doc === null) return;
  document.activeElement && document.activeElement.blur();
  await pending;
  try {
    const a = await req({ cmd: "save", doc });
    showState(a.state);
    status(`Saved ${summary.name}`, "ok");
  } catch (e) {
    fail(e);
  }
}

async function saveAs() {
  if (doc === null) return;
  document.activeElement && document.activeElement.blur();
  await pending;
  const path = await dialog.save({ defaultPath: summary.path, title: "Save the plug-in as (name it .evn, .evo or .ev for an EVN-Native plug-in)" });
  if (!path) return;
  await saveTo(path);
}

// Saves to `path`: in the same form, or, when it's named .evn, .evo or .ev and this isn't one
// already, as an EVN-Native plug-in (crates/evedit-core/src/convert.rs). An EV or EV Override
// plug-in is ported onto Nova for that, against its TC's own records: EV Edit asks where they are.
async function saveTo(path) {
  const native = /\.(evn|evo|ev)$/i.test(path) && summary.format !== "EVN-Native plug-in";
  try {
    if (!native) {
      await req({ cmd: "save_as", doc, path });
      await refreshSummary();
      return status(`Saved as ${summary.name}`, "ok");
    }
    const r = { cmd: "save_as", doc, path, evn: true };
    if (summary.layout !== "EV Nova") {
      const tc = summary.layout === "EV Override" ? "EV Override for Nova" : "EV Classic for Nova";
      const ok = await dialog.ask(
        `${summary.name} is an ${summary.layout} plug-in. To save it as an EVN-Native plug-in, EV Edit ports it onto Nova, the way it plays with ${tc}, using that TC's own records. Next, pick ${tc}'s Nova Files folder. The original file stays as it is.`,
        { title: "Port it onto Nova", kind: "info", okLabel: "Pick the folder…", cancelLabel: "Cancel" },
      );
      if (!ok) return;
      const base = await dialog.open({ directory: true, multiple: false, title: `${tc}'s Nova Files folder` });
      if (!base) return;
      r.base = base;
    }
    const a = await req(r);
    current = null;
    resource = null;
    await refreshSummary();
    showFile();
    showTree();
    const first = summary.types.find((g) => g.template) || summary.types[0];
    if (first) await select(first.resources[0].part, first.resources[0].index);
    const c = a.converted;
    status(`Saved as ${summary.name}, an EVN-Native plug-in for ${c.game}` + (c.ported ? `: ported onto Nova (${c.notes.length} note${c.notes.length === 1 ? "" : "s"}), so Undo starts again` : ". It can keep HD frames and credits now."), "ok");
    if (c.ported && c.notes.length) await dialog.message(c.notes.join("\n\n"), { title: "Ported onto Nova. Worth a look:", kind: "info" });
  } catch (e) {
    fail(e);
  }
}

async function undoRedo(cmd) {
  if (doc === null) return;
  try {
    const a = await req({ cmd, doc });
    await refreshSummary();
    if (a.changed) await select(a.changed.part, a.changed.index, true);
    else if (current && stillThere(current)) await select(current.part, current.index, true);
    else await showFirst();
    status(cmd === "undo" ? "Undone" : "Redone");
  } catch (e) {
    fail(e);
  }
}

// --- the list ----------------------------------------------------------------------------------

function showTree() {
  const q = $("filter").value.trim().toLowerCase();
  const tree = $("tree");
  tree.textContent = "";
  for (const g of summary.types) {
    const typeHit = g.type.toLowerCase().includes(q);
    const items = g.resources.filter(
      (r) => !q || typeHit || String(r.id).includes(q) || r.name.toLowerCase().includes(q),
    );
    if (!items.length) continue;
    const grp = el("div", "group");
    if (closed.has(g.type) && !q) grp.classList.add("closed");
    const head = el("div", "ghead");
    head.title = g.about ? cap(g.about) : "";
    head.append(el("span", "gtype", g.type), el("span", "gcount", String(g.resources.length)));
    if (!g.template) head.append(el("span", "notmpl", "bytes"));
    if (summary.layout === "EV Nova" && NEW_TYPES.includes(g.type)) {
      const add = el("button", "gadd", "+");
      add.title = `Add a ${g.type}`;
      add.onclick = (e) => {
        e.stopPropagation();
        openAdder(g.type);
      };
      head.append(add);
    }
    head.onclick = () => {
      closed.has(g.type) ? closed.delete(g.type) : closed.add(g.type);
      showTree();
    };
    const list = el("div", "items");
    for (const r of items) {
      const it = el("div", "item");
      if (current && current.part === r.part && current.index === r.index) it.classList.add("sel");
      it.append(el("span", "iid", String(r.id)), el("span", "iname", r.name));
      if (summary.parts.length > 1) it.title = summary.parts[r.part];
      it.onclick = () => select(r.part, r.index);
      list.append(it);
    }
    grp.append(head, list);
    tree.append(grp);
  }
}

async function select(part, index, keepScroll) {
  try {
    const a = await req({ cmd: "read", doc, part, index });
    const same = current && current.part === part && current.index === index;
    current = { part, index };
    resource = a.resource;
    $("empty").hidden = true;
    showResource(keepScroll);
    showSprite(same);
    showScene();
    showTree();
    const sel = document.querySelector(".item.sel");
    if (sel) sel.scrollIntoView({ block: "nearest" });
  } catch (e) {
    fail(e);
  }
}

// --- the form ----------------------------------------------------------------------------------

function findRes(type, id) {
  const g = summary.types.find((g) => g.type === type);
  const r = g && g.resources.find((r) => r.id === id);
  return r && Object.assign({ type }, r);
}

function num(s) {
  const t = String(s).trim();
  if (/^-?0x[0-9a-f]+$/i.test(t)) return t.startsWith("-") ? -Number(t.slice(1)) : Number(t);
  return /^-?\d+$/.test(t) ? Number(t) : null;
}

function addOptions(box, f, commit) {
  const exact = f.options.filter((o) => !o.range && num(o.value) !== null);
  const ranges = f.options.filter((o) => o.range);
  if (exact.length) {
    const s = el("select");
    s.dataset.key = f.key + "/options";
    const none = el("option", "", "—");
    none.value = "";
    s.append(none);
    let matched = false;
    for (const o of exact) {
      const opt = el("option", "", `${o.label} (${o.value})`);
      opt.value = o.value;
      if (num(o.value) === f.value) {
        opt.selected = true;
        matched = true;
      }
      s.append(opt);
    }
    if (!matched) none.selected = true;
    s.onchange = () => s.value !== "" && commit(num(s.value));
    box.append(s);
  }
  if (ranges.length) {
    const r = el("div", "ranges");
    r.textContent = ranges.map((o) => `${o.label}: ${o.value}`).join(" · ");
    box.append(r);
  }
}

function addRef(box, f) {
  // some fields count from a base: a weapon's graphic 0 is spïn 3000
  const target = findRes(f.reference, f.value + (f.reference_base || 0)) || (["rlëD", "rlë8", "PICT"].includes(f.reference) && ["rlëD", "rlë8", "PICT"].map((t) => findRes(t, f.value)).find(Boolean));
  if (target) {
    const a = el("span", "ref", `→ ${target.type || f.reference} ${target.id}${target.name ? " " + target.name : ""}`);
    a.title = "Open it";
    a.onclick = () => select(target.part, target.index);
    box.append(a);
  } else {
    box.append(hint(`→ ${f.reference}` + (f.reference_base ? ` ${f.value + f.reference_base}` : "")));
  }
}

function hexOf(v, bytes) {
  if (typeof v === "string") return v;
  return "0x" + v.toString(16).toUpperCase().padStart(bytes * 2, "0");
}

function editor(f) {
  f.options = f.options || []; // left out of the JSON when there are none
  const box = el("div", "fval");
  const commit = (value) => setField(f, value);
  const mark = (e, committed) => {
    e.dataset.key = f.key;
    e.dataset.committed = committed;
    return e;
  };
  if (f.readonly) {
    const t = el("textarea", "bytes");
    t.readOnly = true;
    t.value = typeof f.value === "string" ? f.value : JSON.stringify(f.value);
    box.append(t);
    return box;
  }
  switch (f.type) {
    case "int":
    case "id": {
      const i = mark(input("number"), String(f.value));
      i.value = f.value;
      if (f.min !== undefined) i.min = f.min;
      if (f.max !== undefined) i.max = f.max;
      i.step = 1;
      i.onchange = () => (i.value.trim() === "" ? showResource(true) : commit(Number(i.value)));
      box.append(i);
      addOptions(box, f, commit);
      if (f.type === "id" && f.reference) addRef(box, f);
      break;
    }
    case "hex": {
      const i = mark(input("text", "hex"), hexOf(f.value, f.size));
      i.value = hexOf(f.value, f.size);
      i.onchange = () => commit(i.value.trim());
      box.append(i);
      addOptions(box, f, commit);
      break;
    }
    case "bool": {
      const c = mark(input("checkbox"), String(f.value));
      c.checked = f.value;
      c.onchange = () => commit(c.checked);
      box.append(c);
      break;
    }
    case "flags": {
      const n = BigInt(f.value);
      const i = mark(input("text", "hex"), hexOf(f.value, f.size));
      i.value = hexOf(f.value, f.size);
      i.onchange = () => commit(i.value.trim());
      box.append(i);
      const list = el("div", "flags");
      for (const o of f.options) {
        if (o.range || num(o.value) === null) continue;
        const bit = BigInt(num(o.value));
        if (bit === 0n) continue;
        const lab = el("label");
        const c = input("checkbox");
        c.checked = (n & bit) === bit;
        c.onchange = () => {
          const v = c.checked ? n | bit : n & ~bit;
          commit(f.size === 8 ? "0x" + v.toString(16) : Number(v));
        };
        lab.append(c, el("span", "bit", hexOf(Number(bit), Math.min(f.size, 4))), document.createTextNode(o.label));
        list.append(lab);
      }
      if (list.childElementCount) box.append(list);
      break;
    }
    case "text": {
      const long = f.max_len === undefined || f.max_len > 120;
      const t = mark(long ? el("textarea") : input("text", "text"), f.value);
      t.value = f.value;
      t.spellcheck = false;
      if (f.max_len !== undefined) t.maxLength = f.max_len;
      t.onchange = () => commit(t.value);
      box.append(t);
      if (f.max_len !== undefined) box.append(hint(`up to ${f.max_len} characters`));
      break;
    }
    case "color": {
      const c = mark(input("color"), f.value);
      c.value = f.value;
      c.onchange = () => commit(c.value);
      box.append(c, hint(f.value));
      break;
    }
    case "point":
    case "rect": {
      const i = mark(input("text", "hex"), f.value.join(", "));
      i.value = f.value.join(", ");
      i.onchange = () => commit(i.value);
      box.append(i, hint(f.type === "point" ? "two numbers" : "top, left, bottom, right"));
      break;
    }
    case "bytes": {
      const t = mark(el("textarea", "bytes"), f.value);
      t.value = f.value;
      t.onchange = () => commit(t.value);
      box.append(t);
      break;
    }
    default:
      box.append(hint(JSON.stringify(f.value)));
  }
  if (f.note) box.append(hint(f.note));
  return box;
}

function showResource(keepScroll) {
  const r = resource;
  const pane = $("pane");
  const y = pane.scrollTop;
  const focused = document.activeElement && document.activeElement.dataset ? document.activeElement.dataset.key : null;
  $("welcome").hidden = true;
  $("start").hidden = true;
  $("startbtn").classList.remove("on");
  $("res").hidden = false;
  $("rtype").textContent = r.type;
  $("rid").textContent = r.id;
  $("rname").value = r.name;
  $("rsize").textContent = `${r.size} bytes` + (summary.parts.length > 1 ? ` · ${summary.parts[r.part]}` : "");
  const g = summary.types.find((g) => g.type === r.type);
  $("rabout").textContent = g && g.about ? cap(g.about) + "." : "";
  // a sprite's frames show above its bytes, so "no template" says nothing new
  const notes = GRAPHIC.includes(r.type) ? [] : r.notes || [];
  $("notes").hidden = !notes.length;
  $("notes").textContent = notes.join(" ");
  const box = $("fields");
  box.textContent = "";
  let section = "";
  for (const f of r.fields) {
    if ((f.section || "") !== section) {
      section = f.section || "";
      if (section) box.append(el("div", "section", section));
    }
    const lab = el("div", "flabel" + (f.readonly ? " readonly" : ""), f.label);
    lab.title =
      `${f.code} at byte ${f.offset}` + (f.bits ? `, bits ${f.bits[0]}–${f.bits[0] + f.bits[1] - 1}` : "") + (f.note ? `\n${f.note}` : "");
    if (f.keyed) {
      lab.append(el("span", "fkeyed", " ◆"));
      lab.title += "\nIts value picks the fields after it.";
    }
    box.append(lab, editor(f));
  }
  if (keepScroll) pane.scrollTop = y;
  else pane.scrollTop = 0;
  if (focused) {
    const again = box.querySelector(`[data-key="${CSS.escape(focused)}"]`);
    if (again) again.focus();
  }
}

function setField(f, value) {
  const at = current;
  pending = (async () => {
    try {
      const a = await req({ cmd: "set", doc, part: at.part, index: at.index, field: f.key, value });
      showState(a.state);
      if (current && current.part === at.part && current.index === at.index) {
        resource = a.resource;
        showResource(true);
      }
      status(`Changed ${f.label}`, "ok");
    } catch (e) {
      fail(e);
      showResource(true);
    }
  })();
  return pending;
}

$("rname").onchange = async () => {
  try {
    const a = await req({ cmd: "rename", doc, part: current.part, index: current.index, name: $("rname").value });
    resource = a.resource;
    await refreshSummary();
    status("Renamed", "ok");
  } catch (e) {
    fail(e);
    $("rname").value = resource.name;
  }
};

// --- sprites and pictures ---------------------------------------------------------------------
// A sprite's frames come as a PNG sheet. The panel plays them, swaps them for a sheet from a file,
// changes their colours, and makes or takes HD frames (kept in an .evn beside its .rez files).

const GRAPHIC = ["rlëD", "rlë8", "PICT"];
const look = { zoom: 2, playing: true, frame: 0, view: 1, all: false, method: "smooth" };
let anim = null;

function loadImage(b64) {
  return new Promise((ok, bad) => {
    const i = new Image();
    i.onload = () => ok(i);
    i.onerror = () => bad(new Error("the picture didn't load"));
    i.src = "data:image/png;base64," + b64;
  });
}

function seg(labels, value, pick) {
  const box = el("span", "row seg");
  for (const [v, text] of labels) {
    const b = el("button", v === value ? "on" : "", text);
    b.onclick = () => pick(v);
    box.append(b);
  }
  return box;
}

async function spriteCmd(r, done) {
  try {
    const a = await req(Object.assign({ doc, part: current.part, index: current.index }, r));
    if (a.state) showState(a.state);
    await refreshSummary();
    await select(current.part, current.index, true);
    status(done, "ok");
    return a;
  } catch (e) {
    fail(e);
  }
}

async function showSprite(same) {
  const box = $("sprite");
  clearInterval(anim);
  if (!resource || !GRAPHIC.includes(resource.type)) {
    box.hidden = true;
    box.textContent = "";
    return;
  }
  if (!same) Object.assign(look, { frame: 0, view: 1, all: false });
  let s;
  try {
    s = (await req({ cmd: "sprite", doc, part: current.part, index: current.index })).sprite;
  } catch (e) {
    box.hidden = false;
    box.textContent = "";
    box.append(hint(`Can't show it: ${e.message}`));
    return;
  }
  if (!s.hd.includes(look.view)) look.view = 1;
  const sheet = await loadImage(s.png);
  let hdSheet = null;
  if (look.view > 1) hdSheet = await loadImage((await req({ cmd: "hd", doc, part: current.part, index: current.index, scale: look.view })).png);
  const isSprite = s.type !== "PICT";
  const evn = summary.format === "EVN-Native plug-in";

  box.hidden = false;
  box.textContent = "";
  const stage = el("div", "stage");
  const canvas = el("canvas");
  const side = el("div", "side");
  stage.append(canvas, side);
  box.append(stage);

  const filter = { hue: 0, sat: 100, light: 100 };
  const draw = () => {
    const src = hdSheet || sheet;
    const k = look.view; // pixels of the sheet to one of the sprite's
    const z = look.zoom;
    const ctx = canvas.getContext("2d");
    if (look.all) {
      canvas.width = (sheet.width * z) | 0;
      canvas.height = (sheet.height * z) | 0;
    } else {
      canvas.width = s.width * z;
      canvas.height = s.height * z;
    }
    ctx.imageSmoothingEnabled = false;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (look.all) ctx.drawImage(src, 0, 0, canvas.width, canvas.height);
    else {
      const i = look.frame % s.frames;
      const cols = Math.max(1, Math.round(src.width / (s.width * k)));
      ctx.drawImage(src, (i % cols) * s.width * k, Math.floor(i / cols) * s.height * k, s.width * k, s.height * k, 0, 0, canvas.width, canvas.height);
    }
    canvas.style.filter = `hue-rotate(${filter.hue}deg) saturate(${filter.sat}%) brightness(${filter.light}%)`;
  };

  const info = `${s.width}×${s.height}` + (isSprite ? ` · ${s.frames} frame${s.frames === 1 ? "" : "s"}` : "") + (s.used_by && s.used_by.length ? ` · used by ${s.used_by.join(", ")}` : "");
  side.append(el("div", "dim", info));

  // playing
  const frame = input("range");
  frame.min = 0;
  frame.max = s.frames - 1;
  frame.value = look.frame;
  frame.oninput = () => {
    look.frame = Number(frame.value);
    look.playing = false;
    play.textContent = "▶";
    draw();
  };
  const play = el("button", "", look.playing ? "❚❚" : "▶");
  play.title = "Play or pause";
  play.onclick = () => {
    look.playing = !look.playing;
    play.textContent = look.playing ? "❚❚" : "▶";
  };
  if (isSprite && s.frames > 1) {
    const r = el("div", "row");
    r.append(play, frame);
    side.append(r);
    anim = setInterval(() => {
      if (!look.playing || look.all) return;
      look.frame = (look.frame + 1) % s.frames;
      frame.value = look.frame;
      draw();
    }, 1000 / 15);
  }
  const zr = el("div", "row");
  zr.append(
    seg([[1, "1×"], [2, "2×"], [4, "4×"], [8, "8×"]], look.zoom, (z) => {
      look.zoom = z;
      showSprite(true);
    }),
  );
  if (isSprite && s.frames > 1) {
    const all = el("button", look.all ? "on" : "", "All frames");
    all.onclick = () => {
      look.all = !look.all;
      showSprite(true);
    };
    zr.append(all);
  }
  side.append(zr);
  if (s.hd.length) {
    const views = [[1, "Original"], ...s.hd.map((n) => [n, `HD ×${n}`])];
    side.append(
      seg(views, look.view, (v) => {
        look.view = v;
        showSprite(true);
      }),
    );
  }

  // files
  const files = el("div", "row");
  const exp = el("button", "", "Export PNG…");
  exp.title = "Save the frames as one PNG sheet: frames left to right, then the next row";
  exp.onclick = async () => {
    const path = await dialog.save({ defaultPath: `${s.type.replace("ë", "e")}-${s.id}.png`, filters: [{ name: "PNG", extensions: ["png"] }] });
    if (!path) return;
    try {
      await req({ cmd: "sprite", doc, part: current.part, index: current.index, out: path });
      status(`Saved the frames to ${path}`, "ok");
    } catch (e) {
      fail(e);
    }
  };
  files.append(exp);
  if (isSprite) {
    const imp = el("button", "", "Import PNG…");
    imp.title = "Replace the frames with a PNG sheet laid out like the exported one";
    imp.onclick = async () => {
      const path = await dialog.open({ multiple: false, filters: [{ name: "PNG", extensions: ["png"] }], title: "New frames: a PNG sheet" });
      if (!path) return;
      const r = { cmd: "set_sprite", file: path };
      if (Number(fw.value) !== s.width || Number(fh.value) !== s.height || Number(fc.value) !== s.frames) {
        Object.assign(r, { frame_width: Number(fw.value), frame_height: Number(fh.value), count: Number(fc.value) });
      }
      await spriteCmd(r, "New frames in: Undo takes them back");
    };
    files.append(imp);
  }
  side.append(files);
  if (!isSprite) return draw();

  const size = el("details");
  size.append(el("summary", "", "Frame size for an imported sheet"));
  const sr = el("div", "row");
  const fw = input("number");
  const fh = input("number");
  const fc = input("number");
  fw.value = s.width;
  fh.value = s.height;
  fc.value = s.frames;
  sr.append(el("label", "", "Width"), fw, el("label", "", "Height"), fh, el("label", "", "Frames"), fc);
  size.append(sr);
  side.append(size);

  // colours
  const col = el("details");
  col.append(el("summary", "", "Colours"));
  const slider = (label, min, max, key) => {
    const r = el("div", "row");
    const i = input("range");
    i.min = min;
    i.max = max;
    i.value = filter[key];
    const v = el("span", "dim", String(filter[key]));
    i.oninput = () => {
      filter[key] = Number(i.value);
      v.textContent = i.value;
      draw();
    };
    r.append(el("label", "", label), i, v);
    col.append(r);
  };
  slider("Hue", -180, 180, "hue");
  slider("Saturation", 0, 200, "sat");
  slider("Lightness", 50, 150, "light");
  const apply = el("button", "", "Apply to the frames");
  apply.onclick = () =>
    spriteCmd({ cmd: "adjust_sprite", hue: filter.hue, saturation: filter.sat / 100, lightness: filter.light / 100 }, "Colours changed: Undo takes them back");
  const cr = el("div", "row");
  cr.append(apply, hint("The preview is close; the frames take the exact colours."));
  col.append(cr);
  side.append(col);

  // HD frames
  const hd = el("details");
  hd.open = s.hd.length > 0;
  hd.append(el("summary", "", `HD frames${s.hd.length ? ": ×" + s.hd.join(", ×") : ""}`));
  hd.append(
    el(
      "div",
      "dim",
      "For big screens: the frames 2 to 4 times the size, kept in the .evn beside the plug-in. The original game never sees them, so the plug-in still plays everywhere.",
    ),
  );
  if (!evn) {
    const why = el("div", "hint", "HD frames are kept in EVN-Native plug-ins (.evn); this file is a " + summary.format + ". ");
    const conv = el("button", "", "Save As .evn…");
    conv.title = "Save a copy as an EVN-Native plug-in and go on editing that; the original stays as it is";
    conv.onclick = async () => {
      const ext = summary.layout === "EV Override" ? "evo" : summary.layout === "Escape Velocity" ? "ev" : "evn";
      const stem = summary.name.replace(/\.[^.]*$/, "");
      const path = await dialog.save({ defaultPath: summary.path.replace(/[^/\\]*$/, `${stem}.${ext}`), filters: [{ name: "EVN-Native plug-in", extensions: [ext] }] });
      if (path) await saveTo(path);
    };
    hd.append(why, conv);
  } else {
    const hr = el("div", "row");
    hr.append(
      seg([["smooth", "Smooth"], ["pixel", "Pixel"]], look.method, (m) => {
        look.method = m;
        showSprite(true);
      }),
    );
    for (const n of [2, 3, 4]) {
      const b = el("button", "", `Make ×${n}`);
      b.title = look.method === "smooth" ? "Scale2x/Scale3x: smooths the stair-steps, keeps the colours" : "Each pixel a block: exactly the original, bigger";
      b.onclick = () => spriteCmd({ cmd: "make_hd", scale: n, method: look.method }, `HD frames ×${n} made: Undo takes them back`);
      hr.append(b);
    }
    hd.append(hr);
    const hr2 = el("div", "row");
    const take = el("button", "", "Import HD sheet…");
    take.title = "A sheet made elsewhere (by hand, an upscaler, an image model): the frames at 2, 3 or 4 times the size";
    take.onclick = async () => {
      const path = await dialog.open({ multiple: false, filters: [{ name: "PNG", extensions: ["png"] }], title: "HD frames: a PNG sheet" });
      if (!path) return;
      const n = Number(scaleSel.value);
      await spriteCmd({ cmd: "set_hd", scale: n, file: path }, `HD frames ×${n} in: Undo takes them back`);
    };
    const scaleSel = el("select");
    for (const n of [2, 3, 4]) {
      const o = el("option", "", `×${n}`);
      o.value = n;
      scaleSel.append(o);
    }
    hr2.append(take, scaleSel);
    if (look.view > 1) {
      const out = el("button", "", `Export HD ×${look.view}…`);
      out.onclick = async () => {
        const path = await dialog.save({ defaultPath: `${s.type.replace("ë", "e")}-${s.id}@${look.view}x.png`, filters: [{ name: "PNG", extensions: ["png"] }] });
        if (!path) return;
        try {
          await req({ cmd: "hd", doc, part: current.part, index: current.index, scale: look.view, out: path });
          status(`Saved the HD frames to ${path}`, "ok");
        } catch (e) {
          fail(e);
        }
      };
      const rm = el("button", "", `Remove ×${look.view}`);
      rm.onclick = () => spriteCmd({ cmd: "remove_hd", scale: look.view }, "HD frames removed: Undo brings them back");
      hr2.append(out, rm);
    }
    hd.append(hr2);
  }
  side.append(hd);
  draw();
}

// --- copying in from another plug-in -------------------------------------------------------------

let source = null; // the other plug-in's document and summary

async function copyIn() {
  if (doc === null) return;
  const path = await dialog.open({ multiple: false, directory: false, title: "Copy from which plug-in?" });
  if (!path) return;
  try {
    const a = await req({ cmd: "open", path });
    source = { doc: a.doc, summary: a.summary, path };
  } catch (e) {
    return fail(e);
  }
  $("ptitle").textContent = `Copy from ${source.summary.name}`;
  $("pfilter").value = "";
  showPicker();
  $("picker").showModal();
}

function showPicker() {
  const list = $("plist");
  list.textContent = "";
  const q = $("pfilter").value.trim().toLowerCase();
  // ships, weapons and art first: what copying brings the art along for
  const order = ["shïp", "wëap", "oütf", "shän", "spïn", "rlëD", "rlë8", "PICT", "bööm", "snd "];
  const groups = [...source.summary.types].sort((a, b) => (order.indexOf(a.type) + 1 || 99) - (order.indexOf(b.type) + 1 || 99));
  for (const g of groups) {
    const rows = g.resources.filter((r) => !q || g.type.toLowerCase().includes(q) || String(r.id).includes(q) || r.name.toLowerCase().includes(q));
    if (!rows.length) continue;
    list.append(el("div", "gtitle", `${g.type}${g.about ? " — " + g.about : ""}`));
    for (const r of rows) {
      const it = el("div", "item");
      it.append(el("span", "iid", String(r.id)), el("span", "iname", r.name || "—"));
      it.onclick = () => copyOne(g.type, r.id);
      list.append(it);
    }
  }
}

async function copyOne(type, id) {
  try {
    const a = await req({ cmd: "copy_from", doc, path: source.path, type, id, replace: $("preplace").checked });
    closePicker();
    await refreshSummary();
    showState(a.state);
    const got = (summary.types.find((g) => g.type === type) || { resources: [] }).resources.filter((r) => r.id === id).pop();
    if (got) await select(got.part, got.index);
    status(`Copied ${a.copied.resources.join(", ")} from ${a.copied.from}` + (a.copied.credit ? ", credited in credits.json" : ""), "ok");
  } catch (e) {
    fail(e);
  }
}

function closePicker() {
  $("picker").close();
  if (source) req({ cmd: "close", doc: source.doc, force: true }).catch(() => {});
  source = null;
}

$("pfilter").oninput = () => source && showPicker();
$("pclose").onclick = closePicker;
$("picker").addEventListener("cancel", () => {
  if (source) req({ cmd: "close", doc: source.doc, force: true }).catch(() => {});
  source = null;
});
$("copyin").onclick = copyIn;

// --- the sprite spinner ------------------------------------------------------------------------
// One picture of a ship from straight above, facing up, turned into the frames the game turns it
// with and packed the game's way (crates/evedit-core/src/spin.rs): Nova's rlëD and shän, or EV and
// EV Override's sprite and mask PICTs and spïn.

const NOVA_SQUASH = 0.75;
// EV and EV Override draw their ships from straight above, in their TCs for Nova too; Nova tilts.
const ABOVE = ["EV Override", "Escape Velocity"];
const seenFromAbove = () => !isNova() || ABOVE.includes((summary.plugin && summary.plugin.game) || (base && base.game));
const spun = { file: null, into: "ship", id: 128, sprite: 9000, mask: 9001, frames: 36, size: null, squash: NOVA_SQUASH, sheet: null, info: null };
let spinAnim = null;
let spinTimer = null;

const isNova = () => summary.layout === "EV Nova";
const usedIds = (type) => new Set(((summary.types.find((g) => g.type === type) || { resources: [] }).resources).map((r) => r.id));

// The first ID from 9000 up this plug-in leaves free (Nova's own sprites run to 8080: a plug-in's
// sprite with one of the game's IDs replaces the game's art everywhere it's used), and for EV and
// EV Override the one after it too, for the mask.
function freeSprite() {
  const used = usedIds(isNova() ? "rlëD" : "PICT");
  let id = 9000;
  while (used.has(id) || (!isNova() && used.has(id + 1))) id += isNova() ? 1 : 2;
  return id;
}

// `file`: a picture to start with (dropped on the window, or opened with EV Edit).
function openSpinner(file) {
  if (doc === null) return;
  if (typeof file === "string") Object.assign(spun, { file, info: null });
  // the ship shown, or the plug-in's first ship
  const shown = resource && ["shïp", "shän"].includes(resource.type) ? resource.id : null;
  const ships = [...usedIds("shïp")].sort((a, b) => a - b);
  Object.assign(spun, {
    into: resource && resource.type === "spïn" ? "spin" : "ship",
    id: resource && resource.type === "spïn" ? resource.id : shown ?? ships[0] ?? 128,
    sprite: freeSprite(),
    frames: 36,
    size: null,
    squash: seenFromAbove() ? 1 : NOVA_SQUASH,
  });
  spun.mask = spun.sprite + 1;
  $("stitle").textContent = `Spin Art into ${summary.name}`;
  showSpinForm();
  $("spinner").showModal();
  previewSpin();
}

function numberBox(value, placeholder, set) {
  const i = input("number");
  if (value !== null) i.value = value;
  if (placeholder) i.placeholder = placeholder;
  i.onchange = () => {
    set(i.value === "" ? null : Number(i.value));
    showSpinForm();
    previewSpin();
  };
  return i;
}

function spinRow(label, ...parts) {
  const r = el("div", "row");
  r.append(el("label", "", label), ...parts);
  return r;
}

function showSpinForm() {
  const f = $("sform");
  f.textContent = "";
  const nova = isNova();
  const again = () => {
    showSpinForm();
    previewSpin();
  };

  const pick = el("button", "", spun.file ? "Another picture…" : "Pick a picture…");
  pick.onclick = async () => {
    const path = await dialog.open({ multiple: false, directory: false, title: "A ship from straight above, facing up", filters: [{ name: "PNG", extensions: ["png"] }] });
    if (!path) return;
    spun.file = path;
    spun.size = null;
    again();
  };
  f.append(spinRow("Picture", pick, el("span", "dim", spun.file ? spun.file.split(/[\\/]/).pop() : "")));
  f.append(hint("A ship from straight above, facing up, on a clear or plain background. It keeps its own size unless it's too big for the frame."));

  const into = seg(
    [["ship", "A ship"], ["spin", "Another object (spïn)"]],
    spun.into,
    (v) => {
      spun.into = v;
      again();
    },
  );
  f.append(spinRow("Into", into));
  const label = spun.into === "ship" ? "Ship ID" : "spïn ID";
  f.append(spinRow(label, numberBox(spun.id, "", (v) => (spun.id = v ?? 128))));
  if (spun.into === "ship") {
    const has = usedIds("shïp").has(spun.id);
    f.append(hint(nova ? `Its shän ${spun.id} gets the frames${usedIds("shän").has(spun.id) ? ", keeping its other layers" : " (made new)"}.${has ? "" : " No shïp " + spun.id + " here yet."}` : `EV and EV Override ships are 128 to 191; spïn ${spun.id} gets the frames.${has ? "" : " No shïp " + spun.id + " here yet."}`));
  }

  f.append(spinRow(nova ? "rlëD ID" : "Sprite PICT", numberBox(spun.sprite, "", (v) => {
    spun.sprite = v ?? freeSprite();
    spun.mask = spun.sprite + 1;
  })));
  if (!nova) f.append(spinRow("Mask PICT", numberBox(spun.mask, "", (v) => (spun.mask = v ?? spun.sprite + 1))));
  const clash = (nova ? usedIds("rlëD") : usedIds("PICT")).has(spun.sprite);
  f.append(hint(clash ? `This plug-in already has ${nova ? "rlëD" : "PICT"} ${spun.sprite}: spinning replaces it (Undo brings it back).` : "IDs from 9000 up stay clear of the game's own art."));

  if (nova) {
    f.append(spinRow("Frames", seg([[36, "36"], [64, "64"]], spun.frames, (v) => {
      spun.frames = v;
      again();
    })));
  } else {
    f.append(spinRow("Frames", el("span", "dim", "36, a 6 × 6 grid, as every EV and EV Override ship")));
  }
  const fitted = spun.info ? spun.info.size : null;
  f.append(spinRow("Frame size", numberBox(spun.size, fitted ? `${fitted}` : "auto", (v) => (spun.size = v)), el("span", "dim", spun.size ? "pixels" : "pixels: what the picture needs")));
  if (!nova) f.append(hint("A multiple of 8, as the Bibles ask."));
  f.append(spinRow("Camera", seg([[NOVA_SQUASH, "Nova's, tilted"], [1, "Straight above"]], spun.squash, (v) => {
    spun.squash = v;
    again();
  })));
  f.append(hint(!nova ? "EV and EV Override ships are seen from straight above." : seenFromAbove() ? "EV and EV Override ships are seen from straight above, in their TCs for Nova too." : "Nova's ships look shorter facing up than sideways; tilted matches them."));
}

function previewSpin() {
  clearTimeout(spinTimer);
  $("sgo").disabled = !spun.file;
  if (!spun.file) return;
  spinTimer = setTimeout(async () => {
    try {
      const a = await req({ cmd: "spin", preview: true, file: spun.file, frames: spun.frames, size: spun.size ?? undefined, squash: spun.squash, game: summary.layout });
      spun.sheet = await loadImage(a.png);
      const first = !spun.info || spun.info.size !== a.size;
      spun.info = a;
      $("sinfo").textContent = `${a.frames} frames of ${a.size} × ${a.size}`;
      $("snote").textContent = "";
      if (first && spun.size === null) showSpinForm();
      playSpin();
    } catch (e) {
      spun.info = null;
      $("sinfo").textContent = "";
      $("snote").textContent = String(e.message || e);
    }
  }, 120);
}

function playSpin() {
  clearInterval(spinAnim);
  const c = $("scanvas");
  const { frames, size } = spun.info;
  const cols = Math.max(1, Math.round(spun.sheet.width / size));
  c.width = size;
  c.height = size;
  let k = 0;
  const draw = () => {
    const ctx = c.getContext("2d");
    ctx.imageSmoothingEnabled = false;
    ctx.clearRect(0, 0, size, size);
    ctx.drawImage(spun.sheet, (k % cols) * size, Math.floor(k / cols) * size, size, size, 0, 0, size, size);
    k = (k + 1) % frames;
  };
  draw();
  spinAnim = setInterval(draw, 1000 / 15);
}

async function doSpin() {
  try {
    const r = { cmd: "spin", doc, file: spun.file, sprite: spun.sprite, frames: spun.frames, size: spun.size ?? undefined, squash: spun.squash };
    r[spun.into] = spun.id;
    if (!isNova()) r.mask = spun.mask;
    const a = await req(r);
    closeSpinner();
    await refreshSummary();
    showState(a.state);
    // show what names the frames: Nova's shän, or the spïn
    const type = spun.into === "ship" && isNova() ? "shän" : "spïn";
    const got = (summary.types.find((g) => g.type === type) || { resources: [] }).resources.filter((x) => x.id === spun.id).pop();
    if (got) await select(got.part, got.index);
    status(`Spun into ${a.spun.resources.join(", ")}: ${a.spun.frames} frames of ${a.spun.size} × ${a.spun.size}. Undo takes it all back.`, "ok");
    if (a.spun.notes && a.spun.notes.length) await dialog.message(a.spun.notes.join("\n\n"), { title: "Spun. Worth a look:", kind: "info" });
  } catch (e) {
    $("snote").textContent = String(e.message || e);
  }
}

function closeSpinner() {
  clearInterval(spinAnim);
  clearTimeout(spinTimer);
  if ($("spinner").open) $("spinner").close();
}

$("spinart").onclick = () => openSpinner();

const isPicture = (p) => /\.png$/i.test(p);

function spinPicture(path) {
  if (doc === null) return status("Open a plug-in first; then drop the picture on it to spin it in.", "error");
  openSpinner(path);
}
$("sclose").onclick = closeSpinner;
$("sgo").onclick = doSpin;
$("spinner").addEventListener("close", () => {
  clearInterval(spinAnim);
  clearTimeout(spinTimer);
});


// --- pictures in place: landscapes and the start screen ---------------------------------------
// crates/evedit-core/src/picture.rs. A planet's landscape, the title, the main menu, the About
// screen's text and a new pilot's intro, each shown as the game will show it. A picture
// (PNG or JPEG) is fitted to the one it replaces: Fill crops evenly, Fit puts it on black,
// Stretch stretches.

const FIT = [["cover", "Fill"], ["contain", "Fit"], ["stretch", "Stretch"]];
let fit = store("evedit.fit", "cover");
const fitSeg = () => {
  const box = seg(FIT, fit, (v) => {
    fit = v;
    keep("evedit.fit", v);
    box.querySelectorAll("button").forEach((b, i) => b.classList.toggle("on", FIT[i][0] === v));
  });
  box.title = "How a picture of another shape is fitted: Fill crops it evenly, Fit puts it on black, Stretch stretches it";
  return box;
};

const pickPicture = (title) =>
  dialog.open({ multiple: false, directory: false, title, filters: [{ name: "Pictures", extensions: ["png", "jpg", "jpeg"] }] });

const whose = (p) => (p.own ? "this plug-in's" : base ? `${base.game}'s` : "the game's");

function pictureBox(p, missing) {
  if (!p || !p.png) return el("div", "nopic", missing);
  const img = el("img", "pic");
  img.src = "data:image/png;base64," + p.png;
  img.width = p.width;
  img.height = p.height;
  img.alt = `PICT ${p.id}`;
  img.title = `PICT ${p.id}, ${p.width}×${p.height}, ${whose(p)}`;
  return img;
}

function placedNote(a, what) {
  const notes = a.placed.notes || [];
  status(`${what}${notes.length ? ` (${notes.join("; ")})` : ""}. Save to keep it.`, "ok");
}

// After a change made through a picture: the list again, and the same view.
async function afterPicture(a) {
  showState(a.state);
  await refreshSummary();
}

// A planet's landscape, above its fields.
async function showScene() {
  const box = $("scene");
  if (!resource || resource.type !== "spöb" || !isNova()) {
    box.hidden = true;
    box.textContent = "";
    return;
  }
  const id = resource.id;
  let a;
  try {
    a = await req({ cmd: "landscape", doc, id });
  } catch (e) {
    box.hidden = false;
    box.textContent = "";
    box.append(hint(`Can't show its landscape: ${e.message}`));
    return;
  }
  if (!resource || resource.type !== "spöb" || resource.id !== id) return;
  const l = a.landscape;
  box.hidden = false;
  box.textContent = "";
  const head = el("div", "row");
  const bits = [`PICT ${l.id}`, l.exists ? (l.own ? "this plug-in's" : base ? `${base.game}'s` : "the game's") : "not found"];
  if (!l.custom) bits.push("the default for planets drawn like it");
  if (l.shared_with.length) bits.push(`shown at ${l.shared_with.length} other planet${l.shared_with.length > 1 ? "s" : ""} too`);
  head.append(el("b", "", "Landscape"), el("span", "dim", bits.join(" · ")));
  box.append(head);
  const missing = base
    ? `PICT ${l.id} isn't in this plug-in or ${base.game}: the planet shows no landscape.`
    : `PICT ${l.id} isn't in this plug-in. Choose the base game (on the left) to see the game's own.`;
  box.append(pictureBox(a.picture, missing));
  const row = el("div", "row");
  const b = el("button", "primary", "Import picture…");
  b.title = "A PNG or JPEG for this planet's landscape: the planet gets a picture of its own, so others that looked the same keep theirs";
  b.onclick = () => importLandscape(id);
  const size = l.width && l.height ? `${l.width}×${l.height}` : "the game's landscape size";
  row.append(b, fitSeg(), el("span", "hint inline", `Made ${size}, the size the game shows it.`));
  box.append(row);
}

async function importLandscape(id) {
  const file = await pickPicture("A picture for the planet's landscape");
  if (!file) return;
  try {
    status("Making the landscape…");
    const a = await req({ cmd: "landscape", doc, id, file, fit });
    await afterPicture(a);
    const at = findRes("spöb", id);
    if (at) await select(at.part, at.index, true);
    placedNote(a, `New landscape, PICT ${a.placed.id}`);
  } catch (e) {
    fail(e);
  }
}

// The start screen: its pictures, the About screen's text, and each character's intro.
let startRun = 0;
async function showStart() {
  if (doc === null) return;
  current = null;
  resource = null;
  clearInterval(anim);
  $("welcome").hidden = true;
  $("empty").hidden = true;
  $("res").hidden = true;
  const box = $("start");
  box.hidden = false;
  box.textContent = "";
  showTree();
  $("startbtn").classList.add("on");
  box.append(el("h2", "", "Start screen"));
  const lead = el("p", "dim lead", "What the game shows before you fly: the title while it loads, the main menu, the About screen's text, and a new pilot's intro. Each picture is made the size of the one it replaces.");
  box.append(lead);
  if (!isNova()) {
    box.append(el("p", "notes", "Pictures go in place in plug-ins in Nova's layout: Save As .evn first."));
    return;
  }
  if (!base) box.append(el("p", "notes", "Choose the base game (on the left) to see the game's own pictures here, and to fit yours to their size."));
  const wait = el("p", "dim", "Reading the pictures…");
  box.append(wait);
  const run = ++startRun;
  let s;
  try {
    s = (await req({ cmd: "start_screen", doc, png: true })).start;
  } catch (e) {
    wait.remove();
    box.append(hint(`Can't show it: ${e.message}`));
    return;
  }
  wait.remove();
  // another view, or the view again, while it read
  if (box.hidden || run !== startRun) return;
  const tools = el("div", "row");
  tools.append(el("span", "dim", "Pictures of another shape:"), fitSeg());
  box.append(tools);
  box.append(el("h3", "", "Pictures"));
  const cards = el("div", "cards");
  for (const sc of s.screens) {
    const p = sc.picture;
    const meta = p ? `PICT ${sc.id} · ${p.width}×${p.height} · ${whose(p)}` : `PICT ${sc.id} · not in this plug-in${base ? ` or ${base.game}` : ""}`;
    cards.append(card(sc.label, p, meta, () => importStart(sc.id, sc.label), "No picture"));
  }
  box.append(cards);
  for (const t of s.texts) box.append(textBlock(t));
  for (const it of s.intros) box.append(introBlock(it));
}

function card(title, p, meta, onImport, missing) {
  const c = el("div", "card");
  const b = el("button", "", "Import picture…");
  b.onclick = onImport;
  c.append(el("div", "ctitle", title), pictureBox(p, missing), el("div", "dim cmeta", meta), b);
  return c;
}

async function importStart(id, label) {
  const file = await pickPicture(`A picture for the ${label.toLowerCase()}`);
  if (!file) return;
  try {
    status("Making the picture…");
    const a = await req({ cmd: "set_picture", doc, id, file, fit });
    await afterPicture(a);
    await showStart();
    placedNote(a, `${label}: PICT ${id}, ${a.placed.width}×${a.placed.height}`);
  } catch (e) {
    fail(e);
  }
}

// A text, the Set button lit once it's changed; Preview shows it the way the game does.
function textEditor(value, placeholder, set, preview) {
  const wrap = el("div");
  const ta = el("textarea", "introtext");
  ta.value = value;
  ta.placeholder = placeholder;
  ta.spellcheck = true;
  const row = el("div", "row");
  const go = el("button", "", "Set text");
  go.disabled = true;
  ta.oninput = () => (go.disabled = false);
  go.onclick = async () => {
    go.disabled = true;
    if (!(await set(ta.value))) go.disabled = false;
  };
  const pv = el("button", "", "Preview");
  pv.onclick = () => preview(ta.value);
  row.append(go, pv);
  wrap.append(ta, row);
  return { wrap, row };
}

function textBlock(t) {
  const box = el("div");
  box.append(el("h3", "", t.label));
  const where = t.exists ? `dësc ${t.id}${t.name ? ` “${t.name}”` : ""} · ${t.own ? "this plug-in's" : base ? `${base.game}'s` : "the game's"}` : `dësc ${t.id} · none yet: setting it makes one`;
  const ed = textEditor(
    t.text,
    t.key === "about" ? "The About screen's text" : "Text",
    async (text) => {
      try {
        const a = await req({ cmd: "set_text", doc, id: t.id, text });
        await afterPicture(a);
        placedNote(a, `${t.label}: dësc ${t.id}`);
        return true;
      } catch (e) {
        fail(e);
        return false;
      }
    },
    (text) => previewText(t.label, text),
  );
  ed.row.append(el("span", "hint inline", where));
  box.append(ed.wrap);
  return box;
}

function introBlock(it) {
  const box = el("div");
  box.append(el("h3", "", `New pilot's intro: ${it.name.replace(/^\./, "")} (chär ${it.id}${it.own ? "" : base ? `, ${base.game}'s` : ""})`));
  const cards = el("div", "cards");
  for (const p of it.pictures) {
    let meta = p.id > 0 ? `PICT ${p.id}` + (p.picture ? ` · ${p.picture.width}×${p.picture.height} · ${whose(p.picture)}` : " · not found") : "Empty: a picture here is shown next";
    if (p.id > 0 && p.delay > 0) meta += ` · delay ${p.delay}`;
    cards.append(card(`Picture ${p.slot}`, p.picture, meta, () => importIntro(it.id, p.slot), p.id > 0 ? "Not found" : "Empty"));
  }
  box.append(cards);
  box.append(el("div", "ctitle", "Its text, shown in a box after the pictures"));
  const ed = textEditor(
    it.text ? it.text.text : "",
    "What a new pilot reads before flying",
    async (text) => {
      try {
        const a = await req({ cmd: "intro_text", doc, id: it.id, text });
        await afterPicture(a);
        placedNote(a, `Intro text: dësc ${a.placed.id}`);
        await showStart();
        return true;
      } catch (e) {
        fail(e);
        return false;
      }
    },
    (text) => previewIntro(it, text),
  );
  ed.row.append(el("span", "hint inline", it.text ? `dësc ${it.text.id} · ${it.text.own ? "this plug-in's" : base ? `${base.game}'s` : "the game's"}` : "No text yet: setting it makes a dësc for it"));
  box.append(ed.wrap);
  return box;
}

async function importIntro(id, slot) {
  const file = await pickPicture(`A picture for the intro, picture ${slot}`);
  if (!file) return;
  try {
    status("Making the picture…");
    const a = await req({ cmd: "intro_picture", doc, id, slot, file, fit });
    await afterPicture(a);
    await showStart();
    placedNote(a, `Intro picture ${slot}: PICT ${a.placed.id}`);
  } catch (e) {
    fail(e);
  }
}

// --- previews: the About text rolling, and a new pilot's intro ---
let previewTimer = null;

function openPreview(title, note) {
  clearTimeout(previewTimer);
  $("ititle").textContent = title;
  $("inote").textContent = note;
  const stage = $("istage");
  stage.textContent = "";
  if (!$("introdlg").open) $("introdlg").showModal();
  return stage;
}

function closePreview() {
  clearTimeout(previewTimer);
  $("istage").textContent = "";
  $("introdlg").close();
}

// Text rising from the bottom to off the top, at a reading pace.
function scrollText(stage, text) {
  const t = el("div", "scroll", text || "(no text)");
  stage.append(t);
  const travel = stage.clientHeight + t.clientHeight;
  const secs = Math.max(8, travel / 28);
  t.animate([{ transform: "translateY(0)" }, { transform: `translateY(-${travel}px)` }], { duration: secs * 1000, iterations: Infinity });
}

function previewText(label, text) {
  const stage = openPreview(label, "The text rolling up, to read it through; the game shows it in its About box, in its own font.");
  scrollText(stage, text);
}

function previewIntro(it, text) {
  const stage = openPreview(`Intro: ${it.name.replace(/^\./, "")}`, "Each picture in turn, then the text in a box, as EVN-Native shows them. Click to go on.");
  const pics = it.pictures.filter((p) => p.picture && p.picture.png);
  let k = 0;
  const step = () => {
    clearTimeout(previewTimer);
    stage.textContent = "";
    if (k < pics.length) {
      const img = el("img");
      img.src = "data:image/png;base64," + pics[k].picture.png;
      stage.append(img);
      k += 1;
      previewTimer = setTimeout(step, 4000);
    } else {
      const box = el("div", "ibox", text || "(no text: the game goes straight to space)");
      stage.append(box);
      k = 0;
      previewTimer = setTimeout(step, 9000);
    }
  };
  stage.onclick = step;
  step();
}

$("iclose").onclick = closePreview;
$("introdlg").addEventListener("close", () => clearTimeout(previewTimer));
$("startbtn").onclick = showStart;

// --- base games, new plug-ins and TCs, adding, renumbering, deleting ---------------------------
// crates/evedit-core/src/create.rs. The base game is the one plug-ins build on: its Nova Files
// folder, or a TC's folder or zip. EV Edit remembers each game's on this computer and picks it up
// again when a plug-in for that game opens.

let base = null; // the session's base: {game, path, extension, files, resources, types}

// The types Add can make blank (the rest come from Copy In, Spin Art, or like another).
const NEW_TYPES = ["bööm", "chär", "cölr", "crön", "dësc", "düde", "flët", "gövt", "ïntf", "jünk", "mïsn", "nëbu", "öops", "oütf", "përs", "ränk", "röid", "shän", "shïp", "spïn", "spöb", "sÿst", "wëap", "STR#"];
const NOUN = { "bööm": "explosion", "chär": "starting character", "cölr": "interface colours", "crön": "timed event", "dësc": "description", "düde": "mix of ships", "flët": "fleet", "gövt": "government", "ïntf": "status bar", "jünk": "commodity", "mïsn": "mission", "nëbu": "nebula", "öops": "planetary event", "oütf": "outfit", "përs": "named person", "ränk": "rank", "röid": "asteroid type", "shän": "ship's graphics", "shïp": "ship", "spïn": "sprite", "spöb": "stellar object", "sÿst": "star system", "wëap": "weapon", "STR#": "list of strings" };
// What Nova ties to a resource by number (crates/evedit-core/src/ids.rs, LINKED).
const TIED = {
  "shïp": [["shän", 0, "graphics"], ["PICT", 2872, "target picture"], ["PICT", 4872, "shipyard picture"], ["dësc", 12872, "shipyard text"], ["dësc", 13872, "escort text"]],
  "oütf": [["PICT", 5872, "outfitter picture"], ["dësc", 2872, "outfitter text"]],
  "mïsn": [["dësc", 3872, "offer text"]],
  "spöb": [["dësc", 0, "spaceport text"], ["dësc", 9872, "bar text"]],
  "gövt": [["STR#", 6872, "ship greetings"]],
};
const tiedHere = (type, id) => (TIED[type] || []).filter(([t, off]) => findRes(t, id + off)).map(([t, off, what]) => `${t} ${id + off} (${what})`);
const stillThere = (at) => summary.types.some((g) => g.resources.some((r) => r.part === at.part && r.index === at.index));
const short = (p) => p.split(/[\\/]/).filter(Boolean).slice(-2).join("/");

function store(key, fallback) {
  try {
    return JSON.parse(localStorage.getItem(key)) ?? fallback;
  } catch (e) {
    return fallback;
  }
}

function keep(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch (e) {
    // not remembered, but used
  }
}

// game name → its data's path, for the bases used on this computer
const knownBases = () => store("evedit.bases", {});

function showBase() {
  const b = $("basebtn");
  b.textContent = base ? `Base: ${base.game}` : "Base game…";
  b.title = base
    ? `Building on ${base.game} (${base.path}): free IDs avoid its own, and new records can start from its. Click to change.`
    : "Pick the game this plug-in builds on: its Nova Files folder, or a TC's folder or zip. Then the IDs you add stay clear of its own.";
}

// Reads a game's data to build on; throws if it isn't one.
async function useBase(path, quiet) {
  status(`Reading ${short(path)}…`);
  base = (await req({ cmd: "base", path })).base;
  keep("evedit.bases", Object.assign(knownBases(), { [base.game]: base.path }));
  showBase();
  if (!quiet) status(`Building on ${base.game}: ${base.resources} resources in ${base.files.length} files`, "ok");
  if (doc !== null && !$("start").hidden) showStart();
  else if (doc !== null && !current) showFirst();
  else if (resource && resource.type === "spöb") showScene();
  return base;
}

async function setBase(path, quiet) {
  try {
    return await useBase(path, quiet);
  } catch (e) {
    fail(e);
    return null;
  }
}

async function clearBase() {
  await req({ cmd: "base", clear: true }).catch(() => {});
  base = null;
  showBase();
}

// A plug-in for a game whose data EV Edit has used before builds on it again.
async function autoBase() {
  const game = (summary.plugin && summary.plugin.game) || summary.layout;
  if (base && base.game === game) return;
  const path = knownBases()[game];
  if (path) await setBase(path, true);
}

async function pickBaseFolder() {
  const p = await dialog.open({ directory: true, multiple: false, title: "The game's Nova Files folder, or a TC's folder" });
  return p ? setBase(p) : null;
}

async function pickBaseZip() {
  const p = await dialog.open({ directory: false, multiple: false, title: "A TC's zip", filters: [{ name: "Zip", extensions: ["zip", "evn", "nplay"] }] });
  return p ? setBase(p) : null;
}

// The games used before, to pick from, and a folder or a zip for another.
function baseChooser(after) {
  const box = el("div", "games");
  for (const [game, path] of Object.entries(knownBases())) {
    const b = el("button", base && base.path === path ? "on" : "", `${game} — ${short(path)}`);
    b.title = path;
    b.onclick = async () => {
      if (await setBase(path)) after();
    };
    box.append(b);
  }
  const row = el("div", "row");
  const folder = el("button", "", "A folder…");
  folder.title = "A Nova Files folder (EV Nova's, or a TC's), or the folder holding one";
  folder.onclick = async () => {
    if (await pickBaseFolder()) after();
  };
  const zip = el("button", "", "A TC's zip…");
  zip.onclick = async () => {
    if (await pickBaseZip()) after();
  };
  const none = el("button", base ? "" : "on", "None");
  none.title = "Build on nothing: IDs only stay clear of this plug-in's own";
  none.onclick = async () => {
    await clearBase();
    after();
  };
  row.append(folder, zip, none);
  box.append(row);
  return box;
}

function openBaser() {
  const f = $("bform");
  f.textContent = "";
  f.append(el("div", "dim", "The game plug-ins build on: EV Nova's Nova Files, or a TC's (EV Override for Nova, EV Classic for Nova, or another). New plug-ins are for its game, free IDs stay clear of its own, and new records can start from its."));
  f.append(baseChooser(() => {
    openBaser();
    if (doc !== null && !summary.resources) showFirst();
  }));
  if (!$("baser").open) $("baser").showModal();
}

// --- New… ---

const mk = { tc: false, name: "", author: store("evedit.author", ""), ext: "" };

function formRow(label, ...parts) {
  const r = el("div", "row");
  r.append(el("label", "", label), ...parts);
  return r;
}

function textBox(value, placeholder, set) {
  const i = input("text", "text");
  i.value = value || "";
  i.placeholder = placeholder || "";
  i.spellcheck = false;
  i.oninput = () => set(i.value);
  return i;
}

function initials(name) {
  const words = name.split(/[^A-Za-z0-9]+/).filter(Boolean).map((w) => w.toLowerCase());
  if (!words.length) return "tc";
  return words.length === 1 ? words[0].slice(0, 4) : words.map((w) => w[0]).join("");
}

function showMaker() {
  const f = $("mform");
  f.textContent = "";
  f.append(formRow("Make", seg([[false, "A plug-in"], [true, "A total conversion"]], mk.tc, (v) => {
    mk.tc = v;
    showMaker();
  })));
  const name = textBox(mk.name, mk.tc ? "Frozen Heart" : "Rebel Ships", (v) => {
    mk.name = v;
    note();
  });
  f.append(formRow("Name", name));
  f.append(formRow("Author", textBox(mk.author, "you", (v) => (mk.author = v))));
  f.append(formRow("Base game", el("span", base ? "" : "dim", base ? `${base.game} — ${short(base.path)}` : "none")));
  f.append(baseChooser(showMaker));
  if (mk.tc) {
    f.append(formRow("Extension", textBox(mk.ext, initials(mk.name || "TC"), (v) => (mk.ext = v.replace(/^\./, "")))));
    f.append(hint("The extension its plug-ins use, written in its tc.json."));
  }
  const note = () => {
    const game = base ? base.game : "EV Nova";
    $("mnote").textContent = mk.tc
      ? base
        ? `A game of its own: a zip with its own Nova Files, starting as a copy of ${base.game}'s ${base.files.length} files to change.`
        : "A game of its own: a zip with its own Nova Files, starting with one empty data file."
      : `A plug-in for ${game}: an .${base && base.extension ? base.extension : "evn"} with one empty .rez.` + (base ? ` IDs you add stay clear of ${game}'s own.` : "");
    $("mgo").disabled = !mk.name.trim();
  };
  note();
  setTimeout(() => name.focus(), 0);
}

function openMaker() {
  mk.name = "";
  showMaker();
  $("maker").showModal();
}

async function make() {
  if (!mk.name.trim()) return;
  if (doc !== null && summary.dirty) {
    const ok = await dialog.ask(`Start a new one without saving the changes to ${summary.name}?`, { title: "Unsaved changes", kind: "warning" });
    if (!ok) return;
  }
  const ext = mk.tc ? "zip" : (base && base.extension) || "evn";
  const path = await dialog.save({ defaultPath: `${mk.name.trim()}.${ext}`, title: mk.tc ? "Where to make the total conversion" : "Where to make the plug-in" });
  if (!path) return;
  keep("evedit.author", mk.author);
  try {
    status(mk.tc && base ? `Copying ${base.game}'s data…` : "Making it…");
    const a = await req({ cmd: "new", path, name: mk.name.trim(), author: mk.author || null, tc: mk.tc, extension: mk.tc && mk.ext ? mk.ext : null });
    $("maker").close();
    await adopt(a);
    status(`Made ${summary.name}` + (summary.plugin ? `, ${summary.plugin.tc ? "a total conversion" : "a plug-in for " + summary.plugin.game}` : ""), "ok");
  } catch (e) {
    fail(e);
  }
}

// --- Add… ---

const ad = { type: "shïp", id: null, name: "", like: null, free: null, range: null };

async function freeFor(type, from) {
  const a = await req({ cmd: "free_ids", doc, type, count: 1, from: from ?? null });
  return { id: a.ids[0] ?? null, range: a.range };
}

async function openAdder(type) {
  if (doc === null || summary.layout !== "EV Nova") return;
  ad.type = type || (resource && NEW_TYPES.includes(resource.type) ? resource.type : "shïp");
  ad.id = null;
  ad.name = "";
  ad.like = null;
  await showAdder();
  $("adder").showModal();
}

async function showAdder() {
  try {
    Object.assign(ad, await freeFor(ad.type).then((f) => ({ free: f.id, range: f.range })));
  } catch (e) {
    return fail(e);
  }
  const f = $("aform");
  f.textContent = "";
  const sel = document.createElement("select");
  for (const t of NEW_TYPES) {
    const o = document.createElement("option");
    o.value = t;
    o.textContent = `${t} — ${NOUN[t]}`;
    o.selected = t === ad.type;
    sel.append(o);
  }
  sel.onchange = () => {
    ad.type = sel.value;
    ad.id = null;
    ad.like = null;
    showAdder();
  };
  f.append(formRow("Type", sel));
  const idBox = input("number");
  idBox.placeholder = ad.free === null ? "none free" : String(ad.free);
  if (ad.id !== null) idBox.value = ad.id;
  idBox.onchange = () => {
    ad.id = idBox.value === "" ? null : Number(idBox.value);
    note();
  };
  f.append(formRow("ID", idBox, el("span", "dim", ad.range ? `${ad.range[0]} to ${ad.range[1]}` : "")));
  f.append(hint(ad.free === null ? "No free IDs left in this type's range." : `${ad.free} is the first free ${base ? `here and in ${base.game}` : "here (pick a base game to stay clear of its IDs too)"}, with what Nova ties to it free too.`));
  f.append(formRow("Name", textBox(ad.name, `New ${NOUN[ad.type]}`, (v) => (ad.name = v))));
  const likeBox = input("number");
  likeBox.placeholder = "blank";
  if (ad.like !== null) likeBox.value = ad.like;
  likeBox.onchange = () => {
    ad.like = likeBox.value === "" ? null : Number(likeBox.value);
    note();
  };
  f.append(formRow("Start from", likeBox, el("span", "dim", "an ID, or blank")));
  const tied = (TIED[ad.type] || []).map(([t, , what]) => `its ${what} (${t})`);
  f.append(hint(`Blank: each field at its default, IDs naming nothing. Or the ID of a ${NOUN[ad.type]} in this plug-in${base ? ` or in ${base.game}` : ""} to start from` + (tied.length ? `, with ${tied.join(", ")}.` : ".")));
  const note = () => {
    const id = ad.id ?? ad.free;
    $("anote").textContent = id === null ? "" : `${ad.type} ${id}` + (ad.like !== null ? `, like ${ad.like}` : ", blank");
    $("ago").disabled = id === null;
  };
  note();
}

async function addIt() {
  try {
    const a = await req({ cmd: "add", doc, type: ad.type, id: ad.id, name: ad.name.trim() || null, like: ad.like });
    $("adder").close();
    await afterAdd(a);
  } catch (e) {
    fail(e);
  }
}

async function afterAdd(a) {
  await refreshSummary();
  showState(a.state);
  await select(a.added.at.part, a.added.at.index);
  const extra = a.added.resources.length > 1 ? ` with ${a.added.resources.slice(1).join(", ")}` : "";
  status(`Added ${a.added.resources[0]}${extra}` + (a.added.notes ? `. ${a.added.notes.join(". ")}` : ""), "ok");
}

async function duplicate() {
  if (!resource) return;
  try {
    await afterAdd(await req({ cmd: "add", doc, type: resource.type, like: resource.id }));
  } catch (e) {
    fail(e);
  }
}

// --- Renumber… and Delete ---

async function renumber() {
  if (!resource || $("rid").querySelector("input")) return;
  const r = resource;
  let suggest = null;
  try {
    suggest = (await freeFor(r.type, r.id + 1)).id;
  } catch (e) {
    // no suggestion
  }
  const box = input("number");
  box.value = r.id;
  if (suggest !== null) box.placeholder = String(suggest);
  box.title = `The new ID${suggest !== null ? ` (${suggest} is free)` : ""}. Enter to change it; Esc to leave it.`;
  $("rid").textContent = "";
  $("rid").append(box);
  box.select();
  const done = () => ($("rid").textContent = r.id);
  box.onkeydown = async (e) => {
    if (e.key === "Escape") return done();
    if (e.key !== "Enter") return;
    const to = box.value === "" ? suggest : Number(box.value);
    if (to === null || to === r.id) return done();
    try {
      const a = await req({ cmd: "renumber", doc, part: r.part, index: r.index, to });
      await refreshSummary();
      showState(a.state);
      await select(r.part, r.index, true);
      const n = a.renumbered;
      status(`${n.moved.join(", ")}` + (n.fixed.length ? `; ${n.fixed.length} field${n.fixed.length === 1 ? "" : "s"} naming them changed` : "") + (n.notes ? `. ${n.notes.join(". ")}` : ""), "ok");
    } catch (err) {
      done();
      fail(err);
    }
  };
  box.onblur = () => setTimeout(() => $("rid").querySelector("input") === box && done(), 150);
}

async function deleteIt() {
  if (!resource) return;
  const r = resource;
  const tied = tiedHere(r.type, r.id);
  const ok = await dialog.ask(
    `Delete ${r.type} ${r.id}${r.name ? ` "${r.name}"` : ""}` + (tied.length ? `, with ${tied.join(", ")}?` : "?") + " Undo brings it back.",
    { title: "Delete", kind: "warning", okLabel: "Delete", cancelLabel: "Keep it" },
  );
  if (!ok) return;
  try {
    const a = await req({ cmd: "delete", doc, part: r.part, index: r.index, linked: true });
    await refreshSummary();
    showState(a.state);
    await showFirst();
    const named = a.deleted.named_by;
    status(`Deleted ${a.deleted.removed.join(", ")}` + (named.length ? `; ${named.length} field${named.length === 1 ? "" : "s"} still name${named.length === 1 ? "s" : ""} it` : ""), named.length ? "" : "ok");
    if (named.length) {
      const lines = named.slice(0, 14).map((n) => `${n.type} ${n.id}${n.name ? ` "${n.name}"` : ""}: ${n.field} (${n.names})`);
      if (named.length > 14) lines.push(`and ${named.length - 14} more`);
      await dialog.message(lines.join("\n"), { title: "Still named here", kind: "info" });
    }
  } catch (e) {
    fail(e);
  }
}

$("newplug").onclick = openMaker;
$("new2").onclick = openMaker;
$("mgo").onclick = make;
$("mclose").onclick = () => $("maker").close();
$("addres").onclick = () => openAdder();
$("ago").onclick = addIt;
$("aclose").onclick = () => $("adder").close();
$("basebtn").onclick = openBaser;
$("bclose").onclick = () => $("baser").close();
$("rdup").onclick = duplicate;
$("rrenum").onclick = renumber;
$("rdel").onclick = deleteIt;
$("rid").ondblclick = () => !$("rrenum").disabled && renumber();
showBase();

// --- theme -------------------------------------------------------------------------------------
// Auto follows the system; Dark is black, Light is white. Remembered on this computer.

function applyTheme(t) {
  if (t === "dark" || t === "light") document.documentElement.dataset.theme = t;
  else delete document.documentElement.dataset.theme;
  for (const b of document.querySelectorAll(".theme button")) b.classList.toggle("on", b.dataset.theme === t);
  try {
    const w = window.__TAURI__.window.getCurrentWindow();
    if (w.setTheme) w.setTheme(t === "dark" || t === "light" ? t : null).catch(() => {});
  } catch (e) {
    // an older window without themes: the page still changes
  }
}

let theme = "system";
try {
  theme = localStorage.getItem("evedit.theme") || "system";
} catch (e) {
  // no storage: follow the system
}
applyTheme(theme);
for (const b of document.querySelectorAll(".theme button")) {
  b.onclick = () => {
    theme = b.dataset.theme;
    try {
      localStorage.setItem("evedit.theme", theme);
    } catch (e) {
      // not remembered, but applied
    }
    applyTheme(theme);
  };
}

// --- wiring ------------------------------------------------------------------------------------

$("open").onclick = pickAndOpen;
$("open2").onclick = pickAndOpen;
$("save").onclick = save;
$("saveas").onclick = saveAs;
$("undo").onclick = () => undoRedo("undo");
$("redo").onclick = () => undoRedo("redo");
$("filter").oninput = () => summary && showTree();

document.addEventListener("keydown", (e) => {
  if (!(e.metaKey || e.ctrlKey)) return;
  const k = e.key.toLowerCase();
  if (k === "o") {
    e.preventDefault();
    pickAndOpen();
  } else if (k === "n") {
    e.preventDefault();
    openMaker();
  } else if (k === "s") {
    e.preventDefault();
    e.shiftKey ? saveAs() : save();
  } else if (k === "z" || k === "y") {
    // inside a field with typing not yet committed, the field's own undo; otherwise the file's
    const a = document.activeElement;
    if (a && a.dataset && a.dataset.committed !== undefined && "value" in a && a.type !== "checkbox" && a.value !== a.dataset.committed) return;
    e.preventDefault();
    undoRedo(k === "y" || e.shiftKey ? "redo" : "undo");
  }
});

window.__TAURI__.window.getCurrentWindow().onCloseRequested(async (event) => {
  if (doc !== null && summary.dirty) {
    const ok = await dialog.ask(`Close EV Edit without saving the changes to ${summary.name}?`, {
      title: "Unsaved changes",
      kind: "warning",
    });
    if (!ok) event.preventDefault();
  }
});

// A plug-in dropped on the window opens; a PNG starts Spin Art with it. What doesn't open as a
// plug-in but is a game's data (a Nova Files folder, a TC's folder or zip) becomes the base game.
async function dropped(p) {
  if (isPicture(p)) return spinPicture(p);
  let a;
  try {
    a = await req({ cmd: "open", path: p });
  } catch (e) {
    try {
      return await useBase(p);
    } catch (notData) {
      return fail(e);
    }
  }
  return adoptOrAsk(a);
}

async function adoptOrAsk(a) {
  if (doc !== null && summary.dirty) {
    const ok = await dialog.ask(`Open another plug-in without saving the changes to ${summary.name}?`, { title: "Unsaved changes", kind: "warning" });
    if (!ok) return req({ cmd: "close", doc: a.doc, force: true }).catch(() => {});
  }
  await adopt(a);
  status(`Opened ${summary.name}: ${summary.resources} resources in ${summary.types.length} types`);
  autoBase();
}

window.__TAURI__.webview.getCurrentWebview().onDragDropEvent((e) => {
  if (e.payload.type !== "drop" || !e.payload.paths.length) return;
  dropped(e.payload.paths[0]);
});

// Files EV Edit was opened with: a game's data to build on, a plug-in, and perhaps a PNG to spin
// into it.
invoke("initial_files").then(async (files) => {
  for (const f of files.filter((f) => !isPicture(f))) await dropped(f);
  const pic = files.find(isPicture);
  if (pic) spinPicture(pic);
});
