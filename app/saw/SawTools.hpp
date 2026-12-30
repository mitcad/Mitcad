// SPDX-License-Identifier: MIT
// The Saw tab's tools (app/command-notes/saw-plan.md): solids that are
// plates made into sheet parts, the saw plan of the design's sheet parts,
// and the search for a size that takes fewer sheets. The model finds the
// plates and lays the plans out (core/model-api/src/plates.rs and
// cut_sheets/saw.rs); this asks and shows.
#pragma once

#include <functional>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad {

class DocumentHost;

namespace saw {

// Highlights these bodies (uids) in the view; none: takes it away.
using HoverBodies = std::function<void(const QStringList& bodies)>;

// Convert Solids to Sheet Parts…: the design's solids by what they are,
// the plates checked by thickness and material, and the checked ones
// converted in one undo step. `selected` (body uids): those alone checked
// when any of them can be converted. Says what was done in the status bar.
// Whether a solid was converted.
bool convertSolids(QWidget* parent, DocumentHost& host, const QStringList& selected, const HoverBodies& hover);

// Saw Plan…: asks the sheets, the saw and the parts of a new plan, or of
// `drawing` as it has them, and lays it out. The plan's uid; empty when
// cancelled or refused.
QString editPlan(QWidget* parent, DocumentHost& host, const QString& drawing, const HoverBodies& hover);

// Lays `drawing` out again from the design as it is now.
bool computeAgain(DocumentHost& host, const QString& drawing);

// Find Savings…: a parameter's values tried and how many sheets `drawing`
// takes at each; the value taken sets the parameter and lays the plan out
// again in one undo step.
bool findSavings(QWidget* parent, DocumentHost& host, const QString& drawing);

// --- Shared words ------------------------------------------------------------

// A length in the design's unit with its symbol: "12 mm".
QString lengthText(double millimetres, const QString& unit);
// "2145 × 605 mm".
QString sizeText(double length, double width, const QString& unit);
// "Plywood, 12 mm", or "12 mm" of no material.
QString groupText(const QString& material, double thickness, const QString& unit);
// How many sheets a group takes and whether that is the fewest there can
// be: "8 sheets, the fewest possible", "9 sheets, at least 8 needed".
QString sheetsText(int count, int bound);

} // namespace saw
} // namespace mitcad
