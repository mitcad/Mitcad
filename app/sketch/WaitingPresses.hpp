// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QString>

#include "../framework/InputTurn.hpp"

class QEvent;
class QObject;

namespace mitcad {

class SketchHost;
class SketchView;

namespace sketch {

// The left button's presses in a sketch while a job holds the model
// (mitcad#6114): a constraint tool's pick that came in the wait of the job
// its hover had started (Horizontal/Vertical asks the model which direction
// it would add) read the document beside the worker. The sketch controllers
// ask here before a press, its moves and its release reach a tool: they
// wait for the job's end and are then taken once each, in their order,
// where the view (the 3D view, or a drawing sheet's, mitcad#5845) shows
// what it showed at the press.
class WaitingPresses {
public:
  using Take = std::function<void(QEvent*)>;

  // Whether `event` of the view waits; `take` gets a copy of it later.
  // Other events, and all while nothing holds the model or waits, do not.
  bool keep(SketchHost& host, QObject* context, const SketchView& viewer, const QEvent& event, Take take);
  // The presses that wait are not taken any more: `why` for the log.
  void drop(const QString& why);

private:
  InputTurn m_turn;
};

} // namespace sketch
} // namespace mitcad
