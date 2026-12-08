// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <limits>
#include <optional>

#include <QHash>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// Remembered values of command panels (mitcad#1028, app/COMMANDS.md
// "Remembered values"): a value, choice or check input marked so
// (InputDef::withRemembered; choices since mitcad#1868, checks since
// mitcad#3642: "on" or "off") starts a new
// feature's panel with what was given in it on that command's last OK,
// from any design, kept in the local settings ("commands/<command
// id>/<input id>", commands/solid.fillet/radius=3 mm,
// commands/sheet.flange/position=outside: a choice's option id).
// Editing a feature and Cancel keep nothing. Plain Qt Core: CommandSession
// asks and tells it, and tests use it without a panel.

// Whether panels remember values: on unless MITCAD_REMEMBER_PANEL_VALUES
// is 0, which the UI test libraries set, so that a value given in one step
// never changes where a later step's panel starts; a test of the
// remembered values sets it to 1.
bool panelValuesRemembered();

// The settings key of an input's remembered value.
QString rememberedValueKey(const QString& command, const QString& input);

// What is kept of a field: its expression ("3 mm", also for a bare "3"
// typed where the expression got the document's unit), or its text when it
// has no expression yet, without the name of a parameter it names
// ("r = 3 mm" keeps "3 mm": the next feature would name another parameter
// the same); empty when there is nothing to keep.
QString rememberedText(const QString& text, const QString& expression);

// The remembered value of an input; empty when none is kept.
QString rememberedValue(const QString& command, const QString& input);

// Where a new feature's panel starts an input marked to remember.
struct PanelStart {
  QString text;           // what the field starts with (a choice: its option id)
  QString remembered;     // the remembered value, empty when none is kept
  bool fromMemory = false; // text is the remembered value
};

// The remembered value when one is kept and `evaluates` takes it (an
// expression of the design at hand: a parameter it names is there),
// otherwise the default, without an error.
PanelStart panelStartText(const QString& command, const QString& input, const QString& defaultText,
                          const std::function<bool(const QString&)>& evaluates);

// A choice marked to remember (mitcad#1868): the option kept on the
// command's last OK when the choice offers it here (`offered`, the
// options' ids), otherwise the default, without an error.
PanelStart panelStartChoice(const QString& command, const QString& input, const QString& defaultChoice,
                            const QStringList& offered);

// A check marked to remember (mitcad#3642: Extrude's Manual Profile
// Selection): "on" or "off" (rememberedCheckText) as kept on the
// command's last OK, otherwise the default's, without an error.
PanelStart panelStartCheck(const QString& command, const QString& input, bool defaultChecked);

// The text a check is kept as: "on" or "off".
QString rememberedCheckText(bool checked);

// A panel ended: on a new feature's OK (committed, not editing) the fields
// given, (input id, rememberedText, a choice's option id or a check's
// rememberedCheckText) pairs, are
// kept, an empty text left as it was; Cancel or an edit keeps nothing.
void rememberPanelValues(const QString& command, const QVector<QPair<QString, QString>>& fields,
                         bool committed, bool editing);

// A panel's settings kept by size (mitcad#1298, app/COMMANDS.md
// "Remembered values"): a new feature's OK keeps every value, choice and
// check of its panel with the size it was made for (CommandDef::settingsKey:
// Thread's first cylindrical face, its diameter and side); the next panel
// of the command whose size matches starts from them. One set per
// command, the last OK's, in the local settings beside the remembered
// values ("commands/<command id>/last_settings/…"), from any design.

// The size a panel's settings are kept with: a diameter in mm and a side
// ("internal", "external").
struct PanelSizeKey {
  double diameter = 0.0;
  QString side;
  // "Ø8.5 internal", the diameter to 0.001 mm.
  QString text() const;
  // The same side and diameters within 0.001 mm.
  bool matches(const PanelSizeKey& other) const;
};

// A remembered length in another design's unit (mitcad#3032, app/COMMANDS.md
// "Remembered values"): beside a length input's remembered text, the
// design unit it was given in and its value in mm
// ("commands/<command id>/lengths/<input id>/unit" and ".../mm"), so that
// a new panel in a design of another unit starts at the same length, in
// its own unit: a 2 mm radius (also a bare 2 typed in a design in mm)
// opens as 0.0787401575 in.
struct RememberedLength {
  QString unit;                                             // the design's unit on that OK
  double millimetres = std::numeric_limits<double>::quiet_NaN(); // the value, NaN when unknown
};

// A panel's settings: input id -> the value's rememberedText, the choice's
// option id, the check's state.
struct PanelSettings {
  PanelSizeKey key;
  QHash<QString, QString> values;
  QHash<QString, QString> choices;
  QHash<QString, bool> checks;
  // A length value's design unit and size in mm (mitcad#3065), so that a
  // panel in a design of another unit starts at the same length
  // (keptLengthText); kept as "lengths/<id>/unit" and ".../mm".
  QHash<QString, RememberedLength> lengths;
  // Repeat's only (CommandDef::repeatState, mitcad#1845): the state beside
  // the inputs that says what was set by hand, by key; never kept in the
  // local settings.
  QHash<QString, QJsonObject> stateObjects;
  QHash<QString, bool> stateChecks;
  // And a hidden text input's (mitcad#3027: Constraint's holder).
  QHash<QString, QString> stateTexts;
};

// The settings group of a command's kept settings.
QString panelSettingsGroup(const QString& command);

// A panel ended: on a new feature's OK (committed, not editing) its
// settings replace those kept for the command, whatever size those were;
// Cancel or an edit keeps nothing. Settings without a side are not kept.
void keepPanelSettings(const QString& command, const PanelSettings& settings, bool committed, bool editing);

// The settings kept for a command; none when no OK kept any.
std::optional<PanelSettings> keptPanelSettings(const QString& command);

// The input ids whose value, choice or check differs between two sets of
// settings (one that only one of them has counts), sorted.
QStringList changedSettings(const PanelSettings& from, const PanelSettings& to);

// A panel ended: on a new feature's OK (committed, not editing) each length
// input's unit and value given, (input id, length) pairs, are kept beside
// its remembered text (an empty unit keeps nothing); Cancel or an edit
// keeps nothing.
void rememberPanelLengths(const QString& command, const QVector<QPair<QString, RememberedLength>>& lengths,
                          bool committed, bool editing);

// The unit and value kept beside an input's remembered text; none when
// none is kept (a value remembered before mitcad#3032).
std::optional<RememberedLength> rememberedLength(const QString& command, const QString& input);

// A remembered length's text for a new panel in a design in `unit`:
// - an expression that names parameters (`references`): as remembered;
// - a plain length in the unit it was given in ("2 mm", "2" with `kept`'s
//   unit mm) and that unit is not `unit`: the same length in `unit`
//   (exactLengthText: "0.0787401575 in"); a value remembered without
//   `kept` counts its written unit as the design's;
// - a plain length written in another unit than its design's (5 mm typed
//   in a design in inches): as remembered, the unit was chosen;
// - another expression without parameters ("2 + 1") given in another
//   unit: `kept`'s value in `unit`;
// - anything else (the same unit, a bare number without `kept`): as
//   remembered.
QString rememberedLengthText(const QString& remembered, const std::optional<RememberedLength>& kept,
                             const QString& unit, bool references);

// A length value of kept settings (Thread's by size, Repeat's) for a panel
// in a design in `unit` (mitcad#3065): rememberedLengthText of its text
// with the unit and size kept beside it (`settings.lengths`); settings kept
// before mitcad#3065 have none, their written unit counts as the design's.
QString keptLengthText(const PanelSettings& settings, const QString& input, const QString& unit, bool references);

} // namespace mitcad
