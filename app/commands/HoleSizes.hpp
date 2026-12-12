// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <limits>
#include <optional>
#include <utility>

#include <QHash>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

// The Hole panel's fields that follow a screw size (mitcad#903,
// mitcad#980). Hole Tap Type Clearance takes a screw size and an ISO 273
// fit: the hole's Diameter and its counterbore's, countersink's and
// counterdrill's values come from the model's `hole_sizes` table. A tapped
// hole's counterbore and counterdrill come from the same table for the
// screw of its thread's nominal size (DIN 974-1; an ISO metric size the
// table has a row for), its countersink from its thread's major diameter.
// A field follows the size until the user types in it (or it holds an
// expression): it is then kept when the size changes and marked, its mark
// (FieldMark) saying "Typed: does not follow the size" with the action
// Reset to size. A size that has no value for a field (M24's countersink)
// clears it and marks it "No standard value for M24", never leaving the
// last size's value. Depth follows a counterbore or counterdrill the size
// fills while it is not typed: it is raised to the recess's depth plus the
// drill point when the recess would reach it. The definition keeps the
// values as plain values and names a clearance hole's size and fit
// (`clearance`). Logged for UI tests (app/COMMANDS.md, Hole).

// Hole Tap Type Clearance, and its Screw Size and Fit inputs.
extern const QString kClearance;
extern const QString kScrewSize;
extern const QString kFit;
// Its Screw Standard (mitcad#3034): Metric (ISO 273, DIN 974-1, ISO 10642
// and ISO 15065, 90° countersinks) or Inch (ASME B18.2.8's clearance holes
// Close, Normal and Loose, ASME B18.3's socket head counterbores and 82°
// flat head countersinks); the sizes and fits it offers. A hole's
// definition names only the size (`1/4`), its standard follows from it.
extern const QString kScrewFamily;
extern const QString kMetric;

extern const QString kNutPocket;
extern const QString kPocketNut;
extern const QString kPocketWidth;
extern const QString kPocketDepth;
extern const QString kPocketClearance;
extern const QString kPocketSeat;

bool nutPocket(const CommandState& state);

// Hole Tap Type Heat-Set Insert (mitcad#3865): a simple hole sized from
// the model's insert series (`hole_sizes`' `insert`) for its Screw
// Standard, Screw Size and Fit: the Fit's hole as its Diameter, the
// series' depth as its Depth, both editable and following the size until
// typed, as a clearance hole's fields; the definition names the size and
// fit (`insert`).
extern const QString kInsert;

bool insertHole(const CommandState& state);

// Hole Tap Type Rivet Nut (mitcad#4346): a simple hole for a blind rivet
// nut, sized from the model's rivet nuts (`hole_sizes`' `rivet_nut`, M4 to
// M10) for its Screw Size: the rivet nut's mounting hole as its Diameter,
// editable and following the size until typed, as a clearance hole's; no
// Screw Standard (metric only) and no Fit. The definition names the size
// (`rivet_nut`).
extern const QString kRivetNut;

bool rivetNutHole(const CommandState& state);

// A custom thread (mitcad#893): Thread Type Custom, and its Major Diameter
// input.
extern const QString kCustom;
extern const QString kThreadMajor;

bool customThread(const CommandState& state);

// A size of the `hole_sizes` table: its clearance holes by fit, its
// counterbore (a counterdrill's too) and countersink; NaN where it has
// none.
struct HoleSize {
  QString size;
  // `metric` or `inch` (mitcad#3034).
  QString family = QStringLiteral("metric");
  QHash<QString, double> clearance;
  double cbDiameter = std::numeric_limits<double>::quiet_NaN();
  double cbDepth = std::numeric_limits<double>::quiet_NaN();
  double cdAngle = std::numeric_limits<double>::quiet_NaN();
  double csDiameter = std::numeric_limits<double>::quiet_NaN();
  double csAngle = std::numeric_limits<double>::quiet_NaN();
  std::optional<std::pair<double, double>> nut;
  std::optional<std::pair<double, double>> thinNut;
  // The heat-set insert's hole (mitcad#3865): each fit's diameter and the
  // hole's depth, mm; none for a size the series lacks.
  struct Insert {
    QHash<QString, double> fits;
    double depth = std::numeric_limits<double>::quiet_NaN();
  };
  std::optional<Insert> insert;
  // The blind rivet nut's mounting hole (mitcad#4346), mm; NaN for a size
  // without a rivet nut.
  double rivetNut = std::numeric_limits<double>::quiet_NaN();
};

// A screw standard of the table (mitcad#3034): its name, its fits (an
// inch screw's Close, Normal and Loose are stored as fine, normal and
// coarse) and the size a hole starts at.
struct HoleSizeFamily {
  QString family;
  QString title;
  QVector<QPair<QString, QString>> fits;
  QString defaultSize;
};

struct HoleSizeTable {
  // Every standard's sizes, the metric ones first.
  QVector<HoleSize> sizes;
  QVector<QPair<QString, QString>> fits{{QStringLiteral("fine"), QStringLiteral("Fine")},
                                        {QStringLiteral("normal"), QStringLiteral("Normal")},
                                        {QStringLiteral("coarse"), QStringLiteral("Coarse")}};
  QString defaultFit = QStringLiteral("normal");
  QString defaultSize = QStringLiteral("M6");
  // The standards, Metric first (a model that names none: Metric alone,
  // with `fits` and `defaultSize`).
  QVector<HoleSizeFamily> families;
};

// The table, read once.
const HoleSizeTable& holeSizeTable(const CommandContext& context);
const HoleSize* holeSizeOf(const CommandContext& context, const QString& size);
// A screw standard of the table; Metric's for one it lacks (mitcad#3034).
const HoleSizeFamily& holeSizeFamily(const CommandContext& context, const QString& family);
// The standard of a size (`metric` for a size the table lacks).
QString holeSizeFamilyOf(const CommandContext& context, const QString& size);
// The table's name of a size as a definition writes it (mitcad#3078):
// `1/4` for `1/4-20` or `1/4-28 UNF`, `1 1/8` for `1-1/8`, `M6` for `m6`
// (the model reads the name, the `hole_sizes` query of the size); the size
// itself for one the table lacks.
QString holeSizeName(const CommandContext& context, const QString& size);
// A clearance hole loaded for editing (mitcad#3078): Screw Standard and
// Screw Size are its size's as the table names it (Inch and 1/4 for
// `1/4-20`), and the name as written is kept for savedScrewSize.
void loadScrewSize(const QString& written, CommandState& state, const CommandContext& context);
// The size a clearance hole's definition names: the Screw Size, or the
// name the hole was loaded with (`1/4-20`) while it is still that size.
QString savedScrewSize(const CommandState& state);
// The Screw Size's choices: the sizes of the state's Screw Standard.
QVector<QPair<QString, QString>> screwSizeChoices(const CommandState& state, const CommandContext& context);
// A new Screw Standard: a size of another standard gives way to the new
// one's first size (1/4 for Inch, M6 for Metric), and the fields follow
// it (but those typed).
void startScrewFamily(CommandState& state, const CommandContext& model);
// Heat-Set Insert's Screw Size choices (mitcad#3865): the sizes of the
// Screw Standard that the insert series has.
QVector<QPair<QString, QString>> insertSizeChoices(const CommandState& state, const CommandContext& context);
// Hole Tap Type Heat-Set Insert chosen: a simple hole, and a size the
// series lacks gives way to the standard's first size, else its first
// insert size (the fields are filled by the tap's followSizeAgain).
void startInsert(CommandState& state, const CommandContext& model);
// Rivet Nut's Screw Size choices (mitcad#4346): the metric sizes that have
// a rivet nut.
QVector<QPair<QString, QString>> rivetNutSizeChoices(const CommandContext& context);
// Hole Tap Type Rivet Nut chosen: a simple hole of a metric size, and a
// size without a rivet nut gives way to M6, else the first rivet nut size
// (the fields are filled by the tap's followSizeAgain).
void startRivetNut(CommandState& state, const CommandContext& model);

// What the size gives the fields in a state: the values (mm and degrees)
// of a clearance hole's Diameter and each recess's (all of them, the
// hidden types' too), a tapped hole's countersink and, where its thread's
// size has a screw, its counterbore and counterdrill; none for a simple
// hole. `missing`: the fields the size has no value for; `size` names it
// ("M24"); `bore`: a tapped hole's bore (its thread's minor diameter, NaN
// when unknown).
struct SizedFields {
  QVector<QPair<QString, double>> values;
  QStringList missing;
  QString size;
  double bore = std::numeric_limits<double>::quiet_NaN();
};
SizedFields sizedFields(const CommandState& state, const CommandContext& model);

// Fills the fields the size gives but those typed and those holding an
// expression (both then marked), clears and marks those it has no value
// for, and raises an untyped Depth to fit the recess; the log says which.
void fillSized(CommandState& state, const CommandContext& model);
// A new Hole Tap Type: every field follows the size again (but
// expressions) and is filled.
void followSizeAgain(CommandState& state, const CommandContext& model);
// A value typed in a field the size fills: it stays when the size changes.
std::function<void(CommandState&, const CommandContext&)> markTyped(const QString& id);
// A Depth typed (or dragged): kept when a recess would reach it.
void markDepthTyped(CommandState& state, const CommandContext& model);
// The state that says which fields and whether Depth were typed: Repeat
// sets it as the last OK left it (CommandDef::repeatState, mitcad#1845).
QStringList typedState();
// A hole loaded for editing: the fields whose stored values its size does
// not give (or expressions) count as typed, and so does its Depth.
void markLoaded(const QJsonObject& feature, CommandState& state, const CommandContext& context);
// A user preset applied (mitcad#3865, HolePresets.hpp): the fields whose
// values the size does not give count as typed (kept when the size
// changes), the others follow it; the Depth counts as typed.
void markApplied(CommandState& state, const CommandContext& context);

// A field's mark in a state: typed, or no standard value; none while it
// follows the size or the size does not fill it.
FieldMark sizeMark(const CommandState& state, const QString& id);
// Reset to size: the field follows the size again and is filled from it.
void resetToSize(const QString& id, CommandState& state, const CommandContext& model);

// A value input the size fills: marked typed when typed in, its mark and
// Reset to size.
InputDef sizedValueInput(const QString& id, const QString& label, ValueKind kind, const QString& defaultText);

} // namespace mitcad::cmd
