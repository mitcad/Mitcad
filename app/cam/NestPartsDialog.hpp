// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QJsonArray>
#include <QList>
#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad::cam {

// A body of the design Nest Parts… offers: its uid, the occurrence path
// that places it ("O1/O4", empty for the root's) and its name as shown.
struct NestPartRow {
  QString body;
  QString occurrence;
  QString name;
};

// A closed sketch profile Nest Parts… offers as an offcut.
struct NestOffcut {
  QString sketch;
  QString region;
  QString label;
};

// A setup whose machine, post settings and operations the sheets' setups
// may copy.
struct NestTemplate {
  int id = 0;
  QString name;
};

// What Nest Parts… was asked (mitcad#3362): the `nest_parts` command's
// parts and stocks, the spacing and edge clearance, the job's thickness
// (0: the parts' most common), the template setup (0: none) and the
// copies asked for.
struct NestPartsChoice {
  QJsonArray parts;
  QJsonArray stocks;
  double spacing = 0.0;
  double edge = 0.0;
  double thickness = 0.0;
  int templateSetup = 0;
  int copies = 0;
};

// CNC › Setup › Nest Parts… (mitcad#3362, app/COMMANDS.md "Nest Parts"):
// the design's bodies with a check, their copies and their grain (those of
// `selected`, "body|occurrence" keys, checked when any is, else all); the
// stock sizes (a row each: width, height, how many, grain), an offcut of
// `offcuts` with its grain, the spacing, the clearance from the stock's
// edges, the job's thickness and the template setup of `templates`. The
// lengths are shown and typed in `unit`, the design's length unit
// (mitcad#6456), given back and kept for the next nest in mm. Empty
// when cancelled. Logs "Nest Parts dialog opened: <n> part(s)".
std::optional<NestPartsChoice> askNestParts(QWidget* parent, const QList<NestPartRow>& parts,
                                            const QStringList& selected, const QList<NestOffcut>& offcuts,
                                            const QList<NestTemplate>& templates, const QString& unit);

} // namespace mitcad::cam
