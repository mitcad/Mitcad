// SPDX-License-Identifier: MIT
// A colour in app/ is a role of the role table or a recorded exception (docs/ui-reference/checks.md,
// "The colors"): what the test repo.ui-colors finds, asked of the changed file alone.
//
// Which files are exceptions, and how many literals each may hold, stands only in the program of that
// test. It is read there each time, together with the table's own path and the files whose hex integers
// count: a copy here was soon older than the list (W-753). What a colour literal is (LITERAL, NEEDS,
// withoutComments) is the program's rule written again; a change of it goes into both.

const PROGRAM = "tools/ui-colors-check/check-ui-colors.cpp";
const ROOT = "app/";

// kLiteralNeeds: a file without any of these has no colour literal.
const NEEDS = /QColor|#|Quantity_|qRgb|colorWith|rgb|color|background|0x/;

const LITERAL = new RegExp([
  /QColor\s*(?:\s+[A-Za-z_][A-Za-z0-9_]*)?\s*[({]\s*(?:0x[0-9A-Fa-f]+|[0-9]+)\s*,/,
  /#[0-9A-Fa-f]{6}(?:[0-9A-Fa-f]{2})?(?:[^0-9A-Za-z_]|$)/,
  /Quantity_Color\s*(?:\s+[A-Za-z_][A-Za-z0-9_]*)?\s*[({]\s*[0-9.]+f?\s*,/,
  /QColor::from(?:Rgb|Hsv|Hsl)F?\s*\(\s*[0-9.]/,
  /qRgba?\s*\(\s*[0-9]/,
  /colorWith(?:SRGB|Calibrated|Device)?Red:\s*[0-9.]/,
  /colorWith(?:Calibrated|Device)?White:\s*[0-9.]/,
  /\brgba?\s*\(\s*[0-9]/,
  /\b(?:color|background(?:-color)?)\s*:\s*(?:white|black|gr[ae]y|red|green|blue|yellow|orange|lightgr[ae]y|darkgr[ae]y)\b/,
  /Quantity_NOC_[A-Z0-9_]+/,
  /\{\s*0x[0-9A-Fa-f]{2}\s*,\s*0x[0-9A-Fa-f]{2}\s*,\s*0x[0-9A-Fa-f]{2}/,
].map(part => part.source).join("|"), "g");
const HEX_INTEGER = /\b0x[0-9A-Fa-f]{6}\b/g;

// The text with its comments as spaces; strings, raw strings and characters stay.
function withoutComments(text) {
  const part = /\/\/[^\n]*|\/\*(?:[^*]|\*(?!\/))*(?:\*\/)?|(?<![A-Za-z0-9_])R"([^(]*)\([^]*?(?:\)\1"|$(?![^]))|"(?:\\[^]|[^"\\\n])*(?:"|\n|$)|'(?:\\[^]|[^'\\\n])*(?:'|\n|$)/g;
  return text.replace(part, all => all[0] === "/" ? all.replace(/[^\n]/g, " ") : all);
}

// The line of each colour literal, a line with two of them twice.
function literalLines(text, hexIntegers) {
  const found = [];
  withoutComments(text).split("\n").forEach((line, index) => {
    if (!NEEDS.test(line)) return;
    const count = (line.match(LITERAL) || []).length + (hexIntegers && line.match(HEX_INTEGER) || []).length;
    for (let k = 0; k < count; k++) found.push(index + 1);
  });
  return found;
}

// What the program says: {table, hexIntegerFiles, allowed: path -> number}, paths from app/ on. null
// when a part of it is not found.
function rules(ctx) {
  let text = "";
  try {
    text = withoutComments(ctx.file(PROGRAM).text || "");
  } catch (error) {
    return null;
  }
  const table = /\bkTable\s*=\s*"([^"]+)"/.exec(text);
  const integers = /\bkHexIntegerFiles\[\]\s*=\s*\{([^}]*)\}/.exec(text);
  const list = /\bkAllowed\[\]\s*=\s*\{([^]*?)\n\};/.exec(text);
  if (!table || !integers || !list) return null;
  const allowed = new Map([...list[1].matchAll(/\{\s*"([^"]+)"\s*,\s*([0-9]+)\s*,/g)].map(entry => [entry[1], Number(entry[2])]));
  if (!allowed.size) return null;
  return {table: table[1], hexIntegerFiles: [...integers[1].matchAll(/"([^"]+)"/g)].map(name => name[1]), allowed};
}

exports.check = (change, ctx) => {
  const path = change.path;
  if (!path.startsWith(ROOT) || path.split("/").slice(0, -1).includes("tests")) return [];
  const file = ctx.file(path);
  if (!file || !file.has(NEEDS)) return [];
  const text = file.text || "";
  // Most files have no colour literal at all: the program is read for the others only.
  if (!literalLines(text, true).length) return [];
  const known = rules(ctx);
  if (!known) {
    return [{line: 1, warn: true, message: `The exceptions for colours (kTable, kHexIntegerFiles, kAllowed) are not found in ${PROGRAM}, ` +
      "so the colours of this file were not checked. Correct tools/kudeflux-checks/colours/main.js to its new form."}];
  }
  const name = path.slice(ROOT.length);
  if (name === known.table) return [];
  const lines = literalLines(text, known.hexIntegerFiles.includes(name));
  const limit = known.allowed.get(name) || 0;
  const message = "This colour is not from the table of colour roles. Use themeColor() or viewColor() with a role" +
    (limit ? `. The exception for this file allows ${limit}, and it has ${lines.length}.`
      : `, or record the exception with its reason in kAllowed (${PROGRAM}).`);
  return [...new Set(lines.slice(limit))].map(line => ({line, message}));
};
