// SPDX-License-Identifier: MIT
#pragma once

#include <QString>
#include <QtGlobal>

namespace mitcad {

// The pick place searches of the UI tests' driver step in progress
// (mitcad#5766). Each OcctViewer::pickPoints() search adds what it cost
// (with MITCAD_LOG_PICKS the command inputs' and the idle selection's pick
// places, the refused places, a Create Sketch face list and the driver's
// own pick steps); the test driver takes the record when a step ends and
// adds it to the step's slow line (TestDriver::endStep, mitcad#5740), so
// that the check's table of the UI tests' slow steps
// (check-logs/ui-slow-steps.tsv) says for every UI test how much of a slow
// step the searches took, whether they searched every item shown or only
// those a test asked for (MITCAD_LOG_PICKS_ONLY, mitcad#5736), and the
// costliest one's counts. A click outside the UI tests makes no search.
//
// The UI thread's only, like the searches; nothing but a count, a sum and
// the costliest search's text is kept, so a run without a driver, which
// never takes the record, holds no more.
class PickSearchNotes {
public:
  // One search: its milliseconds and what it cost, in words.
  static void add(qint64 milliseconds, const QString& cost);
  // The searches added since the last take(), as a note to append to a
  // step's text (note()); empty when there were none. The record starts
  // again.
  static QString take();
  // The note for `count` searches of `totalMs` in all, the costliest of
  // `costliestMs` with its words: " (pick place searches: 3, 2410 ms in
  // all; the costliest, 1500 ms: <cost>)"; empty for no search.
  static QString note(int count, qint64 totalMs, qint64 costliestMs, const QString& costliest);
  // What a search's view picks were made of (mitcad#5772), to follow its
  // "<n> view picks in <ms> ms": " (the selector's picks <ms> ms, <n> edge
  // sight tests in <ms> ms)", with ", <n> pixels from the first search"
  // when refusedPickPoints()'s second search tried that many pixels again
  // without picking.
  static QString viewPicks(qint64 selectorMs, int sightTests, qint64 sightMs, int sharedPicks);
};

} // namespace mitcad
