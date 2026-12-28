// SPDX-License-Identifier: MIT
// Bodies posed for a moment (mitcad#7018, view/PosedBodies.hpp): a frame of
// a drag or an animation gives the view only the bodies that moved, those of
// the frame before back where they were, and the whole list for the first
// frame or once another list was shown; a nested copy never moves with its
// source's occurrence.
#include "UnitTests.hpp"
#include "view/PosedBodies.hpp"

#include <cstddef>
#include <cstdio>
#include <optional>
#include <string>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "posed_bodies.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

struct Body {
  std::string occurrence;
  int placement = 0;
  std::string nestCopy;
};
using Base = mitcad::PoseBase<Body>;

bool are(const std::vector<std::size_t>& bodies, const std::vector<std::size_t>& wanted) { return bodies == wanted; }
bool placed(const std::optional<Base::Moved>& places, const Base::Moved& wanted) { return places && *places == wanted; }

// A body in the root, two in Arm (O1), one in its Hand (O1/O2), one in O10,
// whose path only begins as O1's, and a nested copy of the hand's.
Base assembly() {
  return Base({{"", 0, ""}, {"O1", 1, ""}, {"O1", 1, ""}, {"O1/O2", 2, ""}, {"O10", 3, ""}, {"O1/O2", 9, "1/S01-1"}});
}

void placeTests() {
  const Base base = assembly();
  CHECK(base.bodies().size() == 6);
  CHECK(are(base.at("O1"), {1, 2}));
  CHECK(are(base.under("O1"), {1, 2, 3}));
  CHECK(are(base.under("O1/O2"), {3}) && are(base.at("O1/O2"), {3}));
  CHECK(are(base.under("O10"), {4}) && base.under("O3").empty());
  const std::vector<Body> posed = base.posed({{3, 7}});
  CHECK(posed.size() == 6 && posed[3].placement == 7 && posed[1].placement == 1);
  CHECK(base.bodies()[3].placement == 2);
  CHECK(Base().bodies().empty() && Base().under("O1").empty());
}

void frameTests() {
  const Base base = assembly();
  mitcad::PoseShown<Body> view;
  // The first frame: the whole list.
  CHECK(!view.toPlace(base, {{1, 5}}));
  view.shown(base, {{1, 5}});
  // The next: the one that moved, of six.
  std::optional<Base::Moved> places = view.toPlace(base, {{1, 6}});
  CHECK(placed(places, {{1, 6}}));
  // Another one moves: the first goes back.
  places = view.toPlace(base, {{4, 8}});
  CHECK(placed(places, {{1, 1}, {4, 8}}));
  view.shown(base, {{4, 8}});
  places = view.toPlace(base, {});
  CHECK(placed(places, {{4, 3}}));
  // A copy of the same start is the same motion, one made anew is not.
  const Base same = base;
  CHECK(view.toPlace(same, {}).has_value());
  CHECK(!view.toPlace(assembly(), {}).has_value());
  // Another list was shown.
  view.forget();
  CHECK(!view.toPlace(base, {}).has_value());
}

} // namespace

int posedBodiesTests() {
  failures = 0;
  placeTests();
  frameTests();
  return failures;
}
MITCAD_UNIT_TEST(posedBodiesTests);
