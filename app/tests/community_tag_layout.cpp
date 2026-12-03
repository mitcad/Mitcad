// SPDX-License-Identifier: MIT
// A Community card's tag pills (mitcad#2484, files/CommunityTagLayout.hpp):
// every tag shown while there is room, in lines within the card's height;
// otherwise the last ones shown give room to a "+N" pill, so that no tag is
// dropped without a word (the single-board computer case's third tag on a
// 1024 px window was neither shown nor counted).
#include "UnitTests.hpp"
#include "files/CommunityTagLayout.hpp"

#include <cstdio>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "community_tag_layout.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::community::layoutTags;
using mitcad::community::TagLayout;
using mitcad::community::TagSlot;

bool same(const TagSlot& slot, int line, int x, int width) {
  return slot.line == line && slot.x == x && slot.width == width;
}

// "+1" to "+9" are 30 wide, "+10" and more 38.
int moreWidth(int hidden) { return hidden < 10 ? 30 : 38; }

void allFit() {
  const TagLayout layout = layoutTags({40, 50}, 100, 1, 4, moreWidth);
  CHECK(layout.shown.size() == 2);
  CHECK(same(layout.shown.at(0), 0, 0, 40));
  CHECK(same(layout.shown.at(1), 0, 44, 50));
  CHECK(layout.hidden == 0);
  CHECK(layout.more.width == 0);
  // No tags: nothing, nothing hidden.
  const TagLayout none = layoutTags({}, 100, 1, 4, moreWidth);
  CHECK(none.shown.empty() && none.hidden == 0 && none.more.width == 0);
}

// The failure of mitcad#2484: case, electronics and printable on one line
// with room for two. The third is not dropped: "+N" takes the second's
// place, and says two more.
void moreOnOneLine() {
  const TagLayout layout = layoutTags({42, 76, 66}, 146, 1, 4, moreWidth);
  CHECK(layout.shown.size() == 1);
  CHECK(same(layout.shown.at(0), 0, 0, 42));
  CHECK(layout.hidden == 2);
  CHECK(same(layout.more, 0, 46, 30));
  // A little wider: both stay, "+1" after them.
  const TagLayout wider = layoutTags({42, 76, 66}, 160, 1, 4, moreWidth);
  CHECK(wider.shown.size() == 2);
  CHECK(wider.hidden == 1);
  CHECK(same(wider.more, 0, 126, 30));
  // Wide enough for the three: no "+N".
  const TagLayout wide = layoutTags({42, 76, 66}, 192, 1, 4, moreWidth);
  CHECK(wide.shown.size() == 3 && wide.hidden == 0 && wide.more.width == 0);
}

// A second line within the card's height takes what the first did not.
void wraps() {
  const TagLayout layout = layoutTags({42, 76, 66}, 146, 2, 4, moreWidth);
  CHECK(layout.shown.size() == 3);
  CHECK(same(layout.shown.at(2), 1, 0, 66));
  CHECK(layout.hidden == 0);
  CHECK(layout.more.width == 0);
  // Five on two lines of two: the fourth gives room to "+2".
  const TagLayout five = layoutTags({60, 60, 60, 60, 60}, 130, 2, 4, moreWidth);
  CHECK(five.shown.size() == 3);
  CHECK(same(five.shown.at(2), 1, 0, 60));
  CHECK(five.hidden == 2);
  CHECK(same(five.more, 1, 64, 30));
  // "+N" on a line of its own when the next tag is wider than a line.
  const TagLayout own = layoutTags({100, 200}, 120, 2, 4, moreWidth);
  CHECK(own.shown.size() == 1);
  CHECK(own.hidden == 1);
  CHECK(same(own.more, 1, 0, 30));
}

// The pill's width follows the count: "+10" is wider than "+9".
void countWidth() {
  const std::vector<int> widths(12, 20);
  // Two lines of 100: four tags a line (20 + 4 each).
  const TagLayout layout = layoutTags(widths, 100, 2, 4, moreWidth);
  // Eight fit; "+4" (30) fits neither after the eighth (96) nor after the
  // seventh (72 + 30 > 100): six shown, "+6" after the sixth.
  CHECK(layout.shown.size() == 6);
  CHECK(layout.hidden == 6);
  CHECK(same(layout.more, 1, 48, 30));
  // Ten hidden of eleven would be "+10" (38), which does not fit after the
  // first (64 + 38 > 100): the first gives room, "+11" alone.
  const std::vector<int> many(11, 60);
  const TagLayout tens = layoutTags(many, 100, 1, 4, moreWidth);
  CHECK(tens.shown.empty());
  CHECK(tens.hidden == 11);
  CHECK(same(tens.more, 0, 0, 38));
}

// No room at all: nothing shown, everything counted as hidden.
void noRoom() {
  const TagLayout narrow = layoutTags({42}, 20, 1, 4, moreWidth);
  CHECK(narrow.shown.empty());
  CHECK(narrow.hidden == 1);
  CHECK(narrow.more.width == 0);
  const TagLayout noLines = layoutTags({42, 50}, 200, 0, 4, moreWidth);
  CHECK(noLines.shown.empty());
  CHECK(noLines.hidden == 2);
  CHECK(noLines.more.width == 0);
  // Only "+N" fits: it says all of them.
  const TagLayout onlyMore = layoutTags({42, 50}, 35, 1, 4, moreWidth);
  CHECK(onlyMore.shown.empty());
  CHECK(onlyMore.hidden == 2);
  CHECK(same(onlyMore.more, 0, 0, 30));
}

} // namespace

int communityTagLayoutTests() {
  allFit();
  moreOnOneLine();
  wraps();
  countWidth();
  noRoom();
  return failures;
}
MITCAD_UNIT_TEST(communityTagLayoutTests);
