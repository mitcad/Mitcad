// SPDX-License-Identifier: MIT
// The ghost of a joint's side A (mitcad#147, mitcad#2027;
// framework/ViewGhosts.hpp): a pick on a part placed directly in the
// joint's component ghosts that occurrence with everything inside it; a
// deeper pick before a holder is chosen ghosts only its own occurrence's
// bodies, matched exactly; a chosen holder or an edit ghosts the occurrence
// placed directly in that component. And which bodies an entry covers, and
// what origin B leaves out (mitcad#3033), and origin A picked again
// (mitcad#3082).
#include "UnitTests.hpp"
#include "framework/ViewGhosts.hpp"

#include <cstdio>
#include <optional>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "joint_ghost.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QString s(const char* text) { return QString::fromLatin1(text); }

// Root active: O1 a part, O2 a sub-assembly with its own body and the
// parts O2/O3 and O2/O4.
void decisionTests() {
  // A part placed directly in the joint's component: the top-level
  // occurrence, by prefix (as before).
  CHECK(jointSideGhost(s("O1"), s("O1"), false, false) == s("O1"));
  // A pick inside a sub-assembly, no holder yet: its own occurrence only.
  CHECK(jointSideGhost(s("O2/O3"), s("O2/O3"), false, false) == s("=O2/O3"));
  // Deeper still: the pick's own occurrence, not the one between.
  CHECK(jointSideGhost(s("O2/O3/O7"), s("O2/O3/O7"), false, false) == s("=O2/O3/O7"));
  // The sub-assembly's own body: its own bodies only, not its parts.
  CHECK(jointSideGhost(s("O2"), s("O2"), false, true) == s("=O2"));
  // A chosen holder (O2's component, placed at O2) or an edit's component:
  // the occurrence placed directly in it, by prefix.
  CHECK(jointSideGhost(s("O2/O3"), s("O3"), true, false) == s("O2/O3"));
  CHECK(jointSideGhost(s("O2/O3/O7"), s("O3/O7"), true, false) == s("O2/O3"));
  CHECK(jointSideGhost(s("O2/O3"), s("O2/O3"), true, false) == s("O2"));
  CHECK(jointSideGhost(s("O2"), s("O2"), true, true) == s("O2"));
  // The component's own geometry, or a pick outside it: no ghost.
  CHECK(jointSideGhost(s("O2"), s(""), true, false).isEmpty());
  CHECK(jointSideGhost(s("O1"), std::nullopt, false, false).isEmpty());
}

void coverTests() {
  // By prefix: the occurrence and those inside it.
  CHECK(ghostCovers(s("O2"), s("O2")));
  CHECK(ghostCovers(s("O2"), s("O2/O3")));
  CHECK(!ghostCovers(s("O2"), s("O22")));
  CHECK(!ghostCovers(s("O2"), s("")));
  // Exact: the occurrence's own bodies only.
  CHECK(ghostCovers(ownBodiesGhost(s("O2")), s("O2")));
  CHECK(!ghostCovers(ownBodiesGhost(s("O2")), s("O2/O3")));
  CHECK(!ghostCovers(ownBodiesGhost(s("O2/O3")), s("O2")));
  CHECK(!ghostCovers(ownBodiesGhost(s("O2/O3")), s("O2/O4")));
  // The log's names.
  CHECK(ghostLabel(s("O2")) == s("O2"));
  CHECK(ghostLabel(ownBodiesGhost(s("O2/O3"))) == s("only O2/O3"));
}

// Origin B leaves out origin A's occurrence (mitcad#3033), by its whole
// path: O1 and O2 two occurrences of one component at the same place, O3 a
// sub-assembly with the parts O3/O4 and O3/O5.
void sideBTests() {
  // A not picked: everything.
  CHECK(jointSideBTakes(s("O1"), std::nullopt));
  CHECK(jointSideBTakes(s(""), std::nullopt));
  // A on O1: not O1's geometry; O2, the same component placed again, is.
  CHECK(!jointSideBTakes(s("O1"), s("O1")));
  CHECK(jointSideBTakes(s("O2"), s("O1")));
  // Not by prefix: O1 does not cover O11 nor the parts of a sub-assembly.
  CHECK(jointSideBTakes(s("O11"), s("O1")));
  CHECK(jointSideBTakes(s("O3/O4"), s("O3")));
  // In one sub-assembly: the part beside A's is, A's own is not.
  CHECK(!jointSideBTakes(s("O3/O4"), s("O3/O4")));
  CHECK(jointSideBTakes(s("O3/O5"), s("O3/O4")));
  CHECK(jointSideBTakes(s("O3"), s("O3/O4")));
  // The same part placed in another sub-assembly's occurrence.
  CHECK(jointSideBTakes(s("O6/O4"), s("O3/O4")));
  // The root's own geometry on both sides: one component.
  CHECK(!jointSideBTakes(s(""), s("")));
  CHECK(jointSideBTakes(s("O1"), s("")));
}

// As-Built Joint's component B and Constraint's geometry 2 by the same
// rule (mitcad#3067), on the occurrences of sideBTests: a pick's
// occurrence is a body's or a browser row's path, or geometry's.
void secondPickTests() {
  // As-Built Joint, component A picked as the body of O1: component B
  // takes not O1's body nor O1's browser row; O2, the copy at the same
  // place, it does.
  CHECK(!jointSideBTakes(s("O1"), s("O1")));
  CHECK(jointSideBTakes(s("O2"), s("O1")));
  // Component A a part in a sub-assembly: B its neighbour or the
  // sub-assembly itself, not the part again.
  CHECK(!jointSideBTakes(s("O3/O4"), s("O3/O4")));
  CHECK(jointSideBTakes(s("O3/O5"), s("O3/O4")));
  CHECK(jointSideBTakes(s("O3"), s("O3/O4")));
  // Constraint, geometry 1 a face of O2: geometry 2 and the second face
  // not on O2, but on O1 at the same place; geometry 1 on the root's own
  // geometry, geometry 2 on an occurrence, not on the root's own.
  CHECK(!jointSideBTakes(s("O2"), s("O2")));
  CHECK(jointSideBTakes(s("O1"), s("O2")));
  CHECK(jointSideBTakes(s("O1"), s("")));
  CHECK(!jointSideBTakes(s(""), s("")));
  // A Constraint Set row whose geometry 1 is not picked yet: anything.
  CHECK(jointSideBTakes(s("O2"), std::nullopt));
}

// The first pick picked again once the second is set (mitcad#3082): Joint's
// origin A, As-Built Joint's component A, Constraint's and a Constraint Set
// row's geometry 1 leave out the second pick's occurrence, on the
// occurrences of sideBTests (O1 and O2 coincide).
void firstPickTests() {
  // The second not picked yet (the first click, or a new Constraint Set
  // row): anything, the root's own geometry too.
  CHECK(jointSideATakes(s("O1"), std::nullopt));
  CHECK(jointSideATakes(s("O2"), std::nullopt));
  CHECK(jointSideATakes(s(""), std::nullopt));
  // Joint, origin B on an edge of O2, origin A picked again where O1 and
  // O2 coincide: O2's edge or corner is not taken, O1's under it is.
  CHECK(!jointSideATakes(s("O2"), s("O2")));
  CHECK(jointSideATakes(s("O1"), s("O2")));
  // As-Built Joint, component B the body (or browser row) of O1: component
  // A not O1 again, but O2, the copy at the same place.
  CHECK(!jointSideATakes(s("O1"), s("O1")));
  CHECK(jointSideATakes(s("O2"), s("O1")));
  // Not by prefix: B on O1 leaves O11 and a sub-assembly's parts pickable.
  CHECK(jointSideATakes(s("O11"), s("O1")));
  CHECK(jointSideATakes(s("O3/O4"), s("O3")));
  // In one sub-assembly: B on one plate, A the plate beside it or the
  // sub-assembly's own body, not B's plate.
  CHECK(!jointSideATakes(s("O3/O5"), s("O3/O5")));
  CHECK(jointSideATakes(s("O3/O4"), s("O3/O5")));
  CHECK(jointSideATakes(s("O3"), s("O3/O5")));
  // Constraint, geometry 2 on the root's own geometry: geometry 1 not
  // there, on an occurrence it is; geometry 2 on O1: the root's own is.
  CHECK(!jointSideATakes(s(""), s("")));
  CHECK(jointSideATakes(s("O1"), s("")));
  CHECK(jointSideATakes(s(""), s("O1")));
  // Both directions together: A on O1 and B on O2 each refuse only the
  // other's occurrence, so neither can be moved onto the other's.
  CHECK(jointSideBTakes(s("O2"), s("O1")) && !jointSideBTakes(s("O1"), s("O1")));
  CHECK(jointSideATakes(s("O1"), s("O2")) && !jointSideATakes(s("O2"), s("O2")));
}

} // namespace

int jointGhostTests() {
  failures = 0;
  decisionTests();
  coverTests();
  sideBTests();
  secondPickTests();
  firstPickTests();
  return failures;
}
MITCAD_UNIT_TEST(jointGhostTests);
