// SPDX-License-Identifier: MIT
#pragma once
// What Isolate takes from the Browser (mitcad#4572, cloud report #1722):
// the items a row's menu acts on, a selection set's members and the bodies
// and placed components that isolating items shows. Plain Qt, read by
// BrowserController's menus and by the unit test browser_set_menu_row.
#include <QVector>

#include "BrowserPanel.hpp"
#include "../framework/Selection.hpp"

namespace mitcad {

// What isolating the items shows, each once: the body of each face, edge,
// vertex and body, in the occurrence picked, and each placed component's
// occurrence (not the root, which is everything already). Sketches,
// features, joints and construction geometry are left out.
Selection isolationTargetsOf(const Selection& items);

// The items a Browser row's menu entry acts on (Isolate, Transparent, Move,
// Copy): the body and component rows selected with the row, or the row
// alone when it is not one of them.
Selection menuRowItems(const Selection& selected, const SelectionItem& row);

// The items of a selection set's members (the rows the Browser shows under
// the set), each once; features and joints, which have no item, are left
// out. isolationTargetsOf takes what a set's Isolate shows of them.
Selection setMemberItems(const QVector<BrowserNode>& members);

} // namespace mitcad
