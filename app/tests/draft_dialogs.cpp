// SPDX-License-Identifier: MIT
// The Quick Select and Image Adjust dialogs of 2D drafting (mitcad#5453):
// Quick Select asks the model again as its choices change (a stand-in that
// answers as drafting_quick_select_choices does), offers Current selection
// with a selection and makes it the default, shows a list of values or a
// field, and builds drafting_select's filter (exclude, append, Select All
// without a value); a refusal keeps it open and says why. Image Adjust
// keeps each slider and its number field together, tells every change once,
// Reset gives an image's or a PDF underlay's own defaults, and a PDF
// underlay's ranges are the model's.
#include "UnitTests.hpp"
#include "drawings/DraftImageAdjustDialog.hpp"
#include "drawings/DraftQuickSelectDialog.hpp"

#include <QCheckBox>
#include <QComboBox>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QList>
#include <QListWidget>
#include <QPair>
#include <QRadioButton>
#include <QSlider>
#include <QSpinBox>

#include <cstdio>

namespace {

QJsonArray named(const QList<QPair<QString, QString>>& entries, const char* idKey, const char* nameKey) {
  QJsonArray out;
  for (const auto& entry : entries) {
    out.append(QJsonObject{{QString::fromLatin1(idKey), entry.first}, {QString::fromLatin1(nameKey), entry.second}});
  }
  return out;
}

// What the model answers: a space of lines and circles, two selected; a
// circle's radius typed, a layer chosen from the drawing's two.
QJsonObject answer(const QJsonObject& asked) {
  const QString type = asked.value(QStringLiteral("type")).toString();
  const bool circle = type == QLatin1String("CIRCLE");
  QList<QPair<QString, QString>> properties = {{QStringLiteral("layer"), QStringLiteral("Layer")},
                                               {QStringLiteral("color"), QStringLiteral("Color")}};
  if (circle) {
    properties.append({QStringLiteral("radius"), QStringLiteral("Radius")});
  }
  QString property = asked.value(QStringLiteral("property")).toString();
  bool offered = false;
  for (const auto& entry : properties) {
    offered = offered || entry.first == property;
  }
  if (!offered) {
    property = QStringLiteral("layer");
  }
  const bool number = property == QLatin1String("radius");
  QList<QPair<QString, QString>> operators = {{QStringLiteral("equals"), QStringLiteral("Equals")},
                                              {QStringLiteral("not_equal"), QStringLiteral("Not Equal")}};
  if (number) {
    operators.append({QStringLiteral("greater_than"), QStringLiteral("Greater Than")});
  } else {
    operators.append({QStringLiteral("wildcard"), QStringLiteral("Wildcard Match")});
  }
  operators.append({QStringLiteral("select_all"), QStringLiteral("Select All")});
  QJsonArray values;
  if (property == QLatin1String("layer")) {
    values = QJsonArray{QStringLiteral("0"), QStringLiteral("Holes")};
  }
  const bool selection = asked.value(QStringLiteral("scope")).toString() == QLatin1String("selection");
  return QJsonObject{
      {QStringLiteral("selected"), 2},
      {QStringLiteral("types"),
       named(selection ? QList<QPair<QString, QString>>{{QStringLiteral("CIRCLE"), QStringLiteral("Circle")}}
                       : QList<QPair<QString, QString>>{{QStringLiteral("LINE"), QStringLiteral("Line")},
                                                        {QStringLiteral("CIRCLE"), QStringLiteral("Circle")}},
             "type", "name")},
      {QStringLiteral("type"), type.isEmpty() ? QJsonValue() : QJsonValue(type)},
      {QStringLiteral("properties"), named(properties, "id", "label")},
      {QStringLiteral("property"), property},
      {QStringLiteral("operators"), named(operators, "id", "label")},
      {QStringLiteral("values"), values},
  };
}

} // namespace

int draftDialogsTests() {
  using namespace mitcad::drawings;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_dialogs: %s\n", message);
      ++failures;
    }
  };

  // Quick Select.
  {
    QList<QJsonObject> asked;
    QString refusal = QStringLiteral("“reddish” is no color.");
    QList<QJsonObject> selected;
    DraftQuickSelectDialog dialog(
        [&asked](const QJsonObject& choices) {
          asked.append(choices);
          return answer(choices);
        },
        [&selected, &refusal](const QJsonObject& filter) {
          selected.append(filter);
          return refusal;
        });
    // Something is selected: Current selection is offered and chosen.
    check(dialog.scopeChoice()->count() == 2, "Entire drawing and Current selection are offered");
    check(dialog.scopeChoice()->currentData().toString() == QLatin1String("selection"),
          "Current selection is the default with a selection");
    check(!asked.isEmpty() && asked.last().value(QStringLiteral("scope")).toString() == QLatin1String("selection"),
          "the model is asked for the selection's choices");
    check(dialog.typeChoice()->count() == 2 && dialog.typeChoice()->currentIndex() == 0,
          "Multiple and the selection's one type, Multiple chosen");
    check(dialog.propertyList()->count() == 2 && dialog.propertyList()->currentRow() == 0,
          "every type's properties, Layer current");
    check(!dialog.valueChoice()->isHidden() && dialog.valueField()->isHidden(), "a layer is chosen from a list");
    check(dialog.valueChoice()->count() == 2 && dialog.valueChoice()->currentText() == QLatin1String("0"),
          "the drawing's layers offered");
    // The whole space: its types; the circle's radius, typed.
    dialog.scopeChoice()->setCurrentIndex(0);
    check(dialog.typeChoice()->count() == 3, "Multiple and the space's two types");
    dialog.typeChoice()->setCurrentIndex(dialog.typeChoice()->findData(QStringLiteral("CIRCLE")));
    check(asked.last().value(QStringLiteral("type")).toString() == QLatin1String("CIRCLE"),
          "the model is asked for a circle's choices");
    check(dialog.propertyList()->count() == 3, "a circle's own radius offered");
    dialog.propertyList()->setCurrentRow(2);
    check(asked.last().value(QStringLiteral("property")).toString() == QLatin1String("radius"),
          "the model is asked for the radius' operators");
    check(dialog.valueChoice()->isHidden() && !dialog.valueField()->isHidden(), "a radius is typed");
    const int greater = dialog.operatorChoice()->findData(QStringLiteral("greater_than"));
    check(greater >= 0 && dialog.operatorChoice()->itemText(greater) == QLatin1String("> Greater Than"),
          "an operator shown with its sign");
    dialog.operatorChoice()->setCurrentIndex(greater);
    dialog.valueField()->setText(QStringLiteral(" 2 "));
    dialog.excludeChoice()->setChecked(true);
    dialog.appendCheck()->setChecked(true);
    const QJsonObject filter = dialog.filter();
    check(filter == QJsonObject{{QStringLiteral("scope"), QStringLiteral("space")},
                                {QStringLiteral("type"), QStringLiteral("CIRCLE")},
                                {QStringLiteral("property"), QStringLiteral("radius")},
                                {QStringLiteral("operator"), QStringLiteral("greater_than")},
                                {QStringLiteral("value"), QStringLiteral("2")},
                                {QStringLiteral("apply"), QStringLiteral("exclude")},
                                {QStringLiteral("append"), true}},
          "the filter as drafting_select takes it");
    // Select All compares nothing: no value.
    dialog.operatorChoice()->setCurrentIndex(dialog.operatorChoice()->findData(QStringLiteral("select_all")));
    check(!dialog.valueField()->isEnabled(), "no value for Select All");
    check(!dialog.filter().contains(QStringLiteral("value")), "Select All's filter has no value");
    // A refusal keeps the dialog open and says why; then it selects.
    dialog.accept();
    check(selected.size() == 1, "OK selects");
    check(dialog.result() != QDialog::Accepted && !dialog.refusal()->isHidden() &&
              dialog.refusal()->text() == refusal,
          "a refusal is said in the dialog, which stays open");
    refusal.clear();
    dialog.accept();
    check(dialog.result() == QDialog::Accepted && dialog.refusal()->isHidden(), "OK closes once it has selected");
  }

  // Image Adjust.
  {
    DraftImageAdjustDialog image(DraftImageAdjustDialog::Kind::Image,
                                 QJsonObject{{QStringLiteral("brightness"), 60}, {QStringLiteral("fade"), 10}});
    QList<QJsonObject> told;
    QObject::connect(&image, &DraftImageAdjustDialog::changed, [&told](const QJsonObject& values) { told.append(values); });
    check(image.values() == QJsonObject{{QStringLiteral("brightness"), 60},
                                        {QStringLiteral("contrast"), 50},
                                        {QStringLiteral("fade"), 10}},
          "the first image's values, the default for what it lacks");
    check(image.number(QStringLiteral("fade")) != nullptr && image.number(QStringLiteral("fade"))->maximum() == 100,
          "an image's fade from 0 to 100");
    image.number(QStringLiteral("fade"))->setValue(80);
    check(image.slider(QStringLiteral("fade"))->value() == 80, "the slider follows its number");
    check(told.size() == 1 && told.last().value(QStringLiteral("fade")).toInt() == 80, "the change told once");
    image.slider(QStringLiteral("brightness"))->setValue(70);
    check(image.number(QStringLiteral("brightness"))->value() == 70, "the number follows its slider");
    check(told.size() == 2 && told.last().value(QStringLiteral("brightness")).toInt() == 70,
          "a slider's move told at once");
    image.setValues(DraftImageAdjustDialog::defaults(DraftImageAdjustDialog::Kind::Image));
    check(told.size() == 3 && told.last() == QJsonObject{{QStringLiteral("brightness"), 50},
                                                        {QStringLiteral("contrast"), 50},
                                                        {QStringLiteral("fade"), 0}},
          "Reset's values told once");

    DraftImageAdjustDialog pdf(DraftImageAdjustDialog::Kind::Pdf,
                               QJsonObject{{QStringLiteral("contrast"), 100}, {QStringLiteral("fade"), 0}});
    check(pdf.number(QStringLiteral("brightness")) == nullptr, "a PDF underlay has no brightness");
    check(pdf.number(QStringLiteral("fade"))->maximum() == 80 && pdf.number(QStringLiteral("contrast"))->minimum() == 20,
          "a PDF underlay's ranges are the model's");
    pdf.monochromeCheck()->setChecked(true);
    check(pdf.values() == QJsonObject{{QStringLiteral("contrast"), 100},
                                      {QStringLiteral("fade"), 0},
                                      {QStringLiteral("monochrome"), true}},
          "a PDF underlay's values");
    check(DraftImageAdjustDialog::defaults(DraftImageAdjustDialog::Kind::Pdf).value(QStringLiteral("contrast")).toInt() ==
              100,
          "a PDF underlay's contrast is 100 when attached");
  }
  return failures;
}

MITCAD_UNIT_TEST(draftDialogsTests);
