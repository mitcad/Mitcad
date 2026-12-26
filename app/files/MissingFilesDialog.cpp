// SPDX-License-Identifier: MIT
#include "MissingFilesDialog.hpp"

#include <memory>
#include <vector>

#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QLabel>
#include <QPushButton>
#include <QSettings>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/PanelTree.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The file's texts in the context MissingFiles, where lupdate records them
// too (mitcad#1472).
struct Text {
  Q_DECLARE_TR_FUNCTIONS(MissingFiles)
};

enum class State { Missing, Chosen, Found, Skipped };

// A row of the dialog: a missing file and what is decided for it.
struct Row {
  IamMissingFile file;
  State state = State::Missing;
  QString path;   // the file chosen or found
  QString folder; // the search folder it was found in
  QTreeWidgetItem* item = nullptr;
};

enum Column { FileColumn, SavedColumn, UsedColumn, StatusColumn, ActionsColumn, ColumnCount };

QString statusText(const Row& row) {
  switch (row.state) {
  case State::Chosen:
    return Text::tr("Chosen: %1").arg(QDir::toNativeSeparators(row.path));
  case State::Found:
    return Text::tr("Found: %1").arg(QDir::toNativeSeparators(row.path));
  case State::Skipped:
    return Text::tr("Skipped: an empty component");
  case State::Missing:
    break;
  }
  return Text::tr("Not found");
}

// The row's state in the log (UI tests).
QString logState(const Row& row) {
  switch (row.state) {
  case State::Chosen:
    return QStringLiteral("chosen %1").arg(QFileInfo(row.path).fileName());
  case State::Found:
    return QStringLiteral("found %1").arg(QFileInfo(row.path).fileName());
  case State::Skipped:
    return QStringLiteral("skipped");
  case State::Missing:
    break;
  }
  return QStringLiteral("missing");
}

void showRow(Row& row) {
  row.item->setText(StatusColumn, statusText(row));
  row.item->setToolTip(StatusColumn, statusText(row));
}

} // namespace

std::optional<MissingFilesChoice> askMissingFiles(QWidget* parent, const QString& assembly,
                                                  const QVector<IamMissingFile>& files, const QString& folder) {
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("missingFiles"));
  dialog.setWindowTitle(Text::tr("Missing Files"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* text = new QLabel(Text::tr("%1 refers to files that were not found where it saved them. Choose a file for "
                                   "each, search a folder for them, or skip them: a skipped file comes in as an "
                                   "empty component, which Locate Missing File… can fill later.")
                              .arg(assembly));
  text->setWordWrap(true);
  layout->addWidget(text);

  auto* list = new QTreeWidget;
  list->setObjectName(QStringLiteral("missingFilesList"));
  panel::setCompactIndentation(list, panel::Indent::Flat);
  list->setRootIsDecorated(false);
  list->setColumnCount(ColumnCount);
  list->setHeaderLabels(
      {Text::tr("File"), Text::tr("Saved Path"), Text::tr("Used By"), Text::tr("Status"), QString()});
  list->setSelectionMode(QAbstractItemView::SingleSelection);
  list->setMinimumWidth(720);
  layout->addWidget(list, 1);

  // A row per file, its Browse… and Skip in its last column.
  auto rows = std::make_shared<std::vector<Row>>();
  rows->reserve(static_cast<std::size_t>(files.size()));
  for (const IamMissingFile& file : files) {
    Row row;
    row.file = file;
    row.item = new QTreeWidgetItem(list);
    row.item->setText(FileColumn, file.name);
    row.item->setText(SavedColumn, file.saved);
    row.item->setToolTip(SavedColumn, file.saved);
    const QString used = file.occurrences.join(QStringLiteral(", "));
    row.item->setText(UsedColumn, used);
    row.item->setToolTip(UsedColumn, used);
    rows->push_back(row);
    showRow(rows->back());
  }
  QString lastFolder = folder;
  QStringList searched;
  const int rowCount = static_cast<int>(rows->size());
  for (int index = 0; index < rowCount; ++index) {
    const auto i = static_cast<std::size_t>(index);
    auto* actions = new QWidget;
    auto* actionsLayout = new QHBoxLayout(actions);
    actionsLayout->setContentsMargins(0, 0, 0, 0);
    auto* browse = new QPushButton(Text::tr("Browse…"));
    browse->setObjectName(QStringLiteral("missingFileBrowse%1").arg(index));
    browse->setToolTip(Text::tr("Chooses the file to use for this one; it may have another name"));
    auto* skip = new QPushButton(Text::tr("Skip"));
    skip->setObjectName(QStringLiteral("missingFileSkip%1").arg(index));
    skip->setToolTip(Text::tr("Imports without this file: its occurrences stay as an empty component"));
    for (QPushButton* button : {browse, skip}) {
      button->setAutoDefault(false);
      actionsLayout->addWidget(button);
    }
    list->setItemWidget((*rows)[i].item, ActionsColumn, actions);
    QObject::connect(browse, &QPushButton::clicked, &dialog, [&dialog, rows, i, &lastFolder] {
      Row& row = (*rows)[i];
      // Files of the missing one's own extension (.ipt and .iam, .sldprt
      // and .sldasm, mitcad#2929, or .par, .psm and .asm, mitcad#6766), in
      // both spellings.
      const QString suffix = QFileInfo(row.file.name).suffix().toLower();
      const QString patterns =
          suffix.isEmpty() ? QStringLiteral("*")
                           : QStringLiteral("*.%1 *.%2").arg(suffix, suffix.toUpper());
      const QString filter = row.file.assembly ? Text::tr("Assemblies (%1)").arg(patterns)
                                               : Text::tr("Parts (%1)").arg(patterns);
      const QString chosen = dialogChooseFile(&dialog, Text::tr("Find %1").arg(row.file.name), lastFolder, filter,
                                              Text::tr("&Use"), Text::tr("Cancel"));
      if (chosen.isEmpty()) {
        qDebug().noquote() << QStringLiteral("Missing Files: Browse of %1 cancelled").arg(logname::file(row.file.name));
        return;
      }
      row.state = State::Chosen;
      row.path = QDir::cleanPath(chosen);
      row.folder.clear();
      lastFolder = QFileInfo(row.path).absolutePath();
      showRow(row);
      qDebug().noquote() << QStringLiteral("Missing Files: chose %1 for %2")
                                .arg(logname::file(QFileInfo(row.path).fileName()), logname::file(row.file.name));
    });
    QObject::connect(skip, &QPushButton::clicked, &dialog, [rows, i] {
      Row& row = (*rows)[i];
      row.state = State::Skipped;
      row.path.clear();
      row.folder.clear();
      showRow(row);
      qDebug().noquote() << QStringLiteral("Missing Files: skipped %1").arg(logname::file(row.file.name));
    });
  }
  for (int column = 0; column < ActionsColumn; ++column) {
    list->resizeColumnToContents(column);
  }
  list->header()->setSectionResizeMode(ActionsColumn, QHeaderView::ResizeToContents);

  // Search Folder… on the left of the bottom row, Import and Cancel on the
  // right (docs/ui-conventions.md, "Buttons").
  auto* search = new QPushButton(Text::tr("Search Folder…"));
  search->setObjectName(QStringLiteral("missingFilesSearch"));
  search->setToolTip(Text::tr("Looks for every file still not found by name in a folder and its subfolders"));
  search->setAutoDefault(false);
  auto* note = new QLabel;
  note->setObjectName(QStringLiteral("missingFilesNote"));
  note->setWordWrap(true);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dialog);
  QPushButton* importButton = buttons->button(QDialogButtonBox::Ok);
  importButton->setText(Text::tr("&Import"));
  importButton->setToolTip(Text::tr("Imports the assembly with the files chosen and found"));
  buttons->button(QDialogButtonBox::Cancel)->setAutoDefault(false);
  importButton->setDefault(true);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QObject::connect(search, &QPushButton::clicked, &dialog, [&dialog, rows, note, &lastFolder, &searched] {
    const QString chosen = dialogDirectory(&dialog, Text::tr("Search Folder"), lastFolder);
    if (chosen.isEmpty()) {
      return;
    }
    const QString searchFolder = QDir::cleanPath(chosen);
    lastFolder = searchFolder;
    // Every row still without a file: missing or skipped.
    const auto stillMissing = [](const Row& row) { return row.state == State::Missing || row.state == State::Skipped; };
    QStringList names;
    for (const Row& row : *rows) {
      if (stillMissing(row)) {
        names << row.file.name;
      }
    }
    const QHash<QString, QString> found = findFilesByName(searchFolder, names);
    QStringList filled;
    for (Row& row : *rows) {
      const auto at = found.constFind(row.file.name.toLower());
      if (!stillMissing(row) || at == found.constEnd()) {
        continue;
      }
      row.state = State::Found;
      row.path = *at;
      row.folder = searchFolder;
      showRow(row);
      filled << row.file.name;
    }
    if (filled.isEmpty()) {
      note->setText(Text::tr("No file still missing is in %1.").arg(QDir::toNativeSeparators(searchFolder)));
    } else {
      note->setText(Text::tr("Found in %1: %2.")
                        .arg(QDir::toNativeSeparators(searchFolder), filled.join(QStringLiteral(", "))));
      searched.removeAll(searchFolder);
      searched.prepend(searchFolder);
    }
    qDebug().noquote() << QStringLiteral("Missing Files: searched %1: %2 found%3")
                              .arg(searchFolder)
                              .arg(filled.size())
                              .arg(filled.isEmpty() ? QString()
                                                    : QStringLiteral(" (%1)")
                                                        .arg(logname::file(filled).join(QStringLiteral(", "))));
  });
  layout->addWidget(note);
  auto* bottom = new QHBoxLayout;
  bottom->addWidget(search);
  bottom->addStretch(1);
  bottom->addWidget(buttons);
  layout->addLayout(bottom);
  if (list->topLevelItemCount() > 0) {
    list->setCurrentItem(list->topLevelItem(0));
  }
  // Enter imports, as in Import Assembly before it.
  importButton->setFocus();

  QStringList names;
  for (const Row& row : *rows) {
    names << row.file.name;
  }
  qDebug().noquote() << QStringLiteral("Missing Files dialog opened: %1, %2 missing: %3")
                            .arg(logname::file(assembly))
                            .arg(rowCount)
                            .arg(logname::file(names).join(QStringLiteral(", ")));
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Missing Files cancelled");
    return std::nullopt;
  }
  MissingFilesChoice choice;
  int chosen = 0;
  int foundBySearch = 0;
  int skipped = 0;
  int missing = 0;
  QStringList states;
  for (const Row& row : *rows) {
    states << QStringLiteral("%1 %2").arg(row.file.name, logState(row));
    switch (row.state) {
    case State::Chosen:
      choice.files.insert(row.file.saved, row.path);
      choice.assemblyFound = choice.assemblyFound || row.file.assembly;
      ++chosen;
      break;
    case State::Found:
      choice.assemblyFound = choice.assemblyFound || row.file.assembly;
      ++foundBySearch;
      break;
    case State::Skipped:
      choice.left << row.file.saved;
      ++skipped;
      break;
    case State::Missing:
      choice.left << row.file.saved;
      ++missing;
      break;
    }
  }
  // The folders that found files are searched by the import, and first by
  // the next ones (Preferences › Assembly lists them).
  choice.searchFolders = searched;
  QSettings settings;
  for (auto it = searched.crbegin(); it != searched.crend(); ++it) {
    rememberIamSearchFolder(settings, *it);
  }
  qDebug().noquote() << QStringLiteral("Missing Files: import of %1: %2 chosen, %3 found by search, %4 skipped, %5 "
                                       "missing (%6)")
                            .arg(logname::file(assembly))
                            .arg(chosen)
                            .arg(foundBySearch)
                            .arg(skipped)
                            .arg(missing)
                            .arg(states.join(QStringLiteral("; ")));
  return choice;
}

} // namespace mitcad
