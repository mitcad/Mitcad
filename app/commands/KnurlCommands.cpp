// SPDX-License-Identifier: MIT
// Knurl (mitcad#4614; reference/sweeps-surfaces.md "Knurls", app/COMMANDS.md "Knurl"):
// Solid › Modify, after Shell. A knurled band of DIN 82 / ISO 13444 on
// cylindrical faces: its Form (straight, diagonal left or right, crossed
// with raised or sunken points), its Pitch from the standard's series or
// typed, over the whole face or a Length from an Offset. The model rounds
// the teeth so that they close round the face and says how many in a
// remark, which the panel shows with the preview.
#include <cmath>

#include <QCoreApplication>
#include <QJsonArray>
#include <QRegularExpression>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const QString kCustom = QStringLiteral("custom");

const Choices kForms = {{QStringLiteral("straight"), QStringLiteral("Straight (RAA)")},
                        {QStringLiteral("diagonal_left"), QStringLiteral("Diagonal Left (RBL)")},
                        {QStringLiteral("diagonal_right"), QStringLiteral("Diagonal Right (RBR)")},
                        {QStringLiteral("crossed_raised"), QStringLiteral("Crossed, Raised Points (RGE)")},
                        {QStringLiteral("crossed_sunken"), QStringLiteral("Crossed, Sunken Points (RGV)")}};

// DIN 82's pitches (core/model/src/features/knurl.rs, STANDARD_PITCHES).
const char* const kSeries[] = {"0.5", "0.6", "0.8", "1", "1.2", "1.6"};

// The series as the panel offers it: the pitches as numbers, shown as they
// are, and Custom in the interface language (mitcad#3938).
Choices seriesChoices() {
  Choices choices;
  for (const char* pitch : kSeries) {
    const QString id = QString::fromLatin1(pitch);
    choices.append({id, id + QStringLiteral(" mm")});
  }
  choices.append({kCustom, QCoreApplication::translate("Choice", "Custom")});
  return choices;
}

bool custom(const CommandState& state) { return state.choice(QStringLiteral("series")) == kCustom; }

bool partial(const CommandState& state) { return !state.checked(QStringLiteral("full_length")); }

// The series' entry a pitch's expression is, if it is one ("1 mm", "1.2").
QString seriesOf(const QString& expression) {
  static const QRegularExpression number(QStringLiteral("^\\s*([0-9]*\\.?[0-9]+)\\s*(mm)?\\s*$"));
  const QRegularExpressionMatch match = number.match(expression);
  if (!match.hasMatch()) {
    return QString();
  }
  const double value = match.captured(1).toDouble();
  for (const char* pitch : kSeries) {
    if (std::abs(QString::fromLatin1(pitch).toDouble() - value) < 1e-9) {
      return QString::fromLatin1(pitch);
    }
  }
  return QString();
}

} // namespace

CommandDef knurlCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.knurl");
  def.name = QObject::tr("Knurl");
  def.icon = QStringLiteral("knurl");
  def.tooltip = QObject::tr("A knurled grip on the round side of a shaft: straight, diagonal or crossed");
  def.keywords = {QStringLiteral("knurling"), QStringLiteral("grip"),     QStringLiteral("DIN 82"),
                  QStringLiteral("ISO 13444"), QStringLiteral("diamond"), QStringLiteral("serration")};
  def.featureType = QStringLiteral("knurl");
  def.inputs = {
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face, 1, 0)
          .withTooltip(QObject::tr("Round sides of shafts: cylindrical faces on the outside"))
          .withAccepts([](const SelectionItem& item) { return item.geometry == QStringLiteral("cylinder"); })
          .withoutMeshes(),
      choiceInput(QStringLiteral("form"), QObject::tr("Form"), kForms, QStringLiteral("crossed_raised"))
          .withTooltip(QObject::tr("The grooves along the axis, winding left or right, or both crossing")),
      // The pitches are numbers, not words: shown as they are (withChoices).
      choiceInput(QStringLiteral("series"), QObject::tr("Pitch", "the spacing of a row"), {}, QStringLiteral("1"))
          .withChoices([](const CommandState&) { return seriesChoices(); })
          .withTooltip(QObject::tr("Across the grooves; the teeth are rounded to close round the face")),
      valueInput(QStringLiteral("pitch"), QObject::tr("Custom Pitch"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("A pitch outside the series, across the grooves"))
          .withVisible(custom),
      checkInput(QStringLiteral("full_length"), QObject::tr("Full Length"), true)
          .withTooltip(QObject::tr("The knurl covers the whole face; cleared: a band of Length")),
      valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("How long the knurled band is along the shaft's axis"))
          .withStepMinimum(0.0, true)
          .withVisible(partial),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the band starts from the face's end chosen in Measured From"))
          .withStepMinimum(0.0)
          .withVisible(partial),
      choiceInput(QStringLiteral("location"), QObject::tr("Measured From"),
                  {{QStringLiteral("high_end"), QStringLiteral("High End")},
                   {QStringLiteral("low_end"), QStringLiteral("Low End")}},
                  QStringLiteral("high_end"))
          .withTooltip(QObject::tr("The end of the face the offset is measured from"))
          .withVisible(partial),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    QJsonArray faces;
    for (const SelectionItem& item : state.items(QStringLiteral("faces"))) {
      faces.append(item.reference());
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("knurl")},
                  {QStringLiteral("faces"), faces},
                  {QStringLiteral("form"), state.choice(QStringLiteral("form"))}};
    const QString series = state.choice(QStringLiteral("series"));
    result.def.insert(QStringLiteral("pitch"),
                      series == kCustom ? state.expression(QStringLiteral("pitch")) : series + QStringLiteral(" mm"));
    if (partial(state)) {
      result.def.insert(QStringLiteral("length"), state.expression(QStringLiteral("length")));
      if (nonZero(state, QStringLiteral("offset"))) {
        result.def.insert(QStringLiteral("offset"), state.expression(QStringLiteral("offset")));
      }
      if (state.choice(QStringLiteral("location")) != QStringLiteral("high_end")) {
        result.def.insert(QStringLiteral("location"), state.choice(QStringLiteral("location")));
      }
    }
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    Selection faces;
    for (const QJsonValue& face : feature.value(QStringLiteral("faces")).toArray()) {
      faces.append(itemOf(face, context));
    }
    state.setItems(QStringLiteral("faces"), faces);
    state.setChoice(QStringLiteral("form"), feature.value(QStringLiteral("form")).toString(QStringLiteral("crossed_raised")));
    loadValue(state, QStringLiteral("pitch"), feature.value(QStringLiteral("pitch")), feature, context);
    // A pitch of the series stays the series' entry; any other (a
    // parameter, an expression) is Custom.
    const QString series = seriesOf(state.expression(QStringLiteral("pitch")));
    state.setChoice(QStringLiteral("series"), series.isEmpty() ? kCustom : series);
    const bool part = feature.contains(QStringLiteral("length"));
    state.setChecked(QStringLiteral("full_length"), !part);
    loadValue(state, QStringLiteral("length"), feature.value(QStringLiteral("length")), feature, context);
    loadValue(state, QStringLiteral("offset"), feature.value(QStringLiteral("offset")), feature, context);
    state.setChoice(QStringLiteral("location"),
                    feature.value(QStringLiteral("location")).toString(QStringLiteral("high_end")));
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    for (const QJsonValue& face : feature.value(QStringLiteral("faces")).toArray()) {
      if (!isShowable(face, context)) {
        return false;
      }
    }
    return true;
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added knurl (%1)").arg(label(kForms, state.choice(QStringLiteral("form"))));
  };
  return def;
}

} // namespace mitcad::cmd
