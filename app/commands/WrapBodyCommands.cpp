// SPDX-License-Identifier: MIT
// Wrap Body (mitcad#5024; reference/sweeps-surfaces.md "Wrap Body", app/COMMANDS.md "Wrap
// Body"): Solid › Modify, after Scale. Bends bodies round an axis parallel
// to a neutral face, the neutral face's lengths kept: a flat tile bent round
// a ring's axis, then repeated with Circular Pattern about the same axis.
// The model says in a remark through what angle the bodies wrap and how
// many copies close a full turn, which the panel shows with the preview.
// Bend By (mitcad#5420): Axis Distance (the axis' distance is the radius)
// or Angle (the bodies wrap through the angle, 360 degrees a closed ring;
// the axis gives the direction and the side). The Axis tooltip fits both
// (mitcad#5455): the axis sets the side, and with Axis Distance the radius.
#include <QJsonArray>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const Choices kWrapBendBy = {{QStringLiteral("axis_distance"), QStringLiteral("Axis Distance")},
                             {QStringLiteral("angle"), QStringLiteral("Angle")}};
[[maybe_unused]] constexpr const char* kWrapBendByLabels[] = {QT_TRANSLATE_NOOP("Choice", "Axis Distance"),
                                                              QT_TRANSLATE_NOOP("Choice", "Angle")};

bool byAngle(const CommandState& s) { return s.choice(QStringLiteral("bend_by")) == QStringLiteral("angle"); }

} // namespace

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
          .withTooltip(QObject::tr("An axis parallel to the neutral face; it sets the bend's side, and with Axis Distance its radius"))
          .withAccepts(isAxial),
      choiceInput(QStringLiteral("bend_by"), QObject::tr("Bend By"), kWrapBendBy, QStringLiteral("axis_distance"))
          .withTooltip(QObject::tr("Axis Distance: the axis sets the radius; Angle: the bodies wrap through an angle")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("360 deg"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the bodies wrap round the axis, up to 360 degrees for a closed ring"))
          .withVisible(byAngle),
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
    // Saved only when bending by an angle (mitcad#5420).
    if (byAngle(state)) {
      result.def.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
    }
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(feature.value(QStringLiteral("bodies")).toArray()));
    state.setItems(QStringLiteral("neutral"), {itemOf(feature.value(QStringLiteral("neutral")), context)});
    state.setItems(QStringLiteral("axis"), {itemOf(feature.value(QStringLiteral("axis")), context)});
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool(false));
    const bool angle = feature.contains(QStringLiteral("angle"));
    state.setChoice(QStringLiteral("bend_by"), angle ? QStringLiteral("angle") : QStringLiteral("axis_distance"));
    if (angle) {
      loadValue(state, QStringLiteral("angle"), feature.value(QStringLiteral("angle")), feature, context);
    }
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
