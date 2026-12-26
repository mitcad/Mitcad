// SPDX-License-Identifier: MIT
#pragma once

// A step that the event loop starts (a timer, a queued call) and that may
// find the model computing. Application::notify drops the ModelBusy of such
// a step (mitcad#1360), but only where an exception can pass through Qt's
// frames between the step and notify(): not on macOS, whose Qt is built
// without exception support, so that the throw finds no handler and ends
// MitCad (mitcad#1382, and an open's in mitcad#6763). A step run through
// dropWhenModelBusy() is dropped in MitCad's own frame, the same way on
// every platform.

#include <utility>

#include <QDebug>
#include <QString>

#include "ModelBusy.hpp"

namespace mitcad {

// Runs `step`; false when a ModelBusy out of it dropped it, logged as
// Application::notify logs a dropped event ("Input dropped while the model
// computes: <what>"). Other exceptions pass.
template <typename Step>
bool dropWhenModelBusy(const QString& what, Step&& step) {
  try {
    std::forward<Step>(step)();
    return true;
  } catch (const ModelBusy&) {
    qWarning().noquote() << QStringLiteral("Input dropped while the model computes: %1").arg(what);
    return false;
  }
}

} // namespace mitcad
