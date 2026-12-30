// SPDX-License-Identifier: MIT
// The lines of a tab's name in the room it has: one, or two broken at the
// space that leaves them the most alike. A line still too long is the
// caller's to cut, with the whole name in the tab's tooltip.
#pragma once

#include <algorithm>
#include <functional>

#include <QString>
#include <QStringList>

namespace mitcad {

// `advance`: a text's width; `room`: the width a line may have.
inline QStringList tabCaptionLines(const QString& name, const std::function<int(const QString&)>& advance, int room) {
  if (advance(name) <= room) {
    return {name};
  }
  QStringList best{name};
  int least = advance(name);
  for (qsizetype at = name.indexOf(QLatin1Char(' ')); at > 0; at = name.indexOf(QLatin1Char(' '), at + 1)) {
    const QStringList lines{name.left(at), name.mid(at + 1)};
    const int widest = std::max(advance(lines.front()), advance(lines.back()));
    if (widest < least) {
      least = widest;
      best = lines;
    }
  }
  return best;
}

} // namespace mitcad
