// SPDX-License-Identifier: MIT
#include "HistoryKeys.hpp"

#include <QAction>
#include <QKeyCombination>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLineEdit>
#include <QList>

#include "KeyPosition.hpp"

namespace mitcad {
namespace {

// Whether `key` runs `action` now, by what it types or by its place.
bool runs(const QAction* action, const QKeyEvent& key) {
  if (action == nullptr || !action->isEnabled()) {
    return false;
  }
  const QList<QKeySequence> keys = action->shortcuts();
  if (keys.contains(QKeySequence(key.keyCombination()))) {
    return true;
  }
  const QKeyCombination placed = combinationAtPosition(key);
  return placed.toCombined() != 0 && keys.contains(QKeySequence(placed));
}

} // namespace

bool fieldLeavesHistoryKey(const QLineEdit& field, bool typed, const QKeyEvent& key, const QAction* undo,
                           const QAction* redo) {
  if (typed) {
    return false;
  }
  return (runs(undo, key) && !field.isUndoAvailable()) || (runs(redo, key) && !field.isRedoAvailable());
}

} // namespace mitcad
