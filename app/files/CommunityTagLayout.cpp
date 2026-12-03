// SPDX-License-Identifier: MIT
#include "CommunityTagLayout.hpp"

namespace mitcad::community {

namespace {

// The "+N" pill's place after the tags shown, or false when it does not fit
// there nor on a line of its own below them.
bool placeMore(const std::vector<TagSlot>& shown, int wide, int lineWidth, int lines, int gap, TagSlot* more) {
  if (wide <= 0 || wide > lineWidth) {
    return false;
  }
  if (shown.empty()) {
    *more = TagSlot{0, 0, wide};
    return true;
  }
  const TagSlot& last = shown.back();
  const int x = last.x + last.width + gap;
  if (x + wide <= lineWidth) {
    *more = TagSlot{last.line, x, wide};
    return true;
  }
  if (last.line + 1 < lines) {
    *more = TagSlot{last.line + 1, 0, wide};
    return true;
  }
  return false;
}

} // namespace

TagLayout layoutTags(const std::vector<int>& widths, int lineWidth, int lines, int gap,
                     const std::function<int(int hidden)>& moreWidth) {
  TagLayout out;
  const int count = static_cast<int>(widths.size());
  if (lines <= 0 || lineWidth <= 0) {
    out.hidden = count;
    return out;
  }
  // The tags in their order while they fit, a line after another.
  int line = 0;
  int x = 0;
  for (const int width : widths) {
    if (x > 0 && x + width > lineWidth) {
      ++line;
      x = 0;
    }
    if (line >= lines || width > lineWidth) {
      break;
    }
    out.shown.push_back(TagSlot{line, x, width});
    x += width + gap;
  }
  out.hidden = count - static_cast<int>(out.shown.size());
  if (out.hidden == 0 || !moreWidth) {
    return out;
  }
  // The rest behind "+N": the last ones shown make room for it.
  std::vector<TagSlot> shown = out.shown;
  for (;;) {
    const int hidden = count - static_cast<int>(shown.size());
    TagSlot more;
    if (placeMore(shown, moreWidth(hidden), lineWidth, lines, gap, &more)) {
      out.shown = shown;
      out.hidden = hidden;
      out.more = more;
      return out;
    }
    if (shown.empty()) {
      // Not even "+N" alone fits: the tags that fit, nothing more.
      return out;
    }
    shown.pop_back();
  }
}

} // namespace mitcad::community
