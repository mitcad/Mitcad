// SPDX-License-Identifier: MIT
#pragma once

// Assembly instructions (mitcad#7285; app/command-notes/
// assembly-instructions.md): what Create Drawing's kind Assembly
// Instructions asks for and keeps, the model's `add_assembly_instructions`
// command it makes, with the pages' texts in the application's language, and
// the choices of a base view's Step. Plain Qt Core.

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QString>
#include <QStringList>

class QSettings;

namespace mitcad::drawings {

// An exploded view instructions can be made of.
struct InstructionsView {
  QString name;
  int steps = 0;
};

// The component's exploded views of an `explode_views` answer, `first` (the
// one shown in 3D) before the others.
QList<InstructionsView> instructionsViews(const QJsonArray& views, const QString& component, const QString& first);

// What Create Drawing chose for assembly instructions: kept in the user's
// settings (`createDrawing/instructions…`) when a drawing of them is made.
struct InstructionsChoice {
  QString size = QStringLiteral("A4"); // as sheetSizeText gives it
  QString orientation = QStringLiteral("portrait");
  int stepsPerPage = 1;
  bool partsPage = true;
  bool cover = true;

  // The kept choice; a value never kept, or not one of the choices, as above.
  static InstructionsChoice load(QSettings& settings);
  void save(QSettings& settings) const;
};

// How many steps a page can have, in the dialog's order.
QList<int> stepsPerPageChoices();

// The pages' texts in the application's language, as the command takes them;
// `{n}` stands for the number.
QJsonObject instructionsWords();

// "<component> Instructions", with a number when that is taken.
QString instructionsNameFor(const QString& component, const QStringList& taken);

// The model's command for an exploded view.
QJsonObject instructionsCommand(const InstructionsChoice& choice, const QString& explode, const QString& name);

// A base view's Step (value, label): All Steps ("0"), then each step of the
// exploded view by the number the instructions give it (1 is put in place
// first) and its name.
QList<QPair<QString, QString>> explodeStepChoices(const QJsonArray& views, const QString& name);

} // namespace mitcad::drawings
