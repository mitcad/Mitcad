// SPDX-License-Identifier: MIT
#pragma once

// A process by its id and its start time (mitcad#1162), so that an id the
// system gave to another process later is not taken for it: the slicer
// processes Send to Slicer started (SlicerProcesses.hpp) and the MitCad
// that holds a design (DesignOwner.hpp, mitcad#5170). Qt Core only, so
// that mitcad-cli asks it too before it replaces a design (mitcad#5703).

#include <QtGlobal>

#ifdef Q_OS_LINUX
#include <QByteArray>
#include <QList>
#endif

namespace mitcad {

struct SlicerProcess {
  qint64 pid = 0;
  qint64 started = 0; // the system's start time; 0: not running

  bool isValid() const { return pid > 0 && started != 0; }
};

// The process `pid` as it runs now (started 0 when it does not).
SlicerProcess slicerProcess(qint64 pid);

#ifdef Q_OS_LINUX
// The fields of /proc/<pid>/stat after the command's ")": [0] the state,
// [1] the parent, [19] the start time; empty when there is no such
// process.
QList<QByteArray> processStat(qint64 pid);
#endif

} // namespace mitcad
