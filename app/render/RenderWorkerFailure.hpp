// SPDX-License-Identifier: MIT
#pragma once

#include <QObject>
#include <QString>

namespace mitcad::render {

// An actual process crash takes precedence over an earlier recoverable
// command error. A protocol mismatch is different: the client itself
// killed that worker and should retain the reason it did so.
inline QString workerExitReason(const QString& error, int exitCode, bool crashed, bool incompatible) {
  const QString exit = crashed ? QObject::tr("the render process crashed (exit code %1)").arg(exitCode)
                               : QObject::tr("the render process ended (exit code %1)").arg(exitCode);
  if (!error.isEmpty() && (!crashed || incompatible)) {
    return QObject::tr("%1; %2").arg(error, exit);
  }
  return exit;
}

// Whether the rendered view starts again on the CPU after its worker ended
// on its own (mitcad#2686): when the worker was rendering on the automatic
// choice (`choice` "auto" or empty), it spoke this protocol (`greeted`: it
// started and was not of another version), and the view has not already
// started again on the CPU (`restarted`). A GPU that fails inside the
// renderer (its driver, or memory that cannot be allocated for it) can end
// the whole worker, not only its device; the automatic choice then never
// ends in "the renderer stopped" before the CPU has tried. An explicit
// choice, a worker that could not start and one of another version end
// the view with their reason as before.
inline bool restartsOnCpu(const QString& choice, bool greeted, bool incompatible, bool restarted) {
  const QString wanted = choice.trimmed();
  const bool automatic = wanted.isEmpty() || wanted.compare(QLatin1String("auto"), Qt::CaseInsensitive) == 0;
  return automatic && greeted && !incompatible && !restarted;
}

// The view's warning when it starts again on the CPU: the device the worker
// rendered on (its label, empty when it ended before it said) and why it
// ended, in the words of the CPU's other fallbacks ("Rendering on the CPU:
// ... failed (...)", RenderDevices.cpp).
inline QString cpuRestartMessage(const QString& device, const QString& reason) {
  const QString what = device.isEmpty() ? QObject::tr("the render device") : device;
  return QObject::tr("Rendering on the CPU: %1 stopped (%2)").arg(what, reason);
}

// The line the worker writes to its standard error when one of the
// renderer's threads failed (RenderThreadGuard.hpp, RenderWorker.cpp):
// "render-thread-failed <words> (<detail>)", the detail with the render
// device, the stage the renderer reached and the memory figures. Returns
// what follows the marker; empty for any other line.
inline QString threadFailureText(const QString& line) {
  const QLatin1String marker("render-thread-failed ");
  const QString text = line.trimmed();
  return text.startsWith(marker) ? text.mid(marker.size()).trimmed() : QString();
}

// The worker's last such failure in this run (threadFailureText), for the
// diagnostics of a report (ReportCenter): the reports of a GPU worker that
// stopped said nothing of its device, stage or memory (mitcad#2686). The
// application's main thread only.
inline QString& lastWorkerFailure() {
  static QString text;
  return text;
}

} // namespace mitcad::render
