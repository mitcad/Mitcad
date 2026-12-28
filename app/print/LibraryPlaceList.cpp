// SPDX-License-Identifier: MIT
#include "LibraryPlaceList.hpp"

#include <algorithm>

#include <QCheckBox>
#include <QFont>
#include <QHeaderView>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>

#include "../framework/PanelTree.hpp"
#include "../framework/Theme.hpp"
#include "../platform/MacDialogs.hpp"
#include "../platform/NativeDialogs.hpp"

namespace mitcad::librarylist {

int keyRole() { return Qt::UserRole; }
int countRole() { return Qt::UserRole + 1; }
int groupRole() { return Qt::UserRole + 2; }
int nameRole() { return Qt::UserRole + 3; }

QTreeWidget* makeList(const QString& objectName, const QString& accessibleName) {
  auto* list = new QTreeWidget;
  list->setObjectName(objectName);
  list->setAccessibleName(accessibleName);
  list->setColumnCount(2);
  list->setHeaderHidden(true);
  list->setUniformRowHeights(true);
  list->setSelectionMode(QAbstractItemView::SingleSelection);
  list->header()->setStretchLastSection(false);
  // The mark of the design's one right after the names (mitcad#655).
  list->header()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
  list->header()->setSectionResizeMode(1, QHeaderView::Stretch);
  styleItemList(list);
  mac::styleListTree(list);
  // The places' headings keep their fold arrows, in the grouped list's
  // step (mitcad#1214).
  panel::setCompactIndentation(list, panel::Indent::GroupedList);
  // A row's Duplicate, Hide or Delete (mitcad#1270).
  list->setContextMenuPolicy(Qt::CustomContextMenu);
  return list;
}

QTreeWidgetItem* addPlace(QTreeWidget* list, const QString& place, int count) {
  auto* heading = new QTreeWidgetItem(list, {placeHeading(place, count)});
  heading->setData(0, NativeControlIdentifierRole, QStringLiteral("printManager.group.") + place);
  heading->setFlags(Qt::ItemIsEnabled);
  heading->setFirstColumnSpanned(true);
  heading->setData(1, keyRole(), place);
  heading->setData(0, countRole(), count);
  QFont bold = heading->font(0);
  bold.setBold(true);
  heading->setFont(0, bold);
  return heading;
}

QTreeWidgetItem* addGroup(QTreeWidgetItem* place, const QString& title, const QString& key, const QString& identifier) {
  auto* group = new QTreeWidgetItem(place, {title});
  group->setFlags(Qt::ItemIsEnabled);
  group->setFirstColumnSpanned(true);
  group->setData(1, keyRole(), key);
  group->setData(0, groupRole(), title);
  group->setData(0, NativeControlIdentifierRole, identifier);
  group->setForeground(0, themeColor(ColorRole::TextSecondary, place->treeWidget()->palette()));
  return group;
}

QTreeWidgetItem* addItem(QTreeWidgetItem* under, const LibraryItem& item, const QString& identifier) {
  auto* row = new QTreeWidgetItem(under, {item.listName(), QString()}); // "* PETG": a copy with changes
  row->setData(0, keyRole(), item.key());
  row->setData(0, nameRole(), item.name);
  row->setData(0, NativeControlIdentifierRole, identifier);
  return row;
}

void unfold(QTreeWidget* list, QSet<QString>& folded, const QTreeWidgetItem* selected, bool searching) {
  list->expandAll();
  if (searching) {
    return;
  }
  const QTreeWidgetItem* top = selected;
  while (top != nullptr && top->parent() != nullptr) {
    top = top->parent();
  }
  for (int index = 0; index < list->topLevelItemCount(); ++index) {
    QTreeWidgetItem* heading = list->topLevelItem(index);
    const QString place = heading->data(1, keyRole()).toString();
    if (top == heading) {
      folded.remove(place);
    } else if (folded.contains(place)) {
      heading->setExpanded(false);
    }
  }
}

bool listed(const LibraryItem& item, const QString& search, const QCheckBox* showHidden) {
  return matchesSearch(item, search) && (!item.hidden || showHidden->isChecked());
}

int listedCount(const QVector<LibraryItem>& items, const QString& place, const QString& search,
                const QCheckBox* showHidden) {
  return static_cast<int>(std::count_if(items.cbegin(), items.cend(), [&](const LibraryItem& item) {
    return item.place == place && listed(item, search, showHidden);
  }));
}

void offerShowHidden(QCheckBox* box, const QVector<LibraryItem>& items) {
  const bool anyHidden =
      std::any_of(items.cbegin(), items.cend(), [](const LibraryItem& item) { return item.hidden; });
  box->setVisible(anyHidden || box->isChecked());
}

QStringList counts(const QTreeWidget* list) {
  QStringList groups;
  for (int i = 0; i < list->topLevelItemCount(); ++i) {
    const QTreeWidgetItem* heading = list->topLevelItem(i);
    groups << QStringLiteral("%1 %2")
                  .arg(placeName(heading->data(1, keyRole()).toString()))
                  .arg(heading->data(0, countRole()).toInt());
  }
  return groups;
}

QStringList foldedPlaces(const QTreeWidget* list) {
  QStringList folded;
  for (int i = 0; i < list->topLevelItemCount(); ++i) {
    const QTreeWidgetItem* heading = list->topLevelItem(i);
    if (heading->childCount() > 0 && !heading->isExpanded()) {
      folded << placeName(heading->data(1, keyRole()).toString());
    }
  }
  return folded;
}

QStringList grayed(QTreeWidget* list, const QVector<LibraryItem>& items) {
  QStringList names;
  for (QTreeWidgetItemIterator it(list); *it != nullptr; ++it) {
    const LibraryItem* item = findItem(items, (*it)->data(0, keyRole()).toString());
    if (item != nullptr && item->hidden && !names.contains(item->name)) {
      names << item->name;
    }
  }
  return names;
}

} // namespace mitcad::librarylist
