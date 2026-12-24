// SPDX-License-Identifier: MIT
#include "CamDeburrPanel.hpp"

#include "CamToolpaths.hpp"
#include "commands/CommandSupport.hpp"

#include <cmath>

#include <QCoreApplication>

namespace mitcad::cam {
namespace {

QString tr(const char* text) { return QCoreApplication::translate("mitcad::cam", text); }

const QString kPicked = QStringLiteral("picked");
const QString kAllBut = QStringLiteral("all_but");
const QString kAll = QStringLiteral("all");
const QString kOutside = QStringLiteral("outside");
const QString kHoles = QStringLiteral("holes");

// The choices' texts, which the panel shows in the interface language.
[[maybe_unused]] const char* const kChoiceTexts[] = {
    QT_TRANSLATE_NOOP("Choice", "Break Only These"),
    QT_TRANSLATE_NOOP("Choice", "Break All but These"),
    QT_TRANSLATE_NOOP("Choice", "All Sharp Edges"),
    QT_TRANSLATE_NOOP("Choice", "Outside Edges Only"),
    QT_TRANSLATE_NOOP("Choice", "Hole Edges Only"),
};

bool holesLeft(const CommandState& state) { return state.checked(QStringLiteral("deburr_no_holes")); }

} // namespace

void appendDeburrRows(QVector<InputDef>& inputs, const DeburrAuto& worked) {
  const auto length = [worked](const char* key) {
    return [worked, key](const CommandState& state, const CommandContext& context) {
      const QJsonValue value = worked(key, state, context).value(QStringLiteral("value"));
      return value.isDouble() ? cmd::lengthText(value.toDouble(), context) : QString();
    };
  };
  const auto given = [](double mm) {
    return [mm](const CommandState&, const CommandContext& context) { return cmd::lengthText(mm, context); };
  };
  inputs.append(choiceInput(QStringLiteral("deburr_edges"), tr("Picked Edges"),
                            {{kPicked, QStringLiteral("Break Only These")},
                             {kAllBut, QStringLiteral("Break All but These")}},
                            kPicked)
                    .withoutMakeDefault()
                    .withVisible([](const CommandState& state) {
                      return !state.items(QStringLiteral("geometry")).isEmpty();
                    })
                    .withTooltip(tr("What the picks above mean: the only edges to break, or the ones to leave sharp")));
  inputs.append(choiceInput(QStringLiteral("deburr_only"), tr("Edges to Break"),
                            {{kAll, QStringLiteral("All Sharp Edges")},
                             {kOutside, QStringLiteral("Outside Edges Only")},
                             {kHoles, QStringLiteral("Hole Edges Only")}},
                            kAll)
                    .withTooltip(tr("All, all but the rims of holes and pockets, or the rims of round holes alone")));
  inputs.append(checkInput(QStringLiteral("deburr_no_holes"), tr("Exclude Circular Holes"))
                    .withTooltip(tr("Leaves the rims of round holes of the diameters below")));
  inputs.append(valueInput(QStringLiteral("deburr_hole_min"), tr("Smallest Hole Diameter"), ValueKind::Length, QString())
                    .withAuto(given(0.0))
                    .withVisible(holesLeft)
                    .withTooltip(tr("Round holes narrower than this are broken all the same")));
  inputs.append(valueInput(QStringLiteral("deburr_hole_max"), tr("Largest Hole Diameter"), ValueKind::Length, QString())
                    .withAuto(given(10.0))
                    .withVisible(holesLeft)
                    .withTooltip(tr("Round holes wider than this are broken all the same")));
  inputs.append(valueInput(QStringLiteral("deburr_min_angle"), tr("Minimum Edge Angle"), ValueKind::Angle, QString())
                    .withAutoFromModel([worked](const CommandState& state, const CommandContext& context) {
                      const QJsonValue value =
                          worked("deburr_min_angle", state, context).value(QStringLiteral("value"));
                      return value.isDouble() ? QStringLiteral("%1°").arg(shortNumber(value.toDouble())) : QString();
                    })
                    .withTooltip(tr("An edge is sharp when its two faces turn by at least this much; a square corner "
                                    "turns 90°")));
  inputs.append(valueInput(QStringLiteral("deburr_width"), tr("Break Width"), ValueKind::Length, QString())
                    .withAutoFromModel(length("deburr_width"))
                    .withTooltip(tr("How wide the broken edge is, seen from above")));
  inputs.append(valueInput(QStringLiteral("deburr_tip_offset"), tr("Tip Offset"), ValueKind::Length, QString())
                    .withAutoFromModel(length("deburr_tip_offset"))
                    .withAutoSource([worked](const CommandState& state, const CommandContext& context) {
                      const QString source =
                          worked("deburr_tip_offset", state, context).value(QStringLiteral("source")).toString();
                      return source == QStringLiteral("sharp_tip")  ? tr("Auto: 0.5 mm, to keep a sharp tip off the edge")
                             : source == QStringLiteral("flat_tip") ? tr("Auto: none, the tool's tip is flat")
                             : source == QStringLiteral("ball")     ? tr("Auto: none, a ball has no tip to keep off")
                                                                    : QString();
                    })
                    .withTooltip(tr("How far a chamfer mill's tip goes below the broken edge")));
  inputs.append(valueInput(QStringLiteral("deburr_passes"), tr("Number of Passes"), ValueKind::Unitless, QString())
                    .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("1"); })
                    .withTooltip(tr("How many times the tool goes along, each pass wider than the one before")));
  inputs.append(valueInput(QStringLiteral("deburr_clearance"), tr("Fixture Clearance"), ValueKind::Length, QString())
                    .withAutoFromModel(length("deburr_clearance"))
                    .withTooltip(tr("How far the tool and its holder keep from the setup's fixtures")));
}

void deburrFields(const CommandState& state, const DeburrValue& value, QJsonObject& kind, QString* why,
                  QString* input) {
  const auto refuse = [why, input](const QString& text, const char* id) {
    if (why->isEmpty()) {
      *why = text;
      *input = QString::fromLatin1(id);
    }
  };
  if (!state.items(QStringLiteral("geometry")).isEmpty() &&
      state.choice(QStringLiteral("deburr_edges")) == kAllBut) {
    kind.insert(QStringLiteral("edges"), kAllBut);
  }
  const auto put = [&](const char* id, const char* key, ValueKind valueKind, const QString& label, QJsonObject& into) {
    const QJsonValue v = value(id, valueKind, label);
    if (!v.isNull()) {
      into.insert(QLatin1String(key), v);
    }
  };
  put("deburr_width", "width", ValueKind::Length, tr("Break Width"), kind);
  put("deburr_tip_offset", "tip_offset", ValueKind::Length, tr("Tip Offset"), kind);
  put("deburr_min_angle", "min_angle", ValueKind::Angle, tr("Minimum Edge Angle"), kind);
  put("deburr_clearance", "clearance", ValueKind::Length, tr("Fixture Clearance"), kind);
  if (holesLeft(state)) {
    QJsonObject holes;
    put("deburr_hole_min", "min", ValueKind::Length, tr("Smallest Hole Diameter"), holes);
    put("deburr_hole_max", "max", ValueKind::Length, tr("Largest Hole Diameter"), holes);
    kind.insert(QStringLiteral("exclude_holes"), holes);
  }
  if (const QString only = state.choice(QStringLiteral("deburr_only")); only == kOutside || only == kHoles) {
    kind.insert(QStringLiteral("only"), only);
  }
  if (!state.text(QStringLiteral("deburr_passes")).trimmed().isEmpty()) {
    const double passes = state.value(QStringLiteral("deburr_passes"));
    if (!std::isfinite(passes) || std::lround(passes) < 1 || passes > 100.0) {
      refuse(tr("Number of Passes is a number from 1 to 100."), "deburr_passes");
    } else if (const int whole = static_cast<int>(std::lround(passes)); whole > 1) {
      kind.insert(QStringLiteral("passes"), whole);
    }
  }
}

void loadDeburr(CommandState& state, const QJsonObject& kind,
                const std::function<void(const char* id, const QJsonValue& value, ValueKind kind)>& load) {
  state.setChoice(QStringLiteral("deburr_edges"),
                  kind.value(QStringLiteral("edges")).toString() == kAllBut ? kAllBut : kPicked);
  load("deburr_width", kind.value(QStringLiteral("width")), ValueKind::Length);
  load("deburr_tip_offset", kind.value(QStringLiteral("tip_offset")), ValueKind::Length);
  load("deburr_min_angle", kind.value(QStringLiteral("min_angle")), ValueKind::Angle);
  load("deburr_clearance", kind.value(QStringLiteral("clearance")), ValueKind::Length);
  const QJsonValue holes = kind.value(QStringLiteral("exclude_holes"));
  state.setChecked(QStringLiteral("deburr_no_holes"), holes.isObject());
  load("deburr_hole_min", holes.toObject().value(QStringLiteral("min")), ValueKind::Length);
  load("deburr_hole_max", holes.toObject().value(QStringLiteral("max")), ValueKind::Length);
  state.setChoice(QStringLiteral("deburr_only"), kind.value(QStringLiteral("only")).toString(kAll));
  const int passes = kind.value(QStringLiteral("passes")).toInt(1);
  state.setText(QStringLiteral("deburr_passes"), passes > 1 ? QString::number(passes) : QString());
}

} // namespace mitcad::cam
