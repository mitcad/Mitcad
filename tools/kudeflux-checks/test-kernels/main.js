// SPDX-License-Identifier: MIT
// No geometry kernel of a test's own beside the mock kernel (mitcad#6630): what
// tools/light-checks/test-kernels.py finds, asked of the changed file alone. A change of the rules goes
// into both, but the kernels that are allowed stand only in LISTED of the script, which is read here.
//
// Beyond the script: when the script itself changes, each entry of LISTED is looked up in its file, and
// a LISTED that cannot be read here is told. A listed file that is deleted is not seen, since Kudeflux
// asks about no deleted file; the entry is then told at the next change of the script.

const SCRIPT = "tools/light-checks/test-kernels.py";
// Where kernels are made, and what a build leaves.
const HOMES = ["core/ffi-kernel/", "core/model-testkit/", "core/target/"];
// A string, a character or a comment.
const BLANK = /\bb?r(#*)"[^]*?"\1|"(?:[^"\\]|\\[^])*"|'(?:[^'\\\n]|\\.)'|\/\/[^\n]*|\/\*[^]*?\*\//g;
// Quick, for the many files without one.
const MENTIONED = /\bKernel\s+for\b/;
const KERNEL = /\bimpl\b[^{};]*?\bKernel\s+for\s+&?\s*(?:mut\s+)?(?:\w+\s*::\s*)*(\w+)/g;

const lineAt = (text, at) => text.slice(0, at).split("\n").length;

// [{line, name}] of the types that a file implements `Kernel` for; none for a file that is not there.
function kernels(file) {
  if (!file || !file.has(MENTIONED)) return [];
  const code = file.text.replace(BLANK, part => part.replace(/[^\n]/g, " "));
  return [...code.matchAll(KERNEL)].map(match => ({line: lineAt(code, match.index), name: match[1]}));
}

// LISTED of the script: [{path, line, names}], null when it is not there in the form that is read here.
function listed(file) {
  const text = file ? file.text : "";
  const table = /^LISTED = \{\n([^]*?)^\}/m.exec(text);
  if (!table) return null;
  const start = table.index + table[0].indexOf("\n") + 1;
  const body = table[1].replace(/#[^\n]*/g, part => " ".repeat(part.length));
  const entry = /"([^"\n]+)"\s*:\s*\{([^{}]*)\}\s*,?/g;
  if (body.replace(entry, "").trim() !== "") return null;
  return [...body.matchAll(entry)].map(match => ({
    path: match[1],
    line: lineAt(text, start + match.index),
    names: [...match[2].matchAll(/"(\w+)"/g)].map(name => name[1])
  }));
}

const gone = (name, where) => `There is no \`impl Kernel for ${name}\` ${where} any more. Take it out of LISTED in ${SCRIPT}.`;

function checkScript(ctx) {
  const entries = listed(ctx.file(SCRIPT));
  if (!entries) {
    return [{line: 1, message: "The check test-kernels of Kudeflux reads LISTED here and does not find it as " +
      'LISTED = {, lines "<file>": {"<type>", ...}, and }. Keep this form, or change tools/kudeflux-checks/test-kernels too.'}];
  }
  return entries.flatMap(({path, line, names}) => {
    const found = kernels(ctx.file(path)).map(one => one.name);
    return names.filter(name => !found.includes(name)).map(name => ({line, message: gone(name, `in ${path}`)}));
  });
}

exports.check = (change, ctx) => {
  const path = change.path;
  if (path === SCRIPT) return checkScript(ctx);
  if (HOMES.some(home => path.startsWith(home))) return [];
  const found = kernels(ctx.file(path));
  const names = (listed(ctx.file(SCRIPT)) || []).filter(entry => entry.path === path).flatMap(entry => entry.names);
  const own = found.filter(({name}) => !names.includes(name)).map(({line, name}) => ({
    line,
    message: `${name} is a geometry kernel of its own, so everything that is made with it compiles the model and its ` +
      "interface once more. Use the mock kernel of core/model-testkit, and give it a setting, off by default, for what " +
      "it does not do yet."
  }));
  const left = names.filter(name => !found.some(one => one.name === name));
  return [...own, ...left.map(name => ({line: 1, message: gone(name, "here")}))];
};
