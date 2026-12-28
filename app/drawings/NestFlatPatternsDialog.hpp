// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QString>
#include <QStringList>

#include "../framework/SheetStockFields.hpp"

class QWidget;

namespace mitcad::drawings {

// A cut sheet of the design Nest Flat Patterns… may put the parts on: its
// uid, its name and the `cut_sheet` query's answer (its lengths, grain,
// offcut and kerf).
struct NestCutSheet {
  QString uid;
  QString name;
  QJsonObject answer;
};

// What Nest Flat Patterns… was asked (mitcad#2553, mitcad#7222): the cut
// sheet (a design's uid, or empty for a new one), the fields of the sheet
// (`width`, `height`, `grain`, `kerf`, null for From Rules, and `offcut`,
// null for none), those of the nesting (`gap`, `edge` and, when there are
// only so many, `sheets`), and the bodies with their copies and grain
// (`{"body", "count", "grain"}`).
struct NestChoice {
  QString cutSheet;
  QJsonObject sheet;
  QJsonObject nesting;
  QJsonArray bodies;
  int count = 0;
};

// Make › Laser's Nest Flat Patterns… (mitcad#2553, mitcad#7222,
// app/command-notes/sheet-cutting.md): the sheet-metal parts of the
// `sheet_metal_list` query (`rows`) with a check, their copies (as many as
// the design places, a part whose Flat Pattern cannot be developed shown
// with why and not offered) and their grain, those of `selected` (body
// uids) checked when any is, else all; the cut sheet (New Cut Sheet or one
// of `cutSheets`, whose material and kerf it shows), the sheet's size, how
// many there are, its grain, an offcut of `offcuts`, the spacing, the edge
// clearance and the kerf. The lengths are shown and typed in `unit`, the
// design's, or as expressions. Empty when cancelled. Logs "Nest Flat
// Patterns dialog opened: <n> part(s)".
std::optional<NestChoice> askNestFlatPatterns(QWidget* parent, const QJsonArray& rows,
                                              const QList<NestCutSheet>& cutSheets, const QStringList& selected,
                                              const QList<sheetstock::Offcut>& offcuts, const QString& unit);

} // namespace mitcad::drawings
