// SPDX-License-Identifier: MIT
// The tags' pills of a Community card (mitcad#2386, mitcad#2484): as many
// as the card's room holds, in their order, in lines that wrap within the
// card's height; the ones that do not fit are never dropped silently: a
// "+N" pill after the last one shown says how many more there are (a click
// on it opens the item's details, where every tag is a button). Plain C++:
// the widths are measured by the caller.
#pragma once

#include <functional>
#include <vector>

namespace mitcad::community {

// A pill's place: its line (0 is the first) and its left edge and width
// within the line.
struct TagSlot {
  int line = 0;
  int x = 0;
  int width = 0;
};

// The tags laid out: the first shown.size() tags, in their order, then the
// hidden rest (hidden of them) behind the "+N" pill at more, when there is
// room for it (more.width is 0 when there is none).
struct TagLayout {
  std::vector<TagSlot> shown;
  int hidden = 0;
  TagSlot more;
};

// Lays out the pills of widths (each tag's pill, its padding included) in
// at most lines lines of lineWidth, gap apart. moreWidth(n) is the width of
// the pill "+n". The first tags keep their place; when some do not fit,
// the last ones shown give room to the "+N" pill until it fits.
TagLayout layoutTags(const std::vector<int>& widths, int lineWidth, int lines, int gap,
                     const std::function<int(int hidden)>& moreWidth);

} // namespace mitcad::community
