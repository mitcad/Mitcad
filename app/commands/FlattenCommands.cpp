// SPDX-License-Identifier: MIT
// Flatten (mitcad#6260; reference/sweeps-surfaces.md "flatten",
// app/COMMANDS.md "Flatten"): Surface › Modify, after Unstitch. Lays faces of
// a body flat as one net, a surface body in one plane, for paper templates
// and models. The Seam Point is a vertex or another point, or an edge with
// the Seam Position along it (a cone surface's base edge has no vertex to
// pick), a free edge of a surface body too.
#include <optional>

#include <QJsonArray>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const QString kFaces = QStringLiteral("faces");
const QString kCutEdges = QStringLiteral("cut_edges");
const QString kSeam = QStringLiteral("seam");
const QString kSeamPosition = QStringLiteral("seam_position");
const QString kPlacement = QStringLiteral("placement");
const QString kKeepInPlace = QStringLiteral("keep_in_place");

const Choices kPlacements = {{kKeepInPlace, QStringLiteral("Keep in Place")},
                             {QStringLiteral("on_xy_plane"), QStringLiteral("On XY Plane")}};
[[maybe_unused]] constexpr const char* kPlacementLabels[] = {QT_TRANSLATE_NOOP("Choice", "Keep in Place"),
                                                             QT_TRANSLATE_NOOP("Choice", "On XY Plane")};

// The seam is picked by an edge: its place along the edge is asked too.
bool seamOnEdge(const CommandState& state) {
  const Selection& seam = state.items(kSeam);
  return !seam.isEmpty() && isEdgeItem(seam.first());
}

// The faces or edges (`key` "face" or "edge") of the body a definition names.
Selection namedItems(const QString& body, const QString& key, const QJsonValue& names, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& name : names.toArray()) {
    const SelectionItem item = itemOf(QJsonObject{{QStringLiteral("body"), body}, {key, name}}, context);
    if (item.isValid()) {
      items.append(item);
    }
  }
  return items;
}

} // namespace

CommandDef flattenCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("surface.flatten");
  def.name = QObject::tr("Flatten");
  def.icon = QStringLiteral("flatten");
  def.tooltip = QObject::tr("Lays flat, cylindrical and conical faces out in one plane, unstretched");
  def.keywords = {QStringLiteral("surface"),  QStringLiteral("sheet"),  QStringLiteral("unroll"),
                  QStringLiteral("unfold"),   QStringLiteral("develop"), QStringLiteral("net"),
                  QStringLiteral("template"), QStringLiteral("paper"),  QStringLiteral("papercraft")};
  def.featureType = QStringLiteral("flatten");
  def.surfaceBodiesOnly = true; // the view's context menu (mitcad#494)
  def.inputs = {
      selectionInput(kFaces, QObject::tr("Faces/Body"), SelectKind::Face | SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("Faces of one body, the first one staying in place, or a body for all of its faces"))
          .withoutMeshes(),
      selectionInput(kCutEdges, QObject::tr("Cut Edges"), SelectKind::Edge, 0, 0)
          .withTooltip(QObject::tr("Edges between the faces where the flat body is cut open instead of folded"))
          .withEmptyText(QObject::tr("None")),
      selectionInput(kSeam, QObject::tr("Seam Point"), kPointKinds | SelectKind::Edge, 0, 1)
          .withTooltip(QObject::tr("A point or an edge where a face that goes all the way round is cut open"))
          .withEmptyText(QObject::tr("The face's own seam"))
          .withFreeEdges(),
      valueInput(kSeamPosition, QObject::tr("Seam Position"), ValueKind::Unitless, QStringLiteral("0.5"))
          .withTooltip(QObject::tr("Where the seam is on the edge, from 0 at its start to 1 at its end"))
          .withVisible(seamOnEdge),
      choiceInput(kPlacement, QObject::tr("Placement"), kPlacements, kKeepInPlace)
          .withTooltip(QObject::tr("Keep in Place: in the plane of the first face, or touching it; On XY Plane: at the origin")),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const Selection& items = state.items(kFaces);
    const QString body = oneBody(items, result, kFaces);
    if (body.isEmpty()) {
      return result.error.isEmpty() ? Built::failure(QObject::tr("Select faces or a body."), kFaces) : result;
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("flatten")}, {QStringLiteral("body"), body}};
    const QJsonArray faces = names(items, SelectKind::Face);
    if (!faces.isEmpty()) {
      definition.insert(QStringLiteral("faces"), faces);
    }
    const Selection& cuts = state.items(kCutEdges);
    if (!cuts.isEmpty()) {
      for (const SelectionItem& cut : cuts) {
        if (cut.owner != body) {
          return Built::failure(QObject::tr("Select Cut Edges on the body of the faces."), kCutEdges);
        }
      }
      definition.insert(QStringLiteral("cut_edges"), names(cuts, SelectKind::Edge));
    }
    const Selection& seam = state.items(kSeam);
    if (seamOnEdge(state)) {
      const QJsonValue edge = edgePathOf(seam, false, result, kSeam, model);
      if (!result.error.isEmpty()) {
        return result;
      }
      definition.insert(QStringLiteral("seam_edge"), edge);
      definition.insert(QStringLiteral("seam_position"), state.expression(kSeamPosition));
    } else if (!seam.isEmpty()) {
      definition.insert(QStringLiteral("seam"), seam.first().reference());
    }
    if (state.choice(kPlacement) != kKeepInPlace) {
      definition.insert(QStringLiteral("placement"), state.choice(kPlacement));
    }
    return Built::of(definition);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString body = str(feature, "body");
    state.setItems(kFaces, feature.contains(QStringLiteral("faces"))
                               ? namedItems(body, QStringLiteral("face"), feature.value(QStringLiteral("faces")), model)
                               : bodiesOf(QJsonArray{body}));
    state.setItems(kCutEdges,
                   namedItems(body, QStringLiteral("edge"), feature.value(QStringLiteral("cut_edges")), model));
    if (feature.contains(QStringLiteral("seam"))) {
      state.setItems(kSeam, {itemOf(feature.value(QStringLiteral("seam")), model)});
    } else if (feature.contains(QStringLiteral("seam_edge"))) {
      if (const auto edge = edgePathItems(feature.value(QStringLiteral("seam_edge")), model)) {
        state.setItems(kSeam, *edge);
      }
      loadValue(state, kSeamPosition, feature.value(QStringLiteral("seam_position")), feature, model);
    }
    state.setChoice(kPlacement, feature.value(QStringLiteral("placement")).toString(kKeepInPlace));
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    if (feature.contains(QStringLiteral("seam"))) {
      return isShowable(feature.value(QStringLiteral("seam")), context);
    }
    return !feature.contains(QStringLiteral("seam_edge")) ||
           edgePathItems(feature.value(QStringLiteral("seam_edge")), context).has_value();
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const qsizetype faces = names(state.items(kFaces), SelectKind::Face).size();
    return faces > 0 ? QStringLiteral("Added flatten of %1 faces").arg(faces) : QStringLiteral("Added flatten of a body");
  };
  return def;
}

} // namespace mitcad::cmd
