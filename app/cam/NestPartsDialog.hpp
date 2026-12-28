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

namespace mitcad::cam {

// A body of the design Nest Parts… offers: its uid, the occurrence path
// that places it ("O1/O4", empty for the root's), its name as shown, and
// whether it is a wing that is only its structure's reference
// (mitcad#7196): that one is cut only when it is chosen.
struct NestPartRow {
  QString body;
  QString occurrence;
  QString name;
  bool reference = false;
};

// A setup whose machine, post settings and operations the sheets' setups
// may copy.
struct NestTemplate {
  int id = 0;
  QString name;
};

// What Nest Parts… was asked (mitcad#3362): the `nest_parts` command's
// parts and stocks, the spacing and edge clearance and the job's thickness
// (null: the parts' most common), each a number of mm or an expression
// (mitcad#7222), the template setup (0: none) and the copies asked for.
struct NestPartsChoice {
  QJsonArray parts;
  QJsonArray stocks;
  QJsonValue spacing;
  QJsonValue edge;
  QJsonValue thickness;
  int templateSetup = 0;
  int copies = 0;
};

// CNC › Setup › Nest Parts… (mitcad#3362, app/command-notes/
// sheet-cutting.md): the design's bodies with a check, their copies and
// their grain (those of `selected`, "body|occurrence" keys, checked when any
// is, else all); the stock sizes (a row each: width, height, how many,
// grain), an offcut of `offcuts` with its grain, the spacing, the clearance
// from the stock's edges, the job's thickness and the template setup of
// `templates`. The lengths are shown and typed in `unit`, the design's
// length unit (mitcad#6456), or as expressions. `edited` is a nest of the
// `cam_nests` query to nest again (Edit Nest…, mitcad#7222), whose parts and
// values it starts with; empty for a new one. Empty when cancelled. Logs
// "Nest Parts dialog opened: <n> part(s)".
std::optional<NestPartsChoice> askNestParts(QWidget* parent, const QList<NestPartRow>& parts,
                                            const QStringList& selected, const QList<sheetstock::Offcut>& offcuts,
                                            const QList<NestTemplate>& templates, const QString& unit,
                                            const QJsonObject& edited = {});

} // namespace mitcad::cam
