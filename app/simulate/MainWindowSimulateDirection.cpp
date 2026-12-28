// SPDX-License-Identifier: MIT
// Where a Force, a Remote Load's force or a Bearing Load points (mitcad#6149;
// app/COMMANDS.md "The Simulate workspace: load cases, forces by geometry,
// reactions and the mesh before the solve"): the Direction choice of their
// panels. Along X, Y, Z are the force's three components as before; Normal
// to Face (Force only) and Along Axis or Edge take one magnitude and a Flip,
// and the model works the direction out from the geometry picked
// (`direction` of the load), so that the force turns with the design.
#include "../MainWindow.hpp"
#include "../commands/CommandSupport.hpp"
#include "../framework/Command.hpp"
#include "../framework/Json.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>

namespace mitcad {
namespace {

const QString kDirection = QStringLiteral("direction");
const QString kComponents = QStringLiteral("xyz");
const QString kNormal = QStringLiteral("normal");
const QString kAlong = QStringLiteral("along");
const QString kSize = QStringLiteral("size");
const QString kToward = QStringLiteral("toward");
const QString kFlip = QStringLiteral("flip_direction");

// The choices' labels, given in English to the panel, which translates them
// in the "Choice" context.
[[maybe_unused]] const char* const kDirectionLabels[] = {QT_TRANSLATE_NOOP("Choice", "Along X, Y, Z"),
                                                         QT_TRANSLATE_NOOP("Choice", "Normal to Face"),
                                                         QT_TRANSLATE_NOOP("Choice", "Along Axis or Edge")};

bool byComponents(const CommandState& state) {
  const QString chosen = state.choice(kDirection);
  return chosen != kNormal && chosen != kAlong;
}

bool takesDirection(const QString& type) {
  return type == QStringLiteral("force") || type == QStringLiteral("remote") || type == QStringLiteral("bearing");
}

} // namespace

void MainWindow::addLoadDirection(CommandDef& def, const QString& type) {
  if (!takesDirection(type)) {
    return;
  }
  const bool force = type == QStringLiteral("force");
  const auto first = std::find_if(def.inputs.begin(), def.inputs.end(),
                                  [](const InputDef& input) { return input.id == QStringLiteral("fx"); });
  auto at = first - def.inputs.begin();
  for (InputDef& input : def.inputs) {
    // A pointed force has no components, and nothing of a Force's or a
    // Bearing Load's is given in a coordinate system then.
    if (input.id == QStringLiteral("fx") || input.id == QStringLiteral("fy") || input.id == QStringLiteral("fz") ||
        (input.id == QStringLiteral("frame") && type != QStringLiteral("remote"))) {
      input.withVisible(byComponents);
    }
  }
  QVector<QPair<QString, QString>> choices = {{kComponents, QStringLiteral("Along X, Y, Z")}};
  if (force) {
    choices.append(qMakePair(kNormal, QStringLiteral("Normal to Face")));
  }
  choices.append(qMakePair(kAlong, QStringLiteral("Along Axis or Edge")));
  const auto pointed = [](const CommandState& state) { return !byComponents(state); };
  const auto sizeLabel = [this](const CommandState&) {
    return tr("%1 (%2)").arg(tr("Force"), simulate::unitsFor(lengthUnit()).force.name);
  };
  const InputDef inputs[] = {
      choiceInput(kDirection, tr("Direction"), choices, kComponents)
          .withTooltip(force ? tr("How the force points: along X, Y and Z, straight into flat faces, or along picked geometry")
                             : tr("How the force points: by its parts along X, Y and Z, or along picked geometry "
                                  "that it then follows")),
      valueInput(kSize, tr("Force (N)"), ValueKind::Unitless, QStringLiteral("100"))
          .withLabel(sizeLabel)
          .withDefaultInUnit(simulate::startsIn(&simulate::Units::force))
          .withKept(simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); }, &simulate::Units::force))
          .withStepMinimum(0.0, true)
          .withVisible(pointed)
          .withTooltip(tr("The size of the total force")),
      selectionInput(kToward, tr("Along"), SelectKind::Face | SelectKind::Axis | SelectKind::Edge, 0, 1)
          .withVisible([](const CommandState& state) { return state.choice(kDirection) == kAlong; })
          .withActiveWhenShown()
          .withTooltip(tr("A straight edge, an axis, a cylindrical face for its axis or a flat face for its normal")),
      flipInput(kFlip, tr("Flip"))
          .withVisible(pointed)
          .withTooltip(tr("Turns the force the other way: out of a face instead of into it")),
  };
  for (const InputDef& input : inputs) {
    def.inputs.insert(static_cast<int>(at), input);
    ++at;
  }

  const auto load = def.load;
  def.load = [this, load](const QJsonObject& item, CommandState& state, const CommandContext& context) {
    load(item, state, context);
    const QJsonObject direction = item.value(kDirection).toObject();
    const QString by = str(direction, "type");
    state.setChoice(kDirection, by.isEmpty() ? kComponents : by);
    if (by.isEmpty()) {
      return;
    }
    double squares = 0.0;
    for (const QJsonValue& value : item.value(QStringLiteral("force")).toArray()) {
      squares += value.toDouble() * value.toDouble();
    }
    const simulate::QuantityUnit unit = simulate::unitsFor(lengthUnit()).force;
    state.setText(kSize, QString::number(simulate::toShown(std::sqrt(squares), unit), 'g', 12));
    state.setChecked(kFlip, direction.value(QStringLiteral("flip")).toBool());
    // The picked geometry as the panel shows it; kept as it is when it
    // cannot (it is gone, which Check says).
    const QJsonValue reference = direction.value(QStringLiteral("reference"));
    if (by == kAlong) {
      SelectionItem picked = cmd::itemOf(reference, context);
      if (picked.isValid()) {
        picked.occurrence = str(direction, "occurrence");
        state.setItems(kToward, Selection{picked});
      } else {
        state.setObject(QStringLiteral("kept_direction"), direction);
      }
    }
  };
  const auto build = def.build;
  def.build = [build](const CommandState& state, const CommandContext& context) -> Built {
    const QString by = state.choice(kDirection);
    if (by == kNormal) {
      const Selection& places = state.items(QStringLiteral("where"));
      if (std::any_of(places.begin(), places.end(),
                      [](const SelectionItem& item) { return item.kind != SelectKind::Face; })) {
        return Built::failure(tr("Normal to Face needs faces: pick faces only, or choose another direction."),
                              kDirection);
      }
    }
    if (by == kAlong && state.items(kToward).isEmpty() &&
        state.object(QStringLiteral("kept_direction")).isEmpty()) {
      return Built::asking(tr("Pick the edge, axis or face the force points along."), kToward);
    }
    if (!byComponents(state) && !(state.value(kSize) > 0.0)) {
      return Built::failure(tr("Give the size of the force, above 0; Flip turns it the other way."), kSize);
    }
    return build(state, context);
  };
}

void MainWindow::putLoadDirection(const CommandState& state, const QString& type, QJsonObject& item) const {
  if (!takesDirection(type) || byComponents(state)) {
    return;
  }
  const QString by = state.choice(kDirection);
  QJsonObject direction{{QStringLiteral("type"), by}};
  if (by == kAlong) {
    const Selection& picks = state.items(kToward);
    const QJsonObject kept = state.object(QStringLiteral("kept_direction"));
    if (picks.isEmpty()) {
      direction = kept;
      direction.remove(QStringLiteral("flip"));
    } else {
      direction.insert(QStringLiteral("reference"), picks.first().reference());
      if (!picks.first().occurrence.isEmpty()) {
        direction.insert(QStringLiteral("occurrence"), picks.first().occurrence);
      }
    }
  }
  if (state.checked(kFlip)) {
    direction.insert(QStringLiteral("flip"), true);
  }
  // The length of the force's vector is its size; the direction points it.
  const double size = simulate::toModel(state.value(kSize), simulate::unitsFor(lengthUnit()).force);
  item.insert(QStringLiteral("force"), QJsonArray{size, 0.0, 0.0});
  item.insert(kDirection, direction);
  if (type != QStringLiteral("remote")) {
    item.remove(QStringLiteral("frame"));
  }
}

} // namespace mitcad
