// SPDX-License-Identifier: MIT
// Panelize (mitcad#2005; reference/build.md, "Panelize"): the picked planar faces
// of a body split off as panels of one thickness, bodies or components,
// step by step; Remove Remainder drops what is left; Split Remainder (on
// for a new Panelize, mitcad#7514) makes each loose piece left a body of
// its own; Sheet Parts (on for a new Panelize, mitcad#3337) makes each
// panel a sheet part. In the SOLID tab's MODIFY group, after Split Body.
#include <QJsonArray>
#include <QJsonObject>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {

CommandDef panelizeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.panelize");
  def.name = QObject::tr("Panelize");
  def.icon = QStringLiteral("panelize");
  def.tooltip = QObject::tr("Splits planar faces off a body as panels of a set thickness, one step at a time");
  def.keywords = {QStringLiteral("panel"), QStringLiteral("cabinet"), QStringLiteral("board"),
                  QStringLiteral("plate"), QStringLiteral("carcass"), QStringLiteral("thickness")};
  def.featureType = QStringLiteral("panelize");
  def.inputs = {
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face, 1, 0)
          .withoutMeshes()
          .withAccepts(isPlanar)
          .withTooltip(QObject::tr("Planar faces of one body, one panel each; faces that meet at an "
                                   "edge go in separate steps")),
      valueInput(QStringLiteral("thickness"), QObject::tr("Thickness"), ValueKind::Length, QStringLiteral("18 mm"))
          .withTooltip(QObject::tr("The panels' thickness: how far each face is pushed into the body"))
          .withStepMinimum(0.0)
          .withManipulator([](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
            const Selection& faces = state.items(QStringLiteral("faces"));
            if (faces.isEmpty()) {
              return std::nullopt;
            }
            const auto frame = frameOf(faces.first(), model);
            const auto center = centerOf({faces.first()}, model);
            if (!frame || !center) {
              return std::nullopt;
            }
            // Into the material, as the panel runs.
            Manipulator handle = arrow(*center, frame->normal.Reversed());
            handle.scale = itemsScale(faces, model);
            return handle;
          }),
      choiceInput(QStringLiteral("result"), QObject::tr("Result"),
                  {{QStringLiteral("bodies"), QStringLiteral("Bodies")},
                   {QStringLiteral("components"), QStringLiteral("Components")}},
                  QStringLiteral("bodies"))
          .withTooltip(QObject::tr("Panels as bodies, or each in a component of its own")),
      checkInput(QStringLiteral("remove_remainder"), QObject::tr("Remove Remainder"), false)
          .withTooltip(QObject::tr("Removes what is left of the body after this step")),
      // On for a new Panelize; a saved one without it keeps the one body its
      // later features name (mitcad#7514).
      checkInput(QStringLiteral("split_remainder"), QObject::tr("Split Remainder"), true)
          .withTooltip(QObject::tr("Makes each loose piece left of the body a body of its own"))
          .withVisible([](const CommandState& state) { return !state.checked(QStringLiteral("remove_remainder")); }),
      // On for a new Panelize; a saved one without it stays off (mitcad#3337).
      checkInput(QStringLiteral("sheet_parts"), QObject::tr("Sheet Parts"), true)
          .withTooltip(QObject::tr("Makes each panel a sheet part with its flat size, for the sheet list and nesting")),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& items = state.items(QStringLiteral("faces"));
    const QString body = oneBody(items, result, QStringLiteral("faces"));
    if (body.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("panelize")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("faces"), names(items, SelectKind::Face)},
                  {QStringLiteral("thickness"), state.expression(QStringLiteral("thickness"))}};
    if (state.choice(QStringLiteral("result")) == QStringLiteral("components")) {
      result.def.insert(QStringLiteral("result"), QStringLiteral("components"));
    }
    if (state.checked(QStringLiteral("remove_remainder"))) {
      result.def.insert(QStringLiteral("remove_remainder"), true);
    }
    if (state.checked(QStringLiteral("split_remainder"))) {
      result.def.insert(QStringLiteral("split_remainder"), true);
    }
    if (state.checked(QStringLiteral("sheet_parts"))) {
      result.def.insert(QStringLiteral("sheet_parts"), true);
    }
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    Selection items;
    for (const QJsonValue& face : feature.value(QStringLiteral("faces")).toArray()) {
      items.append(itemOf(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                      {QStringLiteral("face"), face}},
                          context));
    }
    state.setItems(QStringLiteral("faces"), items);
    loadValue(state, QStringLiteral("thickness"), feature.value(QStringLiteral("thickness")), feature, context);
    state.setChoice(QStringLiteral("result"), feature.value(QStringLiteral("result")).toString() ==
                                                      QStringLiteral("components")
                                                  ? QStringLiteral("components")
                                                  : QStringLiteral("bodies"));
    state.setChecked(QStringLiteral("remove_remainder"), feature.value(QStringLiteral("remove_remainder")).toBool());
    // A saved Panelize without the value left one body.
    state.setChecked(QStringLiteral("split_remainder"), feature.value(QStringLiteral("split_remainder")).toBool());
    // A saved Panelize without the value made plain bodies.
    state.setChecked(QStringLiteral("sheet_parts"), feature.value(QStringLiteral("sheet_parts")).toBool());
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added panelize of %1 face(s)")
        .arg(names(state.items(QStringLiteral("faces")), SelectKind::Face).size());
  };
  return def;
}

} // namespace mitcad::cmd
