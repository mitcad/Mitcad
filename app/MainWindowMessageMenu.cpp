// SPDX-License-Identifier: MIT
// The Docked status line's message in the context menu of messages
// (mitcad#7827, framework/MessageMenu.hpp), as the Floating band has it.
#include "MainWindow.hpp"

#include <memory>

#include <QLabel>
#include <QPoint>
#include <QRegion>
#include <QString>
#include <QtLogging>

#include "framework/Diagnostics.hpp"
#include "framework/GlassCard.hpp"
#include "framework/MessageBand.hpp"
#include "framework/MessageMenu.hpp"
#include "framework/PlaceWatcher.hpp"

namespace mitcad {

void MainWindow::installStatusMessageMenu() {
  for (QLabel* label : {m_statusIcon, m_statusLabel}) {
    label->setContextMenuPolicy(Qt::CustomContextMenu);
    connect(label, &QWidget::customContextMenuRequested, this,
            [this, label](const QPoint& at) { showStatusMessageMenu(label->mapToGlobal(at)); });
  }
  // `Status message at x,y`: where it is, for the UI tests.
  const auto logged = std::make_shared<QString>();
  new PlaceWatcher(m_statusLabel, [this, logged] {
    if (!uiPlacesLogged() || !m_statusLabel->isVisible()) {
      return;
    }
    // Of the part in sight: a long message is wider than the window.
    const QPoint at = GlassCard::mapToHost(m_statusLabel, m_statusLabel->visibleRegion().boundingRect().center());
    const QString line = QStringLiteral("Status message at %1,%2").arg(at.x()).arg(at.y());
    if (line != *logged) {
      *logged = line;
      qDebug().noquote() << line;
    }
  });
}

void MainWindow::showStatusMessageMenu(const QPoint& global) {
  MessageMenu menu;
  menu.message.emplace();
  menu.message->text = m_statusLabel->text();
  menu.message->level = m_statusLevel;
  if (menu.message->text.isEmpty()) {
    return;
  }
  // Its entry, which has its count and its file; a line only the status bar
  // shows (a recompute's time) has none.
  if (m_messages != nullptr) {
    for (const MessageEntry& entry : m_messages->log().entries()) {
      if (entry.text == menu.message->text && entry.level == m_statusLevel) {
        menu.message = entry;
        break;
      }
    }
  }
  execMessageMenu(this, global, menu);
}

} // namespace mitcad
