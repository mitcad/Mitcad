// SPDX-License-Identifier: MIT
// Cycle Bodies (mitcad#3251, GitHub mitcad/Mitcad#900 and #903;
// app/COMMANDS.md "Cycle Bodies"): the shown body placements one at a time,
// in the Browser's order, each press of N the next one. The cycle keeps its
// place over pauses: a placement hidden, isolated out or deleted meanwhile is
// skipped, the current one too, and the press after the last placement ends
// the cycle. What a step does is a choice (Step): the focused placement
// highlighted alone, or drawn see-through, or every other shown placement
// see-through with the focused one opaque. The see-through looks are the
// view's for the cycle alone, keyed by body and occurrence path; the
// design's Transparent settings are never changed and nothing goes into
// Undo (MainWindow::displayBodies asks seeThrough).
//
// Plain Qt Core, read by the unit test body_cycle.
#pragma once

#include <QSet>
#include <QString>
#include <QVector>

namespace mitcad {

// A body where an occurrence places it: its uid and the occurrence's path by
// ids ("O1/O4"; empty in the root).
struct CyclePlace {
  QString body;
  QString occurrence;

  bool isValid() const { return !body.isEmpty(); }
  // "F2.b0" in the root, "F8.b0@O1/O2" in an occurrence (the view's keys).
  QString key() const { return occurrence.isEmpty() ? body : body + QLatin1Char('@') + occurrence; }
  bool operator==(const CyclePlace& other) const { return body == other.body && occurrence == other.occurrence; }
  bool operator!=(const CyclePlace& other) const { return !(*this == other); }
};

class BodyCycle {
public:
  // What a step does to the view's looks; Highlight by default.
  enum class Step { Highlight, FocusedSeeThrough, OthersSeeThrough };
  // The settings' word of a step ("highlight", "focused", "others") and
  // back; an unknown word is Highlight.
  static QString stepId(Step step);
  static Step stepOf(const QString& id);

  // What advance did.
  enum class Move {
    Started, // the first placement of a new cycle is focused
    Moved,   // the next placement is focused
    Ended,   // there was no next one: the cycle ended
    Empty,   // no cycle ran and nothing is shown: none started
  };

  bool isActive() const { return m_current.isValid(); }
  const CyclePlace& current() const { return m_current; }
  // The placements focused so far in this cycle, the current one with them.
  int visitedCount() const { return static_cast<int>(m_visited.size()); }

  // One press: `shown` is every placement the view shows now, in the
  // Browser's order. The next one is the first after the current one that
  // this cycle has not focused yet; when the current one is no longer
  // shown (hidden, isolated out or deleted meanwhile), the first one not
  // focused yet. None left ends the cycle.
  Move advance(const QVector<CyclePlace>& shown);
  // Ends the cycle (End Cycle, the design closed); false when none ran.
  bool end();

  Step step() const { return m_step; }
  void setStep(Step step) { m_step = step; }

  // Whether the view draws a shown placement see-through while the cycle
  // runs, given its own look (the body's or an ancestor's Transparent, a
  // Set All to Transparent group): Highlight and no cycle leave it as it
  // is; Focused See-Through draws the focused placement see-through;
  // Others See-Through draws the focused one opaque, even when its
  // transparency is inherited, and every other one see-through.
  bool seeThrough(const QString& body, const QString& occurrence, bool own) const;
  // Whether the step changes any look now (a redraw is due when it
  // changes).
  bool changesLooks() const { return isActive() && m_step != Step::Highlight; }

private:
  Step m_step = Step::Highlight;
  CyclePlace m_current;
  QSet<QString> m_visited; // keys of the placements focused in this cycle
};

} // namespace mitcad
