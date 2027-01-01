// SPDX-License-Identifier: MIT
#include "DocumentFrame.hpp"
#include "MainWindow.hpp"
#include "WindowManager.hpp"
#include "browser/BrowserController.hpp"
#include "framework/Dialogs.hpp"
#include "framework/EndingStep.hpp"
#include "platform/MacChrome.hpp"
#include "mcp/LogNames.hpp"
#ifdef MITCAD_MACOS_NATIVE_UI
#include "platform/NativeMacWindow.hpp"
#endif

#include <QApplication>
#include <QDebug>
#include <QPointer>
#include <QtLogging>

#include <functional>

namespace mitcad {
void MainWindow::setDocumentVisible(bool visible) {
  // Each part also when one before it failed (mitcad#8175): a design's tab is
  // chosen whole, its view with its panels and windows.
  const auto step = [visible](const char* what, const auto& run) {
    endingStep(QStringLiteral("a design %1, %2")
                   .arg(visible ? QStringLiteral("shown") : QStringLiteral("hidden"), QLatin1String(what)),
               run);
  };
  // Shown again (its tab chosen, mitcad#2471): the datums' pick places are
  // logged anew once the view rests, also where they stayed, since the
  // last ones logged may be another design's.
  const bool shownAgain = visible && m_viewer && !m_viewer->documentVisible();
  if (shownAgain) m_loggedDatumPlaces.clear();
  step("its view", [this, visible] {
    if (m_viewer) m_viewer->setDocumentVisible(visible);
  });
  // Its floating docks go and come with its tab (mitcad#3634).
  step("its panels", [this, visible] { setPagePanelsShown(visible); });
  // And its modeless windows (mitcad#6691), in every layout. A window of
  // the system's own tabs is told hidden also while another window covers
  // it: its design is still the one shown there.
  const bool covered = !visible && DocumentFrame::containing(this) == nullptr && mac::documentWindowTabSelected(this);
  if (!covered) step("its windows", [this, visible] { setPageWindowsShown(visible); });
  // A design lent to Edit in Place (mitcad#3411): its notice with the
  // Show action each time its tab is chosen, also after the action or
  // another message took it from the band.
  if (shownAgain && m_inPlaceBorrower) showLentNotice();
}
void MainWindow::setPageWindowsShown(bool shown) {
  if (shown == m_pageWindowsShown) return;
  m_pageWindowsShown = shown;
  ++m_pageWindowsTurn;
  if (!shown) {
    const bool parameters = m_controller != nullptr && m_controller->parametersOpen();
    hidePageWindows();
    if (m_controller != nullptr) m_controller->setWindowsHidden(true);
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
void MainWindow::hidePageWindows() {
  const QStringList hidden = m_designWindows.hide(this);
  if (!hidden.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Windows hidden with their design: %1 (%2)")
                             .arg(hidden.join(QStringLiteral(", ")), logname::design(designCueName()));
  }
}
void MainWindow::showForEdit() {
  if (m_pageWindowsShown || m_windowManager == nullptr) return;
  qInfo().noquote() << QStringLiteral("Design shown for its Parameters window: %1").arg(logname::design(designCueName()));
  if (DocumentFrame* frame = DocumentFrame::containing(this)) {
    // The tab alone: the frame is not activated, which would end the cell
    // edited next in the table.
    frame->activateDocument(this);
  } else {
    // The system's own window tabs show a tab only as the active window.
    const QPointer<QWidget> from = QApplication::activeWindow();
    m_windowManager->present(this);
    if (from) {
      from->raise();
      from->activateWindow();
    }
  }
  leaveStartPageForDesign(QStringLiteral("an edit in its Parameters window"));
}
std::function<void()> MainWindow::showForEditLater() {
  if (m_pageWindowsShown || m_windowManager == nullptr) return [] {};
  const QPointer<MainWindow> instead = m_windowManager->shownInPlaceOf(this);
  return [this, turn = m_pageWindowsTurn, instead] {
    // Another tab chosen since, this design's own or a third one's: it stays.
    if (turn == m_pageWindowsTurn && m_windowManager->shownInPlaceOf(this) == instead.data()) showForEdit();
  };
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
