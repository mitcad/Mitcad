// SPDX-License-Identifier: MIT
// Individual Opacity… in a component's Browser menu (mitcad#8085, GitHub
// mitcad/Mitcad#2128; app/command-notes/inactive-opacity.md): the view keeps
// each component's own opacity (OcctViewer::setIndividualOpacity) while the
// design is open. The view alone changes: the model is not asked, so this
// works while it computes, and nothing goes into Undo or the file.
#include "MainWindow.hpp"

#include <QtLogging>

#include "OcctViewer.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {

int MainWindow::globalOpacity() const { return m_viewer->inactiveOpacity().global(); }

std::optional<int> MainWindow::individualOpacity(const QString& component) const {
  return m_viewer->inactiveOpacity().individual(component);
}

void MainWindow::setIndividualOpacity(const QString& component, std::optional<int> percent) {
  qDebug().noquote() << QStringLiteral("Individual opacity of %1: %2")
                            .arg(logname::text(m_snapshot.componentName(component)),
                                 percent ? QStringLiteral("%1%").arg(*percent) : QStringLiteral("global"));
  m_viewer->setIndividualOpacity(component, percent);
}

} // namespace mitcad
