// SPDX-License-Identifier: MIT
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../framework/Command.hpp"

class QSettings;

namespace mitcad::cmd {

// The Hole panel's user presets (mitcad#3865): named sets of the panel's
// geometry choices and dimension values, kept in the user's profile
// (QSettings, `hole/user_presets`) for every design and after a restart.
// A preset holds the choices, the checks and the values of the inputs it
// is given (HolePresetField), never the placement, the bodies cut or
// another reference to a design: the Hole panel leaves those inputs out.
// A value is stored as the physical value it evaluated to with its unit
// (`{"value": 4, "unit": "mm"}`, an angle in degrees), not as the text or
// expression typed, so that a preset does not depend on the design it was
// saved in; applied, it is shown in the design's length unit. Applying a
// preset only fills the panel; a hole made with it keeps its own values,
// whatever later happens to the preset.

// One input a preset keeps: its id, its type (Choice, Check or Value) and
// a value's kind.
struct HolePresetField {
  QString id;
  InputDef::Type type = InputDef::Type::Value;
  ValueKind kind = ValueKind::Length;
};

// The choice, check and value inputs of a panel but those `leftOut`, in
// the panel's order.
QVector<HolePresetField> holePresetFields(const QVector<InputDef>& inputs, const QSet<QString>& leftOut);

// A state's preset: {"choices": {id: value}, "checks": {id: bool},
// "values": {id: {"value": number, "unit": "mm" | "deg" | ""}}}; a value
// that does not evaluate (an empty field) is left out.
QJsonObject holePresetOf(const CommandState& state, const QVector<HolePresetField>& fields);

// A physical value of a preset as a field's text in the design: a length
// in the design's unit (`0.1575 in`), an angle in degrees (`90°`), a
// number as it is. `unit` is the stored one ("mm", "in", "deg", "rad" or
// ""); `value` is set to the state's value (mm, radians); empty for a
// unit not known.
QString holePresetValueText(const QJsonObject& stored, ValueKind kind, const CommandContext& model, double& value);

// Puts a preset's choices, checks and values into a state, those of
// `fields` only (the choices and checks first); the ids set. A value is
// set as its text, its expression and its evaluated value, as the size
// fills a field (HoleSizes.cpp).
QStringList applyHolePreset(const QJsonObject& preset, const QVector<HolePresetField>& fields, CommandState& state,
                            const CommandContext& model);

// Why a name cannot be a preset's (empty, too long, or another preset's
// name when not `renaming` it), in words for the person; empty when it
// can.
QString holePresetNameProblem(const QString& name, const QStringList& names, const QString& renaming = QString());

// The User Preset row's options (mitcad#3934): `noPreset` labelled "None"
// in the interface language (the context Choice), then each preset of
// `names` with its name as the label exactly as the user saved it, in
// every language: a name is never looked up in a catalogue, so a preset
// named "Normal" or "Clearance" does not read as that choice's
// translation. The panel shows these labels as given (InputDef::choicesFor).
QVector<QPair<QString, QString>> holePresetChoices(const QStringList& names, const QString& noPreset);

// The presets kept in a settings store (the application's QSettings; a
// unit test's own file), in the order they were saved.
class HolePresetStore {
public:
  explicit HolePresetStore(QSettings& settings);
  QStringList names() const;
  // A preset's settings (holePresetOf); empty for a name not kept.
  QJsonObject preset(const QString& name) const;
  // Keeps a preset under the name, replacing one of that name in its
  // place, else after the others.
  void save(const QString& name, const QJsonObject& settings);
  // False when `from` is not kept or `to` is another preset's name.
  bool rename(const QString& from, const QString& to);
  bool remove(const QString& name);

private:
  QJsonArray read() const;
  void write(const QJsonArray& presets);
  QSettings& m_settings;
};

} // namespace mitcad::cmd
