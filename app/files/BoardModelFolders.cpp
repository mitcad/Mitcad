// SPDX-License-Identifier: MIT
#include "BoardModelFolders.hpp"

#include <algorithm>
#include <exception>

#include <QAbstractItemView>
#include <QDir>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonObject>
#include <QPushButton>
#include <QSettings>
#include <QSignalBlocker>
#include <QStringList>
#include <QTableWidget>
#include <QTableWidgetItem>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {
namespace {

const char* const kBoardModelFoldersSetting = "import/boardModelFolders";

// The log's text of the folders: `NAME=folder, …`, or `none`.
QString foldersText(const QList<BoardModelFolder>& folders) {
  if (folders.isEmpty()) {
    return QStringLiteral("none");
  }
  QStringList lines;
  for (const BoardModelFolder& f : folders) {
    lines << QStringLiteral("%1=%2").arg(f.variable, f.folder);
  }
  return lines.join(QStringLiteral(", "));
}

// Hands the saved folders to the model; `changed`: after a change, logged
// also when there are none.
void handBoardModelFolders(bool changed);

} // namespace

QString boardVariableName(const QString& typed) {
  QString name = typed.trimmed();
  const bool braces = name.startsWith(QLatin1String("${")) && name.endsWith(QLatin1Char('}'));
  const bool parentheses = name.startsWith(QLatin1String("$(")) && name.endsWith(QLatin1Char(')'));
  if (braces || parentheses) {
    name = name.mid(2, name.size() - 3).trimmed();
  }
  return name;
}

QList<BoardModelFolder> savedBoardModelFolders() {
  QList<BoardModelFolder> folders;
  const QStringList lines = QSettings().value(QLatin1String(kBoardModelFoldersSetting)).toStringList();
  for (const QString& line : lines) {
    const qsizetype at = line.indexOf(QLatin1Char('='));
    if (at <= 0) {
      continue;
    }
    const QString variable = boardVariableName(line.left(at));
    const QString folder = line.mid(at + 1).trimmed();
    if (!variable.isEmpty() && !folder.isEmpty()) {
      folders.append({variable, folder});
    }
  }
  return folders;
}

void saveBoardModelFolders(const QList<BoardModelFolder>& folders) {
  QStringList lines;
  for (const BoardModelFolder& f : folders) {
    lines << QStringLiteral("%1=%2").arg(f.variable, f.folder);
  }
  QSettings settings;
  if (lines.isEmpty()) {
    settings.remove(QLatin1String(kBoardModelFoldersSetting));
  } else {
    settings.setValue(QLatin1String(kBoardModelFoldersSetting), lines);
  }
  handBoardModelFolders(true);
}

void applyBoardModelFolders() {
  handBoardModelFolders(false);
}

namespace {

void handBoardModelFolders(bool changed) {
  QJsonObject object;
  const QList<BoardModelFolder> folders = savedBoardModelFolders();
  for (const BoardModelFolder& f : folders) {
    object.insert(f.variable, f.folder);
  }
  try {
    ::mitcad::set_board_model_folders(rustStr(compactJson(object)));
    // At start only when there are any; after a change also none, which
    // the UI test waits on (mitcad#3151).
    if (changed || !folders.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Circuit board model folders: %1").arg(foldersText(folders));
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Circuit board model folders not set: %1").arg(logname::text(errorText(e)));
  }
}

} // namespace

BoardModelFoldersBox::BoardModelFoldersBox(QWidget* parent) : QWidget(parent) {
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  m_table = new QTableWidget(0, 2);
  m_table->setObjectName(QStringLiteral("boardModelFolders"));
  m_table->setAccessibleName(tr("3D model folders of circuit boards"));
  m_table->setToolTip(tr("Folders for the variables of circuit boards' 3D model paths"));
  m_table->setHorizontalHeaderLabels({tr("Variable"), tr("Folder")});
  m_table->horizontalHeader()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
  m_table->horizontalHeader()->setStretchLastSection(true);
  // The dialogs' list look (mitcad#645): no grid, no row numbers, as the
  // Settings window's other tables (macOS dialog gallery).
  mac::styleListTable(m_table);
  m_table->setSelectionBehavior(QAbstractItemView::SelectRows);
  m_table->setSelectionMode(QAbstractItemView::ExtendedSelection);
  m_table->setEditTriggers(QAbstractItemView::DoubleClicked | QAbstractItemView::EditKeyPressed |
                           QAbstractItemView::AnyKeyPressed);
  m_table->setMinimumHeight(72);
  for (const BoardModelFolder& f : savedBoardModelFolders()) {
    addRow(f.variable, f.folder);
  }
  layout->addWidget(m_table);
  // Add… chooses a folder and starts its variable's name; Remove takes
  // the selected rows off the table.
  m_add = new QPushButton(tr("Add…"));
  m_add->setObjectName(QStringLiteral("boardModelFolderAdd"));
  m_add->setToolTip(tr("Chooses a folder and then its variable's name"));
  m_remove = new QPushButton(tr("Remove"));
  m_remove->setObjectName(QStringLiteral("boardModelFolderRemove"));
  m_remove->setToolTip(tr("Removes the selected rows from the table; the files stay"));
  m_remove->setEnabled(false);
  for (QPushButton* button : {m_add, m_remove}) {
    button->setAutoDefault(false);
  }
  auto* controls = new QHBoxLayout;
  controls->addWidget(m_add);
  controls->addWidget(m_remove);
  controls->addStretch(1);
  layout->addLayout(controls);

  connect(m_add, &QPushButton::clicked, this, [this] {
    const QString folder = dialogDirectory(this, tr("3D Model Folder"));
    if (folder.isEmpty()) {
      return;
    }
    const QString path = QDir::cleanPath(QDir::fromNativeSeparators(folder));
    addRow(QString(), path);
    qDebug().noquote() << QStringLiteral("Preferences: circuit board model folder row added: %1").arg(path);
    const int row = m_table->rowCount() - 1;
    m_table->setCurrentCell(row, 0);
    m_table->editItem(m_table->item(row, 0));
  });
  connect(m_table, &QTableWidget::itemSelectionChanged, this,
          [this] { m_remove->setEnabled(!m_table->selectedItems().isEmpty()); });
  connect(m_table, &QTableWidget::itemChanged, this, [this](QTableWidgetItem* item) {
    if (item->column() == 1) {
      const QString folder = QDir::fromNativeSeparators(item->text().trimmed());
      item->setToolTip(!folder.isEmpty() && !QFileInfo(folder).isDir() ? tr("The folder is not there now")
                                                                       : QString());
    }
    emit changed();
  });
  connect(m_remove, &QPushButton::clicked, this, [this] {
    QList<int> rows;
    for (const QTableWidgetItem* item : m_table->selectedItems()) {
      if (!rows.contains(item->row())) {
        rows.append(item->row());
      }
    }
    std::sort(rows.begin(), rows.end(), [](int a, int b) { return a > b; });
    for (const int row : rows) {
      m_table->removeRow(row);
    }
    qDebug().noquote() << QStringLiteral("Preferences: circuit board model folder rows removed: %1").arg(rows.size());
    emit changed();
  });
}

void BoardModelFoldersBox::addRow(const QString& variable, const QString& folder) {
  const QSignalBlocker quiet(m_table);
  const int row = m_table->rowCount();
  m_table->insertRow(row);
  m_table->setItem(row, 0, new QTableWidgetItem(variable));
  auto* folderItem = new QTableWidgetItem(QDir::toNativeSeparators(folder));
  if (!QFileInfo(folder).isDir()) {
    folderItem->setToolTip(tr("The folder is not there now"));
  }
  m_table->setItem(row, 1, folderItem);
}

QList<BoardModelFolder> BoardModelFoldersBox::chosen() const {
  QList<BoardModelFolder> folders;
  for (int row = 0; row < m_table->rowCount(); ++row) {
    const QTableWidgetItem* name = m_table->item(row, 0);
    const QTableWidgetItem* folder = m_table->item(row, 1);
    if (name == nullptr || folder == nullptr) {
      continue;
    }
    const QString variable = boardVariableName(name->text());
    const QString path = QDir::fromNativeSeparators(folder->text().trimmed());
    if (variable.isEmpty() || path.isEmpty()) {
      continue;
    }
    // A name given twice: its first row's folder.
    bool given = false;
    for (const BoardModelFolder& f : folders) {
      given = given || f.variable == variable;
    }
    if (!given) {
      folders.append({variable, path});
    }
  }
  return folders;
}

void BoardModelFoldersBox::apply() {
  const QList<BoardModelFolder> folders = chosen();
  if (folders == savedBoardModelFolders()) {
    return;
  }
  saveBoardModelFolders(folders);
  qDebug().noquote() << QStringLiteral("Preferences: circuit board model folders %1").arg(foldersText(folders));
}

} // namespace mitcad
