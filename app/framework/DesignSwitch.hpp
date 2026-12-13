// SPDX-License-Identifier: MIT
#pragma once

// The open designs' list and switch (mitcad#4515, GitHub mitcad/Mitcad#1557):
// the parts that need no window, read by the unit test design_switch. The
// window's side is DocumentFrame (the recently used order, the list button,
// the keys) and OpenDesignsPopup (the list).

#include <QKeyCombination>
#include <QKeySequence>
#include <QList>
#include <QString>
#include <QStringList>
#include <Qt>

class QSettings;

namespace mitcad {

// Preferences › General › Ctrl+Tab switches (the setting
// documents/designSwitchOrder): "recent" (In recently used order: Next
// Design and Previous Design go through the window's designs in the order
// they were last shown, with a list while the key's Ctrl or Alt is held)
// or "tabs" (In tab order: one tab right or left, wrapping, no list, as
// before 0.88).
QString designSwitchOrderKey();
QString designSwitchOrderRecent();
QString designSwitchOrderTabs();
// The setting, "recent" or "tabs" (another text, an edited settings file:
// recent).
QString designSwitchOrder();
bool designSwitchInRecentOrder();
void saveDesignSwitchOrder(const QString& order);
// At the start, before anything else writes a setting (main.cpp): a
// settings profile without the setting gets one, "recent" when the profile
// is new (it holds no setting at all), "tabs" when it is one of an earlier
// version (so that Ctrl+Tab goes on as it did there); a stored choice is
// kept, through later upgrades and reinstalls. Returns what it did, for
// the log: "kept recent", "new profile: recent", "earlier profile: tabs".
QString settleDesignSwitchOrder(QSettings& settings);

// `index` moved by `step` among `count` entries, wrapping at both ends; -1
// when there are none.
int wrappedIndex(int index, int step, int count);
// Where the selection starts in the recently used list of `count` designs
// (the current one first): Next Design on the previous one (1), Previous
// Design on the least recently shown one (the last); -1 with fewer than
// two.
int switchStartIndex(int count, bool backward);

// The recently used order of `designs`: those of `recent` that are still
// open, most recent first, then any open one not in it yet, in the order
// given.
template <class T> QList<T> completedRecentOrder(const QList<T>& recent, const QList<T>& designs) {
  QList<T> order;
  for (const T& design : recent) {
    if (designs.contains(design) && !order.contains(design)) order.append(design);
  }
  for (const T& design : designs) {
    if (!order.contains(design)) order.append(design);
  }
  return order;
}

// `design` made the most recently shown: first in `recent`, once.
template <class T> void noteRecentlyShown(QList<T>& recent, const T& design) {
  recent.removeAll(design);
  recent.prepend(design);
}

// The Open Designs… list's search: the indexes of `names` that hold
// `search`, ignoring case and the spaces around it; every index for an
// empty search.
QList<int> openDesignsMatches(const QStringList& names, const QString& search);

// For each design of `names` (their files `paths`, empty for a design
// without a file) the folder its line shows: the folder of a design whose
// name another design in the list has too (ignoring case), so that the two
// can be told apart; empty for the others and for one without a file.
QStringList sameNameFolders(const QStringList& names, const QStringList& paths);

// A key event's key as a binding writes it: Backtab is Shift+Tab, the
// keypad's modifier left out.
QKeyCombination designSwitchKey(int key, Qt::KeyboardModifiers modifiers);
// Whether `binding` is that one key (a single combination; a sequence of
// several keys goes through its command's action, not here).
bool designSwitchKeyMatches(const QKeySequence& binding, int key, Qt::KeyboardModifiers modifiers);
// The modifier key whose release ends a switch started by a key with
// `modifiers`: Ctrl, else Alt; Qt::Key_unknown for a key with neither,
// which switches at once. Shift never ends a switch.
Qt::Key designSwitchHoldKey(Qt::KeyboardModifiers modifiers);

} // namespace mitcad
