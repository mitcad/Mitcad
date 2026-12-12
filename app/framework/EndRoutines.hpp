// SPDX-License-Identifier: MIT
// What runs once the run's window is gone (mitcad#4344): a staged restart
// (framework/Restart.hpp) or update (update/UpdateInstaller.hpp) starts
// from QCoreApplication's destructor, after its windows are destroyed, as
// a routine of qAddPostRoutine. A run that keeps its document windows
// (keptDocumentWindows, framework/DisplayPlatform.hpp) ends before that
// destructor (endWithKeptDocumentWindows, framework/DisplayPlatform.hpp) and
// runs the same routines itself. Header only, plain Qt Core.
#pragma once

#include <QCoreApplication>

#include <vector>

namespace mitcad {

using EndRoutine = void (*)();

inline std::vector<EndRoutine>& endRoutineList() {
  static std::vector<EndRoutine> routines;
  return routines;
}

// Registers `routine` with qAddPostRoutine and keeps it for
// runEndRoutinesNow().
inline void addEndRoutine(EndRoutine routine) {
  qAddPostRoutine(routine);
  endRoutineList().push_back(routine);
}

// Runs the registered routines now, the last registered first (as
// QCoreApplication's destructor would), each taken out of Qt's list so that
// none runs twice.
inline void runEndRoutinesNow() {
  std::vector<EndRoutine> routines;
  routines.swap(endRoutineList());
  for (auto routine = routines.rbegin(); routine != routines.rend(); ++routine) {
    qRemovePostRoutine(*routine);
    (*routine)();
  }
}

} // namespace mitcad
