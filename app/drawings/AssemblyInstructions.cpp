// SPDX-License-Identifier: MIT
#include "AssemblyInstructions.hpp"

#include <QCoreApplication>
#include <QJsonValue>
#include <QSettings>

#include "DrawingTemplates.hpp"

namespace mitcad::drawings {
namespace {

struct Text {
  Q_DECLARE_TR_FUNCTIONS(AssemblyInstructions)
};

const QString kSize = QStringLiteral("createDrawing/instructionsSize");
const QString kOrientation = QStringLiteral("createDrawing/instructionsOrientation");
const QString kStepsPerPage = QStringLiteral("createDrawing/instructionsStepsPerPage");
const QString kPartsPage = QStringLiteral("createDrawing/instructionsPartsPage");
const QString kCover = QStringLiteral("createDrawing/instructionsCover");

} // namespace

QList<InstructionsView> instructionsViews(const QJsonArray& views, const QString& component, const QString& first) {
  const QString of = component.isEmpty() ? QStringLiteral("C0") : component;
  QList<InstructionsView> out;
  for (const QJsonValue& value : views) {
    const QJsonObject view = value.toObject();
    if (view.value(QStringLiteral("component")).toString() != of) {
      continue;
    }
    InstructionsView entry;
    entry.name = view.value(QStringLiteral("name")).toString();
    entry.steps = static_cast<int>(view.value(QStringLiteral("steps")).toArray().size());
    if (entry.name == first) {
      out.prepend(entry);
    } else {
      out.append(entry);
    }
  }
  return out;
}

InstructionsChoice InstructionsChoice::load(QSettings& settings) {
  InstructionsChoice out;
  const QString size = settings.value(kSize, out.size).toString();
  if (!size.isEmpty()) {
    out.size = size;
  }
  const QString orientation = settings.value(kOrientation, out.orientation).toString();
  if (orientation == QStringLiteral("landscape")) {
    out.orientation = orientation;
  }
  const int steps = settings.value(kStepsPerPage, out.stepsPerPage).toInt();
  if (stepsPerPageChoices().contains(steps)) {
    out.stepsPerPage = steps;
  }
  out.partsPage = settings.value(kPartsPage, out.partsPage).toBool();
  out.cover = settings.value(kCover, out.cover).toBool();
  return out;
}

void InstructionsChoice::save(QSettings& settings) const {
  settings.setValue(kSize, size);
  settings.setValue(kOrientation, orientation);
  settings.setValue(kStepsPerPage, stepsPerPage);
  settings.setValue(kPartsPage, partsPage);
  settings.setValue(kCover, cover);
}

QList<int> stepsPerPageChoices() { return {1, 2, 4, 6}; }

QJsonObject instructionsWords() {
  // {n} stays as it is in every language: the model writes the number there.
  return {{QStringLiteral("step"), Text::tr("Step {n}")},
          {QStringLiteral("parts"), Text::tr("Parts needed")},
          {QStringLiteral("page"), Text::tr("Page {n}")},
          {QStringLiteral("count"), Text::tr("{n} x")},
          {QStringLiteral("number"), Text::tr("No. {n}")},
          {QStringLiteral("actual_size"),
           Text::tr("Fasteners are drawn at actual size (1:1): lay yours on the page to tell them apart")},
          {QStringLiteral("scale"), Text::tr("Scale {n}")},
          {QStringLiteral("cover"), Text::tr("Cover")}};
}

QString instructionsNameFor(const QString& component, const QStringList& taken) {
  const QString name = Text::tr("%1 Instructions").arg(component);
  if (!taken.contains(name)) {
    return name;
  }
  for (int n = 2;; ++n) {
    const QString numbered = QStringLiteral("%1 %2").arg(name).arg(n);
    if (!taken.contains(numbered)) {
      return numbered;
    }
  }
}

QJsonObject instructionsCommand(const InstructionsChoice& choice, const QString& explode, const QString& name) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_assembly_instructions")},
                      {QStringLiteral("explode"), explode},
                      {QStringLiteral("size"), sheetSizeValue(choice.size)},
                      {QStringLiteral("orientation"), choice.orientation},
                      {QStringLiteral("steps_per_page"), choice.stepsPerPage},
                      {QStringLiteral("parts_page"), choice.partsPage},
                      {QStringLiteral("cover"), choice.cover},
                      {QStringLiteral("words"), instructionsWords()}};
  if (!name.isEmpty()) {
    command.insert(QStringLiteral("name"), name);
  }
  return command;
}

QList<QPair<QString, QString>> explodeStepChoices(const QJsonArray& views, const QString& name) {
  QList<QPair<QString, QString>> out{{QStringLiteral("0"), Text::tr("All Steps")}};
  if (name.isEmpty()) {
    return out;
  }
  for (const QJsonValue& value : views) {
    const QJsonObject view = value.toObject();
    if (view.value(QStringLiteral("name")).toString() != name) {
      continue;
    }
    const QJsonArray steps = view.value(QStringLiteral("steps")).toArray();
    // From the view's last step, which is put in place first.
    for (qsizetype i = steps.size(); i-- > 0;) {
      const QJsonObject step = steps.at(i).toObject();
      const QString number = QString::number(step.value(QStringLiteral("instruction")).toInt());
      out.append({number, QStringLiteral("%1: %2").arg(number, step.value(QStringLiteral("name")).toString())});
    }
  }
  return out;
}

} // namespace mitcad::drawings
