// SPDX-License-Identifier: MIT
#pragma once

#include <QCoreApplication>
#include <QDialog>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "ParameterField.hpp"

class QComboBox;
class QLabel;
class QTreeWidget;
class QWidget;

namespace mitcad {

// One use of a parameter as Where Used shows it (mitcad#3112): the
// `parameter_uses` query's use in words, no ids. `owner` is the feature
// ("Extrude1", "Extrude1 (suppressed)", "Sketch2 in Bracket" inside a
// component other than the root; "User Parameters" for a user
// parameter's formula, empty for another use), `use` the dimension, field
// or formula ("Length dimension d3", "Distance (d5)", "Distance 2 (d6)",
// "Formula of depth", "The suppression of Extrude2"), `value` the value or
// formula ("width / 2"), `reached` how ("Directly", "Through depth").
// Every word is the interface language's (mitcad#3308).
struct WhereUsedRow {
  QString owner;
  QString use;
  QString value;
  QString reached;
};
WhereUsedRow whereUsedRow(const QJsonObject& use);

// A dimension's or field's use's field in the interface language
// (mitcad#3308), from its `slot` (the model's `field` is English, for
// agents): a sketch dimension's kind ("Horizontal distance"), Extrude's
// fields by its panel's labels, a second side's as the second side's
// ("Distance 2", "Taper Angle 2", "Wall Thickness 2"), another feature's
// field by its name ("Bend Radius"; another one's second side: "Thickness
// of Side 2"). A slot whose name has no label keeps the model's words.
QString whereUsedField(const QJsonObject& use);

// The parameters a field's value lets Where Used choose from: those its
// expression refers to, then its own parameter (`own`, empty for none),
// each once and only those the design has (the `parameter_uses` query
// with `expression`). Empty when there is no source, the model cannot
// answer now, or the value refers to no parameter and has none of its own.
QStringList whereUsedParameters(const ParameterSource& source, const QString& expression,
                                const QString& own);

// Where Used… (mitcad#3112, GitHub mitcad/Mitcad#955): a read-only window
// listing every use of one parameter in the design, as the model gives it
// (the `parameter_uses` query): the sketch dimensions and the features'
// fields whose values refer to it, directly or through other parameters'
// formulas (with those parameters), the formulas of other parameters, and
// its other stored uses (bindings, CAM, the form, the configurations).
// With several parameters (a value that refers to more than one) the
// Parameter choice at the top picks the one shown. It only reads: the
// design, its undo history, the selection and an open command's input
// stay as they were. Edit Parameters' row menu, the right-click menu of
// every value field (ParameterField) and a sketch dimension's menu open
// the same window, so one parameter shows the same uses from each.
//
// Logged for UI tests: "Where used <name>: <n> use(s): <owner> | <use> |
// <value> | <reached>; ..." each time a parameter is shown, "Where used
// <name>: no use" for none, "Where used <name> failed: <why>".
class WhereUsedDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::WhereUsedDialog)

public:
  // `parameters`: the ones to choose from, the first shown.
  WhereUsedDialog(ParameterSource source, const QStringList& parameters, QWidget* parent = nullptr);
  // The parameter shown.
  QString parameter() const;
  // Shows another of the parameters to choose from.
  void showParameter(const QString& name);
  QSize sizeHint() const override;

private:
  void refresh();

  ParameterSource m_source;
  QComboBox* m_choice = nullptr;
  QLabel* m_summary = nullptr;
  QTreeWidget* m_list = nullptr;
  QLabel* m_empty = nullptr;
};

// Opens Where Used over `from`'s window for `parameters` (the first
// shown), with the parameter source of that window, and gives the keyboard
// back to `from` when it closes. False, and nothing opens, when there is
// no source or no parameter.
bool openWhereUsed(QWidget* from, const QStringList& parameters);

} // namespace mitcad
