// SPDX-License-Identifier: MIT
// The geometry tests' shared headers bring no more of MitCad than they use (mitcad#6631): what
// tools/light-checks/geometry-test-headers.py finds, asked of the changed header alone. A change of
// the rules goes into both.
//
// What costs time here is asking whether a file is there: each time is a question to the database.
// The script looks for each include in up to seven folders, for every header that a shared header
// brings; done so here, an edit of a header took about a second. Reading the text is not the cost.
// So this asks for few files:
// - No header below geometry/ includes the umbrella, so it can only come in through a header that is
//   being changed. It is refused there, in the library's headers too: that is every way to a test's
//   header, without following one. The script lets a library header have it that no test gets.
// - Only check_core.hpp, port_test.hpp and the tests' own headers that they include must be free of
//   MitCad. They are followed only when one of the tests' own headers changes. They lead to two files,
//   so each is asked for by its name, once. A list of all of the tests' own headers (ctx.holding) took
//   nearly all of the check's time where it was measured. The headers of OCCT and the standard
//   library, most of the includes, are known by their names and not asked for.

const TESTS = "geometry/tests/";
const BUNDLE = "tools/test-bundle/";
const CORE = [TESTS + "check_core.hpp", TESTS + "port/port_test.hpp"];
const LIBRARY = "geometry/src/";

const own = path => path.startsWith(TESTS) || path.startsWith(BUNDLE);

function normal(path) {
  const parts = [];
  for (const part of path.split("/")) {
    if (part === "..") {
      if (!parts.length) return null;
      parts.pop();
    } else if (part !== "" && part !== ".") parts.push(part);
  }
  return parts.join("/");
}

// Gives the text of a file, null for one that is not there, and asks for each only once.
function reader(ctx) {
  const texts = new Map();
  return path => {
    if (!texts.has(path)) {
      let text = null;
      try {
        text = ctx.file(path).text;
      } catch (error) {
        // Not there.
      }
      texts.set(path, typeof text === "string" && text !== "" ? text : null);
    }
    return texts.get(path);
  };
}

// [{line, name, quoted}] of the includes, comments left out, those under an #if too.
function includes(text) {
  const bare = text.replace(/"(?:[^"\\\n]|\\[^])*"|\/\*[^]*?\*\/|\/\/[^\n]*/g,
    part => part[0] === '"' ? part : part.replace(/[^\n]/g, " "));
  const found = [];
  bare.split("\n").forEach((line, index) => {
    const match = /^[ \t]*#[ \t]*include[ \t]*(?:"([^"]+)"|<([^>]+)>)/.exec(line);
    if (match) found.push({line: index + 1, name: match[1] || match[2], quoted: match[1] !== undefined});
  });
  return found;
}

const isUmbrella = name => /(^|\/)geometry\.hpp$/.test(name);

// Where an include of one of the tests' own headers leads: {library: true}, {path} of another own
// header, or {} for a header of OCCT or the system.
function target(textOf, from, {name, quoted}) {
  if (name.startsWith("mitcad/")) return {library: true};
  const beside = normal(from.slice(0, from.lastIndexOf("/") + 1) + name);
  // "../../src/util.hpp" names the library whether or not the file is there. A path that leaves
  // geometry/ is asked for; that of an OCCT or system include stays in the tests' own folders.
  if (beside !== null && !own(beside) && (beside.startsWith("geometry/") || textOf(beside) !== null)) {
    return {library: true};
  }
  // OCCT's headers end in .hxx and the standard library's in nothing, both between < and >.
  if (!quoted && !/\.(hpp|h|inc)$/.test(name)) return {};
  const path = [beside, normal(TESTS + name), normal(BUNDLE + name)]
    .find(place => place !== null && own(place) && textOf(place) !== null);
  if (path) return {path};
  const inLibrary = normal(LIBRARY + name);
  return inLibrary !== null && inLibrary.startsWith("geometry/") && textOf(inLibrary) !== null ? {library: true} : {};
}

// The tests' own headers that `starts` lead to, themselves too, and the first MitCad header on the way.
function reach(textOf, starts) {
  const seen = new Set(starts), left = [...starts];
  let library = null;
  while (left.length) {
    const from = left.shift();
    for (const include of includes(textOf(from) || "")) {
      const to = target(textOf, from, include);
      if (to.library) library = library || {from, name: include.name};
      else if (to.path && !seen.has(to.path)) {
        seen.add(to.path);
        left.push(to.path);
      }
    }
  }
  return {seen, library};
}

exports.check = (change, ctx) => {
  const path = change.path;
  const file = ctx.file(path);
  if (!file || !own(path) && !file.has(/geometry\.hpp/)) return [];
  const textOf = reader(ctx);
  const text = textOf(path);
  if (text === null) return [];
  const all = includes(text);
  const findings = all.filter(({name}) => isUmbrella(name)).map(({line, name}) => ({
    line,
    message: `Includes the umbrella ${name}: a change in any header of the geometry then compiles every test ` +
      "again that gets this header. Include the headers of the operations it uses."
  }));
  if (!own(path) || !all.length) return findings;
  if (!reach(textOf, CORE).seen.has(path)) return findings;
  for (const include of all) {
    const {line, name} = include;
    if (isUmbrella(name)) continue;
    const to = target(textOf, path, include);
    const through = to.path ? reach(textOf, [to.path]).library : null;
    if (to.library || through) {
      findings.push({
        line,
        message: (to.library ? `Includes MitCad's ${name}` : `${name} brings MitCad's ${through.name} (${through.from})`) +
          ": check_core.hpp and port/port_test.hpp lead here, and the port's tests test OCCT alone. " +
          "A test that needs it includes it itself, or check.hpp does."
      });
    }
  }
  return findings.sort((a, b) => a.line - b.line);
};
