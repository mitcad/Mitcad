// SPDX-License-Identifier: MIT
// Midsurface (mitcad#2643; reference/sweeps-surfaces.md and app/COMMANDS.md, "Midsurface"):
// the mid-surface of a thin-walled solid as a new surface body, in the
// Surface tab's Create group and in Solid › Create. The solid is picked;
// face pairs are optional, picked two at a time (a face, then the face
// opposite it across the wall); without them the walls are searched for.
// Faces the model leaves out are its warning, painted on hover.
#include <QJsonArray>
#include <QJsonObject>

#include "../framework/Json.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {

CommandDef midsurfaceCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("surface.midsurface");
  def.name = QObject::tr("Midsurface");
  def.icon = QStringLiteral("midsurface");
  def.tooltip = QObject::tr("The mid-surface of a thin-walled solid as a new surface body");
  def.keywords = {QStringLiteral("surface"),      QStringLiteral("sheet"),
                  QStringLiteral("mid-surface"),  QStringLiteral("mid surface"),
                  QStringLiteral("thin wall"),    QStringLiteral("thickness"),
                  QStringLiteral("analysis mesh")};
  def.featureType = QStringLiteral("midsurface");
  def.inputs = {
      selectionInput(QStringLiteral("body"), QObject::tr("Body"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("A thin-walled solid; it stays as it is"))
          .withoutMeshes(),
      selectionInput(QStringLiteral("pairs"), QObject::tr("Face Pairs"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Optional: a face, then the face opposite it across the wall; none: "
                                   "the walls are found"))
          .withoutMeshes()
          .withActiveAfterPreselection(), // after a body selected before (mitcad#3168)
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    const Selection& bodies = state.items(QStringLiteral("body"));
    if (bodies.isEmpty()) {
      return Built::asking(QObject::tr("Pick a thin-walled solid"), QStringLiteral("body"));
    }
    const QString body = bodies.front().owner;
    const Selection& faces = state.items(QStringLiteral("pairs"));
    for (const SelectionItem& face : faces) {
      if (face.owner != body) {
        return Built::failure(QObject::tr("The face pairs must be faces of the body picked"),
                              QStringLiteral("pairs"));
      }
    }
    if (faces.size() % 2 != 0) {
      return Built::asking(QObject::tr("Pick the face opposite the last face picked"), QStringLiteral("pairs"));
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("midsurface")}, {QStringLiteral("body"), body}};
    if (!faces.isEmpty()) {
      QJsonArray pairs;
      for (int i = 0; i + 1 < faces.size(); i += 2) {
        pairs.append(QJsonObject{{QStringLiteral("face"), faces[i].name},
                                 {QStringLiteral("opposite"), faces[i + 1].name}});
      }
      definition.insert(QStringLiteral("pairs"), pairs);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString body = str(feature, "body");
    state.setItems(QStringLiteral("body"), bodiesOf(QJsonArray{body}));
    Selection faces;
    for (const QJsonValue& value : feature.value(QStringLiteral("pairs")).toArray()) {
      const QJsonObject pair = value.toObject();
      for (const char* key : {"face", "opposite"}) {
        const SelectionItem item = itemOf(
            QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("face"), pair.value(QLatin1String(key))}},
            context);
        if (item.isValid()) {
          faces.append(item);
        }
      }
    }
    state.setItems(QStringLiteral("pairs"), faces);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added midsurface with %1 face pairs").arg(state.items(QStringLiteral("pairs")).size() / 2);
  };
  return def;
}

} // namespace mitcad::cmd
