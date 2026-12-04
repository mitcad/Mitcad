// SPDX-License-Identifier: MIT
// Set All to Transparent in the Browser's context menus (mitcad#3286,
// GitHub mitcad/Mitcad#901; app/COMMANDS.md "Set All to Transparent"): a
// checkbox on the root's row (the whole design), on a placed component's
// row (its bodies and the components nested in it, in that placement
// alone) and on a body's row (the other bodies directly under the same
// placed parent, the body itself left as it is). Checked, the group is
// drawn see-through as Transparent draws a body; unchecked, every body is
// drawn as its own Transparent setting has it again. The design's
// Transparent settings, appearances and visibility are never changed, a
// hidden body stays hidden, and nothing goes into Undo
// (framework/GroupSeeThrough.hpp).
#include "MainWindow.hpp"

#include <QtLogging>

namespace mitcad {

bool MainWindow::isGroupSeeThrough(const SeeThroughGroup& group) const { return m_seeThrough.isOn(group); }

void MainWindow::setGroupSeeThrough(const SeeThroughGroup& group, bool on) {
  if (modelBusy()) {
    // Drawn when the computation has ended, as the design is then.
    whenIdle(this, [this, group, on] { setGroupSeeThrough(group, on); });
    return;
  }
  if (!m_seeThrough.set(group, on)) {
    return;
  }
  showBodies();
  qDebug().noquote() << QStringLiteral("Set All to Transparent %1: %2")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"), group.text());
}

} // namespace mitcad
