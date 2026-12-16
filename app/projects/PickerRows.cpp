// SPDX-License-Identifier: MIT
#include "PickerRows.hpp"

#include <QAbstractItemView>
#include <QDir>
#include <QEvent>
#include <QItemSelection>
#include <QItemSelectionModel>
#include <QLatin1String>
#include <QMouseEvent>
#include <QObject>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QTreeWidgetItemIterator>

namespace mitcad {
namespace picker {

namespace {

const char* const kRangesName = "pickerDesignRanges";

bool isDesign(const QTreeWidgetItem* item) {
  return item != nullptr && item->data(0, kTypeRole).toInt() == kDesignRow;
}

// Shown in the list: not hidden, and every row above it open.
bool isShown(const QTreeWidgetItem* item) {
  for (const QTreeWidgetItem* row = item; row != nullptr; row = row->parent()) {
    if (row->isHidden() || (row != item && !row->isExpanded())) {
      return false;
    }
  }
  return true;
}

// Ctrl+click and Shift+click on the design rows (setRowSelection). Watches
// the list's viewport; the anchor is kept by the row's key, so it outlives
// a rebuild of the rows. Plain clicks, and clicks on the project and folder
// rows, stay the view's.
class DesignRanges final : public QObject {
public:
  explicit DesignRanges(QTreeWidget* tree) : QObject(tree), m_tree(tree) {
    setObjectName(QLatin1String(kRangesName));
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    const QEvent::Type type = event->type();
    if (type == QEvent::MouseButtonRelease && m_swallowRelease) {
      m_swallowRelease = false;
      return true;
    }
    if (type != QEvent::MouseButtonPress) {
      return QObject::eventFilter(watched, event);
    }
    const auto* mouse = static_cast<const QMouseEvent*>(event);
    if (mouse->button() != Qt::LeftButton) {
      return QObject::eventFilter(watched, event);
    }
    QTreeWidgetItem* item = m_tree->itemAt(mouse->position().toPoint());
    if (!isDesign(item)) {
      return QObject::eventFilter(watched, event);
    }
    const bool shift = mouse->modifiers().testFlag(Qt::ShiftModifier);
    const bool control = mouse->modifiers().testFlag(Qt::ControlModifier);
    QItemSelectionModel* selection = m_tree->selectionModel();
    if (!shift) {
      m_anchor = item->data(0, kKeyRole).toString();
      if (!control) {
        return QObject::eventFilter(watched, event);
      }
      // Ctrl+click: that design in or out, the others kept.
      const QModelIndex index = m_tree->indexFromItem(item);
      selection->select(index, QItemSelectionModel::Toggle | QItemSelectionModel::Rows);
      selection->setCurrentIndex(index, QItemSelectionModel::NoUpdate);
      m_tree->setFocus(Qt::MouseFocusReason);
      m_swallowRelease = true;
      return true;
    }
    QTreeWidgetItem* anchor = rowOf(m_anchor);
    if (anchor == nullptr) {
      anchor = isDesign(m_tree->currentItem()) ? m_tree->currentItem() : item;
      m_anchor = anchor->data(0, kKeyRole).toString();
    }
    // The rows from the first end met to the second, in the list's order
    // (the anchor may be above or below the row clicked).
    QItemSelection range;
    int endsMet = 0;
    for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
      QTreeWidgetItem* row = *it;
      endsMet += (row == anchor ? 1 : 0) + (row == item && item != anchor ? 1 : 0);
      if (endsMet == 0) {
        continue;
      }
      if (isDesign(row) && isShown(row)) {
        const QModelIndex index = m_tree->indexFromItem(row);
        range.select(index, index);
      }
      if (endsMet == 2 || anchor == item) {
        break;
      }
    }
    const QItemSelectionModel::SelectionFlags how =
        control ? QItemSelectionModel::Select : QItemSelectionModel::ClearAndSelect;
    selection->select(range, how | QItemSelectionModel::Rows);
    selection->setCurrentIndex(m_tree->indexFromItem(item), QItemSelectionModel::NoUpdate);
    m_tree->setFocus(Qt::MouseFocusReason);
    m_swallowRelease = true;
    return true;
  }

private:
  QTreeWidgetItem* rowOf(const QString& key) const {
    if (key.isEmpty()) {
      return nullptr;
    }
    for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
      if (isDesign(*it) && (*it)->data(0, kKeyRole).toString() == key) {
        return *it;
      }
    }
    return nullptr;
  }

  QTreeWidget* m_tree;
  QString m_anchor;
  bool m_swallowRelease = false;
};

} // namespace

void setRowSelection(QTreeWidget* tree, bool multipleDesigns) {
  tree->setSelectionMode(multipleDesigns ? QAbstractItemView::ExtendedSelection
                                         : QAbstractItemView::SingleSelection);
  QObject* ranges = tree->findChild<QObject*>(QLatin1String(kRangesName), Qt::FindDirectChildrenOnly);
  if (multipleDesigns && ranges == nullptr) {
    tree->viewport()->installEventFilter(new DesignRanges(tree));
  } else if (!multipleDesigns && ranges != nullptr) {
    tree->viewport()->removeEventFilter(ranges);
    ranges->deleteLater();
  }
}

Qt::ItemFlags rowFlags(int type, bool multipleDesigns) {
  if (multipleDesigns && type != kDesignRow) {
    return Qt::ItemIsEnabled;
  }
  return Qt::ItemIsEnabled | Qt::ItemIsSelectable;
}

QList<QTreeWidgetItem*> chosenDesigns(QTreeWidget* tree, bool multipleDesigns) {
  QList<QTreeWidgetItem*> chosen;
  if (tree == nullptr) {
    return chosen;
  }
  if (multipleDesigns) {
    for (QTreeWidgetItemIterator it(tree, QTreeWidgetItemIterator::Selected); *it != nullptr; ++it) {
      if ((*it)->data(0, kTypeRole).toInt() == kDesignRow) {
        chosen << *it;
      }
    }
    return chosen;
  }
  QTreeWidgetItem* current = tree->currentItem();
  if (current != nullptr && current->data(0, kTypeRole).toInt() == kDesignRow) {
    chosen << current;
  }
  return chosen;
}

QString designFileOf(const QTreeWidgetItem* item) {
  if (item == nullptr) {
    return {};
  }
  return QDir::cleanPath(QDir(item->data(0, kRootRole).toString()).filePath(item->data(0, kPathRole).toString()));
}

QStringList designFilesOf(const QList<QTreeWidgetItem*>& rows) {
  QStringList files;
  for (const QTreeWidgetItem* row : rows) {
    files << designFileOf(row);
  }
  return files;
}

} // namespace picker
} // namespace mitcad
