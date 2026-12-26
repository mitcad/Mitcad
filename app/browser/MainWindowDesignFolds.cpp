// SPDX-License-Identifier: MIT
// The Browser's and the timeline's folds kept (mitcad#6572, GitHub
// mitcad/Mitcad#1918; app/COMMANDS.md of that name): a saved design's row
// and group folds as it leaves its window, given back as it opens
// (BrowserController::designOpened), and the Browser's and the History
// list's cards collapsed as the user left them.
#include "../MainWindow.hpp"

#include <QFileInfo>
#include <QLatin1String>
#include <QSettings>
#include <QtLogging>

#include <optional>

#include "../framework/GlassCard.hpp"
#include "BrowserController.hpp"
#include "DesignFolds.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

void MainWindow::rememberDesignFolds() {
  if (!designFoldsRemembered() || m_controller == nullptr || m_noDesign || m_filePath.isEmpty()) {
    return;
  }
  // None while the design's rows were never shown (an open that failed):
  // what is kept stays.
  const std::optional<DesignFolds> folds = m_controller->designFolds();
  if (!folds) {
    return;
  }
  QSettings settings;
  if (folds->isEmpty() && DesignFolds::load(settings, m_filePath).isEmpty()) {
    return; // as it opens by itself, and nothing to forget
  }
  folds->save(settings, m_filePath);
  qInfo().noquote() << QStringLiteral("Design folds kept: %1: %2 row(s), %3 group(s)")
                           .arg(logname::file(QFileInfo(m_filePath).fileName()))
                           .arg(folds->rows.size())
                           .arg(folds->groups.size());
}

void MainWindow::restoreCardCollapsed(GlassCard* card, const char* key, const QString& name) {
  if (designFoldsRemembered() && card->isCollapsible() && !card->isCollapsed() &&
      QSettings().value(QLatin1String(key), false).toBool()) {
    card->setCollapsed(true);
    qInfo().noquote() << QStringLiteral("%1 card: collapsed (remembered)").arg(name);
  }
}

void MainWindow::keepCardCollapsed(GlassCard* card, const char* key, const QString& name) {
  if (!designFoldsRemembered()) {
    return;
  }
  // The signal comes for the header's changes too, and as the timeline's
  // card opens to become the strip, which cannot be collapsed: neither is
  // a choice of the user's.
  connect(card, &GlassCard::collapsedChanged, this,
          [card, setting = QString(QLatin1String(key)), name, was = card->isCollapsed()](bool now) mutable {
            if (now == was) {
              return;
            }
            was = now;
            QSettings settings;
            if (!card->isCollapsible() || settings.value(setting, false).toBool() == now) {
              return;
            }
            settings.setValue(setting, now);
            qInfo().noquote() << QStringLiteral("%1 card: %2, remembered")
                                     .arg(name, now ? QStringLiteral("collapsed") : QStringLiteral("expanded"));
          });
}

} // namespace mitcad
