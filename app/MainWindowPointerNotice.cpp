// SPDX-License-Identifier: MIT
// Warnings at the pointer (mitcad#4510, GitHub mitcad/Mitcad#1576;
// framework/PointerNotice.hpp, docs/ui-conventions.md "Warnings at the
// pointer"): with Preferences › Display › Warnings at cursor on, a warning
// the window posts, or an action the edit guard refuses (Rename from the
// Browser or the Timeline while a sketch or a command is open), also shows
// beside the pointer that asked for it for the time the preference sets.
// The history keeps it once, as always; a warning shown there leaves the
// band its stub, an error stays in full in the band (its usual
// presentation) and the Docked status line keeps either. Show Warning
// History, in the 3D view's, the Browser's and the Timeline's context menus
// while the preference is on, opens the warnings and refusals of the
// session at the right click.
#include "MainWindow.hpp"

#include <QAction>
#include <QMenu>
#include <QTimer>
#include <QtLogging>

#include "OcctViewer.hpp"
#include "framework/Icons.hpp"
#include "framework/MessageBand.hpp"
#include "framework/PointerNotice.hpp"
#include "mcp/LogNames.hpp"
#include "print/ImportDetailsDialog.hpp"
#include "browser/BrowserController.hpp"

namespace mitcad {

bool MainWindow::isActionRefusal(const QString& given, NoticeLevel level) const {
  if (level != NoticeLevel::Error || given.isEmpty()) {
    return false;
  }
  if (given == changeBlockedReason()) {
    return true;
  }
  const QString readOnly = readOnlyReason();
  return !readOnly.isEmpty() && given == readOnly;
}

void MainWindow::presentAtPointer(const QString& message, NoticeLevel level, bool refusal) {
  if (message.isEmpty() || (level != NoticeLevel::Warning && !refusal)) {
    return;
  }
  const PointerWarnings warnings = savedPointerWarnings();
  if (!warnings.on || !isVisible()) {
    return;
  }
  // Anywhere in the window this design is shown in (a tab of a document
  // frame), its floating panels and its detached Timeline included.
  const std::optional<PointerOrigin> origin = pointerOrigin(window());
  if (!origin) {
    // Nothing points at where it came from: the band and the status line
    // show it as always.
    qDebug().noquote() << QStringLiteral("Pointer notice: none (no origin) %1 %2")
                              .arg(noticeLevelName(level), logname::text(message));
    return;
  }
  if (m_pointerNotice == nullptr) {
    m_pointerNotice = new PointerNotice(this);
  }
  if (!m_pointerNotice->present(message, level, *origin, warnings)) {
    return;
  }
  // A warning's transient place is the pointer now: the band keeps its
  // stub. An error keeps its persistent presentation in the band.
  if (level == NoticeLevel::Warning && m_messages != nullptr) {
    m_messages->shownAtPointer(message);
  }
}

bool MainWindow::warningHistoryOffered() const { return savedPointerWarnings().on; }

void MainWindow::openWarningHistory(const QPoint& global, QWidget* invoker) {
  if (m_messages == nullptr) {
    return;
  }
  if (m_warningHistory == nullptr) {
    m_warningHistory = new MessageHistory(*m_messages, this, MessageHistory::Scope::Warnings);
    // A row does what the history's row does: a feature's selects it, one
    // with details shows them.
    connect(m_warningHistory, &MessageHistory::featureChosen, this, [this](const QString& uid) {
      if (m_controller == nullptr || !m_controller->selectFeature(uid)) {
        showStatus(tr("That feature is no longer in the design."), NoticeLevel::Information);
      }
    });
    connect(m_warningHistory, &MessageHistory::detailsChosen, this, [this](const MessageDetails& details) {
      QTimer::singleShot(0, this, [this, details] { ImportDetailsDialog::showDetails(details, this); });
    });
  }
  if (m_messageHistory != nullptr) {
    m_messageHistory->dismiss();
  }
  // On the display of the click, else of what was clicked when it is one
  // of this window's own (a floating panel, a detached Timeline).
  QWidget* host = invoker != nullptr && belongsToWindow(invoker, window()) ? invoker : this;
  qDebug().noquote() << QStringLiteral("Warning history opened at %1,%2").arg(global.x()).arg(global.y());
  m_warningHistory->openNear(global, host);
}

void MainWindow::addWarningHistoryEntry(QMenu& menu, QStringList& entries, const QPoint& global) {
  if (!warningHistoryOffered()) {
    return;
  }
  menu.addSeparator();
  auto* action = new QAction(themeIcon(QStringLiteral("version-history")), tr("Show Warning History"), &menu);
  connect(action, &QAction::triggered, &menu, [this, global] { openWarningHistory(global, m_viewer); });
  menu.addAction(action);
  entries << action->text();
}

} // namespace mitcad
