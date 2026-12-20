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

} // namespace mitcad
