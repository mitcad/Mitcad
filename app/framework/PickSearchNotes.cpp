// SPDX-License-Identifier: MIT
#include "framework/PickSearchNotes.hpp"

namespace mitcad {

namespace {

// The searches since the last take() (the UI thread's).
struct Record {
  int count = 0;
  qint64 totalMs = 0;
  qint64 costliestMs = -1;
  QString costliest;
};

Record& record() {
  static Record searches;
  return searches;
}

} // namespace

void PickSearchNotes::add(qint64 milliseconds, const QString& cost) {
  Record& searches = record();
  ++searches.count;
  searches.totalMs += milliseconds;
  if (milliseconds > searches.costliestMs) {
    searches.costliestMs = milliseconds;
    searches.costliest = cost;
  }
}

QString PickSearchNotes::take() {
  Record& searches = record();
  const QString text = note(searches.count, searches.totalMs, searches.costliestMs, searches.costliest);
  searches = Record();
  return text;
}

QString PickSearchNotes::note(int count, qint64 totalMs, qint64 costliestMs, const QString& costliest) {
  if (count <= 0) {
    return QString();
  }
  return QStringLiteral(" (pick place searches: %1, %2 ms in all; the costliest, %3 ms: %4)")
      .arg(count)
      .arg(totalMs)
      .arg(costliestMs)
      .arg(costliest);
}

QString PickSearchNotes::viewPicks(const ViewPicks& picks) {
  QString text = QStringLiteral(" (the selector's picks %1 ms, of them %2 search trees built in %3 ms and the order "
                                "of the items %4 ms, up to %5 items under a pixel, %6 edge sight tests in %7 ms")
                     .arg(picks.selectorMs)
                     .arg(picks.trees)
                     .arg(picks.treesMs)
                     .arg(picks.orderingMs)
                     .arg(picks.mostUnderPixel)
                     .arg(picks.sightTests)
                     .arg(picks.sightMs);
  if (picks.sharedPicks > 0) {
    text += QStringLiteral(", %1 pixels from the first search").arg(picks.sharedPicks);
  }
  return text + QLatin1Char(')');
}

} // namespace mitcad
