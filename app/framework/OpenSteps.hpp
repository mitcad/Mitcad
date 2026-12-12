// SPDX-License-Identifier: MIT
#pragma once

// The steps of opening a design (File › Open…, its shortcut, the Recent
// designs, a file handed to MitCad) run model commands on the UI thread
// around the open's own job: a new window's untitled design, the old
// design's Save, the window shown, the open design shown again. A model
// error out of one of them (mitcad#4335: the memory guard of model
// commands refused a command because the system had no memory left) stops
// the open and is said, instead of ending MitCad.

#include <exception>

#include <QDebug>
#include <QString>

#include "framework/Json.hpp"
#include "framework/ModelBusy.hpp"

namespace mitcad {

// Runs `step`. Returns empty when it ran; else the error a model command
// threw out of it, logged with `what` (the step, in English) and returned
// as a person reads it (errorText). ModelBusy is not caught: the input
// guard (Application::notify) drops the input as for every other access
// while a job computes.
template <typename Step>
QString runOpenStep(const QString& what, Step&& step) {
  try {
    step();
    return {};
  } catch (const ModelBusy&) {
    throw;
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Open: %1 stopped by an error: %2").arg(what, modelText(error));
    return errorText(error);
  }
}

} // namespace mitcad
