// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QList>
#include <QString>
#include <QStringList>

class QMenu;

namespace mitcad::drawings {

// Drawing views to another sheet (mitcad#6961), in the Drawings card's
// menu of a view's row and in the sheet's of a view or of several: the
// drawing's sheets by name (`sheets`, in their order) but the one every
// view is on already (`on`: each view's sheet, from 0). One such sheet is
// an entry of `menu` itself, "Move to Sheet2" (mitcad#7262); more are the
// submenu Move to Sheet ▸. `move` takes the sheet chosen, from 0. Answers
// the entry's text, a sheet's name as it is; adds nothing and answers an
// empty one when there is no other sheet. Logs the sheets offered, "Move
// to Sheet: Sheet2 | Sheet3".
QString addMoveToSheet(QMenu& menu, const QStringList& sheets, const QList<int>& on,
                       const std::function<void(int)>& move);

} // namespace mitcad::drawings
