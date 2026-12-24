// SPDX-License-Identifier: MIT
// Why the GPU stopped while a study was solved (mitcad#3882), for the log.
// The status line's message says what a person can do (turn the GPU off in
// Preferences); the device's own error is written here beside it. The
// solver writes it on standard error too, which an app without a console
// (Windows) does not have.
#pragma once

#include <QString>
#include <QtLogging>

#include "mitcad_bridge/lib.h"

namespace mitcad::simulate {

// Logs why the GPU stopped, when it did since the last call. Called after a
// study's solve, a range's or an export's ended with an error.
inline void logGpuFault(const QString& study) {
  const rust::String fault = take_gpu_fault();
  if (!fault.empty()) {
    qWarning().noquote() << QStringLiteral("Simulation GPU stopped in %1: %2")
                                .arg(study, QString::fromUtf8(fault.data(), static_cast<qsizetype>(fault.size())));
  }
}

} // namespace mitcad::simulate
