// SPDX-License-Identifier: MIT
#include "SyncPreviewDialog.hpp"

#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QHeaderView>
#include <QJsonArray>
#include <QLabel>
#include <QPushButton>
#include <QStringList>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/PanelTree.hpp"
#include "SettingNames.hpp"

namespace mitcad {
namespace {

struct Text {
  Q_DECLARE_TR_FUNCTIONS(mitcad::SyncPreview)
};

QLabel* line(const QString& text) {
  auto* label = new QLabel(text);
  label->setTextFormat(Qt::PlainText);
  label->setWordWrap(true);
  return label;
}

} // namespace

bool confirmSyncPreview(QWidget* parent, const QJsonObject& preview, const SyncPreviewTexts& texts) {
  const QJsonArray changes = preview.value(QStringLiteral("changes")).toArray();
  const QString organization = preview.value(QStringLiteral("organization")).toString();
  const int restart = preview.value(QStringLiteral("restart")).toInt();
  const int notHere = preview.value(QStringLiteral("not_here")).toInt();

  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("syncPreview"));
  dialog.setWindowTitle(Text::tr("Settings Profile"));
  auto* column = new QVBoxLayout(&dialog);
  QLabel* title = line(texts.title);
  QFont strong = title->font();
  strong.setBold(true);
  title->setFont(strong);
  column->addWidget(title);

  int locked = 0;
  QStringList keys;
  if (preview.value(QStringLiteral("empty")).toBool()) {
    column->addWidget(line(Text::tr("The profile has no settings yet: it takes this computer's.")));
  } else if (changes.isEmpty()) {
    column->addWidget(line(Text::tr("This computer's settings are the same already.")));
  } else {
    column->addWidget(line(Text::tr("%n setting(s) on this computer change:", nullptr, int(changes.size()))));
    auto* list = new QTreeWidget;
    list->setObjectName(QStringLiteral("syncPreviewChanges"));
    list->setAccessibleName(Text::tr("Settings that change"));
    list->setHeaderLabels({Text::tr("Setting"), Text::tr("Now"), Text::tr("In the Profile")});
    list->setRootIsDecorated(false);
    panel::setCompactIndentation(list, panel::Indent::Flat);
    list->setSelectionMode(QAbstractItemView::NoSelection);
    list->setUniformRowHeights(true);
    for (const QJsonValue& value : changes) {
      const QJsonObject change = value.toObject();
      const bool isLocked = change.value(QStringLiteral("locked")).toBool();
      locked += isLocked ? 1 : 0;
      QStringList cells;
      if (change.contains(QStringLiteral("file"))) {
        cells << change.value(QStringLiteral("file")).toString()
              << (change.value(QStringLiteral("replaces")).toBool() ? Text::tr("Your file") : Text::tr("None"))
              << Text::tr("Library file");
      } else {
        const QString key = change.value(QStringLiteral("key")).toString();
        keys << key;
        cells << settingName(change.value(QStringLiteral("label")).toString())
              << settingValueText(key, change.value(QStringLiteral("from")))
              << settingValueText(key, change.value(QStringLiteral("to")));
      }
      if (isLocked) {
        cells[2] = Text::tr("%1 (locked)").arg(cells.at(2));
      }
      list->addTopLevelItem(new QTreeWidgetItem(cells));
    }
    list->header()->setSectionResizeMode(QHeaderView::ResizeToContents);
    list->setMinimumSize(420, 160);
    column->addWidget(list, 1);
  }
  if (locked > 0) {
    column->addWidget(line(Text::tr("Locked by the organization's profile “%1”: %n setting(s) you cannot change here.",
                                    nullptr, locked)
                               .arg(organization)));
  }
  if (restart > 0) {
    column->addWidget(line(Text::tr("%n of them take effect when MitCad starts again.", nullptr, restart)));
  }
  if (notHere > 0) {
    column->addWidget(
        line(Text::tr("%n setting(s) of the profile do not apply on this system and stay as they are here.", nullptr,
                      notHere)));
  }

  auto* buttons = new QDialogButtonBox;
  QPushButton* accept = buttons->addButton(texts.accept, QDialogButtonBox::AcceptRole);
  accept->setObjectName(QStringLiteral("syncPreviewTake"));
  QPushButton* keep = buttons->addButton(Text::tr("Keep This Computer's Settings"), QDialogButtonBox::RejectRole);
  keep->setObjectName(QStringLiteral("syncPreviewKeep"));
  // Return alone changes nothing.
  keep->setDefault(true);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  column->addWidget(buttons);

  qInfo().noquote() << QStringLiteral("Settings sync preview: %1, %2 changes, %3 locked, %4 at the next start")
                           .arg(preview.value(QStringLiteral("profile")).toObject().value(QStringLiteral("name")).toString())
                           .arg(changes.size())
                           .arg(locked)
                           .arg(restart);
  qInfo().noquote() << QStringLiteral("Settings sync preview changes: %1").arg(keys.join(QStringLiteral(", ")));
  prepareModal(&dialog);
  const bool taken = execDialog(&dialog) == QDialog::Accepted;
  qInfo().noquote() << QStringLiteral("Settings sync preview: %1").arg(taken ? QStringLiteral("taken")
                                                                            : QStringLiteral("kept"));
  return taken;
}

} // namespace mitcad
