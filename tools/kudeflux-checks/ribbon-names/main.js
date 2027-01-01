// SPDX-License-Identifier: MIT
// The toolbar's labels in English: what tools/light-checks/ribbon-labels.py finds, asked of the changed file.
//
// 1. A label that must be whole in English is whole under its icon: the rows of kShortLabels and
//    kOwnContextLabels and the label test's kWholeInEnglish. Its unrounded width is over the room, or it is no
//    finding: the toolbar elides only what is wider (app/tests/ribbon_label_fit.cpp). One of 72 to 75 px is
//    whole and gets not even a warning, because each would stay as an old place. The rows of kEdgeNameLabels
//    may be over the room in English (the comment above that table says why).
// 2. A command of the default layout has a label that the label test finds: a name or a short label in its
//    definition, a row of the tables of short labels, or one of the test's kCommandTexts.
//
// The other languages, and an English name that is too wide, are the check translated-label-widths's.
// A command's name is read as tools/command-labels/command-labels.py reads it; the code for it (from PIECES to
// Source) is that of translated-label-widths/main.js. A change of the rules goes into all three.

const LABELS = "app/framework/RibbonLabels.cpp";
const FIT = "app/tests/ribbon_label_fit.cpp";
const LAYOUT = "app/resources/layout/default.json";
const SCAN = "tools/command-labels/command-labels.py";
const SOURCES = ["app/**/*.cpp", "app/**/*.hpp", "app/**/*.h", "app/**/*.mm"];
// The room under the Floating layout's icon in px (ribbonLabelWidthLimit(30)).
const ROOM = 75;

// ---- The width, made by tools/kudeflux-checks/label-width-table.py --english: 1/64 px of each character in the
// labels' font, and the kerning of a pair by the class of its left and its right character.

const ADVANCES =
  "0:202a-202e|106:202f|112:2018-2019 201b|144:27 b8|148:2032 2035|160:201a|165:69-6a 6c ec-ef 129 12b 12d 12f 131 " +
  "135 13a 13c 13e 142|166:20 a0|171:2c 2e 3a-3b b7 140 2027|172:21 a1|174:4a 134|179:60 b4|192:28-29|198:2039-203a" +
  "|206:2d ad 2010-2011|208:17f|210:5b 5d|216:49 cc-cf 128 12a 12c 12e 130|220:66|224:b2-b3 b9|228:aa|229:201c-201d" +
  " 201f|231:74 163 165 167|235:2023|238:2f 5c|240:ba 2022|243:7b 7d|255:2038|261:22 2033|263:2017|264:72 155 157 1" +
  "59|266:201e|273:b0|277:3f bf|281:2036|284:5f|300:7a 17a 17c 17e|306:73 15b 15d 15f 161|307:63 e7 107 109 10b 10d" +
  "|320:af 2013 2024|325:76 ab bb|326:79 fd ff 177|327:2020-2021|328:a7|330:133|332:46|335:4c 139 13b 13d 13f 141|3" +
  "38:78|341:6b 137-138|343:2025|351:53 15a 15c 15e 160|352:2a 7c a6 2016|355:45 54 c8-cb 112 114 116 118 11a 162 1" +
  "64 166 2212|359:61 e0-e5 101 103 105|360:65 e8-eb 113 115 117 119 11b|362:59 dd 176 178|366:24 2b 30-39 3c-3e 5a" +
  " 5e 7e a2-a5 ac b1 d7 f7 179 17b 17d 2012|371:a8|373:2034|375:58|384:56 7f-9f 2028-2029|385:2037|387:50 6f de f0" +
  " f2-f6 f8 14d 14f 151|391:132|393:62 64 67 70-71 fe 10f 11d 11f 121 123|394:111|395:68 6e 75 f1 f9-fc 125 127 14" +
  "4 146 148 14b 169 16b 16d 16f 171 173|396:4b 136|398:52 b5 154 156 158|403:df|404:43 c7 106 108 10a 10c|408:41 c" +
  "0-c5 100 102 104|413:23|416:42|419:b6|440:149|465:47 11c 11e 120 122|467:44 55 d0 d9-dc 10e 110 168 16a 16c 16e " +
  "170 172|468:26|474:48 124 126|476:bc|486:4e d1 143 145 147 14a|493:bd|494:2122|499:4f 51 be d2-d6 d8 14c 14e 150" +
  "|503:77 175|506:2026|531:25|532:a9 ae|552:e6|563:c6|575:40|580:4d|593:152|595:57 174|598:6d|605:153|640:2014-201" +
  "5 2190-2193|753:2030|988:2031";
const LEFT =
  "22 27 2018-2019 201c-201d|26|28 5b 7b|2c 2e 201a 201e|2d 2013-2015|41 c0-c5 100 102|42|43 4b 58 c7 106 108 10a 1" +
  "0c 136|44 4f 51 d0 d2-d6 d8 10e 110 14c 14e 150|45 c6 c8-cb 112 114 116 118 11a 152|46|4c 139 13b 13d 13f 141|50" +
  " de|52|54 162 164 166|55 d9-dc 168 16a 16c 16e 170 172|56-57 174|59 dd 176 178|5a 179 17b 17d|5f|61 68 6d-6e e0-" +
  "e5 101 103 105 125 144 146 149 14b|62 65 6f-70 e6 e8-eb f0 f2-f6 f8 fe 113 115 117 119 11b 14d 14f 151 153|63 74" +
  " 163 165 167|66|72 155 157 159|76-77 79 fd ff 175 177|78 138|a1|ab 2039|bb 203a|bf|ee-ef 129 12b|104|10f 13e|12e";
const RIGHT =
  "22 27 2019 201d|26|29 5d 7d|2c 2e 201a 201e 2026|2d 2013-2015|3f|41 c0-c5 100 102 104|43 47 4f 51 c7 d2-d6 d8 10" +
  "6 108 10a 10c 11c 11e 120 122 14c 14e 150 152|4a|54 162 164 166|55 d9-dc 168 16a 16c 16e 170 172|56-57 174|58|59" +
  " dd 176 178|5a 179 17b 17d|61 e1-e6 101 103 105|62 68 6b-6c fe 125 137 13a 13c 13e 140|63-65 6f 71 e0 e7-eb f2-f" +
  "6 f8 107 109 10b 10d 10f 111 113 115 117 119 11b 14d 14f 151 153|67 11d 11f 121 123|6a|6d-6e 70 72 75 f9-fc 138 " +
  "144 146 14b 155 157 169 16b 16d 16f 171 173|73 15b 15f|76-79 fd ff 175 177|7a 17a 17c 17e|ab 2039|bb 203a|c6|127";
const KERNING =
  "6:-45 9:13 11:13 13:6 15:-26 17:-38 18:-19 20:-19 21:-19 26:-51|9:-38 11:-13 13:-19|8:58 19:26|7:-32 9:-45 10:-1" +
  "3 11:-38 13:-38|9:-26|0:-45 7:-13 8:32 9:-45 11:-26 13:-38|3:-6|7:-13 24:-13|3:-26 6:-13 9:-19 11:-6 12:-13 13:-" +
  "6 14:-6|8:38|2:13 3:-38 5:13 6:-13|0:-51 7:-13 9:-13 10:-6 11:-13 13:-19|1:-6 3:-83 6:-32 12:-13 14:-6 24:-13 26" +
  ":-19|24:-6|1:-13 3:-38 4:-26 5:13 6:-45 7:-13 9:13 15:-51 17:-45 18:-45 20:-32 21:-38 22:-13 23:-26 24:-38 25:-1" +
  "9|3:-13 6:-6|3:-32 5:13 6:-26 7:-6 15:-13 17:-13 18:-6 20:-6 21:-6 24:-19 25:-6|1:-19 3:-38 5:13 6:-38 7:-13 15:" +
  "-32 17:-32 18:-32 20:-19 21:-26 23:-13 24:-51 25:-19|7:-6 24:-13|8:61|0:-6|0:-6 22:-13 23:-6|0:13|0:38 2:26 3:-1" +
  "3|0:26 3:-102 15:-13 17:-13 18:-6|0:26 3:-26 5:13|17:-13|8:32 9:-13 11:-6 13:-19|9:-19 11:-6 13:-19|9:-38 11:-19" +
  " 12:-13 13:-51|8:64 9:-26 11:-19 13:-26|2:32|0:-45 7:-13 8:70 9:-45 11:-26 13:-38|0:26 2:45 5:51 16:19 27:45|8:3" +
  "2";

function spans(text, value, into) {
  for (const part of text.split(" ")) {
    const [first, last] = part.split("-").map(code => parseInt(code, 16));
    into.push([first, last === undefined ? first : last, value]);
  }
}

// Gives the value of a code point; the spans do not overlap.
function lookup(rows) {
  const all = [];
  rows.forEach(([text, value]) => spans(text, value, all));
  all.sort((a, b) => a[0] - b[0]);
  const known = new Map();
  return code => {
    if (!known.has(code)) {
      let low = 0, high = all.length - 1, found;
      while (low <= high && found === undefined) {
        const middle = (low + high) >> 1, [first, last, value] = all[middle];
        if (code < first) high = middle - 1;
        else if (code > last) low = middle + 1;
        else found = value;
      }
      known.set(code, found);
    }
    return known.get(code);
  };
}

let font = null;

function fontOf() {
  if (!font) {
    font = {
      advance: lookup(ADVANCES.split("|").map(row => row.split(":")).map(([width, codes]) => [codes, Number(width)])),
      left: lookup(LEFT.split("|").map((codes, index) => [codes, index])),
      right: lookup(RIGHT.split("|").map((codes, index) => [codes, index])),
      kerning: KERNING.split("|").map(row => new Map(row.split(" ").map(pair => pair.split(":").map(Number))))
    };
  }
  return font;
}

// The width of a label in 1/64 px, null when a character is not in the table: nothing is guessed.
function width(text) {
  const {advance, left, right, kerning} = fontOf();
  let total = 0, row;
  for (const char of text) {
    const code = char.codePointAt(0), own = advance(code);
    if (own === undefined) return null;
    if (row !== undefined) total += kerning[row].get(right(code)) || 0;
    total += own;
    row = left(code);
  }
  return total;
}

const over = text => width(text) > ROOM * 64;

// In whole px as the label test prints it; with a decimal where the whole px would say that it fits.
function pixels(text) {
  const wide = width(text), whole = (wide + 32) >> 6;
  return whole > ROOM ? String(whole) : (Math.ceil(wide / 6.4) / 10).toFixed(1);
}

// A text as the toolbar shows it (ribbonButtonLabel): without the mnemonic's "&" and the closing dots.
function shown(text) {
  return text.replace(/&([^])/g, "$1").split(/\s+/).join(" ").trim().replace(/(…|\.\.\.)$/, "").trim();
}

// ---- What a source file says of commands

const PIECES = /\/\/[^\n]*|\/\*[^]*?(?:\*\/|$)|"(?:[^"\\\n]|\\[^])*"|'(?:[^'\\\n]|\\[^])*'/g;
const withoutComments = text => text.replace(PIECES, piece => piece[0] === "/" ? piece.replace(/[^\n]/g, " ") : piece);
const LITERAL = '"(?:[^"\\\\\\n]|\\\\.)*"';
const LITERALS = `${LITERAL}(?:\\s*${LITERAL})*`;
const TEXT = `(?:((?:\\w+::)*\\w+)\\s*::\\s*)?\\b(tr|translate|QT_TRANSLATE_NOOP)\\s*\\(\\s*(?:(${LITERAL})\\s*,\\s*)?` +
  `(${LITERALS})\\s*(?:,\\s*(${LITERAL})\\s*)?\\)`;
const WHOLE_TEXT = new RegExp(`^\\s*${TEXT}\\s*$`);
const WRAPPED = /^\s*(?:(?:QStringLiteral|QLatin1String|QLatin1StringView|QString::fromLatin1|QString::fromUtf8|QString)\s*\(\s*)?(?:"([a-z0-9_]+(?:\.[a-z0-9_]+)+)"|((?:\w+::)*\w+)\s*(?:\(\s*\))?)\s*\)?\s*$/;
const CONSTANT_NAME = /^(?:k[A-Z]\w*|\w*Command)$/;
// A literal that may be a command's id, and what stands before one that a constant or a function gives.
const ID = /"([a-z0-9_]+(?:\.[a-z0-9_]+)+)"/g;
const CONSTANT = /\b(\w+)\s*(?:\[\s*\]\s*)?(?:=|\{|\(\s*\)\s*(?:const\s*)?\{\s*return\b)\s*(?:\w+(?:::\w+)?\s*\(\s*)?$/;
const CALL = /\b(?:tr|translate|QT_TRANSLATE_NOOP)\s*\(/g;

const unquote = literals => (literals.match(new RegExp(LITERAL, "g")) || []).map(piece => piece.slice(1, -1)
  .replace(/\\(.)/g, (all, c) => c === "n" ? "\n" : c === "t" ? "\t" : c)).join("");

// Gives the line of a place; the text is split once.
function liner(text) {
  let starts = null;
  return at => {
    if (!starts) {
      let next = 0;
      starts = text.split("\n").map(line => (next += line.length + 1) - line.length - 1);
    }
    let low = 0, high = starts.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (starts[middle] <= at) low = middle + 1;
      else high = middle;
    }
    return low;
  };
}

// The two branches of `c ? a : b`, or the expression alone.
function branches(expression) {
  const question = expression.indexOf("?");
  if (question < 0) return [expression];
  const parts = expression.slice(question + 1).split(/(?<!:):(?!:)/);
  return parts.length === 2 ? parts : [];
}

// Where the argument or statement begins that ends at `end`, and where the one ends that begins at `start`.
function startOf(code, end) {
  let depth = 0;
  for (let k = end - 1; k >= 0; k--) {
    const c = code[k];
    if (c === ")" || c === "]" || c === "}") depth++;
    else if (c === "(" || c === "[" || c === "{") {
      if (!depth) return k + 1;
      depth--;
    } else if (!depth && (c === "," || c === ";")) return k + 1;
  }
  return 0;
}

function endOf(code, start) {
  let depth = 0;
  for (let k = start; k < code.length; k++) {
    const c = code[k];
    if (c === '"') for (k++; k < code.length && code[k] !== '"'; k++) k += code[k] === "\\" ? 1 : 0;
    else if (c === "(" || c === "[" || c === "{") depth++;
    else if (c === ")" || c === "]" || c === "}") {
      if (!depth) return k;
      depth--;
    } else if (!depth && (c === "," || c === ";")) return k;
  }
  return code.length;
}

class Source {
  constructor(path, text) {
    this.path = path;
    this.code = withoutComments(text);
    this.constants = new Map();
    this.declared = new Map();
    this.members = [];
  }

  read() {
    const code = this.code;
    for (const literal of code.matchAll(ID)) {
      const [, name] = CONSTANT.exec(code.slice(Math.max(0, literal.index - 120), literal.index)) || [], id = literal[1];
      if (name && CONSTANT_NAME.test(name)) this.constants.set(name, this.constants.has(name) && this.constants.get(name) !== id ? null : id);
    }
    this.classes = null;
  }

  // The classes of tr() without one: those that declare a context, and where member functions begin.
  readClasses() {
    const code = this.code;
    this.classes = true;
    if (code.includes("Q_DECLARE_TR_FUNCTIONS")) for (const match of code.matchAll(/\b(?:struct|class)\s+(\w+)\s*(?::[^{;]*)?\{\s*Q_DECLARE_TR_FUNCTIONS\s*\(\s*([\w:]+)\s*\)/g)) {
      this.declared.set(match[1], match[2]);
    }
    this.inside = /^namespace\s+mitcad\s*\{/m.test(code) ? "mitcad::" : "";
    for (const match of code.matchAll(/^[A-Za-z_][\w:<>,*& ]*?\b((?:\w+::)*?\w+)::~?\w+\s*\(/gm)) this.members.push([match.index, match[1]]);
  }

  // The command that an expression names: its id, "$kName" for a constant of another file, else null.
  command(term) {
    const match = WRAPPED.exec(term);
    if (!match) return null;
    if (match[1]) return match[1];
    const name = match[2].split("::").pop();
    if (!CONSTANT_NAME.test(name)) return null;
    return this.constants.has(name) ? this.constants.get(name) : "$" + name;
  }

  commands(expression) {
    const all = branches(expression).map(term => this.command(term));
    return all.length && all.every(one => one) ? all : [];
  }

  qualified(name) {
    if (!this.classes) this.readClasses();
    if (this.declared.has(name)) return this.declared.get(name);
    return name.includes("::") || /^Q(Object|CoreApplication|Application|GuiApplication)$/.test(name) ? name : this.inside + name;
  }

  // [context, source, comment] of each branch of an expression that is a text, or [].
  texts(start, end) {
    const out = [];
    for (const branch of branches(this.code.slice(start, end))) {
      const match = WHOLE_TEXT.exec(branch);
      if (!match) return [];
      const [, cls, call, context, source, comment] = match, literal = call !== "tr";
      if (literal !== (context !== undefined)) {
        // tr("source", "comment") reads as a context and a source.
        if (literal || comment !== undefined) return [];
        out.push([this.contextAt(cls, start), unquote(context), unquote(source)]);
      } else out.push([literal ? unquote(context) : this.contextAt(cls, start), unquote(source), comment ? unquote(comment) : ""]);
    }
    return out.every(text => text[0]) ? out : [];
  }

  contextAt(cls, at) {
    if (cls) return this.qualified(cls);
    if (!this.classes) this.readClasses();
    let near = "";
    for (const [start, name] of this.members) {
      if (start > at) break;
      near = name;
    }
    return near && this.qualified(near);
  }

  // Where the function begins that a place is in: after the last brace that closes one.
  functionAt(at) {
    if (!this.ends) this.ends = [0, ...[...this.code.matchAll(/\n\}/g)].map(match => match.index + 2)];
    let low = 0, high = this.ends.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (this.ends[middle] <= at) low = middle + 1;
      else high = middle;
    }
    return this.ends[low - 1];
  }

  // The commands of the variable `name` at a place: from its `.id =`, or from the call that makes it.
  owner(name, at) {
    const from = this.functionAt(at), before = this.code.slice(from, at);
    const all = [...before.matchAll(new RegExp(`\\b${name}\\s*(?:(?:\\.|->)\\s*id\\s*=(?!=)|=\\s*\\w+\\s*\\()`, "g"))];
    if (!all.length) return null;
    const last = all[all.length - 1], start = from + last.index + last[0].length;
    const expression = this.code.slice(start, endOf(this.code, start));
    return {expression, between: this.code.slice(start, at), commands: this.commands(expression)};
  }
}

// {"<command>", QT_TRANSLATE_NOOP("<context>", "<label>")}, with the context before it in kOwnContextLabels.
const ROW = new RegExp(`\\{\\s*(${LITERAL})\\s*,\\s*(?:${LITERAL}\\s*,\\s*)?QT_TRANSLATE_NOOP\\(\\s*${LITERAL}\\s*,\\s*(${LITERALS})\\s*\\)\\s*\\}`, "g");
// {"<command>", {"<context>", "<text>"}, …}
const TEXT_ROW = new RegExp(`\\{\\s*(${LITERAL})\\s*,\\s*\\{\\s*${LITERAL}\\s*,\\s*(${LITERALS})\\s*\\}`, "g");
// {"<context>", "<text>"}
const BUTTON = new RegExp(`\\{\\s*(${LITERAL})\\s*,\\s*(${LITERALS})\\s*\\}`, "g");

// [{command, text, line, held}] of the tables of a file; held: the label must be whole in English.
function tableRows(path, text) {
  const code = withoutComments(text), lineAt = liner(code), out = [];
  const tables = path === LABELS ? [["kShortLabels", ROW, true], ["kOwnContextLabels", ROW, true], ["kEdgeNameLabels", ROW, false]]
    : [["kCommandTexts", TEXT_ROW, false], ["kWholeInEnglish", BUTTON, true]];
  for (const [name, row, held] of tables) {
    const block = new RegExp(`\\b${name}\\[\\]\\s*=\\s*\\{([^]*?)\\n\\};`).exec(code);
    if (!block) continue;
    const at = block.index + block[0].indexOf("{") + 1;
    for (const match of block[1].matchAll(row)) {
      out.push({command: row === BUTTON ? null : unquote(match[1]), text: unquote(match[2]), line: lineAt(at + match.index), held});
    }
  }
  return out;
}

const isSource = path => /^app\/.*\.(?:cpp|hpp|h|mm)$/.test(path) && !path.startsWith("app/tests/") && !/Test[^/]*$/.test(path);

// What a source names: the commands with a name or a short label ("$kName" for a constant of another file), and
// its constants with their ids.
function scan(path, text) {
  if (!isSource(path) || path === LABELS || !/"[a-z0-9_]+\.[a-z0-9_.]+"|\bk[A-Z]|Command\b/.test(text)) return {named: new Set(), constants: new Map()};
  const source = new Source(path, text), code = source.code, named = new Set(), starts = new Set();
  source.read();
  for (const match of code.matchAll(CALL)) {
    const start = startOf(code, match.index);
    if (starts.has(start)) continue;
    starts.add(start);
    const statement = /^[^"]*?(\w+)\s*(?:\.|->)\s*name\s*=(?!=)/.exec(code.slice(start, match.index));
    if (!statement && code[start - 1] !== ",") continue;
    let commands = [];
    if (statement) {
      const owner = source.owner(statement[1], start);
      commands = owner ? owner.commands : [];
    } else {
      for (let at = start, skipped = 0; skipped < 4 && at > 0 && code[at - 1] === ","; skipped++) {
        const previous = startOf(code, at - 1);
        commands = source.commands(code.slice(previous, at - 1));
        if (commands.length || source.texts(previous, at - 1).length) break;
        at = previous;
      }
    }
    if (!commands.length) continue;
    const begin = statement ? start + statement[0].length : start, texts = source.texts(begin, endOf(code, begin));
    if (!texts.length || texts.some(one => one[1].includes("(*."))) continue;
    if (texts.length === 1 || texts.length === commands.length) commands.forEach(command => named.add(command));
  }
  return {named, constants: new Map([...source.constants].filter(([, id]) => id))};
}

// ---- The labels of the commands

const textOf = (side, path) => {
  try {
    return side && side.file(path) && side.file(path).text || "";
  } catch (error) {
    return "";  // The file is not there on this side.
  }
};

// The commands of the default layout as layout_ids of command-labels.py takes them, null when it is no JSON.
function layoutIds(text) {
  let layout;
  try {
    layout = JSON.parse(text);
  } catch (error) {
    return null;
  }
  const ids = new Set();
  const walk = entries => (entries || []).forEach(entry => {
    if (typeof entry === "string") {
      if (entry !== "-") ids.add(entry);
    } else if (entry.command) ids.add(entry.command);
    else walk(entry.entries);
  });
  (layout.tabs || []).forEach(tab => (tab.groups || []).forEach(group => walk(group.entries)));
  (layout.menus || []).forEach(menu => walk(menu.entries));
  [...(layout.unplaced || []), ...(layout.optional || [])].forEach(id => ids.add(id));
  return ids;
}

// Those of the commands that have no label anywhere. The sources are found by the ids that they write, and by the
// constants that hold one.
function withoutLabel(ids, ctx) {
  // The commands of the test driver have none and need none.
  const left = new Set([...ids].filter(id => !id.startsWith("test.")));
  const drop = commands => commands.forEach(command => left.delete(command));
  if (left.size) drop(tableRows(LABELS, textOf(ctx, LABELS)).map(row => row.command));
  if (left.size) drop(tableRows(FIT, textOf(ctx, FIT)).map(row => row.command));
  if (!left.size) return left;
  const read = new Map();
  const look = texts => {
    for (const file of ctx.holding(texts, ...SOURCES)) {
      const path = String(file.path || file);
      if (!read.has(path) && isSource(path)) read.set(path, scan(path, textOf(ctx, path)));
    }
  };
  look([...left].map(id => `"${id}"`));
  const holders = new Map();
  for (const {named, constants} of read.values()) {
    drop(named);
    constants.forEach((id, name) => holders.set(name, holders.has(name) && holders.get(name) !== id ? null : id));
  }
  const names = [...holders].filter(([, id]) => left.has(id)).map(([name]) => name);
  if (names.length) {
    look(names);
    for (const {named} of read.values()) names.forEach(name => named.has("$" + name) && left.delete(holders.get(name)));
  }
  return left;
}

const HELP = `Give its definition a name that ${SCAN} reads, such as def.name = tr("…"), or add the command to kCommandTexts in ${FIT}.`;

function checkLayout(ctx) {
  const text = textOf(ctx, LAYOUT), ids = layoutIds(text);
  if (!ids) return [];
  // Asked are the commands that the change brings; without the code before, those in the changed lines.
  const before = layoutIds(textOf(ctx.before, LAYOUT)), lineAt = liner(text);
  const changed = before ? "" : ctx.file(LAYOUT).changes().map(({start, end}) => {
    const close = text.indexOf("\n", end);
    return text.slice(text.lastIndexOf("\n", start - 1) + 1, close < 0 ? text.length : close);
  }).join("\n");
  return [...withoutLabel([...ids].filter(id => before ? !before.has(id) : changed.includes(`"${id}"`)), ctx)].map(id => ({
    line: lineAt(text.indexOf(`"${id}"`)),
    message: `The command ${id} has no toolbar label that the label test finds. ${HELP}`
  }));
}

// Both texts from the function with the first difference to the one with the last: a source of 1 MB takes too long.
function changedParts(old, text) {
  const most = Math.min(old.length, text.length);
  let start = 0, end = 0;
  for (let step = 4096; step; step >>= 1) {
    while (start + step <= most && old.slice(start, start + step) === text.slice(start, start + step)) start += step;
  }
  for (let step = 4096; step; step >>= 1) {
    while (start + end + step <= most && old.slice(old.length - end - step, old.length - end) ===
      text.slice(text.length - end - step, text.length - end)) end += step;
  }
  const open = start < 2 ? -1 : old.lastIndexOf("\n}", start - 2), close = old.indexOf("\n}", old.length - end);
  const from = open < 0 ? 0 : open + 2, rest = close < 0 ? 0 : old.length - close - 2;
  return [old.slice(from, old.length - rest), text.slice(from, text.length - rest)];
}

// The commands that lose what this file said of them.
function checkLost(path, text, ctx) {
  const old = textOf(ctx.before, path);
  if (!old) return [];
  let gone;
  if (path === LABELS || path === FIT) {
    const now = new Set(tableRows(path, text).map(row => row.command));
    gone = tableRows(path, old).map(row => row.command).filter(command => command && !now.has(command));
  } else {
    // Most changes take away no line with a text, a command or a constant.
    const lines = new Set(text.split("\n"));
    if (!old.split("\n").some(line => !lines.has(line) && /"[a-z0-9_]+(?:\.[a-z0-9_]+)+"|\b(?:tr|translate|QT_TRANSLATE_NOOP|name|id)\b|\bk[A-Z]|Command\b/.test(line))) return [];
    const [was, is] = changedParts(old, text).map(part => scan(path, part));
    gone = [...was.named].filter(command => !is.named.has(command));
    was.constants.forEach((id, name) => is.constants.get(name) === id || gone.push(id));
    // The id that a constant holds which is defined elsewhere.
    const names = gone.filter(command => command[0] === "$").map(command => command.slice(1));
    if (names.length) {
      for (const file of ctx.holding(names, ...SOURCES)) {
        const other = String(file.path || file), {constants} = scan(other, textOf(ctx, other));
        names.forEach(name => constants.has(name) && gone.push(constants.get(name)));
      }
    }
  }
  if (!gone.length) return [];
  const ids = layoutIds(textOf(ctx, LAYOUT));
  if (!ids) return [];
  const lineAt = liner(text), change = text && ctx.file(path).changes()[0];
  return [...withoutLabel(new Set(gone.filter(id => ids.has(id))), ctx)].map(id => {
    const at = text.indexOf(`"${id}"`);
    return {
      line: at >= 0 ? lineAt(at) : change ? change.line : 1,
      message: `The command ${id} of the default layout has no toolbar label any more that the label test finds. ${HELP}`
    };
  });
}

const checkWidths = (path, text) => tableRows(path, text).filter(row => row.held && over(shown(row.text))).map(row => ({
  line: row.line,
  message: `The label "${shown(row.text)}"${row.command ? ` of ${row.command}` : ""} is ${pixels(shown(row.text))} pixels wide and has room ` +
    `for ${ROOM} under its icon, so the toolbar cuts it. Use a shorter word or a common abbreviation.`
}));

exports.check = (change, ctx) => {
  const path = String(change.path);
  if (path === LAYOUT) return checkLayout(ctx);
  const tables = path === LABELS || path === FIT;
  if (!tables && !isSource(path)) return [];
  const text = textOf(ctx, path);
  return [...(tables ? checkWidths(path, text) : []), ...checkLost(path, text, ctx)].sort((a, b) => a.line - b.line);
};
