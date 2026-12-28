// SPDX-License-Identifier: MIT
// Mesh tools for reverse engineering (mitcad#1871; reference/import-export.md, "Mesh tools
// for reverse engineering"), in the SOLID tab's MODIFY group under Mesh,
// after Convert Mesh:
// - Mesh Section: a mesh body's sections into sketches, spread over the
//   whole mesh along a plane's normal (the default Extent, mitcad#5968) or
//   from a plane, one or a parallel series (the `mesh_section` command,
//   previewed as it is applied and taken back);
// - Repair Mesh, Decimate Mesh, Remove Region, Segment Mesh and Fit
//   Surface: features that make new bodies of a mesh body, the mesh body
//   hidden. Remove Region picks triangles with a lasso clicked round them
//   on a plane facing the view, a brush clicked on the mesh, or one by one
//   (Triangles, mitcad#3366: Delete removes them as OK does).
#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <optional>
#include <utility>
#include <vector>

#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>
#include <QtMath>

#include <gp_Ax3.hxx>

#include "../mcp/LogNames.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "MeshToolsSupport.hpp"
#include "SketchNormal.hpp"

namespace mitcad::cmd {
// Shared with MeshShapeCommands.cpp (mitcad#2515, MeshToolsSupport.hpp).
namespace meshtools {

// A mesh body, or a face of one (the view picks a mesh body's triangles as
// its face).
bool isMeshPick(const SelectionItem& item) {
  return (item.kind == SelectKind::Body || item.kind == SelectKind::Face) &&
         item.geometry == QStringLiteral("mesh");
}

SelectionItem meshBodyOf(const SelectionItem& item) {
  SelectionItem body{SelectKind::Body, item.owner, QString(), QStringLiteral("mesh")};
  body.occurrence = item.occurrence;
  return body;
}

// The mesh body input every mesh tool starts with.
InputDef meshBodyInput(const QString& tool) {
  return selectionInput(QStringLiteral("body"), QObject::tr("Mesh Body"), SelectKind::Body | SelectKind::Face, 1, 1)
      .withTooltip(QObject::tr("The mesh body, picked in the view or the browser"))
      .withAccepts(isMeshPick)
      .withConvert(meshBodyOf)
      .withRefusedHint([tool](const SelectionItem& item, const CommandState&) {
        return QObject::tr("%1 works on mesh bodies; pick a mesh body (the picked %2 is not one).")
            .arg(tool, SelectionItem::kindText(item.kind));
      });
}

QString meshBody(const CommandState& state) {
  const Selection& items = state.items(QStringLiteral("body"));
  return items.isEmpty() ? QString() : items.first().owner;
}

void loadMeshBody(const QJsonObject& feature, CommandState& state) {
  state.setItems(QStringLiteral("body"),
                 {SelectionItem{SelectKind::Body, str(feature, "body"), QString(), QStringLiteral("mesh")}});
}

// At the top of a mesh body's context menus.
bool allMeshOfOneBody(const Selection& items) {
  if (items.isEmpty()) {
    return false;
  }
  const QString owner = items.first().owner;
  for (const SelectionItem& item : items) {
    if (!isMeshPick(item) || item.owner != owner) {
      return false;
    }
  }
  return true;
}

// A mesh body's triangle count (the mesh_stats query); 0 when unknown.
int triangleCount(const QString& body, const CommandContext& context) {
  if (body.isEmpty()) {
    return 0;
  }
  const QJsonObject stats =
      context.queryObject({{QStringLiteral("query"), QStringLiteral("mesh_stats")}, {QStringLiteral("body"), body}});
  return stats.value(QStringLiteral("triangles")).toInt();
}

QJsonArray pointJson(const gp_Pnt& p) {
  return QJsonArray{p.X(), p.Y(), p.Z()};
}

} // namespace meshtools

using namespace meshtools;

// Mesh Section -------------------------------------------------------------

namespace {

// Mesh Section's Extent (mitcad#5968), for the catalogues: the panel looks
// the label up in the context Choice (mitcad#2737).
[[maybe_unused]] const char* const kSectionExtentChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Whole Mesh"),
    QT_TRANSLATE_NOOP("Choice", "From Plane"),
};

// Whole Mesh (the default): the sections spread over the mesh's extent
// along the plane's normal; From Plane: the first on the plane, the rest
// Spacing apart.
const Choices kSectionExtents = {
    {QStringLiteral("mesh"), QStringLiteral("Whole Mesh")},
    {QStringLiteral("plane"), QStringLiteral("From Plane")},
};

bool sectionsOverWholeMesh(const CommandState& state) {
  return state.choice(QStringLiteral("extent")) != QStringLiteral("plane");
}

// The Sections value the extent shows: Whole Mesh's own (10 by default) or
// From Plane's (1 by default, as before mitcad#5968).
QString sectionCountInput(const CommandState& state) {
  return sectionsOverWholeMesh(state) ? QStringLiteral("mesh_count") : QStringLiteral("count");
}

} // namespace

CommandDef meshSectionCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.mesh_section");
  def.name = QObject::tr("Mesh Section");
  def.icon = QStringLiteral("mesh-section");
  def.tooltip = QObject::tr("Cuts a mesh body by parallel planes into sketches of lines and arcs");
  def.keywords = {QStringLiteral("mesh"), QStringLiteral("section"), QStringLiteral("scan"),
                  QStringLiteral("reverse"), QStringLiteral("stl"), QStringLiteral("slice")};
  def.sketchCommand = true;
  // One section is one sketch, named in the panel (mitcad#6699).
  def.makesFeature = QStringLiteral("sketch");
  def.makesOneFeature = [](const CommandState& state) { return state.value(sectionCountInput(state)) == 1.0; };
  def.inputs = {
      meshBodyInput(QObject::tr("Mesh Section")),
      selectionInput(QStringLiteral("plane"), QObject::tr("Plane"), kPlaneKinds, 1, 1)
          .withTooltip(QObject::tr("A plane or planar face the sections lie parallel to"))
          .withAccepts(isPlanar)
          .withoutMeshes(),
      choiceInput(QStringLiteral("extent"), QObject::tr("Extent"), kSectionExtents, QStringLiteral("mesh"))
          .withTooltip(
              QObject::tr("Whole Mesh: from the mesh's bottom to its top. From Plane: the first on the plane")),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.05 mm"))
          .withTooltip(QObject::tr("How far the lines and arcs may lie from the section's points")),
      valueInput(QStringLiteral("mesh_count"), QObject::tr("Sections"), ValueKind::Unitless, QStringLiteral("10"))
          .withTooltip(QObject::tr("The number of sections over the mesh's height, each in a sketch of its own"))
          .withVisible(sectionsOverWholeMesh),
      valueInput(QStringLiteral("count"), QObject::tr("Sections"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The number of parallel sections, each in a sketch of its own"))
          .withVisible([](const CommandState& state) { return !sectionsOverWholeMesh(state); }),
      valueInput(QStringLiteral("spacing"), QObject::tr("Spacing"), ValueKind::Length, QStringLiteral("5 mm"))
          .withTooltip(QObject::tr("The distance between neighboring sections, along the plane's normal"))
          .withVisible([](const CommandState& state) {
            return !sectionsOverWholeMesh(state) && state.value(QStringLiteral("count")) > 1.0;
          }),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const QString body = meshBody(state);
    const Selection& plane = state.items(QStringLiteral("plane"));
    if (body.isEmpty() || plane.isEmpty()) {
      return result;
    }
    const bool wholeMesh = sectionsOverWholeMesh(state);
    const QString countInput = sectionCountInput(state);
    const double tolerance = state.value(QStringLiteral("tolerance"));
    const double count = state.value(countInput);
    const double spacing = state.value(QStringLiteral("spacing"));
    if (qIsNaN(tolerance) || qIsNaN(count)) {
      return result;
    }
    if (count < 1.0 || count != std::floor(count)) {
      return Built::failure(QObject::tr("The number of sections is a whole number, 1 or more."), countInput);
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("mesh_section")},
                        {QStringLiteral("body"), body},
                        {QStringLiteral("plane"), plane.first().reference()},
                        {QStringLiteral("tolerance"), tolerance}};
    if (wholeMesh) {
      // Whole Mesh (mitcad#5968): the spacing follows from the count and
      // the mesh's height.
      command.insert(QStringLiteral("extent"), QStringLiteral("mesh"));
      command.insert(QStringLiteral("count"), static_cast<int>(count));
    } else if (count > 1.0) {
      if (qIsNaN(spacing)) {
        return result;
      }
      command.insert(QStringLiteral("count"), static_cast<int>(count));
      command.insert(QStringLiteral("spacing"), spacing);
    }
    result.def = {{QStringLiteral("commands"), QJsonArray{command}}};
    return result;
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added mesh section of %1, %2 section(s)%3")
        .arg(meshBody(state))
        .arg(number(state.value(sectionCountInput(state))))
        .arg(sectionsOverWholeMesh(state) ? QStringLiteral(" over the whole mesh") : QString());
  };
  return def;
}

// Repair Mesh --------------------------------------------------------------

CommandDef meshRepairCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.mesh_repair");
  def.name = QObject::tr("Repair Mesh");
  def.icon = QStringLiteral("mesh-repair");
  def.tooltip = QObject::tr("Welds, orients and closes the holes of a mesh body, as a new body");
  def.keywords = {QStringLiteral("mesh"), QStringLiteral("repair"), QStringLiteral("weld"), QStringLiteral("holes"),
                  QStringLiteral("manifold"), QStringLiteral("orient"), QStringLiteral("stl")};
  def.featureType = QStringLiteral("mesh_repair");
  def.inputs = {
      meshBodyInput(QObject::tr("Repair Mesh")),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Weld Tolerance"), ValueKind::Length,
                 QStringLiteral("0.01 mm"))
          .withTooltip(QObject::tr("Corners closer than this become one")),
      checkInput(QStringLiteral("fill"), QObject::tr("Fill Holes"), true)
          .withTooltip(QObject::tr("Closes the holes up to the size below with new triangles")),
      valueInput(QStringLiteral("max_hole"), QObject::tr("Largest Hole"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("Holes up to this across are filled; larger ones stay open"))
          .withVisible([](const CommandState& state) { return state.checked(QStringLiteral("fill")); }),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.offeredAtTop = allMeshOfOneBody;
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const QString body = meshBody(state);
    if (body.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("mesh_repair")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("tolerance"), state.expression(QStringLiteral("tolerance"))}};
    if (state.checked(QStringLiteral("fill"))) {
      result.def.insert(QStringLiteral("max_hole"), state.expression(QStringLiteral("max_hole")));
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadMeshBody(feature, state);
    loadValue(state, QStringLiteral("tolerance"), feature.value(QStringLiteral("tolerance")), feature, context);
    const bool fill = feature.contains(QStringLiteral("max_hole"));
    state.setChecked(QStringLiteral("fill"), fill);
    if (fill) {
      loadValue(state, QStringLiteral("max_hole"), feature.value(QStringLiteral("max_hole")), feature, context);
    }
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added mesh repair of %1, weld tolerance %2")
        .arg(meshBody(state))
        .arg(number(state.value(QStringLiteral("tolerance"))));
  };
  return def;
}

// Decimate Mesh ------------------------------------------------------------

namespace {

const Choices kReduceTo = {
    {QStringLiteral("count"), QStringLiteral("Triangle Count")},
    {QStringLiteral("tolerance"), QStringLiteral("Tolerance")},
};

bool byCount(const CommandState& state) {
  return state.choice(QStringLiteral("reduce")) != QStringLiteral("tolerance");
}

// Keep (%) is the feature's own `keep` (mitcad#3528). A feature saved with
// only a count (`triangles`, before the share was kept) shows the share its
// count is of the mesh's triangles and keeps that count, as it was saved,
// while the share shown and the mesh body are left as they are: under this
// state object, the slot to give back ("triangles"), its value ("value",
// when known), the text shown in Keep (%) ("shown") and the mesh body
// ("body").
const char* const kSavedTarget = "saved_target";

// The model's count for a share (MeshDecimateDef's keep_target): rounded, at
// least 4.
long keepTarget(int total, double keep) {
  return std::max(4L, std::lround(total * keep / 100.0));
}

// The share a count is of a mesh of `total` triangles, as short as it can be
// written with the same count; empty when it cannot be worked out.
QString inferredShare(int total, double count) {
  if (total <= 0 || !(count > 0.0) || !std::isfinite(count)) {
    return QString();
  }
  const double exact = std::min(100.0, 100.0 * count / total);
  for (int decimals = 0; decimals <= 6; ++decimals) {
    const double scale = std::pow(10.0, decimals);
    const double share = std::round(exact * scale) / scale;
    if (share > 0.0 && share <= 100.0 && static_cast<double>(keepTarget(total, share)) == count) {
      return number(share);
    }
  }
  return number(std::round(exact * 100.0) / 100.0);
}

// The input mesh's triangle count; 0 when the body cannot be counted.
int countedTriangles(const QString& body, const CommandContext& context) {
  try {
    return triangleCount(body, context);
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Decimate Mesh: the mesh body %1 could not be counted: %2")
                              .arg(body, logname::text(QString::fromUtf8(e.what())));
    return 0;
  }
}

// A saved count's slot as the definition gives it back and its value (NaN
// when not known): a number as it is, the feature's own parameter as its
// expression, a borrowed one by name (as loadCount reads a count slot).
std::pair<QJsonValue, double> savedCount(const QJsonValue& slot, const QJsonObject& feature,
                                         const CommandContext& context) {
  if (slot.isDouble()) {
    return {slot, slot.toDouble()};
  }
  const QString name = slot.toString();
  const QString owner = feature.value(QStringLiteral("uid")).toString();
  try {
    for (const QJsonValue& value : context.queryArray(QStringLiteral("parameters"))) {
      const QJsonObject parameter = value.toObject();
      if (parameter.value(QStringLiteral("name")).toString() != name) {
        continue;
      }
      const QJsonValue given = parameter.value(QStringLiteral("owner")).toString() == owner
                                   ? parameter.value(QStringLiteral("expression"))
                                   : QJsonValue(name);
      return {given, parameter.value(QStringLiteral("value")).toDouble(qQNaN())};
    }
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Decimate Mesh: the parameters could not be read: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
  return {slot, qQNaN()};
}

// Keep (%) for a saved count, of the mesh as the panel finds it (again
// once the timeline is rolled back to the feature) while it still shows
// what was put there.
void showSavedShare(CommandState& state, const CommandContext& context) {
  QJsonObject saved = state.object(QString::fromLatin1(kSavedTarget));
  const QJsonValue count = saved.value(QStringLiteral("value"));
  if (saved.isEmpty() || !count.isDouble() ||
      state.text(QStringLiteral("keep")) != saved.value(QStringLiteral("shown")).toString()) {
    return;
  }
  const QString body = saved.value(QStringLiteral("body")).toString();
  const QString shown = inferredShare(countedTriangles(body, context), count.toDouble());
  if (shown.isEmpty()) {
    return;
  }
  state.setText(QStringLiteral("keep"), shown);
  saved.insert(QStringLiteral("shown"), shown);
  state.setObject(QString::fromLatin1(kSavedTarget), saved);
}

// Whether the build gives the saved count back: Keep (%) and the mesh body
// as they were loaded.
bool keepsSavedCount(const CommandState& state, const QString& body) {
  const QJsonObject saved = state.object(QString::fromLatin1(kSavedTarget));
  return !saved.isEmpty() && saved.value(QStringLiteral("body")).toString() == body &&
         state.text(QStringLiteral("keep")) == saved.value(QStringLiteral("shown")).toString();
}

} // namespace

CommandDef meshDecimateCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.mesh_decimate");
  def.name = QObject::tr("Decimate Mesh");
  def.icon = QStringLiteral("mesh-decimate");
  def.tooltip = QObject::tr("Makes a mesh body of fewer triangles, keeping its outline and sharp edges");
  def.keywords = {QStringLiteral("mesh"), QStringLiteral("decimate"), QStringLiteral("reduce"),
                  QStringLiteral("simplify"), QStringLiteral("triangles"), QStringLiteral("stl")};
  def.featureType = QStringLiteral("mesh_decimate");
  def.inputs = {
      meshBodyInput(QObject::tr("Decimate Mesh")),
      choiceInput(QStringLiteral("reduce"), QObject::tr("Reduce To"), kReduceTo, QStringLiteral("count"))
          .withTooltip(QObject::tr("Triangle Count: a share of the triangles. Tolerance: as few as stay within it")),
      valueInput(QStringLiteral("keep"), QObject::tr("Keep (%)"), ValueKind::Unitless, QStringLiteral("50"))
          .withTooltip(QObject::tr("The share of the mesh's triangles to keep, in percent"))
          .withVisible(byCount),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.05 mm"))
          .withTooltip(QObject::tr("How far the new surface may move from the mesh"))
          .withVisible([](const CommandState& state) { return !byCount(state); }),
      valueInput(QStringLiteral("sharp_angle"), QObject::tr("Sharp Edge Angle"), ValueKind::Angle,
                 QStringLiteral("30 deg"))
          .withTooltip(QObject::tr("Edges whose triangles meet at more than this are kept as they are")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const QString body = meshBody(state);
    if (body.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("mesh_decimate")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("sharp_angle"), state.expression(QStringLiteral("sharp_angle"))}};
    if (byCount(state)) {
      // A count saved without its share stays as it was saved until the
      // share or the mesh body is changed (mitcad#3528).
      if (keepsSavedCount(state, body)) {
        result.def.insert(QStringLiteral("triangles"),
                          state.object(QString::fromLatin1(kSavedTarget)).value(QStringLiteral("triangles")));
        return result;
      }
      const double keep = state.value(QStringLiteral("keep"));
      if (qIsNaN(keep)) {
        return result;
      }
      if (keep <= 0.0 || keep > 100.0) {
        return Built::failure(QObject::tr("Keep a share of the triangles above 0 and at most 100 percent."),
                              QStringLiteral("keep"));
      }
      // The share as entered: the model works the count out of the mesh as
      // the feature finds it.
      result.def.insert(QStringLiteral("keep"), state.expression(QStringLiteral("keep")));
    } else {
      result.def.insert(QStringLiteral("tolerance"), state.expression(QStringLiteral("tolerance")));
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadMeshBody(feature, state);
    state.setObject(QString::fromLatin1(kSavedTarget), QJsonObject());
    if (feature.contains(QStringLiteral("keep"))) {
      state.setChoice(QStringLiteral("reduce"), QStringLiteral("count"));
      loadCount(state, QStringLiteral("keep"), feature.value(QStringLiteral("keep")), feature, context);
    } else if (feature.contains(QStringLiteral("triangles"))) {
      state.setChoice(QStringLiteral("reduce"), QStringLiteral("count"));
      const auto [given, count] = savedCount(feature.value(QStringLiteral("triangles")), feature, context);
      QJsonObject saved{{QStringLiteral("triangles"), given}, {QStringLiteral("body"), str(feature, "body")}};
      if (!qIsNaN(count)) {
        saved.insert(QStringLiteral("value"), count);
      }
      // Without a share to show, Keep (%) keeps its default and the saved
      // count stays unless the share is changed.
      saved.insert(QStringLiteral("shown"), state.text(QStringLiteral("keep")));
      state.setObject(QString::fromLatin1(kSavedTarget), saved);
      showSavedShare(state, context);
    } else {
      state.setChoice(QStringLiteral("reduce"), QStringLiteral("tolerance"));
      loadValue(state, QStringLiteral("tolerance"), feature.value(QStringLiteral("tolerance")), feature, context);
    }
    if (feature.contains(QStringLiteral("sharp_angle"))) {
      loadValue(state, QStringLiteral("sharp_angle"), feature.value(QStringLiteral("sharp_angle")), feature, context);
    }
  };
  // A saved count's share, of the mesh as the feature finds it.
  def.rolledBack = showSavedShare;
  def.describe = [](const CommandState& state, const CommandContext&) {
    return byCount(state) ? QStringLiteral("Added mesh decimate of %1, keep %2 percent")
                                .arg(meshBody(state), number(state.value(QStringLiteral("keep"))))
                          : QStringLiteral("Added mesh decimate of %1, tolerance %2")
                                .arg(meshBody(state), number(state.value(QStringLiteral("tolerance"))));
  };
  return def;
}

// Remove Region ------------------------------------------------------------

namespace {

// Remove Region's Triangles (mitcad#3366), for the catalogues: the panel
// looks the label up in the context Choice (mitcad#2737).
[[maybe_unused]] const char* const kRemoveToolChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Triangles"),
};

const Choices kRemoveTools = {
    {QStringLiteral("lasso"), QStringLiteral("Lasso")},
    {QStringLiteral("brush"), QStringLiteral("Brush")},
    {QStringLiteral("triangles"), QStringLiteral("Triangles")},
};

bool brushTool(const CommandState& state) {
  return state.choice(QStringLiteral("tool")) == QStringLiteral("brush");
}

// Triangles picked one by one (mitcad#3366).
bool trianglesTool(const CommandState& state) {
  return state.choice(QStringLiteral("tool")) == QStringLiteral("triangles");
}

bool lassoTool(const CommandState& state) {
  return !brushTool(state) && !trianglesTool(state);
}

// How far a click may lie from the triangle the mesh_triangles query finds
// nearest to it (mm), at least: a click on the mesh lies on its triangle,
// one on another body does not.
constexpr double kTriangleClickTolerance = 0.01;

// The triangles picked: {"body": uid, "numbers": [n, ...], "corners":
// [[[x, y, z] × 3] or [], ...]}, the corners in the body's coordinates in
// the order of the numbers (none where not known). Picks of another body
// than the one in Mesh Body are none.
QJsonObject pickedTriangles(const CommandState& state) {
  const QJsonObject picked = state.object(QStringLiteral("picked_triangles"));
  const QString body = meshBody(state);
  return !body.isEmpty() && picked.value(QStringLiteral("body")).toString() == body ? picked : QJsonObject();
}

QJsonArray triangleNumbers(const CommandState& state) {
  return pickedTriangles(state).value(QStringLiteral("numbers")).toArray();
}

void setPickedTriangles(CommandState& state, const QString& body, const QJsonArray& numbers,
                        const QJsonArray& corners) {
  state.setObject(QStringLiteral("picked_triangles"), QJsonObject{{QStringLiteral("body"), body},
                                                                  {QStringLiteral("numbers"), numbers},
                                                                  {QStringLiteral("corners"), corners}});
}

// The mesh_triangles query's triangles; empty when it refused.
QJsonArray meshTriangles(const QString& body, const QString& key, const QJsonValue& value,
                         const CommandContext& context) {
  try {
    return context
        .queryObject({{QStringLiteral("query"), QStringLiteral("mesh_triangles")},
                      {QStringLiteral("body"), body},
                      {key, value}})
        .value(QStringLiteral("triangles"))
        .toArray();
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Remove Region triangles: the mesh's triangles are not known: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
    return QJsonArray();
  }
}

// A click on the mesh takes the triangle under it, or a picked one out
// again.
void toggleTriangleAt(const SelectionItem& item, CommandState& state, const CommandContext& context) {
  const QString body = meshBody(state);
  if (!item.at || body.isEmpty()) {
    return;
  }
  const QJsonObject hit =
      meshTriangles(body, QStringLiteral("point"), QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]}, context)
          .at(0)
          .toObject();
  // A click beside an edge hits within the view's pick tolerance of it,
  // a few pixels.
  const double pixel = context.pixelSize(gp_Pnt((*item.at)[0], (*item.at)[1], (*item.at)[2]));
  const double tolerance =
      std::isfinite(pixel) && pixel > 0.0 ? std::max(kTriangleClickTolerance, 3.0 * pixel) : kTriangleClickTolerance;
  if (hit.isEmpty() || hit.value(QStringLiteral("distance")).toDouble() > tolerance) {
    qDebug().noquote() << QStringLiteral("Remove Region triangles: the click is not on the mesh body");
    return;
  }
  const int number = hit.value(QStringLiteral("triangle")).toInt();
  const QJsonObject picked = pickedTriangles(state);
  QJsonArray numbers = picked.value(QStringLiteral("numbers")).toArray();
  QJsonArray corners = picked.value(QStringLiteral("corners")).toArray();
  qsizetype found = -1;
  for (qsizetype i = 0; i < numbers.size(); ++i) {
    if (numbers.at(i).toInt() == number) {
      found = i;
      break;
    }
  }
  if (found >= 0) {
    numbers.removeAt(found);
    if (found < corners.size()) {
      corners.removeAt(found);
    }
  } else {
    numbers.append(number);
    while (corners.size() < numbers.size() - 1) {
      corners.append(QJsonArray());
    }
    corners.append(hit.value(QStringLiteral("corners")));
  }
  setPickedTriangles(state, body, numbers, corners);
  qDebug().noquote() << QStringLiteral("Remove Region triangles: %1 picked").arg(numbers.size());
}

// The lasso's state: {"normal": [x, y, z], "points": [[x, y, z], ...]}.
QJsonArray lassoPoints(const CommandState& state) {
  return state.object(QStringLiteral("lasso")).value(QStringLiteral("points")).toArray();
}

QJsonArray brushPoints(const CommandState& state) {
  return state.object(QStringLiteral("brush_points")).value(QStringLiteral("points")).toArray();
}

} // namespace

CommandDef meshRemoveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.mesh_remove");
  def.name = QObject::tr("Remove Region");
  def.icon = QStringLiteral("mesh-remove");
  def.tooltip = QObject::tr("Removes mesh triangles inside a lasso, under a brush or picked one by one");
  def.keywords = {QStringLiteral("mesh"), QStringLiteral("remove"), QStringLiteral("delete"),
                  QStringLiteral("lasso"), QStringLiteral("brush"), QStringLiteral("triangles"),
                  QStringLiteral("clean")};
  def.featureType = QStringLiteral("mesh_remove");
  def.inputs = {
      meshBodyInput(QObject::tr("Remove Region")),
      choiceInput(QStringLiteral("tool"), QObject::tr("Select With"), kRemoveTools, QStringLiteral("lasso"))
          .withTooltip(QObject::tr("Lasso: click round triangles. Brush: click where triangles go. Triangles: "
                                   "click each one")),
      // Triangles picked one by one (mitcad#3366): a click takes the
      // triangle under it, a click on a picked one takes it out again
      // (seen with the preview hidden, Ctrl held), Backspace the last one;
      // Delete removes the picked ones as OK does.
      selectionInput(QStringLiteral("triangles"), QObject::tr("Triangles"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("Click each triangle to remove; Backspace drops the last one, Delete removes "
                                   "the picked triangles"))
          .withAccepts(isMeshPick)
          .withVisible(trianglesTool)
          .withActiveWhenShown()
          .withOnPick(toggleTriangleAt)
          .withDeleteApplies(
              [](const CommandState& state) { return trianglesTool(state) && !triangleNumbers(state).isEmpty(); })
          .withItemsText([](const Selection&, const CommandState& state, const CommandContext&) {
            const qsizetype count = triangleNumbers(state).size();
            return count == 1 ? QObject::tr("1 triangle") : QObject::tr("%1 triangles").arg(count);
          }),
      selectionInput(QStringLiteral("brush"), QObject::tr("Brush"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("Click on the mesh: the triangles within the radius go; click again for more"))
          .withAccepts(isMeshPick)
          .withVisible(brushTool)
          .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext&) {
            if (!item.at) {
              return;
            }
            QJsonArray points = brushPoints(state);
            points.append(QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
            state.setObject(QStringLiteral("brush_points"), QJsonObject{{QStringLiteral("points"), points}});
            qDebug().noquote() << QStringLiteral("Remove Region brush: %1 points").arg(points.size());
          }),
      valueInput(QStringLiteral("radius"), QObject::tr("Brush Radius"), ValueKind::Length, QStringLiteral("2 mm"))
          .withTooltip(QObject::tr("The triangles within this of a brush click go"))
          .withVisible(brushTool),
      checkInput(QStringLiteral("through"), QObject::tr("Through"), false)
          .withTooltip(QObject::tr("Also the triangles inside the lasso that face away from the view"))
          .withVisible(lassoTool),
      checkInput(QStringLiteral("fill"), QObject::tr("Fill Hole"), false)
          .withTooltip(QObject::tr("Closes the hole the triangles leave with new triangles")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  // The lasso: clicks on a plane through the mesh's middle, facing the view
  // when the lasso began.
  def.cursorPlane = [&context](const CommandState& state) -> std::optional<gp_Ax3> {
    if (!lassoTool(state) || state.items(QStringLiteral("body")).isEmpty()) {
      return std::nullopt;
    }
    const std::optional<gp_Pnt> centre = centerOf(state.items(QStringLiteral("body")), context);
    if (!centre) {
      return std::nullopt;
    }
    const QJsonArray normal = state.object(QStringLiteral("lasso")).value(QStringLiteral("normal")).toArray();
    if (normal.size() == 3) {
      const gp_Vec n(normal.at(0).toDouble(), normal.at(1).toDouble(), normal.at(2).toDouble());
      if (n.Magnitude() > 1e-12) {
        return gp_Ax3(*centre, gp_Dir(n));
      }
    }
    const std::optional<gp_Dir> toward = context.towardViewer(*centre);
    if (!toward) {
      return std::nullopt;
    }
    return gp_Ax3(*centre, *toward);
  };
  def.cursorPlaneMoved = [](const std::optional<gp_Pnt>&, CommandState&, const CommandContext&) { return false; };
  def.cursorPlaneClicked = [&context](const gp_Pnt& point, CommandState& state, const CommandContext&) {
    QJsonObject lasso = state.object(QStringLiteral("lasso"));
    QJsonArray points = lasso.value(QStringLiteral("points")).toArray();
    if (points.isEmpty()) {
      const std::optional<gp_Pnt> centre = centerOf(state.items(QStringLiteral("body")), context);
      const std::optional<gp_Dir> toward = centre ? context.towardViewer(*centre) : std::nullopt;
      if (!toward) {
        return false;
      }
      lasso.insert(QStringLiteral("normal"), QJsonArray{toward->X(), toward->Y(), toward->Z()});
    }
    points.append(pointJson(point));
    lasso.insert(QStringLiteral("points"), points);
    state.setObject(QStringLiteral("lasso"), lasso);
    qDebug().noquote() << QStringLiteral("Remove Region lasso: %1 points").arg(points.size());
    return true;
  };
  // Backspace takes the last lasso point or brush click back.
  def.backspace = [](CommandState& state, const CommandContext&) {
    if (lassoTool(state)) {
      QJsonObject lasso = state.object(QStringLiteral("lasso"));
      QJsonArray points = lasso.value(QStringLiteral("points")).toArray();
      if (points.isEmpty()) {
        return false;
      }
      points.removeLast();
      if (points.isEmpty()) {
        lasso = QJsonObject();
      } else {
        lasso.insert(QStringLiteral("points"), points);
      }
      state.setObject(QStringLiteral("lasso"), lasso);
      return true;
    }
    if (trianglesTool(state)) {
      // The last triangle picked (mitcad#3366).
      const QJsonObject picked = pickedTriangles(state);
      QJsonArray numbers = picked.value(QStringLiteral("numbers")).toArray();
      if (numbers.isEmpty()) {
        return false;
      }
      QJsonArray corners = picked.value(QStringLiteral("corners")).toArray();
      if (corners.size() >= numbers.size()) {
        corners.removeAt(numbers.size() - 1);
      }
      numbers.removeLast();
      setPickedTriangles(state, meshBody(state), numbers, corners);
      qDebug().noquote() << QStringLiteral("Remove Region triangles: %1 picked").arg(numbers.size());
      return true;
    }
    QJsonArray points = brushPoints(state);
    if (points.isEmpty()) {
      return false;
    }
    points.removeLast();
    state.setObject(QStringLiteral("brush_points"), QJsonObject{{QStringLiteral("points"), points}});
    return true;
  };
  // The picked triangles' edges drawn over the view (mitcad#3366): the
  // preview shows the mesh without them, the outlines where they were.
  def.viewLines = [](const CommandState& state, const CommandContext& context) {
    std::vector<std::vector<gp_Pnt>> lines;
    if (!trianglesTool(state)) {
      return lines;
    }
    // The corners are in the body's component's coordinates; the lines
    // are drawn in the design's, through the occurrence the body was
    // picked in.
    const Selection& bodies = state.items(QStringLiteral("body"));
    const QString occurrence = bodies.isEmpty() ? QString() : bodies.first().occurrence;
    QJsonArray occurrences;
    if (!occurrence.isEmpty()) {
      try {
        occurrences = componentsOf(context).value(QStringLiteral("occurrences")).toArray();
      } catch (const std::exception&) {
        return lines;
      }
    }
    const auto placed = [&occurrence, &occurrences](const QJsonValue& corner) -> std::optional<gp_Pnt> {
      const QJsonArray xyz = corner.toArray();
      if (xyz.size() != 3) {
        return std::nullopt;
      }
      const std::array<double, 3> at{xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble()};
      if (occurrence.isEmpty()) {
        return gp_Pnt(at[0], at[1], at[2]);
      }
      return clickInDesign(at, occurrences, occurrence);
    };
    for (const QJsonValue& triangle : pickedTriangles(state).value(QStringLiteral("corners")).toArray()) {
      const QJsonArray corners = triangle.toArray();
      std::vector<gp_Pnt> outline;
      for (const QJsonValue& corner : corners) {
        if (const std::optional<gp_Pnt> p = placed(corner)) {
          outline.push_back(*p);
        }
      }
      if (outline.size() == 3) {
        outline.push_back(outline.front());
        lines.push_back(outline);
      }
    }
    return lines;
  };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const QString body = meshBody(state);
    if (body.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("mesh_remove")}, {QStringLiteral("body"), body}};
    if (lassoTool(state)) {
      const QJsonObject lasso = state.object(QStringLiteral("lasso"));
      if (lassoPoints(state).size() < 3) {
        return Built::asking(QObject::tr("Click round the triangles to remove in the view, three points or more."));
      }
      result.def.insert(QStringLiteral("lassos"), QJsonArray{lasso});
      if (state.checked(QStringLiteral("through"))) {
        result.def.insert(QStringLiteral("through"), true);
      }
    } else if (trianglesTool(state)) {
      // The picked triangles by their numbers (mitcad#3366).
      const QJsonArray numbers = triangleNumbers(state);
      if (numbers.isEmpty()) {
        return Built::asking(QObject::tr("Click the triangles to remove on the mesh."), QStringLiteral("triangles"));
      }
      result.def.insert(QStringLiteral("triangles"), numbers);
    } else {
      const QJsonArray points = brushPoints(state);
      if (points.isEmpty()) {
        return Built::asking(QObject::tr("Click on the mesh where triangles are to go."), QStringLiteral("brush"));
      }
      result.def.insert(QStringLiteral("brush"), points);
      result.def.insert(QStringLiteral("radius"), state.expression(QStringLiteral("radius")));
    }
    if (state.checked(QStringLiteral("fill"))) {
      result.def.insert(QStringLiteral("fill"), true);
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadMeshBody(feature, state);
    const QJsonArray lassos = feature.value(QStringLiteral("lassos")).toArray();
    const QJsonArray triangles = feature.value(QStringLiteral("triangles")).toArray();
    if (!lassos.isEmpty()) {
      state.setChoice(QStringLiteral("tool"), QStringLiteral("lasso"));
      state.setObject(QStringLiteral("lasso"), lassos.first().toObject());
    } else if (!triangles.isEmpty()) {
      // Picked triangles (mitcad#3366), their corners asked again for the
      // outlines; none where the mesh does not have the number.
      state.setChoice(QStringLiteral("tool"), QStringLiteral("triangles"));
      const QString body = str(feature, "body");
      QJsonArray corners;
      const QJsonArray found = meshTriangles(body, QStringLiteral("triangles"), triangles, context);
      for (const QJsonValue& number : triangles) {
        QJsonValue cornersOf = QJsonArray();
        for (const QJsonValue& entry : found) {
          if (entry.toObject().value(QStringLiteral("triangle")).toInt() == number.toInt()) {
            cornersOf = entry.toObject().value(QStringLiteral("corners"));
            break;
          }
        }
        corners.append(cornersOf);
      }
      setPickedTriangles(state, body, triangles, corners);
    } else {
      state.setChoice(QStringLiteral("tool"), QStringLiteral("brush"));
      state.setObject(QStringLiteral("brush_points"),
                      QJsonObject{{QStringLiteral("points"), feature.value(QStringLiteral("brush")).toArray()}});
      loadValue(state, QStringLiteral("radius"), feature.value(QStringLiteral("radius")), feature, context);
    }
    state.setChecked(QStringLiteral("through"), feature.value(QStringLiteral("through")).toBool());
    state.setChecked(QStringLiteral("fill"), feature.value(QStringLiteral("fill")).toBool());
  };
  // The panel holds one lasso, one brush's clicks or picked triangles
  // (mitcad#3366), one of them.
  def.canEdit = [](const QJsonObject& feature) {
    const QJsonArray lassos = feature.value(QStringLiteral("lassos")).toArray();
    const int picks = (lassos.isEmpty() ? 0 : 1) +
                      (feature.value(QStringLiteral("brush")).toArray().isEmpty() ? 0 : 1) +
                      (feature.value(QStringLiteral("triangles")).toArray().isEmpty() ? 0 : 1);
    return lassos.size() <= 1 && picks <= 1;
  };
  def.editRefusal = [](const QJsonObject&) {
    return QObject::tr("This region was picked by several lassos, or by more than one of a lasso, a brush and "
                       "triangles, which the panel cannot show; change it through its definition.");
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString filled = state.checked(QStringLiteral("fill")) ? QStringLiteral(", filled") : QString();
    if (trianglesTool(state)) {
      return QStringLiteral("Added mesh remove of %1 by %2 picked triangles%3")
          .arg(meshBody(state))
          .arg(triangleNumbers(state).size())
          .arg(filled);
    }
    return lassoTool(state) ? QStringLiteral("Added mesh remove of %1 by a lasso of %2 points%3")
                                  .arg(meshBody(state))
                                  .arg(lassoPoints(state).size())
                                  .arg(filled)
                            : QStringLiteral("Added mesh remove of %1 by %2 brush clicks%3")
                                  .arg(meshBody(state))
                                  .arg(brushPoints(state).size())
                                  .arg(filled);
  };
  return def;
}

// Segment Mesh -------------------------------------------------------------

CommandDef meshSegmentCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.mesh_segment");
  def.name = QObject::tr("Segment Mesh");
  def.icon = QStringLiteral("mesh-segment");
  def.tooltip = QObject::tr("Splits a mesh body into planes, cylinders and free-form regions");
  def.keywords = {QStringLiteral("mesh"), QStringLiteral("segment"), QStringLiteral("regions"),
                  QStringLiteral("curvature"), QStringLiteral("split"), QStringLiteral("reverse")};
  def.featureType = QStringLiteral("mesh_segment");
  def.inputs = {
      meshBodyInput(QObject::tr("Segment Mesh")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("20 deg"))
          .withTooltip(QObject::tr("Neighboring triangles whose normals differ by more than this part regions")),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.05 mm"))
          .withTooltip(QObject::tr("How far a region may lie from the plane or cylinder it is taken for")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const QString body = meshBody(state);
    if (body.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("mesh_segment")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("angle"), state.expression(QStringLiteral("angle"))},
                  {QStringLiteral("tolerance"), state.expression(QStringLiteral("tolerance"))}};
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadMeshBody(feature, state);
    loadValue(state, QStringLiteral("angle"), feature.value(QStringLiteral("angle")), feature, context);
    loadValue(state, QStringLiteral("tolerance"), feature.value(QStringLiteral("tolerance")), feature, context);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added mesh segment of %1, angle %2")
        .arg(meshBody(state), degrees(state.value(QStringLiteral("angle"))));
  };
  return def;
}

// Fit Surface --------------------------------------------------------------

namespace {

const Choices kFitSurfaces = {
    {QStringLiteral("auto"), QStringLiteral("Auto")},          {QStringLiteral("plane"), QStringLiteral("Plane")},
    {QStringLiteral("cylinder"), QStringLiteral("Cylinder")}, {QStringLiteral("cone"), QStringLiteral("Cone")},
    {QStringLiteral("sphere"), QStringLiteral("Sphere")},     {QStringLiteral("bspline"), QStringLiteral("B-Spline")},
};

} // namespace

CommandDef meshFitSurfaceCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.mesh_fit_surface");
  def.name = QObject::tr("Fit Surface");
  def.icon = QStringLiteral("mesh-fit-surface");
  def.tooltip = QObject::tr("Fits a plane, cylinder, cone, sphere or B-spline surface to a mesh");
  def.keywords = {QStringLiteral("mesh"), QStringLiteral("fit"), QStringLiteral("surface"), QStringLiteral("reverse"),
                  QStringLiteral("plane"), QStringLiteral("cylinder"), QStringLiteral("bspline")};
  def.featureType = QStringLiteral("mesh_fit_surface");
  def.inputs = {
      meshBodyInput(QObject::tr("Fit Surface")),
      choiceInput(QStringLiteral("surface"), QObject::tr("Surface"), kFitSurfaces, QStringLiteral("auto"))
          .withTooltip(QObject::tr("Auto: the simplest that lies within the tolerance")),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.05 mm"))
          .withTooltip(QObject::tr("How far the surface may lie from the mesh")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const QString body = meshBody(state);
    if (body.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("mesh_fit_surface")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("tolerance"), state.expression(QStringLiteral("tolerance"))}};
    const QString surface = state.choice(QStringLiteral("surface"));
    if (!surface.isEmpty() && surface != QStringLiteral("auto")) {
      result.def.insert(QStringLiteral("surface"), surface);
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadMeshBody(feature, state);
    const QString surface = feature.value(QStringLiteral("surface")).toString();
    state.setChoice(QStringLiteral("surface"), surface.isEmpty() ? QStringLiteral("auto") : surface);
    loadValue(state, QStringLiteral("tolerance"), feature.value(QStringLiteral("tolerance")), feature, context);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added mesh fit surface (%1) of %2")
        .arg(label(kFitSurfaces, state.choice(QStringLiteral("surface"))), meshBody(state));
  };
  return def;
}

} // namespace mitcad::cmd
