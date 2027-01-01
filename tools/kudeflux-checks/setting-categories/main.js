// SPDX-License-Identifier: MIT
// Every settings key of the application has a class (mitcad#1959): what core.cloud's test
// every_settings_key_of_the_application_has_a_class (core/cloud/src/tests/settings_catalogue.rs) finds,
// asked of the changed file alone. looksLikeAKey, constant, isClassified and the loop in keysOf are that
// test's: a change of its reading goes into this file and into tools/light-checks/settings-catalogue.py.
//
// The rows are read from the catalogue and NOT_SETTINGS from the test, and only for a source that has
// something like a key. A row or an entry of NOT_SETTINGS that is taken away is looked at too: the
// sources that may have one of its keys are found by their text.

const CATALOGUE = "core/cloud/src/settings/catalogue.rs";
const TEST = "core/cloud/src/tests/settings_catalogue.rs";
const SOURCES = ["app/**/*.cpp", "app/**/*.hpp", "app/**/*.mm"];
// So many places of a key are named in one finding.
const NAMED = 5;

// A string literal (kept) or a line comment of a Rust list.
const TOKEN = /"((?:[^"\\]|\\[^])*)"|\/\/[^\n]*/g;
const ROW = /\b(synced|restart|device|secret)\(((?:[^()"]|"(?:[^"\\]|\\[^])*")*)\)/g;

const isSource = path => path.startsWith("app/") && !path.split("/").slice(0, -1).includes("tests");

// ---- The catalogue

const textsOf = part => [...part.matchAll(TOKEN)].filter(match => match[1] !== undefined).map(match => match[1]);

// The text of a Rust list constant between its brackets, without comments.
function rustList(text, start, path) {
  const at = text.indexOf(start), end = at < 0 ? -1 : text.indexOf("\n];", at);
  if (end < 0) throw new Error(`${path}: "${start}" is not found, so this check cannot tell which settings have a class`);
  return text.slice(at + start.length, end).replace(TOKEN, part => part[0] === '"' ? part : "");
}

// The rows' keys and the literals that are no settings, on one side of the change.
function catalogueOf(side) {
  const rows = [];
  for (const row of rustList(side.file(CATALOGUE).text, "pub const RULES: &[Rule] = &[", CATALOGUE).matchAll(ROW)) {
    // device(key) and secret(key), but synced(category, kind, key, label).
    const texts = textsOf(row[2]), single = row[1] === "device" || row[1] === "secret";
    if (texts.length !== (single ? 1 : 3)) throw new Error(`${CATALOGUE}: this check cannot read the row ${row[0]}`);
    rows.push(single ? texts[0] : texts[1]);
  }
  return {
    rows,
    groups: new Set(rows.filter(row => row.includes("/")).map(row => row.split("/")[0])),
    notSettings: textsOf(rustList(side.file(TEST).text, "const NOT_SETTINGS: &[&str] = &[", TEST))
  };
}

const isPrefix = row => /[/.*]$/.test(row);
const fixedPart = row => row.replace(/\*+$/, "");

// Whether a row takes the key.
const hasRow = (rows, key) => rows.some(row => isPrefix(row)
  ? key.length > fixedPart(row).length && key.startsWith(fixedPart(row))
  : key === row);

function isClassified(rows, key) {
  // A name filled in ("chat/api/%1/url") is judged by what is fixed.
  const fixed = key.split("%")[0];
  if (fixed.endsWith("/")) {
    return hasRow(rows, fixed + "x") || rows.some(row => row.startsWith(fixed)) || hasRow(rows, fixed.replace(/\/+$/, ""));
  }
  // A literal that is all of a row's prefix ("printLibrary/hidden_" of "printLibrary/hidden_*") has a
  // name added to it. But the name of a group's row ("view/spaceMouse" of "view/spaceMouse*") is a key
  // of its own and not in the group (mitcad#6362).
  const namesAGroup = fixed === key && /[A-Za-z0-9]$/.test(key) && rows.includes(key + "*");
  return hasRow(rows, fixed) || !namesAGroup && hasRow(rows, fixed + "/x");
}

const lacks = (catalogue, key) => !isClassified(catalogue.rows, key) &&
  !catalogue.notSettings.some(not => key === not || not.endsWith("/") && key.startsWith(not));

// ---- The application's sources

// A string literal of a line.
const LITERAL = /"((?:[^"\\]|\\[^])*)"/g;

// `group/name`, perhaps deeper, perhaps a prefix ending in `/`.
const looksLikeAKey = text => /^[a-z][A-Za-z0-9]*(?:\/[A-Za-z0-9_%]+)+\/*$/.test(text);

// What stands before a literal, without Qt's literal macros.
const unwrapped = before => before.replace(/(?:QStringLiteral\()+$/, "").replace(/(?:QLatin1String\()+$/, "").trimEnd();

// The name of the constant a literal is the value of (`kOpenKey` of
// `const QString kOpenKey = QStringLiteral(`), or null.
function constant(before) {
  const left = unwrapped(before.trimEnd());
  if (!left.endsWith("=")) return null;
  const name = left.slice(0, -1).trimEnd().replace(/(?:\[\])+$/, "").split(/[ *]/).pop();
  return /^k[A-Z]/.test(name) ? name : null;
}

// {key: its first line} of a source, as a Map. Without QSettings in the source only the keys count
// whose group is one of the catalogue's: ofGroups leaves the others out.
function keysOf(text) {
  const usesSettings = text.includes("QSettings"), prefixes = new Map(), found = new Map();
  const add = (key, line) => found.has(key) || found.set(key, line);
  text.split("\n").forEach((line, index) => {
    if (!line.includes('"') || !usesSettings && !line.includes("/") || /^\s*(?:\/\/|#)/.test(line)) return;
    for (const match of line.matchAll(LITERAL)) {
      const literal = match[1];
      if (literal.includes("/") && looksLikeAKey(literal)) add(literal, index + 1);
      if (!usesSettings) continue;
      const before = line.slice(0, match.index);
      const name = before.includes("=") ? constant(before) : null;
      if (name) {
        if (/^[A-Za-z0-9]*\/$/.test(literal)) prefixes.set(name, literal);
        else if (/Key|Group|Setting|Array/.test(name) && /^[A-Za-z][A-Za-z0-9_\-/.]*$/.test(literal)) add(literal, index + 1);
      }
      // kGroup + QStringLiteral("name")
      if (!prefixes.size) continue;
      const added = unwrapped(before);
      if (!added.endsWith("+")) continue;
      const prefix = prefixes.get(added.slice(0, -1).trimEnd().split(/[^A-Za-z0-9]/).pop());
      if (prefix !== undefined) add(prefix + literal, index + 1);
    }
  });
  return found;
}

const ofGroups = (keys, text, groups) => [...keys].filter(([key]) => text.includes("QSettings") || groups.has(key.split("/")[0]));

function checkSource(path, ctx) {
  const file = ctx.file(path);
  if (!isSource(path) || !file || !file.has(/QSettings|"[a-z][A-Za-z0-9]*\/[A-Za-z0-9_%]/)) return [];
  const text = file.text || "";
  // Most sources have no key at all and need no catalogue.
  const keys = keysOf(text);
  if (!keys.size) return [];
  const catalogue = catalogueOf(ctx);
  return ofGroups(keys, text, catalogue.groups).filter(([key]) => lacks(catalogue, key)).map(([key, line]) => ({
    line,
    message: `The settings key ${key} has no class. Add a row for it to ${CATALOGUE} (synced, device or secret), ` +
      `or to NOT_SETTINGS in ${TEST} when it is no setting.`
  }));
}

// ---- A row that is taken away

// What a source with a key of this row or entry has in it: the key's beginning, or a group above it
// alone ("view/" + name, "view/%1").
function textsOfRow(row) {
  const start = fixedPart(row).replace(/\/+$/, ""), out = ['"' + start];
  for (let at = start.indexOf("/"); at >= 0; at = start.indexOf("/", at + 1)) {
    out.push('"' + start.slice(0, at + 1) + '"', '"' + start.slice(0, at + 1) + "%");
  }
  return out;
}

function checkCatalogue(path, ctx) {
  const now = catalogueOf(ctx);
  if (!ctx.before) return [];
  const before = catalogueOf(ctx.before);
  const gone = [...before.rows.filter(row => !now.rows.includes(row)),
    ...before.notSettings.filter(not => !now.notSettings.includes(not))];
  if (!gone.length) return [];
  const files = ctx.holding([...new Set(gone.flatMap(textsOfRow))], ...SOURCES).map(file => String(file.path || file));
  const places = new Map();
  for (const source of [...new Set(files)].filter(isSource).sort()) {
    const text = ctx.file(source).text || "";
    for (const [key, line] of ofGroups(keysOf(text), text, now.groups)) {
      if (lacks(now, key) && !lacks(before, key)) places.set(key, [...(places.get(key) || []), `${source}:${line}`]);
    }
  }
  const start = path === CATALOGUE ? "pub const RULES" : "const NOT_SETTINGS", own = ctx.file(path).text;
  const line = own.slice(0, own.indexOf(start)).split("\n").length;
  return [...places].map(([key, at]) => ({
    line,
    message: `The settings key ${key} has no class any more, and the application still has it: ` +
      at.slice(0, NAMED).join(", ") + (at.length > NAMED ? " and more" : "") +
      `. Keep a row for it in ${CATALOGUE}, or its entry in NOT_SETTINGS in ${TEST} when it is no setting.`
  }));
}

exports.check = (change, ctx) => change.path === CATALOGUE || change.path === TEST
  ? checkCatalogue(change.path, ctx) : checkSource(change.path, ctx);
