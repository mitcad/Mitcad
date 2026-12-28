// SPDX-License-Identifier: MIT
#pragma once

// The rows of an airfoil's profile in a command panel (mitcad#6184,
// app/COMMANDS.md "Airfoil profile rows"), shared by the sketch's Airfoil
// and a wing's root and tip: the Profile Type (shown once there is more
// than one), the Designation and the type's values, ratios in percent; and
// the trailing edge's rows, on their own, as a wing has one trailing edge
// for its root and tip. The designation is a preset: typed, it sets the
// values, leaves the formulas and names those that give another value, with
// a button that replaces them; a change of type names the formulas it has no
// rows for. The rules are the model's
// (`airfoil_profile`, mitcad_sketch::airfoil); nothing here knows a code.
//
// A profile from a coordinate file (mitcad#6186) has a file instead of
// values: its path is typed or chosen, the file is read once, by the model
// from its text, and the section the model answered is what the definition
// takes, so that neither a recompute nor an edit needs the file. The row
// below it says what was read, how far the curves are from the points at
// the present chord, and what the reader skipped.
//
// A panel adds the rows under a prefix of its own for each profile it has
// ("" for one, "root_" and "tip_" for two), so their ids do not meet:
// `<prefix>profile_type`, `<prefix>designation`, `<prefix>thickness_ratio`.

#include <functional>
#include <vector>

#include <QJsonObject>
#include <QString>
#include <QVector>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

// A value of a type of profile: its field in the model's definition, which
// is also its row's id after the prefix. Types that share a field share
// its row.
struct AirfoilField {
  QString id;
  const char* label = "";   // in English, translated in the context QObject
  const char* tooltip = ""; // likewise
  QString initial;          // of a new airfoil
  ValueKind kind = ValueKind::Ratio;
  // Instead of a value (mitcad#6187): a choice of these, the same text in
  // the definition and in the row (types that share the row can have others),
  // or with `check` a check mark.
  std::vector<QString> options{};
  bool check = false;
};

// A type of profile, a variant of the model's AirfoilProfile. Another
// family is another entry of airfoilTypes().
struct AirfoilType {
  QString id;    // `type` in the definition
  QString label; // of the Profile Type row, translated in the context Choice
  std::vector<AirfoilField> fields;
  bool designation = true; // has a Designation row
  bool file = false;       // has the rows of a coordinate file
};
const std::vector<AirfoilType>& airfoilTypes();

// The rows under `prefix`, the first one with `heading` when it is not
// empty; `shown` (none: always) hides them all, as a wing's tip that
// follows its root does. `chord` is the panel's value row of the profile's
// chord, for the deviation of a file's section in the design's unit; or the
// chord itself, in mm, where no one row always has it (NaN: none yet).
using AirfoilChord = std::function<double(const CommandState&)>;
QVector<InputDef> airfoilProfileInputs(const QString& prefix, const QString& heading,
                                       std::function<bool(const CommandState&)> shown, const AirfoilChord& chord);
QVector<InputDef> airfoilProfileInputs(const QString& prefix, const QString& heading = QString(),
                                       std::function<bool(const CommandState&)> shown = nullptr,
                                       const QString& chord = QStringLiteral("chord"));

// The rows' `profile` into a definition or a command, as the model's
// commands take it:
//   "profile": {"type": "naca_four_digit", "camber_ratio": "2 %",
//               "camber_position_ratio": "40 %", "thickness_ratio": "Thick"}
// and of a file the section as the model answered or stored it:
//   "profile": {"type": "file", "name": "…", "points": 61, "deviation": …,
//               "upper": […], "lower": […]}
// False with `result`'s error and row set when a row still needs something.
bool addAirfoilProfile(QJsonObject& def, const CommandState& state, const QString& prefix, Built& result);

// A stored airfoil's `profile` (`stored` has it, its values parameter names
// as the `feature` query and the `sketch` query's `airfoils` give them)
// into the rows: the parameters of the feature
// `owner` by their expressions, others by name, and the designation when
// the values are exactly one's. A file's section is kept as it is, with no
// path: a file chosen then replaces it, and clearing the path returns to it.
void loadAirfoilProfile(CommandState& state, const QString& prefix, const QJsonObject& stored, const QString& owner,
                        const CommandContext& context);

// The trailing edge's rows, Trailing Edge and, with Custom Thickness, Edge
// Thickness (`<prefix>trailing_edge`, `<prefix>trailing_edge_thickness`);
// `shown` as airfoilProfileInputs has it.
QVector<InputDef> airfoilTrailingEdgeInputs(const QString& prefix,
                                            std::function<bool(const CommandState&)> shown = nullptr);
// Its rows' `trailing_edge` into a definition or a command:
//   "trailing_edge": {"type": "custom", "thickness": "1 mm"}
// and back from a stored one, as the profile's.
bool addAirfoilTrailingEdge(QJsonObject& def, const CommandState& state, const QString& prefix, Built& result);
void loadAirfoilTrailingEdge(CommandState& state, const QString& prefix, const QJsonObject& stored,
                             const QString& owner, const CommandContext& context);

// A stored ratio into a value row of the kind Ratio, a plain number in
// percent; the parameter's name goes with the row as in loadValue().
void loadRatio(CommandState& state, const QString& key, const QJsonValue& slot, const QString& owner,
               const CommandContext& context);

// What the log says of the profile, "NACA 2412" or its values,
// "camber_ratio 2 %, …", or "file ROOT SECTION", and of the trailing edge,
// "trailing edge standard".
QString airfoilProfileText(const CommandState& state, const QString& prefix);
QString airfoilTrailingEdgeText(const CommandState& state, const QString& prefix);

} // namespace mitcad::cmd
