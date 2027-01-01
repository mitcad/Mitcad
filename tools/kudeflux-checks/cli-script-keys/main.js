// SPDX-License-Identifier: MIT
// The commands of the CLI test scripts carry only keys that their command reads (mitcad#5410): what
// tools/light-checks/cli-script-keys.py finds, asked of the changed file alone. A change of the rules
// goes into both.
//
// What costs time here is reading: the command enums stand in some 125 files, 3 MB of text, and there
// are 2000 scripts under tools/ besides. So:
// - The commands are a table that Kudeflux keeps: a Rust file is read again only when it has changed, and
//   a command is asked for by its name. It covers the one folder that has command enums; all folders
//   together are 1800 files, and the first run has to read them.
// - The structs of all commands of a script are looked for with one question.
// - Of a changed script only the steps that it did not have before are looked at.
// - Of a changed Rust file only the enums and structs whose text changed are read. Scripts are looked
//   for when a command lost a key, takes no other keys any more or is new, by its name and that key.

const FOLDERS = ["core/model-api/src", "core/model/src", "core/model-commands/src", "core/model-base/src",
  "core/model-leaves/src", "core/model-cam/src", "core/model-build/src"];
const SOURCES = FOLDERS.map(folder => folder + "/**/*.rs");
// All command enums stand in the first folder today. The others are searched, so that one there counts too.
const [COMMANDS, ...OTHERS] = SOURCES;
const SCRIPTS = "tools/**/*.json";
const PREVIEW = "PreviewCommand";
const TAG = /tag\s*=\s*"cmd"/;
// So many scripts are named in one finding; the others are not read.
const NAMED = 5;

const unique = list => [...new Set(list)];
const pathsOf = files => unique(files.map(file => String(file.path || file))).sort();
const lineAt = (text, at) => text.slice(0, at).split("\n").length;

// The text of a file on one side, null for one that is not there.
function textOf(side, path) {
  let text = null;
  try {
    text = side.file(path).text;
  } catch (error) {
    return null;
  }
  return typeof text === "string" && text !== "" ? text : null;
}

// ---- Rust, as rustscan.py reads it

const TOKEN = /\s+|\/\/[^\n]*|\/\*|b?r(#*)"|b?"((?:[^"\\]|\\[^])*)"|'(?:\\u\{[0-9a-fA-F]+\}|\\[^]|[^\\'])'|'\w+|((?:r#)?\w+)|=>|->|::|[^]/g;
const CLOSING = {"(": ")", "[": "]", "{": "}"};

// The tokens {kind, value, at} from `at` to `end`; without an end to the brace that closes the first
// one, or to a semicolon before it. Comments and lifetimes are left out.
function tokens(text, at, end) {
  const out = [], limit = end === undefined ? text.length : end;
  let depth = 0, next = at;
  while (next < limit) {
    TOKEN.lastIndex = next;
    const match = TOKEN.exec(text), all = match[0], from = next;
    next = from + all.length;
    if (all === "/*") {
      for (let open = 1; open && next < limit;) {
        if (text.startsWith("/*", next)) { open++; next += 2; }
        else if (text.startsWith("*/", next)) { open--; next += 2; }
        else next++;
      }
    } else if (match[1] !== undefined) {
      const close = '"' + match[1], stop = text.indexOf(close, next);
      out.push({kind: "str", value: text.slice(next, stop < 0 ? limit : stop), at: from});
      next = stop < 0 ? limit : stop + close.length;
    } else if (match[2] !== undefined) out.push({kind: "str", value: match[2], at: from});
    else if (match[3] !== undefined) out.push({kind: "id", value: all, at: from});
    else if (all[0] === "'" && all.length > 1) {
      if (all.endsWith("'")) out.push({kind: "char", value: all, at: from});
    } else if (all.trim() !== "" && !all.startsWith("//")) {
      out.push({kind: "p", value: all, at: from});
      if (end !== undefined) continue;
      if (CLOSING[all]) depth++;
      else if (all === ")" || all === "]" || all === "}") {
        depth--;
        if (depth <= 0 && all === "}") break;
      } else if (all === ";" && depth === 0) break;
    }
  }
  return out;
}

const is = (token, value) => token !== undefined && token.kind === "p" && token.value === value;

// The index of the bracket that closes the one at `at`.
function matching(toks, at) {
  const stack = [];
  for (let k = at; k < toks.length; k++) {
    if (toks[k].kind !== "p") continue;
    const value = toks[k].value;
    if (CLOSING[value]) stack.push(CLOSING[value]);
    else if (value === ")" || value === "]" || value === "}") {
      if (!stack.length || stack.pop() !== value || !stack.length) return k;
    }
  }
  return toks.length - 1;
}

// The serde options of the attributes from token `at` on, name -> [values], true for a bare word; and
// the index after the attributes.
function attributes(toks, at) {
  const options = {};
  let i = at;
  while (is(toks[i], "#") && is(toks[i + 1], "[")) {
    const end = matching(toks, i + 1);
    if (toks[i + 2] && toks[i + 2].value === "serde" && is(toks[i + 3], "(")) {
      const close = matching(toks, i + 3);
      for (let k = i + 4; k < close;) {
        let stop = k;
        while (stop < close && !is(toks[stop], ",")) stop = CLOSING[toks[stop].value] ? matching(toks, stop) + 1 : stop + 1;
        const name = toks[k].kind === "id" ? toks[k].value : null;
        if (name && stop === k + 1) (options[name] = options[name] || []).push(true);
        else if (name && stop === k + 3 && is(toks[k + 1], "=") && toks[k + 2].kind === "str") {
          (options[name] = options[name] || []).push(toks[k + 2].value);
        }
        k = stop + 1;
      }
    }
    i = end + 1;
  }
  return {options, next: i};
}

const texts = (options, name) => (options[name] || []).filter(value => value !== true);
const snake = name => name.replace(/([a-z0-9])(?=[A-Z])/g, "$1_").toLowerCase();

function renamed(name, rule) {
  if (rule === "snake_case") return snake(name);
  if (rule === "lowercase") return name.toLowerCase();
  if (rule === "kebab-case") return snake(name).replace(/_/g, "-");
  if (rule === "SCREAMING_SNAKE_CASE") return snake(name).toUpperCase();
  return name;
}

// The keys of the fields between two tokens, and whether one is flattened.
function fields(toks, start, end, rule) {
  const keys = new Set();
  let flattened = false, i = start;
  while (i < end) {
    const read = attributes(toks, i);
    i = read.next;
    while (i < end && toks[i].kind === "id" && toks[i].value === "pub") {
      i++;
      if (i < end && is(toks[i], "(")) i = matching(toks, i) + 1;
    }
    if (i + 1 >= end || toks[i].kind !== "id" || !is(toks[i + 1], ":")) {
      i++;
      continue;
    }
    const name = toks[i].value.replace(/^r#/, ""), options = read.options;
    if (options.flatten) flattened = true;
    else if (!options.skip && !options.skip_deserializing) {
      keys.add(texts(options, "rename")[0] || renamed(name, rule));
      texts(options, "alias").forEach(alias => keys.add(alias));
    }
    // The type, to the comma at this depth.
    i += 2;
    for (let depth = 0; i < end;) {
      const token = toks[i];
      if (token.kind === "p" && CLOSING[token.value]) {
        i = matching(toks, i) + 1;
        continue;
      }
      i++;
      if (is(token, "<")) depth++;
      else if (is(token, ">")) depth--;
      else if (is(token, ",") && depth <= 0) break;
    }
  }
  return {keys, flattened};
}

// The enums and structs of a text: {kind, name, start, at, text}, `start` with the attributes and
// comments above. An item of one line's comment or string does not begin a line.
function items(text) {
  const found = [], item = /^[ \t]*(?:pub(?:\([^)\n]*\))?[ \t]+)?(enum|struct)[ \t]+(\w+)/gm;
  for (let match; (match = item.exec(text));) {
    let start = match.index;
    for (let within = false; start > 0;) {
      const above = start < 2 ? 0 : text.lastIndexOf("\n", start - 2) + 1;
      const line = text.slice(above, start).trim();
      if (line.startsWith("#[")) within = false;
      else if (within ? line === "" : !line.startsWith("//")) {
        // The last line of an attribute of several lines.
        if (within || !/^\)?\]$/.test(line)) break;
        within = true;
      }
      start = above;
    }
    found.push({kind: match[1], name: match[2], start, at: match.index + match[0].length});
  }
  found.forEach((one, index) => {
    one.text = text.slice(one.start, index + 1 < found.length ? found[index + 1].start : text.length);
  });
  return found;
}

function optionsOf(text, item) {
  return attributes(tokens(text, item.start, item.at), 0).options;
}

// The variants of a command enum: {enum, path, names, keys, open, struct, held, at}. The keys of a
// `held` one are those of its struct.
function variants(text, item, path) {
  const options = optionsOf(text, item), rule = texts(options, "rename_all")[0];
  if (texts(options, "tag").join() !== "cmd") return [];
  const toks = tokens(text, item.at), start = toks.findIndex(token => is(token, "{"));
  if (start < 0) return [];
  const out = [], end = matching(toks, start);
  for (let i = start + 1; i < end;) {
    const read = attributes(toks, i), own = read.options;
    i = read.next;
    if (i >= end) break;
    let wire = null;
    if (toks[i].kind === "str" && is(toks[i + 1], "=>")) {
      wire = toks[i].value;
      i += 2;
    }
    if (toks[i].kind !== "id") {
      i++;
      continue;
    }
    const variant = {enum: item.name, path, at: toks[i].at, keys: new Set(), struct: null, held: false,
      open: !options.deny_unknown_fields};
    variant.names = [wire || texts(own, "rename")[0] || renamed(toks[i].value, rule), ...texts(own, "alias")];
    i++;
    if (is(toks[i], "{")) {
      const close = matching(toks, i), read = fields(toks, i + 1, close, texts(own, "rename_all")[0]);
      variant.keys = read.keys;
      variant.open = variant.open || read.flattened;
      i = close + 1;
    } else if (is(toks[i], "(")) {
      const close = matching(toks, i);
      variant.held = true;
      variant.struct = toks.slice(i + 1, close).filter(token => token.kind === "id").map(token => token.value)
        .filter(name => name !== "Box" && name !== "Option").pop() || null;
      i = close + 1;
    }
    out.push(variant);
    while (i < end && !is(toks[i], ",")) i++;
    i++;
  }
  return out;
}

// The variants of all command enums of a text.
function variantsOf(text, path) {
  return items(text).filter(item => item.kind === "enum" && TAG.test(item.text)).flatMap(item => variants(text, item, path));
}

// The keys of a struct with named fields, null for another.
function struct(text, item) {
  const toks = tokens(text, item.at);
  let k = 0;
  if (is(toks[0], "<")) {
    for (let depth = 0; k < toks.length; k++) {
      if (is(toks[k], "<")) depth++;
      else if (is(toks[k], ">") && --depth === 0) break;
    }
  }
  while (k < toks.length && !is(toks[k], "{") && !is(toks[k], ";") && !is(toks[k], "(")) k++;
  if (!is(toks[k], "{")) return null;
  const options = optionsOf(text, item);
  const read = fields(toks, k + 1, matching(toks, k), texts(options, "rename_all")[0]);
  return {keys: read.keys, open: read.flattened || !options.deny_unknown_fields};
}

// ---- One side of the change

// The commands that a Rust file declares, by key: the variants under "command add_feature", and under
// "holds Thing" those whose keys are the struct's. No places: what stays the same is not written again.
function commands(file) {
  const text = file.text || "", found = {};
  if (!TAG.test(text)) return found;
  for (const {at, ...variant} of variantsOf(text, String(file.path))) {
    const value = {...variant, keys: [...variant.keys]};
    const keys = unique(variant.names).map(name => "command " + name);
    if (variant.struct) keys.push("holds " + variant.struct);
    keys.forEach(key => (found[key] = found[key] || []).push(value));
  }
  return found;
}

exports.tables = {commands};

class Side {
  constructor(side) {
    this.side = side;
    this.rows = new Map();
    this.structs = new Map();
    this.others = null;
  }

  holding(wanted, ...globs) {
    return wanted.length ? pathsOf(this.side.holding(wanted, ...globs)) : [];
  }

  // What the table has under a key, in the order of the paths.
  row(key) {
    if (!this.rows.has(key)) {
      const rows = [...this.side.table("commands", COMMANDS).get(key)];
      rows.sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
      this.rows.set(key, rows.flatMap(row => row.value).map(one => ({...one, keys: new Set(one.keys)})));
    }
    return this.rows.get(key);
  }

  // The variants in the folders that the table does not have.
  elsewhere() {
    if (!this.others) {
      this.others = this.holding(['tag = "cmd"'], ...OTHERS)
        .flatMap(path => variantsOf(textOf(this.side, path) || "", path));
    }
    return this.others;
  }

  // The variants of a command, and those that hold a struct.
  declared(cmd) {
    return [...this.row("command " + cmd), ...this.elsewhere().filter(one => one.names.includes(cmd))];
  }

  holders(name) {
    return [...this.row("holds " + name), ...this.elsewhere().filter(one => one.struct === name)];
  }

  // Reads the structs with one question. One that is not there, or there twice, takes any key.
  load(names) {
    const asked = unique(names).filter(name => !this.structs.has(name)), found = new Map(asked.map(name => [name, []]));
    for (const path of this.holding(asked.map(name => `struct ${name}`), ...SOURCES)) {
      const text = textOf(this.side, path) || "";
      for (const item of items(text)) {
        const read = item.kind === "struct" && found.has(item.name) ? struct(text, item) : null;
        if (read) found.get(item.name).push(read);
      }
    }
    found.forEach((all, name) => this.structs.set(name, all.length === 1 ? all[0] : {keys: new Set(), open: true}));
  }

  struct(name) {
    this.load([name]);
    return this.structs.get(name);
  }

  read(variant) {
    return !variant.held ? variant : variant.struct ? this.struct(variant.struct) : {keys: new Set(), open: true};
  }

  // The keys of a step that none of the variants reads, and the first variant; null when the command
  // is not known or takes any key.
  unknown(step, known) {
    const mine = known.filter(one => (one.enum === PREVIEW) === step.preview && one.names.includes(step.cmd));
    if (!mine.length) return null;
    const allowed = new Set(["cmd"]);
    for (const one of mine) {
      const read = this.read(one);
      if (read.open) return null;
      read.keys.forEach(key => allowed.add(key));
    }
    return {keys: step.keys.filter(key => !allowed.has(key)).sort(), variant: mine[0]};
  }

  // [{step, keys, variant}] of the steps with a key that their command does not read. More variants of a
  // command only add keys, so the other folders are asked only about a step that the table does not clear.
  refused(steps) {
    this.load(steps.flatMap(step => this.row("command " + step.cmd)).map(one => one.struct).filter(name => name));
    return steps.filter(step => {
      const near = this.row("command " + step.cmd), found = this.unknown(step, near);
      return found ? found.keys.length : !near.some(one => (one.enum === PREVIEW) === step.preview);
    }).map(step => ({step, ...this.unknown(step, this.declared(step.cmd))})).filter(one => one.keys && one.keys.length);
  }
}

// ---- Scripts

// The line of each element of a JSON array.
function lines(text) {
  const out = [], part = /"(?:[^"\\]|\\[^])*"|[[\]{},\n]|[^\s"[\]{},]+/g;
  let depth = 0, starts = false, line = 1;
  for (let match; (match = part.exec(text));) {
    const all = match[0], c = all[0];
    if (c === "\n") {
      line++;
      continue;
    }
    if (depth === 1 && starts && c !== "," && c !== "]") {
      out.push(line);
      starts = false;
    }
    if (c === "[" || c === "{") {
      depth++;
      if (depth === 1) starts = true;
    } else if (c === "]" || c === "}") depth--;
    else if (c === "," && depth === 1) starts = true;
  }
  return out;
}

const isObject = value => typeof value === "object" && value !== null && !Array.isArray(value);

// [{index, line, cmd, preview, keys}] of a script's commands; [] for another JSON file.
function stepsOf(text) {
  let all = null;
  try {
    all = JSON.parse(text);
  } catch (error) {
    return [];
  }
  if (!Array.isArray(all)) return [];
  const at = lines(text), out = [];
  all.forEach((step, index) => {
    if (!isObject(step)) return;
    const preview = typeof step.cmd !== "string";
    if (preview && (!isObject(step.preview) || "cmd" in step)) return;
    const command = preview ? step.preview : step;
    if (typeof command.cmd !== "string") return;
    out.push({index, line: at[index] || 1, cmd: command.cmd, preview, keys: Object.keys(command)});
  });
  return out;
}

const formOf = step => JSON.stringify([step.preview, step.cmd, ...step.keys.slice().sort()]);
const quoted = keys => keys.map(key => "`" + key + "`").join(", ");
const called = step => (step.preview ? "preview of " : "command ") + step.cmd;

function checkScript(path, ctx) {
  const text = textOf(ctx, path);
  if (text === null) return [];
  const had = new Map();
  for (const step of stepsOf(ctx.before && textOf(ctx.before, path) || "")) {
    had.set(formOf(step), (had.get(formOf(step)) || 0) + 1);
  }
  const steps = stepsOf(text).filter(step => {
    const count = had.get(formOf(step)) || 0;
    if (count) had.set(formOf(step), count - 1);
    return !count;
  });
  if (!steps.length) return [];
  return new Side(ctx).refused(steps).map(({step, keys, variant}) => ({
    line: step.line,
    message: `steps[${step.index}]: the ${called(step)} takes no ${quoted(keys)} (its fields: ${variant.path}, ` +
      `${variant.enum}). Take it out, or use the command's own field.`
  }));
}

// ---- The Rust sources

// The items of `one` that `other` has not with the same text.
function differing(one, other) {
  const same = new Set(other.map(item => item.kind + item.text));
  return one.filter(item => !same.has(item.kind + item.text));
}

// The keys that `now` lacks of `old`; null when any key may be refused now that was not before.
function lost(old, now) {
  if (!old || old.open) return null;
  return [...old.keys].filter(key => !now.keys.has(key));
}

// {cmd, preview, keys, at} of the commands that may refuse what they took, for the changed file.
function narrowed(path, text, old, now, before) {
  const mine = items(text), its = items(old);
  const news = differing(mine, its), olds = differing(its, mine);
  const out = [];
  const add = (variant, keys, at) => {
    if (keys !== null && !keys.length) return;
    const preview = variant.enum === PREVIEW;
    for (const cmd of variant.names) {
      const one = out.find(other => other.cmd === cmd && other.preview === preview);
      if (one) one.keys = keys && one.keys && unique([...one.keys, ...keys]);
      else out.push({cmd, preview, keys, at});
    }
  };
  const declaredIn = (source, list) => list.filter(item => item.kind === "enum" && TAG.test(item.text))
    .flatMap(item => variants(source, item, path));
  const had = declaredIn(old, olds), has = declaredIn(text, news);
  const find = (list, cmd, preview) => list.find(one => (one.enum === PREVIEW) === preview && one.names.includes(cmd));
  for (const variant of has) {
    const preview = variant.enum === PREVIEW, cmd = variant.names[0];
    let was = find(had, cmd, preview);
    if (was && was.held && variant.held && was.struct === variant.struct && was.open === variant.open &&
        was.names.join() === variant.names.join()) continue;
    const reads = now.read(variant);
    if (reads.open) continue;
    was = was || find(before.declared(cmd), cmd, preview);
    const names = was ? was.names : [];
    add({...variant, names: variant.names.filter(name => names.includes(name))}, lost(was && before.read(was), reads), variant.at);
    add({...variant, names: variant.names.filter(name => !names.includes(name))}, null, variant.at);
  }
  // A command that is gone here: another enum may have it, moved there or all along, with fewer keys.
  const gone = had.filter(variant => !variant.held && !find(has, variant.names[0], variant.enum === PREVIEW));
  for (const variant of gone) {
    const left = variant.names.flatMap(name => now.declared(name)).filter(one => (one.enum === PREVIEW) === (variant.enum === PREVIEW))
      .map(one => now.read(one));
    if (left.some(one => one.open)) continue;
    const keys = new Set(left.flatMap(one => [...one.keys]));
    add(variant, variant.open ? null : [...variant.keys].filter(key => !keys.has(key)), 0);
  }
  for (const name of unique([...news, ...olds].filter(item => item.kind === "struct").map(item => item.name))) {
    const one = (source, list) => list.filter(item => item.kind === "struct" && item.name === name)
      .map(item => struct(source, item)).filter(found => found);
    const was = one(old, olds), has = one(text, news);
    // Nothing is refused that was taken when it has no named fields, only got keys, or takes any.
    if (!was.length && !has.length) continue;
    if (has.length === 1 && (has[0].open || was.length === 1 && !was[0].open && !lost(was[0], has[0]).length)) continue;
    const holders = now.holders(name);
    if (!holders.length || now.struct(name).open) continue;
    const item = news.find(found => found.kind === "struct" && found.name === name);
    holders.forEach(variant => add(variant, lost(before.struct(name), now.struct(name)), item ? item.at : 0));
  }
  return out;
}

function checkSource(path, ctx) {
  if (!ctx.before) return [];
  const text = textOf(ctx, path) || "", old = textOf(ctx.before, path) || "";
  if (text === old || !/deny_unknown_fields/.test(text) && !/deny_unknown_fields/.test(old)) return [];
  const now = new Side(ctx), findings = [];
  const commands = narrowed(path, text, old, now, new Side(ctx.before));
  if (!now.holding(commands.map(one => `"${one.cmd}"`), SCRIPTS).length) return [];
  for (const {cmd, preview, keys, at} of commands) {
    let scripts = now.holding([`"${cmd}"`], SCRIPTS);
    if (scripts.length && keys) {
      const with_ = new Set(now.holding(keys.map(key => `"${key}"`), SCRIPTS));
      scripts = scripts.filter(script => with_.has(script));
    }
    const places = [], refused = new Set();
    let named = 0;
    for (const script of scripts) {
      const steps = stepsOf(textOf(ctx, script) || "").filter(step => step.cmd === cmd && step.preview === preview &&
        (!keys || step.keys.some(key => keys.includes(key))));
      const found = steps.length ? now.refused(steps) : [];
      if (!found.length) continue;
      if (++named > NAMED) break;
      found.forEach(one => {
        places.push(`${script}:${one.step.line}`);
        one.keys.forEach(key => refused.add(key));
      });
    }
    if (places.length) {
      findings.push({
        line: lineAt(text, at),
        message: `The ${called({cmd, preview})} takes no ${quoted([...refused].sort())}, and scripts give it: ` +
          places.join(", ") + (named > NAMED ? " and more" : "") +
          ". Change them together with this, or keep the key as an alias."
      });
    }
  }
  return findings.sort((a, b) => a.line - b.line);
}

exports.check = (change, ctx) => change.path.endsWith(".json") ? checkScript(change.path, ctx) : checkSource(change.path, ctx);
