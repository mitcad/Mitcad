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
#include <utility>

#include <QDebug>
#include <QString>

#include "framework/Json.hpp"
#include "framework/ModelBusyDrop.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {

// Runs `step`. Returns empty when it ran; else the error a model command
// threw out of it, logged with `what` (the step, in English) and returned
// as a person reads it (errorText). A ModelBusy drops the step, as the input
// guard drops the input of every other access while a job computes: logged,
// nothing said, empty returned, so what the step sets on its way tells the
// caller that it did not run to its end, as for a cancelled open. It is
// caught here because on macOS it does not reach Application::notify
// (ModelBusyDrop.hpp, mitcad#6763).
template <typename Step>
QString runOpenStep(const QString& what, Step&& step) {
  try {
    dropWhenModelBusy(what, std::forward<Step>(step));
    return {};
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Open: %1 stopped by an error: %2")
                                .arg(what, logname::text(modelText(error)));
    return errorText(error);
  }
}

} // namespace mitcad
