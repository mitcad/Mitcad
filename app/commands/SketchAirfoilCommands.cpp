// SPDX-License-Identifier: MIT
// Airfoil and Edit Airfoil in sketches (mitcad#6184, app/COMMANDS.md
// "Airfoils in sketches"): a section drawn from its values and kept as one
// object of the sketch (`sketch.airfoil`, `sketch.edit_airfoil`,
// reference/sketch-geometry.md "Airfoils in a sketch"). Both have the same
// rows (AirfoilInputs), and as sketch commands they preview by applying the
// change and taking it back, so that Cancel leaves neither geometry nor
// parameters. Edit Airfoil opens from a double-click on any of the
// airfoil's curves and points and from their right-click menu.
#include "Commands.hpp"

#include <cmath>
#include <functional>
#include <limits>

#include <QDebug>
#include <QJsonObject>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../framework/CommandRegistry.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/SketchModel.hpp"
#include "AirfoilInputs.hpp"
#include "CommandSupport.hpp"

namespace mitcad {
namespace {

using sketch::SketchController;

const QString kAirfoil = QStringLiteral("airfoil");
// Which airfoil Edit Airfoil's rows were filled from (its `id`).
const QString kOpened = QStringLiteral("opened");

// Where the section lies in the sketch: each row's id is its field in the
// commands and in the stored `placement`. They start as Insert Points
// starts an airfoil file.
QVector<InputDef> placementInputs() {
  return {
      valueInput(QStringLiteral("chord"), QObject::tr("Chord Length"), ValueKind::Length, QStringLiteral("100 mm"))
          .withHeading(QObject::tr("Position"))
          .withTooltip(QObject::tr("From the leading edge to the trailing edge"))
          .withStepMinimum(0.0, true),
      valueInput(QStringLiteral("incidence_angle"), QObject::tr("Incidence Angle"), ValueKind::Angle,
                 QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("Turns the section about its pivot; a positive angle raises the leading edge")),
      valueInput(QStringLiteral("pivot_ratio"), QObject::tr("Pivot"), ValueKind::Ratio, QStringLiteral("0 %"))
          .withTooltip(QObject::tr("The point of the chord that the position gives and the incidence turns about; "
                                   "0\u00a0%: leading edge")),
      valueInput(QStringLiteral("x"), QObject::tr("Position X"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Where the pivot is in the sketch")),
      valueInput(QStringLiteral("y"), QObject::tr("Position Y"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Where the pivot is in the sketch")),
  };
}

QVector<InputDef> airfoilInputs() {
  QVector<InputDef> rows = cmd::airfoilProfileInputs(QString(), QObject::tr("Profile"));
  rows += cmd::airfoilTrailingEdgeInputs(QString());
  rows += placementInputs();
  return rows;
}

// The rows' fields into `command`, or what a row still needs.
Built airfoilCommand(QJsonObject command, const CommandState& s) {
  Built refused;
  if (!cmd::addAirfoilProfile(command, s, QString(), refused) ||
      !cmd::addAirfoilTrailingEdge(command, s, QString(), refused)) {
    return refused;
  }
  for (const InputDef& row : placementInputs()) {
    const QString value = s.expression(row.id).trimmed();
    if (value.isEmpty()) {
      return Built::failure(QObject::tr("Give the value of %1.").arg(row.label), row.id);
    }
    command.insert(row.id, value);
  }
  return Built::of(command);
}

// "NACA 2412, trailing edge standard, chord 300 mm, incidence 3 deg, pivot
// 25 %, at 0 mm, 0 mm".
QString airfoilText(const CommandState& s) {
  const auto value = [&s](const char* id) { return s.expression(QLatin1String(id)); };
  QStringList parts{cmd::airfoilProfileText(s, QString()), cmd::airfoilTrailingEdgeText(s, QString())};
  parts << QStringLiteral("chord ") + value("chord") << QStringLiteral("incidence ") + value("incidence_angle")
        << QStringLiteral("pivot ") + value("pivot_ratio") << QStringLiteral("at ") + value("x") << value("y");
  return parts.join(QStringLiteral(", "));
}

// "(300.000, 0.000)", without a "-0.000".
QString placeText(const sketch::SketchModel& model, const QString& point) {
  const sketch::PointData* p = model.point(point);
  if (p == nullptr) {
    return QStringLiteral("(none)");
  }
  const auto coordinate = [](double v) { return QString::number(std::abs(v) < 5e-4 ? 0.0 : v, 'f', 3); };
  return QStringLiteral("(%1, %2)").arg(coordinate(p->at.x), coordinate(p->at.y));
}

// For the UI tests, what a preview drew: "Preview Airfoil drawn: k1, upper
// c31, lower c56, trailing edge c57, chord from (0.000, 0.000) to
// (300.000, 0.000), pivot (0.000, 0.000)" ("trailing edge none" when it is
// sharp).
std::function<void(const QJsonObject&)> previewLog(SketchController& c, const QString& name) {
  return [&c, name](const QJsonObject& answer) {
    const QJsonObject drawn = answer.value(QStringLiteral("airfoil")).toObject();
    if (drawn.isEmpty()) {
      return;
    }
    const auto id = [&drawn](const char* key) { return drawn.value(QLatin1String(key)).toString(); };
    const QString edge = id("trailing_edge");
    qDebug().noquote() << QStringLiteral("Preview %1 drawn: %2, upper %3, lower %4, trailing edge %5, chord from %6 "
                                         "to %7, pivot %8")
                              .arg(name, id("id"), id("upper"), id("lower"),
                                   edge.isEmpty() ? QStringLiteral("none") : edge,
                                   placeText(c.model(), id("leading_edge")), placeText(c.model(), id("chord_end")),
                                   placeText(c.model(), id("pivot")));
  };
}

// The airfoil Edit Airfoil works on, null when none is picked.
const sketch::AirfoilData* pickedAirfoil(SketchController& c, const CommandState& s) {
  const Selection& picked = s.items(kAirfoil);
  return picked.isEmpty() ? nullptr : c.model().airfoilOf(picked.first().name);
}

// The rows from the picked airfoil; the one they were filled from already
// keeps what was typed.
void fillFromPicked(SketchController& c, CommandState& s, const CommandContext& context) {
  const sketch::AirfoilData* airfoil = pickedAirfoil(c, s);
  if (airfoil == nullptr || s.object(kOpened).value(QStringLiteral("id")).toString() == airfoil->id) {
    return;
  }
  cmd::loadAirfoilProfile(s, QString(), airfoil->section, c.uid(), context);
  cmd::loadAirfoilTrailingEdge(s, QString(), airfoil->section, c.uid(), context);
  const QJsonObject placement = airfoil->section.value(QStringLiteral("placement")).toObject();
  for (const InputDef& row : placementInputs()) {
    if (row.valueKind == ValueKind::Ratio) {
      cmd::loadRatio(s, row.id, placement.value(row.id), c.uid(), context);
    } else {
      cmd::loadValue(s, row.id, placement.value(row.id), QJsonObject{{QStringLiteral("uid"), c.uid()}}, context);
    }
  }
  s.setObject(kOpened, {{QStringLiteral("id"), airfoil->id}});
}

} // namespace

void registerSketchAirfoilCommands(CommandRegistry& registry, SketchController& c) {
  CommandDef add;
  add.id = QStringLiteral("sketch.airfoil");
  add.name = QObject::tr("Airfoil");
  add.icon = QStringLiteral("airfoil");
  add.tooltip = QObject::tr("An airfoil section, standard or from a file, that follows its values");
  add.keywords = {QStringLiteral("naca"), QStringLiteral("wing section"), QStringLiteral("aerofoil"),
                  QStringLiteral("profile"), QStringLiteral("foil"), QStringLiteral("chord")};
  add.kind = CommandDef::Kind::Feature;
  add.mode = CommandDef::Mode::Sketch;
  add.sketchCommand = true;
  add.inputs = airfoilInputs();
  add.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    return airfoilCommand({{QStringLiteral("cmd"), QStringLiteral("sketch.airfoil")},
                           {QStringLiteral("sketch"), c.uid()}},
                          s);
  };
  add.sketchPreviewShown = previewLog(c, QStringLiteral("Airfoil"));
  add.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Added airfoil %1").arg(airfoilText(s));
  };
  registry.add(add);

  CommandDef edit;
  edit.id = QStringLiteral("sketch.edit_airfoil");
  edit.name = QObject::tr("Edit Airfoil");
  edit.icon = QStringLiteral("airfoil");
  edit.tooltip = QObject::tr("An airfoil's profile, trailing edge, chord length, incidence and position");
  edit.kind = CommandDef::Kind::Feature;
  edit.mode = CommandDef::Mode::Sketch;
  edit.sketchCommand = true;
  // Any curve or point of the airfoil stands for it as its upper surface,
  // which stays when a trailing edge that becomes sharp goes.
  edit.inputs = {selectionInput(kAirfoil, QObject::tr("Airfoil"), SelectKind::SketchCurve, 1, 1)
                     .withAccepts([&c](const SelectionItem& item) {
                       return item.owner == c.uid() && c.model().airfoilOf(item.name) != nullptr;
                     })
                     .withAlsoTakes(SelectKind::SketchPoint)
                     .withConvert([&c](const SelectionItem& item) {
                       const sketch::AirfoilData* airfoil =
                           item.owner == c.uid() ? c.model().airfoilOf(item.name) : nullptr;
                       return airfoil == nullptr ? item
                                                 : SelectionItem{SelectKind::SketchCurve, item.owner, airfoil->upper,
                                                                 QString(), item.occurrence};
                     })
                     .withTooltip(QObject::tr("The airfoil to change, by any of its curves"))};
  const QVector<InputDef> rows = airfoilInputs();
  QStringList values;
  for (const InputDef& row : rows) {
    if (row.type == InputDef::Type::Value) {
      values << row.id;
    }
  }
  // Picked in the panel after it opened: filled as from one selected
  // before, its values evaluated again.
  edit.inputs.first().withOnPick(
      [&c, values](const SelectionItem&, CommandState& s, const CommandContext& context) {
        const QJsonObject before = s.object(kOpened);
        fillFromPicked(c, s, context);
        if (s.object(kOpened) != before) {
          for (const QString& value : values) {
            s.setValue(value, std::numeric_limits<double>::quiet_NaN());
          }
        }
      },
      false);
  edit.inputs += rows;
  edit.init = [&c](CommandState& s, const CommandContext& context) { fillFromPicked(c, s, context); };
  edit.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const sketch::AirfoilData* airfoil = pickedAirfoil(c, s);
    if (airfoil == nullptr) {
      return Built::failure(QObject::tr("Pick an airfoil of the sketch."), kAirfoil);
    }
    return airfoilCommand({{QStringLiteral("cmd"), QStringLiteral("sketch.edit_airfoil")},
                           {QStringLiteral("sketch"), c.uid()},
                           {QStringLiteral("airfoil"), airfoil->id}},
                          s);
  };
  edit.sketchPreviewShown = previewLog(c, QStringLiteral("Edit Airfoil"));
  edit.describe = [&c](const CommandState& s, const CommandContext&) {
    const sketch::AirfoilData* airfoil = pickedAirfoil(c, s);
    return QStringLiteral("Edited airfoil %1, %2").arg(airfoil == nullptr ? QString() : airfoil->id, airfoilText(s));
  };
  registry.add(edit);
}

} // namespace mitcad
