// SPDX-License-Identifier: MIT
// Wrap Body (mitcad#5024; commands.md "Wrap Body", app/COMMANDS.md "Wrap
// Body"): Solid › Modify, after Scale. Bends bodies round an axis parallel
// to a neutral face, the neutral face's lengths kept: a flat tile bent round
// a ring's axis, then repeated with Circular Pattern about the same axis.
// The model says in a remark through what angle the bodies wrap and how
// many copies close a full turn, which the panel shows with the preview.
#include <QJsonArray>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {

CommandDef wrapBodyCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.wrap_body");
  def.name = QObject::tr("Wrap Body");
  def.icon = QStringLiteral("wrap-body");
  def.tooltip = QObject::tr("Bends bodies round an axis, keeping the lengths of a neutral face");
  def.keywords = {QStringLiteral("bend"), QStringLiteral("fold"), QStringLiteral("roll"),
                  QStringLiteral("curve"), QStringLiteral("cylinder"), QStringLiteral("ring")};
  def.featureType = QStringLiteral("wrap_body");
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("Solids and surface bodies to bend"))
          .withoutMeshes(),
      selectionInput(QStringLiteral("neutral"), QObject::tr("Neutral Face"), kPlaneKinds, 1, 1)
          .withTooltip(QObject::tr("A planar face or a plane whose lengths stay"))
          .withAccepts(isPlanar),
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"), kAxisKinds, 1, 1)
          .withTooltip(QObject::tr("An axis parallel to the neutral face, at the radius to bend round"))
          .withAccepts(isAxial),
      checkInput(QStringLiteral("flip"), QObject::tr("Flip"), false)
          .withTooltip(QObject::tr("Bend the other way, round the axis mirrored in the neutral face")),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    result.def = {{QStringLiteral("type"), QStringLiteral("wrap_body")},
                  {QStringLiteral("bodies"), bodyUids(state.items(QStringLiteral("bodies")))},
                  {QStringLiteral("neutral"), state.items(QStringLiteral("neutral")).first().reference()},
                  {QStringLiteral("axis"), state.items(QStringLiteral("axis")).first().reference()}};
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(feature.value(QStringLiteral("bodies")).toArray()));
    state.setItems(QStringLiteral("neutral"), {itemOf(feature.value(QStringLiteral("neutral")), context)});
    state.setItems(QStringLiteral("axis"), {itemOf(feature.value(QStringLiteral("axis")), context)});
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool(false));
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(feature.value(QStringLiteral("neutral")), context) &&
           isShowable(feature.value(QStringLiteral("axis")), context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Wrapped %1 body(ies)").arg(state.items(QStringLiteral("bodies")).size());
  };
  return def;
}

} // namespace mitcad::cmd
