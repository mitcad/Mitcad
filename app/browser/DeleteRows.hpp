// SPDX-License-Identifier: MIT
#pragma once

#include <QList>
#include <QTreeWidgetItem>

namespace mitcad {

// Deletes the rows under `parent` that `goes` names; how many. Where it names
// all of them (a sketch's curve rows) they are taken away in one step
// (mitcad#6402): deleted one by one, each of a dense sketch's 14 000 rows was
// looked for among those left and told to the view by itself.
template <class Goes>
int deleteRows(QTreeWidgetItem* parent, const Goes& goes) {
  QList<QTreeWidgetItem*> rows;
  for (int at = 0; at < parent->childCount(); ++at) {
    if (goes(parent->child(at))) {
      rows.append(parent->child(at));
    }
  }
  if (rows.isEmpty()) {
    return 0;
  }
  if (rows.size() == parent->childCount()) {
    qDeleteAll(parent->takeChildren());
  } else {
    // From the last, so that the others keep their places.
    for (auto row = rows.crbegin(); row != rows.crend(); ++row) {
      delete *row;
    }
  }
  return static_cast<int>(rows.size());
}

} // namespace mitcad
