// SPDX-License-Identifier: MIT
// Linear Dimension and Radial Dimension (mitcad#7919, GitHub #2101;
// reference/face-features.md, app/command-notes/face-dimensions.md): the
// distance between two parallel flat faces of a body, from an edge's midpoint
// or a vertex to a flat face (mitcad#8201), or from the midpoint of an edge
// to a second edge of one flat face (mitcad#8107), or the radius of a bore or
// a boss, set to a value; and Fillet Radius (mitcad#8202), the radius of the
// body's roundings. Each panel starts with the size the picks have,
// until the field is typed over.
#include <algorithm>
#include <cmath>
#include <limits>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Trsf.hxx>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "DraftType.hpp"
#include "OriginPoint.hpp"
#include "mitcad/geometry/rounding_radius.hpp"

namespace mitcad::cmd {
namespace {

const QString kFixed = QStringLiteral("fixed");
const QString kMoved = QStringLiteral("moved");
// The feature's keys of picks that are no faces; the panel's inputs are the
// same.
const QString kFixedEdge = QStringLiteral("fixed_edge");
const QString kFixedVertex = QStringLiteral("fixed_vertex");
const QString kMovedEdge = QStringLiteral("moved_edge");
const QString kDistance = QStringLiteral("distance");
const QString kFace = QStringLiteral("face");
const QString kFaces = QStringLiteral("faces");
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

bool isStraightEdge(const SelectionItem& item) { return item.kind == SelectKind::Edge && isLine(item); }

bool holdsKind(const CommandState& state, const QString& input, SelectKind kind) {
  const Selection& items = state.items(input);
  return !items.isEmpty() && items.first().kind == kind;
}

bool holdsEdge(const CommandState& state, const QString& input) { return holdsKind(state, input, SelectKind::Edge); }

// The ends of a picked straight edge.
std::optional<std::pair<gp_Pnt, gp_Pnt>> endsOf(const SelectionItem& item, const CommandContext& context) {
  if (!isStraightEdge(item)) {
    return std::nullopt;
  }
  TopExp_Explorer edges(context.itemShape(item), TopAbs_EDGE);
  if (!edges.More()) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
  return std::make_pair(curve.Value(curve.FirstParameter()), curve.Value(curve.LastParameter()));
}

gp_Pnt middleOf(const std::pair<gp_Pnt, gp_Pnt>& ends) {
  return gp_Pnt((ends.first.XYZ() + ends.second.XYZ()) * 0.5);
}

// The point a Fixed Reference is measured from (mitcad#8201): a straight
// edge's midpoint or the vertex. None for a face, whose plane counts.
std::optional<gp_Pnt> fixedPointOn(const SelectionItem& item, const CommandContext& context) {
  if (item.kind == SelectKind::Vertex) {
    TopExp_Explorer vertices(context.itemShape(item), TopAbs_VERTEX);
    return vertices.More() ? std::make_optional(BRep_Tool::Pnt(TopoDS::Vertex(vertices.Current()))) : std::nullopt;
  }
  const auto ends = endsOf(item, context);
  return ends ? std::make_optional(middleOf(*ends)) : std::nullopt;
}

// How far a flat face lies from the Fixed Reference, along the face's own
// normal (below 0: behind it), with its middle and that normal.
struct FaceLevel {
  gp_Pnt middle;
  gp_Dir normal;
  double level = 0.0;
};

// None for a face that is not flat, one not parallel to a fixed face, and
// one in the plane of the fixed face or point.
std::optional<FaceLevel> levelOf(const SelectionItem& fixed, const SelectionItem& moved,
                                 const CommandContext& context) {
  // Both on one placement of the body, whichever each was picked at.
  SelectionItem second = moved;
  if (second.owner == fixed.owner) {
    second.occurrence = fixed.occurrence;
  }
  const auto face = frameOf(second, context) ? faceNormal(second, context) : std::nullopt;
  if (!face) {
    return std::nullopt;
  }
  std::optional<gp_Pnt> from;
  if (fixed.kind == SelectKind::Face) {
    const std::optional<PlaneFrame> plane = frameOf(fixed, context);
    if (!plane || !plane->normal.IsParallel(face->second, 1e-6)) {
      return std::nullopt;
    }
    from = plane->origin;
  } else {
    from = fixedPointOn(fixed, context);
  }
  if (!from) {
    return std::nullopt;
  }
  const double level = gp_Vec(*from, face->first).Dot(gp_Vec(face->second));
  if (std::abs(level) <= 1e-6) {
    return std::nullopt;
  }
  return FaceLevel{face->first, face->second, level};
}

// The distance from the fixed face's plane, edge's midpoint or vertex to the
// face that moves, along its normal. Between faces it is shown at the middle
// of the second. None for other picks and for a distance of 0.
std::optional<Size> spacingOf(const CommandState& state, const CommandContext& context) {
  const Selection& fixed = state.items(kFixed);
  const Selection& moved = state.items(kMoved);
  if (fixed.isEmpty() || moved.isEmpty() || fixed.first().owner != moved.first().owner) {
    return std::nullopt;
  }
  const std::optional<FaceLevel> found = levelOf(fixed.first(), moved.first(), context);
  if (!found) {
    return std::nullopt;
  }
  const std::optional<gp_Pnt> point =
      fixed.first().kind == SelectKind::Face ? std::nullopt : fixedPointOn(fixed.first(), context);
  return Size{point ? *point : found->middle.Translated(gp_Vec(found->normal) * -found->level),
              found->level > 0.0 ? found->normal : found->normal.Reversed(), std::abs(found->level)};
}

// A face of the body that `edge` is of, where the edge was picked.
SelectionItem faceOn(const SelectionItem& edge, const QString& name, const CommandContext& context) {
  SelectionItem item =
      itemOf(QJsonObject{{QStringLiteral("body"), edge.owner}, {QStringLiteral("face"), name}}, context);
  item.occurrence = edge.occurrence;
  return item;
}

// The face that moves with the second of two edges: beside it, on the other
// side from the flat face both edges bound, as the model takes it. An
// invalid item for other picks, whose reason the model gives.
SelectionItem faceBeside(const SelectionItem& fixed, const SelectionItem& moved, const CommandContext& context) {
  if (!isStraightEdge(fixed) || !isStraightEdge(moved) || fixed.owner != moved.owner || fixed.name == moved.name) {
    return SelectionItem();
  }
  const QStringList first = facesOfEdge(fixed.name);
  const QStringList second = facesOfEdge(moved.name);
  for (qsizetype i = 0; i < second.size(); ++i) {
    const QString& beside = second.at(1 - i);
    if (second.at(i) != beside && first.contains(second.at(i)) && isPlanar(faceOn(moved, second.at(i), context))) {
      return faceOn(moved, beside, context);
    }
  }
  return SelectionItem();
}

SelectionItem faceBesideMoved(const CommandState& state, const CommandContext& context) {
  return holdsEdge(state, kFixed) && holdsEdge(state, kMoved)
             ? faceBeside(state.items(kFixed).first(), state.items(kMoved).first(), context)
             : SelectionItem();
}

// What a pick gives Face to Move (mitcad#8201): a face itself; an edge its
// face that can be set to a distance from the Fixed Reference, beside a flat
// one the parallel face, and of two the one that faces the viewer more. An
// edge stays an edge beside a fixed edge of the same flat face, whose
// distance is measured in that face (mitcad#8107), and a straight one until
// the Fixed Reference is picked. An invalid item where no face of the edge
// fits.
SelectionItem movedPick(const SelectionItem& item, const CommandState& state, const CommandContext& context) {
  if (item.kind != SelectKind::Edge) {
    return item;
  }
  const Selection& fixed = state.items(kFixed);
  if (isStraightEdge(item) &&
      (fixed.isEmpty() || item == fixed.first() || faceBeside(fixed.first(), item, context).isValid())) {
    return item;
  }
  SelectionItem best;
  double most = 0.0;
  for (const QString& name : facesOfEdge(item.name)) {
    const SelectionItem face = faceOn(item, name, context);
    if (!isPlanar(face) || (!fixed.isEmpty() && !levelOf(fixed.first(), face, context))) {
      continue;
    }
    // Faces that face the viewer alike: the first by its name, every time.
    const auto at = faceNormal(face, context);
    const std::optional<gp_Dir> toward = at ? context.towardViewer(at->first) : std::nullopt;
    const double facing = toward ? at->second.Dot(*toward) : 0.0;
    if (!best.isValid() || facing > most + 1e-9) {
      best = face;
      most = facing;
    }
  }
  return best;
}

// The distance from the first edge's midpoint to the second edge, square to
// it. None for picks that are not two edges of one flat face, and for a
// midpoint in line with the second edge.
std::optional<Size> edgeSpacingOf(const CommandState& state, const CommandContext& context) {
  if (!faceBesideMoved(state, context).isValid()) {
    return std::nullopt;
  }
  // Both on one placement of the body, whichever each was picked at.
  SelectionItem second = state.items(kMoved).first();
  second.occurrence = state.items(kFixed).first().occurrence;
  const auto from = endsOf(state.items(kFixed).first(), context);
  const auto to = endsOf(second, context);
  if (!from || !to || to->first.Distance(to->second) <= 1e-9) {
    return std::nullopt;
  }
  const gp_Pnt middle = middleOf(*from);
  const gp_Vec along(gp_Dir(gp_Vec(to->first, to->second)));
  const gp_Vec reach(middle, to->first);
  const gp_Vec across = reach - along * reach.Dot(along);
  if (across.Magnitude() <= 1e-6) {
    return std::nullopt;
  }
  return Size{middle, gp_Dir(across), across.Magnitude()};
}

// The distance of the picks: to a flat face, or between two edges.
std::optional<Size> distanceOf(const CommandState& state, const CommandContext& context) {
  return holdsEdge(state, kMoved) ? edgeSpacingOf(state, context) : spacingOf(state, context);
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

// The rounding a face is: one of constant radius between two faces it runs
// smoothly into along its sides, in the body's coordinates; none for a bore,
// a boss or any other face.
std::optional<geometry::Rounding> roundingOf(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Face || isPlanar(item)) {
    return std::nullopt;
  }
  const auto body = context.bodyShape(item.owner);
  if (!body) {
    return std::nullopt;
  }
  try {
    return geometry::rounding_of(*body, item.name.toStdString());
  } catch (const std::exception&) {
    return std::nullopt; // the face is gone; the model says so
  }
}

// The radius of the first picked rounding, from the rolling ball's centre to
// the middle of the face.
std::optional<Size> roundingSizeOf(const CommandState& state, const CommandContext& context) {
  const Selection& faces = state.items(kFaces);
  const std::optional<geometry::Rounding> rounding =
      faces.isEmpty() ? std::nullopt : roundingOf(faces.first(), context);
  if (!rounding) {
    return std::nullopt;
  }
  const TopoDS_Shape placed = context.itemShape(faces.first());
  const gp_Trsf place = placed.IsNull() ? gp_Trsf() : placed.Location().Transformation();
  return Size{rounding->centre.Transformed(place), rounding->towards.Transformed(place), rounding->radius};
}

// The faces that change with the picked ones: the rest of their tangent
// chains, where they were picked.
Selection chainsOf(const Selection& picks, const CommandContext& context) {
  Selection added;
  const auto holds = [](const Selection& items, const SelectionItem& pick, const QString& name) {
    return std::any_of(items.begin(), items.end(), [&](const SelectionItem& item) {
      return item.owner == pick.owner && item.occurrence == pick.occurrence && item.name == name;
    });
  };
  for (const SelectionItem& pick : picks) {
    const std::optional<geometry::Rounding> rounding = roundingOf(pick, context);
    if (!rounding) {
      continue;
    }
    for (const std::string& face : rounding->faces) {
      const QString name = QString::fromStdString(face);
      if (!holds(picks, pick, name) && !holds(added, pick, name)) {
        added.append(faceOn(pick, name, context));
      }
    }
  }
  return added;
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

// The input's pick from the feature's `key`, a name of `kind` ("face",
// "edge" or "vertex") on its body.
void loadPick(const QJsonObject& feature, const QString& key, const QString& kind, const QString& input,
              CommandState& state, const CommandContext& context) {
  const SelectionItem item =
      itemOf(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))}, {kind, feature.value(key)}},
             context);
  if (item.isValid()) {
    state.setItems(input, {item});
  }
}

void loadFace(const QJsonObject& feature, const QString& input, CommandState& state, const CommandContext& context) {
  loadPick(feature, input, QStringLiteral("face"), input, state, context);
}

} // namespace

CommandDef linearDimensionCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.linear_dimension");
  def.name = QObject::tr("Linear Dimension");
  def.icon = QStringLiteral("linear-dimension");
  def.tooltip = QObject::tr("Sets a flat face's distance from a parallel face, edge midpoint or vertex");
  def.keywords = {QStringLiteral("synchronous modeling"), QStringLiteral("direct editing"),
                  QStringLiteral("face distance"), QStringLiteral("edge distance"), QStringLiteral("edge midpoint"),
                  QStringLiteral("vertex distance"), QStringLiteral("thickness"), QStringLiteral("gap")};
  def.featureType = QStringLiteral("linear_dimension");
  // From a flat face, a straight edge's midpoint or a vertex to a flat face
  // (mitcad#8201), or between two straight edges of one flat face
  // (mitcad#8107).
  const auto stays = [](const SelectionItem& item) {
    return item.kind == SelectKind::Vertex || isPlanar(item) || isStraightEdge(item);
  };
  const auto refused = [](const SelectionItem& item, const CommandState&) {
    switch (item.kind) {
    case SelectKind::Face:
      return QObject::tr("Linear Dimension works on flat faces; this one is curved.");
    case SelectKind::Edge:
      return QObject::tr("Linear Dimension works on straight edges; this one is curved.");
    default:
      return QString();
    }
  };
  // An edge none of whose faces fits, or a curved face.
  const auto refusedSecond = [refused](const SelectionItem& item, const CommandState& state) {
    if (item.kind != SelectKind::Edge) {
      return refused(item, state);
    }
    if (state.items(kFixed).isEmpty()) {
      return QObject::tr("Face to Move takes a flat face, or an edge of one.");
    }
    return holdsKind(state, kFixed, SelectKind::Face)
               ? QObject::tr("Face to Move takes a flat face parallel to the Fixed Reference, or an edge of one.")
               : QObject::tr("Face to Move takes a flat face away from the Fixed Reference, or an edge of one.");
  };
  // An edge picked to move is taken anew by the new Fixed Reference.
  const auto fixedChanged = [](CommandState& state, const CommandContext& model) {
    if (!state.items(kFixed).isEmpty() && holdsEdge(state, kMoved)) {
      const SelectionItem taken = movedPick(state.items(kMoved).first(), state, model);
      state.setItems(kMoved, taken.isValid() ? Selection{taken} : Selection());
    }
    suggest(state, model, kDistance, distanceOf);
  };
  def.inputs = {
      selectionInput(kFixed, QObject::tr("Fixed Reference"), SelectKind::Face | SelectKind::Edge | SelectKind::Vertex, 1,
                     1)
          .withoutMeshes()
          .withTooltip(QObject::tr("A flat face, straight edge (its midpoint) or vertex; it stays where it is"))
          .withAccepts(stays)
          .withRefusedHint(refused)
          // A face is measured from its plane, not from a point of it.
          .withPickCloseUp(false)
          .withOnChange(fixedChanged),
      selectionInput(kMoved, QObject::tr("Face to Move"), SelectKind::Face | SelectKind::Edge, 1, 1)
          .withoutMeshes()
          .withLabel([](const CommandState& state) {
            return holdsEdge(state, kMoved) ? QObject::tr("Edge to Move") : QObject::tr("Face to Move");
          })
          .withTooltip(QObject::tr("The flat face that moves to the distance, or an edge of it"))
          .withAccepts([](const SelectionItem& item) { return isPlanar(item) || item.kind == SelectKind::Edge; })
          .withPickRule([](const CommandState&) { return SelectFilter(SelectKind::Face | SelectKind::Edge); },
                        [&context](const SelectionItem& item, const CommandState& state) {
                          return movedPick(item, state, context).isValid();
                        })
          .withConvertNow(movedPick)
          .withRefusedHint(refusedSecond)
          // The face that moves with a picked edge, in the edge's color.
          .withAddedPicks([](const Selection&, const CommandState& state, const CommandContext& model) {
            const SelectionItem face = faceBesideMoved(state, model);
            return face.isValid() ? Selection{face} : Selection{};
          })
          .withOnChange(suggesting(kDistance, distanceOf)),
      sizeInput(kDistance, QObject::tr("Distance"), distanceOf)
          .withTooltip(QObject::tr("From the Fixed Reference square to what moves; starts at the distance they have")),
  };
  // The point the distance starts at: a dot on the picked edge or vertex,
  // and a ring where a click on one would put it, as Move/Copy's points.
  def.pickMarkers = [](const CommandState& state, const CommandContext& model) {
    std::vector<PreviewMarker> markers;
    if (!state.items(kFixed).isEmpty()) {
      const SelectionItem& item = state.items(kFixed).first();
      if (const auto point = fixedPointOn(item, model)) {
        markers.push_back(PreviewMarker{originPointCaption(item), *point, std::nullopt, kFixed});
      }
    }
    return markers;
  };
  def.hoverMarker = [](const QString& input, const SelectionItem& item, const CommandState&,
                       const CommandContext& model) -> std::optional<PreviewMarker> {
    const auto point = input == kFixed ? fixedPointOn(item, model) : std::nullopt;
    return point ? std::make_optional(PreviewMarker{originPointCaption(item), *point}) : std::nullopt;
  };
  def.hoverMarkerByItem = true;
  def.init = starting(kDistance, distanceOf);
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& fixed = state.items(kFixed);
    const Selection& moved = state.items(kMoved);
    const QString body = oneBody(fixed + moved, result, kMoved);
    if (body.isEmpty() || fixed.isEmpty() || moved.isEmpty()) {
      return result;
    }
    const SelectKind from = fixed.first().kind;
    result.def = {{QStringLiteral("type"), QStringLiteral("linear_dimension")},
                  {QStringLiteral("body"), body},
                  {from == SelectKind::Edge     ? kFixedEdge
                   : from == SelectKind::Vertex ? kFixedVertex
                                                : kFixed,
                   fixed.first().name},
                  {holdsEdge(state, kMoved) ? kMovedEdge : kMoved, moved.first().name},
                  {kDistance, state.expression(kDistance)}};
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    state.setObject(kSuggested, QJsonObject{{QStringLiteral("kept"), true}});
    if (feature.contains(kFixedEdge)) {
      loadPick(feature, kFixedEdge, QStringLiteral("edge"), kFixed, state, model);
    } else if (feature.contains(kFixedVertex)) {
      loadPick(feature, kFixedVertex, QStringLiteral("vertex"), kFixed, state, model);
    } else {
      loadFace(feature, kFixed, state, model);
    }
    if (feature.contains(kMovedEdge)) {
      loadPick(feature, kMovedEdge, QStringLiteral("edge"), kMoved, state, model);
    } else {
      loadFace(feature, kMoved, state, model);
    }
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
          // A rounding's axis moves with its radius: Fillet Radius's.
          .withAccepts([&context](const SelectionItem& item) { return isRound(item) && !roundingOf(item, context); })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            if (item.kind != SelectKind::Face) {
              return QString();
            }
            return roundingOf(item, context)
                       ? QObject::tr("To change a rounding, use Fillet Radius or change it in its own feature.")
                       : QObject::tr("Radial Dimension works on the round wall of a bore or a boss.");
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

// Fillet Radius (mitcad#8202, GitHub #2190; app/command-notes/fillet-radius.md):
// the radius of roundings the body already has, also of an imported one.
CommandDef filletRadiusCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.fillet_radius");
  def.name = QObject::tr("Fillet Radius");
  def.icon = QStringLiteral("fillet-radius");
  def.tooltip = QObject::tr("Sets the radius of a rounding of a body; the faces beside it stay");
  def.keywords = {QStringLiteral("fillet"), QStringLiteral("round"), QStringLiteral("rounding radius"),
                  QStringLiteral("synchronous modeling"), QStringLiteral("direct editing")};
  def.featureType = QStringLiteral("rounding_radius");
  def.inputs = {
      selectionInput(kFaces, QObject::tr("Rounding"), SelectKind::Face, 1, 0)
          .withoutMeshes()
          .withTooltip(QObject::tr("Roundings of one body; the ones of the same radius that continue them come along"))
          .withAccepts([&context](const SelectionItem& item) { return roundingOf(item, context).has_value(); })
          .withRefusedHint([](const SelectionItem& item, const CommandState&) {
            return item.kind == SelectKind::Face
                       ? QObject::tr("Fillet Radius works on a rounding of one radius between two faces.")
                       : QString();
          })
          .withAddedPicks([](const Selection& picks, const CommandState&, const CommandContext& model) {
            return chainsOf(picks, model);
          })
          .withOnChange(suggesting(kRadius, roundingSizeOf)),
      sizeInput(kRadius, QObject::tr("Radius"), roundingSizeOf)
          .withTooltip(QObject::tr("The rounding's radius; starts at the one it has")),
  };
  def.init = starting(kRadius, roundingSizeOf);
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& faces = state.items(kFaces);
    const QString body = oneBody(faces, result, kFaces);
    if (body.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("rounding_radius")},
                  {QStringLiteral("body"), body},
                  {kFaces, names(faces, SelectKind::Face)},
                  {kRadius, state.expression(kRadius)}};
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    state.setObject(kSuggested, QJsonObject{{QStringLiteral("kept"), true}});
    Selection faces;
    for (const QJsonValue& face : feature.value(kFaces).toArray()) {
      const SelectionItem item =
          itemOf(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                             {QStringLiteral("face"), face}},
                 model);
      if (item.isValid()) {
        faces.append(item);
      }
    }
    state.setItems(kFaces, faces);
    loadValue(state, kRadius, feature.value(kRadius), feature, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added rounding radius, radius %1").arg(number(state.value(kRadius)));
  };
  return def;
}

} // namespace mitcad::cmd
