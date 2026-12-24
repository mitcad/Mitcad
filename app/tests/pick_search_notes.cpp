// SPDX-License-Identifier: MIT
// The pick place searches noted on a UI test driver's step (mitcad#5766,
// framework/PickSearchNotes.hpp): no note without a search; the searches'
// count and milliseconds in all with the costliest one's words; each take
// starts the record again, so a step has only its own searches.
#include "UnitTests.hpp"
#include "framework/PickSearchNotes.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pick_search_notes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int pickSearchNotesTests() {
  using mitcad::PickSearchNotes;
  failures = 0;
  // Whatever an earlier test left: the record starts empty.
  PickSearchNotes::take();
  CHECK(PickSearchNotes::take().isEmpty());
  CHECK(PickSearchNotes::note(0, 0, 0, QStringLiteral("unused")).isEmpty());

  // Three searches: their sum, and the costliest one's words.
  PickSearchNotes::add(400, QStringLiteral("faces of all shown: 900 items"));
  PickSearchNotes::add(1500, QStringLiteral("faces, edges, vertices of all shown: 5200 items"));
  PickSearchNotes::add(510, QStringLiteral("faces of only those asked for: 40 wanted"));
  CHECK(PickSearchNotes::take() ==
        QStringLiteral(" (pick place searches: 3, 2410 ms in all; the costliest, 1500 ms: faces, edges, vertices "
                       "of all shown: 5200 items)"));
  // Taken: the next step has none of them.
  CHECK(PickSearchNotes::take().isEmpty());

  // A search of no milliseconds still counts and is the costliest of one.
  PickSearchNotes::add(0, QStringLiteral("faces of only those asked for: 2 wanted"));
  CHECK(PickSearchNotes::take() ==
        QStringLiteral(" (pick place searches: 1, 0 ms in all; the costliest, 0 ms: faces of only those asked for: "
                       "2 wanted)"));

  // Of two equally costly searches, the first is kept.
  PickSearchNotes::add(30, QStringLiteral("first"));
  PickSearchNotes::add(30, QStringLiteral("second"));
  CHECK(PickSearchNotes::take() ==
        QStringLiteral(" (pick place searches: 2, 60 ms in all; the costliest, 30 ms: first)"));

  // What the view picks were made of (mitcad#5772): the selector's own
  // picks, of them the search trees they built and the order of what they
  // found, the most items one of them found (mitcad#5877) and the edges'
  // sight tests; the pixels of refusedPickPoints()'s first search only when
  // there were any.
  PickSearchNotes::ViewPicks picks;
  picks.selectorMs = 40;
  picks.trees = 512;
  picks.treesMs = 21;
  picks.orderingMs = 7;
  picks.mostUnderPixel = 812;
  picks.sightTests = 300;
  picks.sightMs = 450;
  CHECK(PickSearchNotes::viewPicks(picks) ==
        QStringLiteral(" (the selector's picks 40 ms, of them 512 search trees built in 21 ms and the order of the "
                       "items 7 ms, up to 812 items under a pixel, 300 edge sight tests in 450 ms)"));
  picks = PickSearchNotes::ViewPicks();
  picks.selectorMs = 12;
  picks.mostUnderPixel = 3;
  picks.sharedPicks = 2363;
  CHECK(PickSearchNotes::viewPicks(picks) ==
        QStringLiteral(" (the selector's picks 12 ms, of them 0 search trees built in 0 ms and the order of the items "
                       "0 ms, up to 3 items under a pixel, 0 edge sight tests in 0 ms, 2363 pixels from the first "
                       "search)"));
  return failures;
}
MITCAD_UNIT_TEST(pickSearchNotesTests);
