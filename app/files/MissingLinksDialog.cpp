// SPDX-License-Identifier: MIT
#include "MissingLinksDialog.hpp"

#include <algorithm>
#include <vector>

#include <QCheckBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QLabel>
#include <QPushButton>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/PanelTree.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The file's texts in the context MissingLinks, where lupdate records them
// too (mitcad#1472).
struct Text {
  Q_DECLARE_TR_FUNCTIONS(MissingLinks)
};

// A row of the dialog: a missing link and the file it gets.
struct Row {
  MissingLink link;
  QString file;    // empty: none yet
  QString refused; // why the file found last cannot be used
  QTreeWidgetItem* item = nullptr;
};

enum Column { ComponentColumn, FileColumn, ExpectedColumn, UsedColumn, StatusColumn, ActionsColumn, ColumnCount };

QString fileName(const QString& path) { return QFileInfo(path).fileName(); }

void showRow(const Row& row) {
  QString status = Text::tr("Not found");
  if (!row.file.isEmpty()) {
    status = Text::tr("Found: %1").arg(QDir::toNativeSeparators(row.file));
  } else if (!row.refused.isEmpty()) {
    status = Text::tr("Found, but it cannot be used: %1").arg(row.refused);
  }
  row.item->setText(StatusColumn, status);
  row.item->setToolTip(StatusColumn, status);
}

} // namespace

std::optional<MissingLinksChoice>
askMissingLinks(QWidget* parent, const QString& design, const QVector<MissingLink>& links, bool inProject,
                const std::function<QString(const QString& component, const QString& file)>& refusal) {
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("missingLinks"));
  dialog.setWindowTitle(Text::tr("Resolve Missing Links"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* text = new QLabel(Text::tr("These linked components keep the bodies saved with the design, because their "
                                   "files were not found. Locate each file, or search a folder for all of them. The "
                                   "components, their joints and everything else that uses them stay."));
  text->setWordWrap(true);
  layout->addWidget(text);

  auto* list = new QTreeWidget;
  list->setObjectName(QStringLiteral("missingLinksList"));
  list->setAccessibleName(Text::tr("Missing links"));
  panel::setCompactIndentation(list, panel::Indent::Flat);
  list->setRootIsDecorated(false);
  list->setColumnCount(ColumnCount);
  list->setHeaderLabels({Text::tr("Component"), Text::tr("File"), Text::tr("Expected Location"),
                         Text::tr("Used By"), Text::tr("Status"), QString()});
  list->setSelectionMode(QAbstractItemView::SingleSelection);
  list->setMinimumWidth(760);
  layout->addWidget(list, 1);

  std::vector<Row> rows;
  rows.reserve(static_cast<std::size_t>(links.size()));
  for (const MissingLink& link : links) {
    Row row;
    row.link = link;
    row.item = new QTreeWidgetItem(list);
    row.item->setText(ComponentColumn, link.name);
    row.item->setText(FileColumn, fileName(link.file));
    const QString expected = QDir::toNativeSeparators(QFileInfo(link.file).absolutePath());
    row.item->setText(ExpectedColumn, expected);
    row.item->setToolTip(ExpectedColumn, QDir::toNativeSeparators(link.file));
    QStringList users{design};
    for (const QString& user : link.usedBy) {
      users << fileName(user);
    }
    const QString used = users.join(QStringLiteral(", "));
    row.item->setText(UsedColumn, used);
    row.item->setToolTip(UsedColumn, used);
    rows.push_back(row);
    showRow(rows.back());
  }

  auto* note = new QLabel;
  note->setObjectName(QStringLiteral("missingLinksNote"));
  note->setWordWrap(true);
  auto* project = new QCheckBox(Text::tr("Also repair the project's other designs that link these files"));
  project->setObjectName(QStringLiteral("missingLinksProject"));
  project->setToolTip(Text::tr("Repairs closed designs too, recorded as one version of the project"));
  project->setChecked(inProject);
  project->setVisible(inProject);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dialog);
  QPushButton* repair = buttons->button(QDialogButtonBox::Ok);
  repair->setText(Text::tr("&Repair"));
  repair->setToolTip(Text::tr("Gives the links the files found; the others stay as they are"));
  repair->setDefault(true);
  buttons->button(QDialogButtonBox::Cancel)->setAutoDefault(false);
  const auto update = [&rows, repair] {
    for (const Row& row : rows) {
      showRow(row);
    }
    repair->setEnabled(std::any_of(rows.begin(), rows.end(), [](const Row& row) { return !row.file.isEmpty(); }));
  };
  update();

  // Where the next file dialog starts: the folder of the last file found.
  QString lastFolder;
  // Gives `file` to the row, unless its component cannot take it.
  const auto give = [&refusal](Row& row, const QString& file) {
    row.refused = refusal(row.link.component, file);
    if (row.refused.isEmpty()) {
      row.file = file;
    }
    return row.refused.isEmpty();
  };
  for (std::size_t i = 0; i < rows.size(); ++i) {
    auto* actions = new QWidget;
    auto* actionsLayout = new QHBoxLayout(actions);
    actionsLayout->setContentsMargins(0, 0, 0, 0);
    auto* locate = new QPushButton(Text::tr("Locate…"));
    locate->setObjectName(QStringLiteral("missingLinkLocate%1").arg(i));
    locate->setAccessibleName(Text::tr("Locate the file of %1").arg(rows[i].link.name));
    locate->setToolTip(Text::tr("Chooses the file of this component; it may have another name"));
    locate->setAutoDefault(false);
    actionsLayout->addWidget(locate);
    list->setItemWidget(rows[i].item, ActionsColumn, actions);
    QObject::connect(locate, &QPushButton::clicked, &dialog, [&, i] {
      Row& row = rows[i];
      const QString name = fileName(row.link.file);
      const QString patterns = sameEndingPatterns(name);
      const QString chosen =
          dialogChooseFile(&dialog, Text::tr("Locate %1").arg(name),
                           lastFolder.isEmpty() ? nearestFolder(row.link.file) : lastFolder,
                           Text::tr("Linked files (%1)").arg(patterns), Text::tr("&Use"), Text::tr("Cancel"));
      if (chosen.isEmpty()) {
        qDebug().noquote() << QStringLiteral("Missing links: Locate of %1 cancelled").arg(row.link.name);
        return;
      }
      const QString file = QDir::cleanPath(QDir::fromNativeSeparators(chosen));
      lastFolder = QFileInfo(file).absolutePath();
      if (!give(row, file)) {
        // Said by a message of its own; the row stays as it was.
        const QString reason = row.refused;
        row.refused.clear();
        qDebug().noquote() << QStringLiteral("Missing links: %1 refused for %2: %3")
                                  .arg(logname::file(fileName(file)), row.link.name, logname::text(reason));
        sheetWarning(&dialog, Text::tr("Resolve Missing Links"),
                     Text::tr("%1 cannot be used: %2.").arg(fileName(file), reason));
        return;
      }
      int others = 0;
      for (Row& other : rows) {
        if (other.link.component != row.link.component && other.link.file == row.link.file && other.file.isEmpty() &&
            give(other, file)) {
          ++others;
        }
      }
      note->setText(others > 0 ? Text::tr("%n other component(s) linked to the same file got it too.", nullptr, others)
                               : QString());
      update();
      qDebug().noquote() << QStringLiteral("Missing links: chose %1 for %2 and %3 other(s)")
                                .arg(logname::file(fileName(file)), row.link.name)
                                .arg(others);
    });
  }
  for (int column = 0; column < ActionsColumn; ++column) {
    list->resizeColumnToContents(column);
  }
  list->header()->setSectionResizeMode(ActionsColumn, QHeaderView::ResizeToContents);

  // On the left of the bottom row, as the Missing Files dialog's.
  auto* search = new QPushButton(Text::tr("Search a Folder…"));
  search->setObjectName(QStringLiteral("missingLinksSearch"));
  search->setToolTip(Text::tr("Looks for every file still not found by name in a folder and its subfolders"));
  search->setAutoDefault(false);
  QObject::connect(search, &QPushButton::clicked, &dialog, [&] {
    const QString chosen =
        dialogDirectory(&dialog, Text::tr("Search a Folder"),
                        lastFolder.isEmpty() && !rows.empty() ? nearestFolder(rows.front().link.file) : lastFolder);
    if (chosen.isEmpty()) {
      return;
    }
    const QString folder = QDir::cleanPath(QDir::fromNativeSeparators(chosen));
    lastFolder = folder;
    QStringList missing;
    for (const Row& row : rows) {
      if (row.file.isEmpty()) {
        missing << row.link.file;
      }
    }
    const QHash<QString, QString> found = findMovedFiles(folder, missing);
    int filled = 0;
    for (Row& row : rows) {
      if (const auto at = found.constFind(row.link.file);
          row.file.isEmpty() && at != found.constEnd() && give(row, *at)) {
        ++filled;
      }
    }
    note->setText(filled > 0 ? Text::tr("%n link(s) found in %1.", nullptr, filled).arg(QDir::toNativeSeparators(folder))
                             : Text::tr("No file still missing was found in %1.").arg(QDir::toNativeSeparators(folder)));
    update();
    qDebug().noquote() << QStringLiteral("Missing links: searched %1: %2 of %3 found")
                              .arg(folder)
                              .arg(filled)
                              .arg(missing.size());
  });
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(note);
  layout->addWidget(project);
  auto* bottom = new QHBoxLayout;
  bottom->addWidget(search);
  bottom->addStretch(1);
  bottom->addWidget(buttons);
  layout->addLayout(bottom);
  if (list->topLevelItemCount() > 0) {
    list->setCurrentItem(list->topLevelItem(0));
  }
  search->setFocus();

  QStringList names;
  for (const Row& row : rows) {
    names << QStringLiteral("%1 (%2)").arg(row.link.name, logname::file(fileName(row.link.file)));
  }
  qDebug().noquote() << QStringLiteral("Resolve Missing Links dialog opened: %1 missing: %2")
                            .arg(rows.size())
                            .arg(names.join(QStringLiteral(", ")));
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Resolve Missing Links cancelled");
    return std::nullopt;
  }
  MissingLinksChoice choice;
  for (const Row& row : rows) {
    if (!row.file.isEmpty()) {
      choice.files.insert(row.link.component, row.file);
    }
  }
  choice.project = inProject && project->isChecked();
  return choice;
}

} // namespace mitcad
