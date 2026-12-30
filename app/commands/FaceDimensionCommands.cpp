// SPDX-License-Identifier: MIT
// Linear Dimension and Radial Dimension (mitcad#7919, GitHub #2101;
// reference/face-features.md, app/command-notes/face-dimensions.md): the
// distance between two parallel flat faces of a body, or the radius of a
// bore or a boss, set to a value. Each panel starts with the size the picked
// faces have, until the field is typed over.
#include <cmath>
#include <limits>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const QString kFixed = QStringLiteral("fixed");
const QString kMoved = QStringLiteral("moved");
const QString kDistance = QStringLiteral("distance");
const QString kFace = QStringLiteral("face");
const QString kRadius = QStringLiteral("radius");

// The size the panel gave by itself (CommandState::object): `text` while it
// is the panel's, `kept` when the feature's own is shown.
const QString kSuggested = QStringLiteral("suggested");

// The least size a drag gives (mm).
constexpr double kLeastDragged = 0.01;

// A size of the body as it is: where its reference is, the way to the face
// that moves, and how far that is.
struct Size {
  gp_Pnt from;
  gp_Dir towards;
  double length = 0.0;
};

// The distance across two parallel flat faces, from the first one's plane to
// the middle of the second. None for other picks and for faces in one plane.
std::optional<Size> spacingOf(const CommandState& state, const CommandContext& context) {
  const Selection& fixed = state.items(kFixed);
  const Selection& moved = state.items(kMoved);
  if (fixed.isEmpty() || moved.isEmpty() || fixed.first().owner != moved.first().owner) {
    return std::nullopt;
  }
  // Both on one placement of the body, whichever each was picked at.
  SelectionItem second = moved.first();
  second.occurrence = fixed.first().occurrence;
  const std::optional<PlaneFrame> plane = frameOf(fixed.first(), context);
  const auto face = frameOf(second, context) ? faceNormal(second, context) : std::nullopt;
  if (!plane || !face || !plane->normal.IsParallel(face->second, 1e-6)) {
    return std::nullopt;
  }
  const double level = gp_Vec(plane->origin, face->first).Dot(gp_Vec(face->second));
  if (std::abs(level) <= 1e-6) {
    return std::nullopt;
  }
  return Size{face->first.Translated(gp_Vec(face->second) * -level), level > 0.0 ? face->second : face->second.Reversed(),
              std::abs(level)};
}

bool isRound(const SelectionItem& item) {
  return item.kind == SelectKind::Face && item.geometry == QStringLiteral("cylinder");
}

// The radius of a cylindrical face, from its axis to a point on it.
std::optional<Size> radiusOf(const CommandState& state, const CommandContext& context) {
  const Selection& faces = state.items(kFace);
  if (faces.isEmpty() || !isRound(faces.first())) {
    return std::nullopt;
  }
  const auto axis = axisOf(faces.first(), context);
  const auto on = faceNormal(faces.first(), context);
  if (!axis || !on) {
    return std::nullopt;
  }
  const gp_Vec along(axis->second);
  const gp_Pnt foot = axis->first.Translated(along * gp_Vec(axis->first, on->first).Dot(along));
  const double radius = foot.Distance(on->first);
  if (radius <= 1e-6) {
    return std::nullopt;
  }
  return Size{foot, gp_Dir(gp_Vec(foot, on->first)), radius};
}

using SizeOf = std::optional<Size> (*)(const CommandState&, const CommandContext&);

// A size as a value input's text in the design's unit, with the digits it has
// (lengthText rounds to four places, which would move the face).
QString sizeText(double millimetres, const CommandContext& context) {
  return number(millimetres / context.unitMillimetres()) + QLatin1Char(' ') + context.lengthUnit();
}

// The field shows the picked faces' size until it is typed over.
void suggest(CommandState& state, const CommandContext& context, const QString& input, SizeOf sizeOf) {
  const QJsonObject suggested = state.object(kSuggested);
  if (suggested.value(QStringLiteral("kept")).toBool() ||
      state.text(input) != suggested.value(QStringLiteral("text")).toString()) {
    return;
  }
  const std::optional<Size> size = sizeOf(state, context);
  if (!size) {
    return;
  }
  const QString text = sizeText(size->length, context);
  if (state.text(input) == text) {
    return;
  }
  state.setText(input, text);
  state.setExpression(input, text);
  state.setValue(input, std::numeric_limits<double>::quiet_NaN()); // evaluated again
  state.setObject(kSuggested, QJsonObject{{QStringLiteral("text"), text}});
}

// A value whose field, arrow and note follow the picked faces' size.
InputDef sizeInput(const QString& input, const QString& label, SizeOf sizeOf) {
  return valueInput(input, label, ValueKind::Length, QStringLiteral("10 mm"))
      // The faces give it, no setting from another design's.
      .withoutRepeat()
      .withoutMakeDefault()
      .withStepMinimum(0.0, true)
      .withManipulator([sizeOf](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
        const std::optional<Size> size = sizeOf(state, model);
        if (!size) {
          return std::nullopt;
        }
        Manipulator handle = arrow(size->from, size->towards);
        handle.minimum = kLeastDragged;
        handle.scale = size->length;
        handle.valueBox = true;
        return handle;
      })
      .withRowNote([sizeOf](const CommandState& state, const CommandContext& model) {
        const std::optional<Size> size = sizeOf(state, model);
        return size ? QObject::tr("Before: %1").arg(lengthText(size->length, model)) : QString();
      });
}

std::function<void(CommandState&, const CommandContext&)> suggesting(const QString& input, SizeOf sizeOf) {
  return [input, sizeOf](CommandState& state, const CommandContext& context) { suggest(state, context, input, sizeOf); };
}

// The start text counts as the panel's own; faces selected before the
// command give theirs at once.
std::function<void(CommandState&, const CommandContext&)> starting(const QString& input, SizeOf sizeOf) {
  return [input, sizeOf](CommandState& state, const CommandContext& context) {
    state.setObject(kSuggested, QJsonObject{{QStringLiteral("text"), state.text(input)}});
    suggest(state, context, input, sizeOf);
  };
}

void loadFace(const QJsonObject& feature, const QString& input, CommandState& state, const CommandContext& context) {
  const SelectionItem face = itemOf(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                                {QStringLiteral("face"), feature.value(input)}},
                                    context);
  if (face.isValid()) {
    state.setItems(input, {face});
  }
}

} // namespace

CommandDef linearDimensionCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.linear_dimension");
  def.name = QObject::tr("Linear Dimension");
  def.icon = QStringLiteral("linear-dimension");
  def.tooltip = QObject::tr("Sets the distance between two parallel flat faces of a body");
  def.keywords = {QStringLiteral("synchronous modeling"), QStringLiteral("direct editing"),
                  QStringLiteral("face distance"), QStringLiteral("thickness"), QStringLiteral("gap")};
  def.featureType = QStringLiteral("linear_dimension");
  const auto flat = [](const SelectionItem& item) { return isPlanar(item); };
  const auto notFlat = [](const SelectionItem& item, const CommandState&) {
    return item.kind == SelectKind::Face ? QObject::tr("Linear Dimension works on flat faces; this one is curved.")
                                         : QString();
  };
  def.inputs = {
      selectionInput(kFixed, QObject::tr("Fixed Face"), SelectKind::Face, 1, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("The flat face to measure from; it stays where it is"))
          .withAccepts(flat)
          .withRefusedHint(notFlat)
          .withOnChange(suggesting(kDistance, spacingOf)),
      selectionInput(kMoved, QObject::tr("Face to Move"), SelectKind::Face, 1, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("A parallel flat face of the same body; it moves to the distance"))
          .withAccepts(flat)
          .withRefusedHint(notFlat)
          .withOnChange(suggesting(kDistance, spacingOf)),
      sizeInput(kDistance, QObject::tr("Distance"), spacingOf)
          .withTooltip(QObject::tr("The distance between the faces; starts at the one they have")),
  };
  def.init = starting(kDistance, spacingOf);
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& fixed = state.items(kFixed);
    const Selection& moved = state.items(kMoved);
    const QString body = oneBody(fixed + moved, result, kMoved);
    if (body.isEmpty() || fixed.isEmpty() || moved.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("linear_dimension")},
                  {QStringLiteral("body"), body},
                  {kFixed, fixed.first().name},
                  {kMoved, moved.first().name},
                  {kDistance, state.expression(kDistance)}};
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    state.setObject(kSuggested, QJsonObject{{QStringLiteral("kept"), true}});
    loadFace(feature, kFixed, state, model);
    loadFace(feature, kMoved, state, model);
    loadValue(state, kDistance, feature.value(kDistance), feature, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added linear dimension, distance %1").arg(number(state.value(kDistance)));
  };
  return def;
}

CommandDef radialDimensionCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.radial_dimension");
  def.name = QObject::tr("Radial Dimension");
  def.icon = QStringLiteral("radial-dimension");
  def.tooltip = QObject::tr("Sets the radius of a round bore or boss of a body");
  def.keywords = {QStringLiteral("synchronous modeling"), QStringLiteral("direct editing"), QStringLiteral("bore"),
                  QStringLiteral("boss"), QStringLiteral("resize hole")};
  def.featureType = QStringLiteral("radial_dimension");
  def.inputs = {
      selectionInput(kFace, QObject::tr("Round Face"), SelectKind::Face, 1, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("The wall of a bore or a boss; its axis stays"))
          .withAccepts(isRound)
          .withRefusedHint([](const SelectionItem& item, const CommandState&) {
            return item.kind == SelectKind::Face
                       ? QObject::tr("Radial Dimension works on the round wall of a bore or a boss.")
                       : QString();
          })
          .withOnChange(suggesting(kRadius, radiusOf)),
      sizeInput(kRadius, QObject::tr("Radius"), radiusOf)
          .withTooltip(QObject::tr("The face's radius; starts at the one it has")),
  };
  def.init = starting(kRadius, radiusOf);
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& faces = state.items(kFace);
    const QString body = oneBody(faces, result, kFace);
    if (body.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("radial_dimension")},
                  {QStringLiteral("body"), body},
                  {kFace, faces.first().name},
                  {kRadius, state.expression(kRadius)}};
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    state.setObject(kSuggested, QJsonObject{{QStringLiteral("kept"), true}});
    loadFace(feature, kFace, state, model);
    loadValue(state, kRadius, feature.value(kRadius), feature, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added radial dimension, radius %1").arg(number(state.value(kRadius)));
  };
  return def;
}

} // namespace mitcad::cmd
