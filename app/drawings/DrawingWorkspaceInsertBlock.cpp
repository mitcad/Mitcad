// SPDX-License-Identifier: MIT
// Insert Block's chooser (mitcad#5810, app/COMMANDS.md "2D drafting: Insert
// Block's chooser"): Drafting › Blocks › Insert lists the drawing's blocks
// to choose from, with a filter, and From File… lists the blocks of a .dxf,
// .dwg or .mitcad file (a design's per drawing). The block chosen starts the
// command line's Insert with it given, as typed: its name, or the file, the
// design's drawing and the block's name in the file; Insert then asks the
// insertion point, the scale, the rotation and the attributes' values. Esc
// or Cancel changes nothing.
#include "DrawingWorkspace.hpp"

#include <exception>

#include <QDebug>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QSet>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>

#include "../browser/DocumentHost.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PanelTree.hpp"
#include "DraftCommandLine.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad::drawings {

namespace {

// A row's block name (empty on a design's drawing row) and its drawing's id.
constexpr int kBlockRole = Qt::UserRole;
constexpr int kDrawingRole = Qt::UserRole + 1;

// A block's row: its name and description.
QTreeWidgetItem* blockRow(const QJsonObject& block, const QString& drawing) {
  const QString name = block.value(QStringLiteral("name")).toString();
  auto* row = new QTreeWidgetItem(QStringList{name, block.value(QStringLiteral("description")).toString()});
  row->setData(0, kBlockRole, name);
  row->setData(0, kDrawingRole, drawing);
  return row;
}

// The blocks shown, by name, in the list's order.
QStringList shownBlocks(QTreeWidget* list) {
  QStringList names;
  for (QTreeWidgetItemIterator it(list); *it != nullptr; ++it) {
    const QTreeWidgetItem* row = *it;
    if (!row->isHidden() && !row->data(0, kBlockRole).toString().isEmpty() &&
        (row->parent() == nullptr || !row->parent()->isHidden())) {
      names << row->data(0, kBlockRole).toString();
    }
  }
  return names;
}

} // namespace

void DrawingWorkspace::startInsertBlock() {
  if (!isOpen() || m_cutSheet) {
    return;
  }
  // A command running ends first, as the toolbar's buttons end it.
  if (!m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  endSheetTool();
  // The drawing's blocks Insert offers: neither anonymous nor an external
  // reference's.
  QSet<QString> own;
  QJsonArray ownBlocks;
  const QJsonObject answer = draftingQuery(
      QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_blocks")}, {QStringLiteral("drawing"), m_drawing}});
  for (const QJsonValue& value : answer.value(QStringLiteral("blocks")).toArray()) {
    const QJsonObject block = value.toObject();
    own.insert(block.value(QStringLiteral("name")).toString().toLower());
    if (block.value(QStringLiteral("insertable")).toBool()) {
      ownBlocks.append(block);
    }
  }

  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("insertBlockDialog"));
  dialog.setWindowTitle(tr("Insert Block"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* source = new QLabel;
  source->setObjectName(QStringLiteral("insertBlockSource"));
  source->setWordWrap(true);
  layout->addWidget(source);
  auto* filter = new QLineEdit;
  filter->setObjectName(QStringLiteral("insertBlockFilter"));
  filter->setPlaceholderText(tr("Filter"));
  filter->setClearButtonEnabled(true);
  layout->addWidget(filter);
  auto* list = new QTreeWidget;
  list->setObjectName(QStringLiteral("insertBlockList"));
  list->setColumnCount(2);
  list->setHeaderLabels({tr("Name"), tr("Description")});
  list->header()->setStretchLastSection(true);
  list->setUniformRowHeights(true);
  // Rows without children; a design's blocks under their drawings' rows.
  panel::setCompactIndentation(list, panel::Indent::Flat);
  layout->addWidget(list, 1);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel, &dialog);
  QPushButton* fromFile = buttons->addButton(tr("From File…"), QDialogButtonBox::ActionRole);
  fromFile->setObjectName(QStringLiteral("insertBlockFromFile"));
  fromFile->setAutoDefault(false);
  fromFile->setToolTip(tr("Lists the blocks of a DXF, DWG or MitCad file to insert one of them"));
  QPushButton* insert = buttons->addButton(tr("Insert"), QDialogButtonBox::AcceptRole);
  insert->setObjectName(QStringLiteral("insertBlockInsert"));
  layout->addWidget(buttons);
  // Insert is the dialog's default only when set inside the dialog: a
  // button made default before it is the dialog's child leaves the dialog
  // without one, and on showing it makes the first button (Cancel) the
  // default, so Return in the filter cancelled.
  insert->setDefault(true);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);

  // What is listed: the drawing's blocks (file empty), or a file's.
  QString file;
  bool design = false;
  int drawingsWithBlocks = 0;
  const auto applyFilter = [list, filter, insert] {
    const QString text = filter->text().trimmed();
    QTreeWidgetItem* first = nullptr;
    for (int i = 0; i < list->topLevelItemCount(); ++i) {
      QTreeWidgetItem* top = list->topLevelItem(i);
      const auto shows = [&text](const QTreeWidgetItem* row) {
        return text.isEmpty() || row->data(0, kBlockRole).toString().contains(text, Qt::CaseInsensitive);
      };
      if (top->childCount() == 0) {
        top->setHidden(!shows(top));
        if (!top->isHidden() && first == nullptr) {
          first = top;
        }
        continue;
      }
      bool any = false;
      for (int c = 0; c < top->childCount(); ++c) {
        QTreeWidgetItem* row = top->child(c);
        row->setHidden(!shows(row));
        if (!row->isHidden()) {
          any = true;
          if (first == nullptr) {
            first = row;
          }
        }
      }
      top->setHidden(!any);
    }
    // The first block shown is chosen unless the one chosen still shows.
    QTreeWidgetItem* current = list->currentItem();
    const bool shown = current != nullptr && !current->isHidden() &&
                       !current->data(0, kBlockRole).toString().isEmpty() &&
                       (current->parent() == nullptr || !current->parent()->isHidden());
    if (!shown) {
      list->setCurrentItem(first);
    }
    insert->setEnabled(list->currentItem() != nullptr &&
                       !list->currentItem()->data(0, kBlockRole).toString().isEmpty());
    qDebug().noquote() << QStringLiteral("Insert Block rows: %1").arg(shownBlocks(list).join(QStringLiteral(", ")));
  };
  const auto fillOwn = [&] {
    list->clear();
    list->setRootIsDecorated(false);
    panel::setCompactIndentation(list, panel::Indent::Flat);
    for (const QJsonValue& value : ownBlocks) {
      list->addTopLevelItem(blockRow(value.toObject(), QString()));
    }
    source->setText(ownBlocks.isEmpty() ? tr("The drawing has no blocks yet: choose From File… to insert one of a file.")
                                        : tr("The drawing's blocks"));
  };
  const auto fillFile = [&](const QJsonObject& blocks) {
    list->clear();
    design = blocks.value(QStringLiteral("design")).toBool();
    const QJsonArray drawings = blocks.value(QStringLiteral("drawings")).toArray();
    drawingsWithBlocks = 0;
    for (const QJsonValue& value : drawings) {
      if (!value.toObject().value(QStringLiteral("blocks")).toArray().isEmpty()) {
        ++drawingsWithBlocks;
      }
    }
    // A design's blocks under each of its drawings.
    list->setRootIsDecorated(design);
    panel::setCompactIndentation(list, design ? panel::Indent::GroupedList : panel::Indent::Flat);
    for (const QJsonValue& value : drawings) {
      const QJsonObject drawing = value.toObject();
      const QJsonArray rows = drawing.value(QStringLiteral("blocks")).toArray();
      if (rows.isEmpty()) {
        continue;
      }
      const QString id = drawing.value(QStringLiteral("id")).toString();
      QTreeWidgetItem* parent = nullptr;
      if (design) {
        parent = new QTreeWidgetItem(QStringList{drawing.value(QStringLiteral("name")).toString()});
        parent->setFlags(Qt::ItemIsEnabled);
        list->addTopLevelItem(parent);
      }
      for (const QJsonValue& row : rows) {
        QTreeWidgetItem* item = blockRow(row.toObject(), id);
        if (parent != nullptr) {
          parent->addChild(item);
        } else {
          list->addTopLevelItem(item);
        }
      }
      if (parent != nullptr) {
        parent->setExpanded(true);
      }
    }
    const QString name = QFileInfo(file).fileName();
    source->setText(drawingsWithBlocks == 0 ? tr("%1 has no blocks to insert.").arg(name)
                                            : tr("The blocks of %1").arg(name));
  };
  fillOwn();
  connect(filter, &QLineEdit::textChanged, &dialog, [applyFilter] { applyFilter(); });
  connect(list, &QTreeWidget::currentItemChanged, &dialog, [insert](QTreeWidgetItem* current) {
    insert->setEnabled(current != nullptr && !current->data(0, kBlockRole).toString().isEmpty());
  });
  connect(list, &QTreeWidget::itemDoubleClicked, &dialog, [&dialog](QTreeWidgetItem* row) {
    if (row != nullptr && !row->data(0, kBlockRole).toString().isEmpty()) {
      dialog.accept();
    }
  });
  connect(fromFile, &QPushButton::clicked, &dialog, [&] {
    // The design's project folder first (the reporter's “maybe even
    // project”), else the folder files were last imported from.
    QString start = m_host.projectFolder();
    if (start.isEmpty()) {
      start = m_host.documentFolder();
    }
    if (start.isEmpty()) {
      start = dialogStartFolder(DialogGroup::Import, QDir::homePath());
    }
    const QString path = dialogOpenFileName(&dialog, tr("Insert Block from File"), start,
                                            tr("Drawings and designs (*.dxf *.dwg *.mitcad);;All files (*)"));
    if (path.isEmpty()) {
      return;
    }
    rememberDialogFolder(DialogGroup::Import, path);
    QJsonObject blocks;
    try {
      blocks = readModel().queryObject(
          QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_file_blocks")}, {QStringLiteral("file"), path}});
    } catch (const std::exception& e) {
      const QString why = mitcad::modelMessage(QString::fromUtf8(e.what()));
      qDebug().noquote() << QStringLiteral("Insert Block file refused: %1").arg(logname::text(why));
      setStatus(why, true);
      return;
    }
    file = path;
    fillFile(blocks);
    filter->clear();
    applyFilter();
    qDebug().noquote() << QStringLiteral("Insert Block file listed: %1, %2 drawing(s) with blocks")
                              .arg(logname::file(QFileInfo(path).fileName()))
                              .arg(drawingsWithBlocks);
  });
  applyFilter();
  qDebug().noquote() << QStringLiteral("Insert Block dialog opened: %1 block(s)").arg(ownBlocks.size());
  if (execDialog(&dialog) != QDialog::Accepted || list->currentItem() == nullptr) {
    qDebug().noquote() << QStringLiteral("Insert Block cancelled");
    return;
  }
  const QString block = list->currentItem()->data(0, kBlockRole).toString();
  const QString drawing = list->currentItem()->data(0, kDrawingRole).toString();
  if (block.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Insert Block chosen: %1 from %2")
                            .arg(block,
                                 file.isEmpty() ? QStringLiteral("the drawing")
                                     : logname::file(QFileInfo(file).fileName()));
  // Insert with the block given as typed; it asks the insertion point next.
  m_draftLine->giveText(QStringLiteral("insert"));
  if (file.isEmpty()) {
    m_draftLine->giveText(block);
  } else {
    m_draftLine->giveText(QDir::toNativeSeparators(file));
    if (design && drawingsWithBlocks > 1) {
      m_draftLine->giveText(drawing);
    }
    m_draftLine->giveText(block);
    // The drawing's own block of the name is placed (the command line's
    // note says so too).
    if (own.contains(block.toLower())) {
      setStatus(tr("The drawing has a block of that name already: its own block is placed."), false);
    }
  }
  m_draftLine->field()->setFocus(Qt::OtherFocusReason);
}

} // namespace mitcad::drawings
