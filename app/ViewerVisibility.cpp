// SPDX-License-Identifier: MIT
#include "DocumentFrame.hpp"
#include "MainWindow.hpp"
#include "WindowManager.hpp"
#include "browser/BrowserController.hpp"
#include "framework/Dialogs.hpp"
#include "platform/MacChrome.hpp"
#include "mcp/LogNames.hpp"
#ifdef MITCAD_MACOS_NATIVE_UI
#include "platform/NativeMacWindow.hpp"
#endif

#include <QDebug>
#include <QtLogging>

namespace mitcad {
void MainWindow::setDocumentVisible(bool visible) {
  // Shown again (its tab chosen, mitcad#2471): the datums' pick places are
  // logged anew once the view rests, also where they stayed, since the
  // last ones logged may be another design's.
  const bool shownAgain = visible && m_viewer && !m_viewer->documentVisible();
  if (shownAgain) m_loggedDatumPlaces.clear();
  if (m_viewer) m_viewer->setDocumentVisible(visible);
  // Its floating docks go and come with its tab (mitcad#3634).
  setPagePanelsShown(visible);
  // And its modeless windows (mitcad#6691), in every layout. A window of
  // the system's own tabs is told hidden also while another window covers
  // it: its design is still the one shown there.
  const bool covered = !visible && DocumentFrame::containing(this) == nullptr && mac::documentWindowTabSelected(this);
  if (!covered) setPageWindowsShown(visible);
  // A design lent to Edit in Place (mitcad#3411): its notice with the
  // Show action each time its tab is chosen, also after the action or
  // another message took it from the band.
  if (shownAgain && m_inPlaceBorrower) showLentNotice();
}
void MainWindow::setPageWindowsShown(bool shown) {
  if (shown == m_pageWindowsShown) return;
  m_pageWindowsShown = shown;
  if (!shown) {
    const bool parameters = m_controller != nullptr && m_controller->parametersOpen();
    const QStringList hidden = m_designWindows.hide(this);
    if (m_controller != nullptr) m_controller->setWindowsHidden(true);
    if (!hidden.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Windows hidden with their design: %1 (%2)")
                               .arg(hidden.join(QStringLiteral(", ")), logname::design(designCueName()));
    }
    // The design that takes its place shows its own parameters there.
    if (parameters && m_windowManager != nullptr) m_windowManager->parametersLeft(this);
    return;
  }
  const QStringList back = m_designWindows.show([](QWidget* window) { showDialog(window); });
  if (m_controller != nullptr) m_controller->setWindowsHidden(false);
  if (!back.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Windows shown with their design: %1 (%2)")
                             .arg(back.join(QStringLiteral(", ")), logname::design(designCueName()));
  }
}
void MainWindow::showParametersInPlace() {
  // Its own came back with its tab; a read-only design has no Edit
  // Parameters.
  if (!m_pageWindowsShown || m_controller == nullptr || m_controller->parametersOpen() || !hasDesign() ||
      windowReadOnly()) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Parameters window for the shown design: %1")
                           .arg(logname::design(designCueName()));
  openParameterTable(false);
}
void MainWindow::minimizeDocumentWindow() {
#ifdef MITCAD_MAC_UI
  mac::minimizeDocumentWindow(window());
#else
  window()->showMinimized();
#endif
  qInfo().noquote() << "Document window minimized";
}
bool MainWindow::closeDocumentWindow() {
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeWindow) return m_nativeWindow->close();
#endif
  return close();
}
} // namespace mitcad
