// SPDX-License-Identifier: MIT
#include "view/SelectionMemory.hpp"

#include <QDebug>
#include <QElapsedTimer>
#include <QString>

#include "mitcad_bridge/lib.h"

namespace mitcad {

void giveBackSelectionMemory() {
  QElapsedTimer clock;
  clock.start();
  const SelectionMemory memory = give_back_selection_memory();
  if (memory.given) {
    qDebug().noquote() << QStringLiteral("Memory after a large selection: %1 MB, %2 MB with the free memory given "
                                         "back (%3 ms)")
                              .arg(static_cast<qulonglong>(memory.before_mib))
                              .arg(static_cast<qulonglong>(memory.after_mib))
                              .arg(clock.elapsed());
  }
}

} // namespace mitcad
