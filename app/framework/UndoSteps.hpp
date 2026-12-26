// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QJsonObject>
#include <QString>

namespace mitcad {

// The undo steps an action has made since it began (mitcad#6469): made at
// its start, it knows how many there are, takes them back when the action
// fails or is cancelled, and joins them into one step when it succeeds.
//
//   const UndoSteps steps = undoSteps();       // the depth now
//   if (!runCommand(first) || !runCommand(second)) {
//     takeBack(steps);                         // nothing of it is left
//     return false;
//   }
//   steps.merge(tr("Insert %1").arg(name));    // one step for both
//
// What is taken back was never made for the user: the steps are dropped,
// not kept for Redo (`undo` with `keep_redo: false`). An action whose
// taken-back steps Redo is to bring back (Cancel Sketch) runs its own plain
// `undo` and says why.
class UndoSteps {
public:
  // Runs a model command; false when the model refuses it or the user
  // cancels its computation. What it throws leaves rollBack and merge.
  using Run = std::function<bool(const QJsonObject& command)>;
  // The model's undo depth now (the `document` query's `undo_depth`), 0 or
  // less when it cannot be read.
  using Depth = std::function<int()>;
  // Whether the last command that failed was cancelled by the user.
  using Cancelled = std::function<bool()>;

  // The steps made from now on: the depth is read here.
  UndoSteps(Run run, Depth depth, Cancelled cancelled = {});
  // The steps made since the depth was `start`; none when it is negative
  // (a depth that could not be read).
  UndoSteps(int start, Run run, Depth depth, Cancelled cancelled = {});

  int start() const { return m_start; }
  // How many there are now.
  int steps() const;
  // Takes them back, the newest first, and returns how many went. The depth
  // is read once. A step the model refuses to undo ends it, the older ones
  // left; one whose computation the user cancelled is tried again a few
  // times, so that nothing half made stays.
  int rollBack() const;
  // Joins them into one step named `label` when there are several; a single
  // one is renamed so when `nameSingle` is set. True when it ran.
  bool merge(const QString& label, bool nameSingle = false) const;

  // The command that takes the last step back and drops it.
  static QJsonObject dropCommand();

private:
  int m_start = -1;
  Run m_run;
  Depth m_depth;
  Cancelled m_cancelled;
};

} // namespace mitcad
