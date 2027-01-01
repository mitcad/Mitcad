// SPDX-License-Identifier: MIT
// The SURFACE group (mitcad#455; reference/sweeps-surfaces.md, "Surface modelling" and
// "Patch, Stitch and Thicken"): surface bodies made by Surface Extrude,
// Surface Revolve, Surface Sweep and Surface Loft (the solid features with
// "surface" set), filled, sewn and made solid by Patch, Stitch and Thicken
// (mitcad#456), and the surface features of the later families.
#include <algorithm>
#include <array>
#include <cmath>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include <QDebug>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>

// Surface Loft's chains of edges (mitcad#2395).
#include <BRep_Tool.hxx>
#include <TopExp.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "../framework/CommandRegistry.hpp"
#include "../framework/InputPicks.hpp"
#include "../framework/OpeningEdges.hpp"
#include "BlendSides.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "Commands.hpp"
#include "LoftEdit.hpp"
#include "LoftEnds.hpp"
#include "LoftPanelExtras.hpp"
#include "PathLinks.hpp"
#include "PlaceInputs.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kSurfaceCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Angle"),
    QT_TRANSLATE_NOOP("Choice", "Full"),
};

namespace mitcad::cmd {
namespace {

const QString kOneSide = QStringLiteral("one_side");
const QString kTwoSides = QStringLiteral("two_sides");
const QString kSymmetric = QStringLiteral("symmetric");

const Choices kDirections = {{QStringLiteral("one_side"), QStringLiteral("One Side")},
                             {QStringLiteral("two_sides"), QStringLiteral("Two Sides")},
                             {QStringLiteral("symmetric"), QStringLiteral("Symmetric")}};
const Choices kContinuity = {{QStringLiteral("g0"), QStringLiteral("G0 (through the edges)")},
                             {QStringLiteral("g1"), QStringLiteral("G1 (tangent)")},
                             {QStringLiteral("g2"), QStringLiteral("G2 (curvature)")}};

std::function<bool(const CommandState&)> choiceIs(const QString& id, const QString& value) {
  return [id, value](const CommandState& state) { return state.choice(id) == value; };
}

CommandDef surfaceCommand(const char* id, const QString& name, const char* icon, const QString& tooltip) {
  CommandDef def;
  def.id = QString::fromLatin1(id);
  def.name = name;
  def.icon = QString::fromLatin1(icon);
  def.tooltip = tooltip;
  def.keywords = {QStringLiteral("surface"), QStringLiteral("sheet")};
  return def;
}

// --- Profiles and curves of a surface sweep

// The input of the profiles and sketch curves a surface sweep takes, and
// Chain Selection for the curves. A 3D sketch's profiles and curves in its
// sketch plane too (mitcad#1550). With `acrossSketches` sketch curves
// alone may be of several sketches (mitcad#3212, addSheetInputs). With
// `bodyEdges` (Surface Extrude and Surface Revolve, mitcad#5020) edges of
// one body alone too, open or closed, in one plane or not: the model's
// `profile_edges`. With `curveFeatures` (Surface Extrude and Surface
// Revolve, mitcad#5021) a curve feature's curve too, clicked in the view or
// the Browser: the model's `curves: {"feature"}`.
QVector<InputDef> sheetInputs(const CommandContext& context, bool acrossSketches = false, bool bodyEdges = false,
                              bool curveFeatures = false) {
  SelectFilter kinds = SelectKind::Profile | SelectKind::SketchCurve;
  if (bodyEdges) {
    kinds |= SelectKind::Edge;
  }
  if (curveFeatures) {
    kinds |= SelectKind::Feature;
  }
  const QString tooltip =
      bodyEdges && curveFeatures
          ? QObject::tr("Profiles' boundaries, sketch curves, edges of one body, or a curve feature's curve")
      : bodyEdges ? QObject::tr("Profiles' boundaries, sketch curves of one sketch or several, or edges of one body")
      : curveFeatures
          ? QObject::tr("Profiles' boundaries, sketch curves of one sketch or several, or a curve feature's curve")
      : acrossSketches
          ? QObject::tr("Profiles' boundaries and sketch curves, open or closed; curves alone may be of several "
                        "sketches")
          : QObject::tr("Profiles' boundaries and sketch curves, open or closed, of one sketch");
  InputDef profiles =
      selectionInput(QStringLiteral("profiles"), QObject::tr("Profiles"), kinds, 1, 0)
          .withTooltip(tooltip)
          .withAccepts([&context, curveFeatures](const SelectionItem& item) {
            if (item.kind == SelectKind::Feature) {
              return curveFeatures && isFeatureCurve(item);
            }
            return isEdgeItem(item) || planeCurveTakes(item, context);
          })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState& state) {
            if (item.kind == SelectKind::Feature && !isFeatureCurve(item)) {
              return QObject::tr("This feature makes no curve: pick sketch curves, profiles or a curve feature's "
                                 "curve.");
            }
            const Selection& held = state.items(QStringLiteral("profiles"));
            if (isEdgeItem(item)) {
              return std::all_of(held.begin(), held.end(), isEdgeItem)
                         ? QObject::tr("Profiles holds edges of another body: select edges of one body.")
                         : QObject::tr("Profiles holds profiles or sketch curves, which body edges do not join: "
                                       "clear Profiles first.");
            }
            if (std::any_of(held.begin(), held.end(), isEdgeItem)) {
              return QObject::tr("Profiles holds body edges, which go alone: clear Profiles first.");
            }
            if (item.kind == SelectKind::Feature) {
              return QString();
            }
            return planeCurveRefusal(item, context);
          })
          .withWholeTexts(); // mitcad#7368
  if (bodyEdges) {
    // Edges of one body alone (mitcad#5020); a curve feature's curve not
    // beside them (mitcad#5021).
    profiles.withPickRule(
        nullptr, [&context](const SelectionItem& item, const CommandState& state) {
          const Selection& held = state.items(QStringLiteral("profiles"));
          if (isEdgeItem(item)) {
            return edgeJoins(item, held);
          }
          if (std::any_of(held.begin(), held.end(), isEdgeItem)) {
            return false;
          }
          return item.kind == SelectKind::Feature || planeCurveTakes(item, context);
        });
  }
  return {
      profiles,
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("Also take the curves joined to the selected ones")),
  };
}

// The profiles and curves picked into the definition; false (with the
// error) when they are not of one sketch. With `acrossSketches` (Surface
// Extrude, Revolve and Sweep, mitcad#3212), sketch curves alone of several
// sketches are one profile of curves joined across them.
bool addSheetInputs(QJsonObject& def, const CommandState& state, const CommandContext& context, Built& result,
                    bool acrossSketches = false) {
  Selection picked = state.items(QStringLiteral("profiles"));
  // Edges of one body alone (mitcad#5020): open or closed, in one plane
  // or not, as the model's `profile_edges`.
  QJsonObject edges;
  if (const QString refused = surfaceProfileEdges(picked, edges); !refused.isEmpty()) {
    result = Built::failure(refused, QStringLiteral("profiles"));
    return false;
  }
  if (!edges.isEmpty()) {
    def.insert(QStringLiteral("profile_edges"), edges);
    def.insert(QStringLiteral("surface"), true);
    def.insert(QStringLiteral("operation"), QStringLiteral("new_body"));
    return true;
  }
  // A curve feature's curve (mitcad#5021, sheetInputs' `curveFeatures`):
  // one, as `curves`, beside profiles but not beside sketch curves.
  Selection features;
  for (qsizetype i = picked.size() - 1; i >= 0; --i) {
    if (isFeatureCurve(picked.at(i))) {
      features.prepend(picked.takeAt(i));
    }
  }
  if (!features.isEmpty()) {
    if (features.size() > 1) {
      result = Built::failure(QObject::tr("Pick one curve feature's curve; join several with Composite Curve."),
                              QStringLiteral("profiles"));
      return false;
    }
    if (std::any_of(picked.begin(), picked.end(),
                    [](const SelectionItem& item) { return item.kind == SelectKind::SketchCurve; })) {
      result = Built::failure(QObject::tr("Pick sketch curves or a curve feature's curve, not both."),
                              QStringLiteral("profiles"));
      return false;
    }
    if (!picked.isEmpty()) {
      const QString sketch = oneSketch(picked, result, QStringLiteral("profiles"), context);
      if (sketch.isEmpty()) {
        return false;
      }
      def.insert(QStringLiteral("profiles"), profileRefsOf(picked, state, context));
    }
    def.insert(QStringLiteral("curves"), QJsonObject{{QStringLiteral("feature"), features.first().owner}});
    def.insert(QStringLiteral("surface"), true);
    def.insert(QStringLiteral("operation"), QStringLiteral("new_body"));
    return true;
  }
  if (acrossSketches && curvesOfSeveralSketches(picked)) {
    def.insert(QStringLiteral("profile_curves"), profileCurvesOf(picked, state.checked(QStringLiteral("chain"))));
    def.insert(QStringLiteral("surface"), true);
    def.insert(QStringLiteral("operation"), QStringLiteral("new_body"));
    return true;
  }
  const QString sketch = oneSketch(picked, result, QStringLiteral("profiles"), context);
  if (sketch.isEmpty()) {
    return false;
  }
  Selection profiles;
  Selection curves;
  for (const SelectionItem& item : picked) {
    (item.kind == SelectKind::Profile ? profiles : curves).append(item);
  }
  if (!profiles.isEmpty()) {
    def.insert(QStringLiteral("profiles"), profileRefsOf(profiles, state, context));
  }
  if (!curves.isEmpty()) {
    def.insert(QStringLiteral("curves"),
               pathOf(curves, state.checked(QStringLiteral("chain")), result, QStringLiteral("profiles")));
  }
  def.insert(QStringLiteral("surface"), true);
  def.insert(QStringLiteral("operation"), QStringLiteral("new_body"));
  return result.error.isEmpty();
}

void loadSheetInputs(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  Selection picked = profilesOf(feature.value(QStringLiteral("profiles")).toArray());
  bool chain = true;
  // Curves Replace Component marked are an edge that is not there
  // (mitcad#7068): nothing to show, so other curves are picked.
  const QJsonValue swept = feature.value(QStringLiteral("curves"));
  if (feature.contains(QStringLiteral("curves")) && !swept.toObject().contains(QStringLiteral("edges"))) {
    if (const auto curves = pathItems(swept, context, &chain)) {
      picked += *curves;
    }
  }
  // Curves of several sketches (mitcad#3212).
  if (feature.contains(QStringLiteral("profile_curves"))) {
    if (const auto curves = profileCurvesItems(feature.value(QStringLiteral("profile_curves")), context, &chain)) {
      picked += *curves;
    }
  }
  // Edges of one body (mitcad#5020).
  if (const auto edges = wallEdgeItems(feature.value(QStringLiteral("profile_edges")), context)) {
    picked += *edges;
  }
  state.setItems(QStringLiteral("profiles"), picked);
  // Another component's regions' links (mitcad#3553).
  keepProfileLinks(state, feature.value(QStringLiteral("profiles")).toArray());
  state.setChecked(QStringLiteral("chain"), chain);
}

// A surface feature (surface set) whose curves the panel can show.
bool sheetEditable(const QJsonObject& feature, const CommandContext& context) {
  if (!feature.value(QStringLiteral("surface")).toBool() ||
      feature.value(QStringLiteral("operation")).toString() != QStringLiteral("new_body")) {
    return false;
  }
  // Curves of several sketches (mitcad#3212), without portions to keep.
  if (feature.contains(QStringLiteral("profile_curves")) &&
      !profileCurvesItems(feature.value(QStringLiteral("profile_curves")), context).has_value()) {
    return false;
  }
  // Edges of one body (mitcad#5020), each shown.
  if (feature.contains(QStringLiteral("profile_edges")) &&
      !wallEdgeItems(feature.value(QStringLiteral("profile_edges")), context).has_value()) {
    return false;
  }
  return !feature.contains(QStringLiteral("curves")) ||
         pathItems(feature.value(QStringLiteral("curves")), context).has_value();
}

// --- A curve feature's curve in Surface Extrude (mitcad#5021)

// Whether Profiles hold a curve feature's curve: it lies in no sketch
// plane, so Along gives the model's `direction` (alongOf).
bool picksCurveFeature(const CommandState& state) {
  const Selection& items = state.items(QStringLiteral("profiles"));
  return std::any_of(items.begin(), items.end(), [](const SelectionItem& item) { return isFeatureCurve(item); });
}

QString sheetCount(const CommandState& state) {
  int profiles = 0;
  int curves = 0;
  int edges = 0;
  for (const SelectionItem& item : state.items(QStringLiteral("profiles"))) {
    ++(item.kind == SelectKind::Profile ? profiles : isEdgeItem(item) ? edges : curves);
  }
  // Body edges go alone (mitcad#5020).
  if (edges > 0) {
    return QStringLiteral("%1 edges").arg(edges);
  }
  return QStringLiteral("%1 profiles and %2 curves").arg(profiles).arg(curves);
}

// --- Surface Extrude

// The arrows of Surface Extrude's distances (mitcad#3534, GitHub #1192),
// as the solid Extrude's (ExtrudeCommands.cpp, sideInputs): from the
// profiles' and curves' middle along the normal of the first one's sketch,
// the way the model extrudes them. Distance's arrow follows that normal
// (One Side: against it with Flip on); in Symmetric two mirrored arrows
// both drag Distance, the length each way; Distance 2's goes against the
// normal (Two Sides only, where its field shows). Symmetric stops at zero:
// the model takes its distance as a length, without a side to cross to.
// Two Sides' arrows do not (mitcad#3614, as the solid Extrude's): its
// distances are signed, and a drag across the start ends that side on the
// other side's side; an edited extrusion that keeps unsigned distances
// (`load`) stops at zero. Drawn clear of the profile at zero, so that a
// click on it still takes it away or adds it (mitcad#2481).
// Whether Profiles hold body edges (mitcad#5020).
bool holdsEdges(const CommandState& state) {
  const Selection& profiles = state.items(QStringLiteral("profiles"));
  return std::any_of(profiles.begin(), profiles.end(), isEdgeItem);
}

// The way Surface Extrude's Along picks for body edges (mitcad#5020) or a
// curve feature's curve (mitcad#5021): a straight line's direction or a
// plane's normal, in the design; none without a pick, or without body
// edges or a curve feature in Profiles.
std::optional<gp_Dir> alongOf(const CommandState& state, const CommandContext& context) {
  const Selection& along = state.items(QStringLiteral("along"));
  if (along.isEmpty() || !(holdsEdges(state) || picksCurveFeature(state))) {
    return std::nullopt;
  }
  const SelectionItem& item = along.first();
  if (isStraightLine(item)) {
    if (const auto axis = axisOf(item, context)) {
      return axis->second;
    }
    return std::nullopt;
  }
  if (const auto frame = frameOf(item, context)) {
    return frame->normal;
  }
  return std::nullopt;
}

std::function<std::vector<Manipulator>(const CommandState&, const CommandContext&)> sheetDistanceArrows(
    bool second) {
  return [second](const CommandState& state, const CommandContext& context) {
    std::vector<Manipulator> handles;
    if (!std::isfinite(state.value(second ? QStringLiteral("distance2") : QStringLiteral("distance")))) {
      return handles;
    }
    const Selection& profiles = state.items(QStringLiteral("profiles"));
    // Body edges (mitcad#5020): from their middle along their plane's
    // normal as the model finds it, or along Along's way.
    std::optional<std::pair<gp_Pnt, gp_Dir>> base =
        holdsEdges(state) ? edgesBase(profiles, context) : profileNormal(profiles, context);
    if (const std::optional<gp_Dir> along = alongOf(state, context)) {
      const std::optional<gp_Pnt> center = base ? std::optional<gp_Pnt>(base->first) : centerOf(profiles, context);
      base = center ? std::optional<std::pair<gp_Pnt, gp_Dir>>(std::make_pair(*center, *along)) : std::nullopt;
    }
    if (!base) {
      return handles;
    }
    const QString direction = state.choice(QStringLiteral("direction"));
    gp_Dir way = base->second;
    if (second || (direction == kOneSide && state.checked(QStringLiteral("flip")))) {
      way.Reverse();
    }
    Manipulator handle = arrow(base->first, way);
    handle.scale = itemsScale(profiles, context); // mitcad#1431
    handle.clearOfOrigin = true;
    if (direction == kSymmetric ||
        (direction == kTwoSides &&
         state.object(QStringLiteral("kept")).value(QStringLiteral("unsigned_two_sides")).toBool())) {
      handle.minimum = 0.0;
    }
    if (direction == kSymmetric && !second) {
      Manipulator mirrored = handle;
      mirrored.direction = way.Reversed();
      handle.element = 0;
      mirrored.element = 1;
      handles.push_back(handle);
      handles.push_back(mirrored);
      return handles;
    }
    handles.push_back(handle);
    return handles;
  };
}

// A side's Taper Angle in Surface Extrude (mitcad#6980): of profiles, closed
// curves and open ones, which lean to a side of their own.
InputDef sheetTaperInput(const QString& id, const QString& label) {
  return valueInput(id, label, ValueKind::Angle, QStringLiteral("0 deg"))
      .withTooltip(QObject::tr("Positive: widens profiles, leans open curves' walls to their left as drawn. "
                               "Negative: the other way"));
}

// A side's distance and, where it is not zero, its taper.
QJsonObject sheetSide(const CommandState& state, const QString& distance, const QString& taper) {
  QJsonObject side{{QStringLiteral("type"), QStringLiteral("distance")},
                   {QStringLiteral("distance"), state.expression(distance)}};
  if (nonZero(state, taper)) {
    side.insert(QStringLiteral("taper"), state.expression(taper));
  }
  return side;
}

CommandDef surfaceExtrudeCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.extrude", QObject::tr("Surface Extrude"), "surface-extrude",
                                  QObject::tr("Pushes profiles' boundaries and sketch curves into surfaces, "
                                              "without caps"));
  def.featureType = QStringLiteral("extrude");
  // Edges of one body too (mitcad#5020); a curve feature's curve too
  // (mitcad#5021), along the Along pick.
  def.inputs = sheetInputs(context, true, true, true);
  def.inputs += {
      // The way a surface of body edges goes instead of their plane's
      // normal (mitcad#5020, the model's `direction`): edges in no one
      // plane need one; a curve feature's curve, in no sketch plane,
      // always does (mitcad#5021).
      selectionInput(QStringLiteral("along"), QObject::tr("Along"), kPlaneKinds | kStraightLineKinds, 0, 1)
          .withTooltip(QObject::tr("The way the surface goes: a straight edge, an axis, a sketch line or a plane's "
                                   "normal"))
          .withAccepts([](const SelectionItem& item) { return isPlanar(item) || isStraightLine(item); })
          .withRefusedHint([](const SelectionItem&, const CommandState&) {
            return QObject::tr("Pick a straight edge, an axis, a sketch line or a plane: the surface goes along "
                               "it.");
          })
          .withoutMeshes()
          .withVisible([](const CommandState& state) { return holdsEdges(state) || picksCurveFeature(state); }),
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"), kDirections, kOneSide)
          .withTooltip(QObject::tr("One Side, Two Sides with a distance each, or Symmetric: Distance each way")),
      // Both at zero, as Extrude's (mitcad#8109), or at Preferences › General › Default distance when one is set
      // (mitcad#3245).
      // Their arrows on the preview (mitcad#3534, sheetDistanceArrows).
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the surfaces reach from the profiles' sketch plane; Symmetric: each way"))
          .withDefaultDistance()
          .withManipulators(sheetDistanceArrows(false)),
      // The walls' lean on each side (mitcad#6980), as the solid Extrude's.
      sheetTaperInput(QStringLiteral("taper"), QObject::tr("Taper Angle")),
      valueInput(QStringLiteral("distance2"), QObject::tr("Distance 2"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far side two reaches against the normal; negative: it ends on the other side"))
          .withDefaultDistance()
          .withVisible(choiceIs(QStringLiteral("direction"), kTwoSides))
          .withManipulators(sheetDistanceArrows(true)),
      sheetTaperInput(QStringLiteral("taper2"), QObject::tr("Taper Angle %1").arg(QStringLiteral("2")))
          .withVisible(choiceIs(QStringLiteral("direction"), kTwoSides)),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withVisible(choiceIs(QStringLiteral("direction"), kOneSide)),
  };
  def.init = newestProfile;
  // A body's edges are a profile too (mitcad#5020), and a curve feature's
  // curve (mitcad#5021).
  def.enabled = [&context] {
    return hasSketches(context, true) || hasBodies(context) || hasFeatureCurves(context);
  };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("extrude")}};
    if (!addSheetInputs(definition, state, model, result, true)) {
      return result;
    }
    const QString direction = state.choice(QStringLiteral("direction"));
    // Every distance zero, as a new Surface Extrude starts (mitcad#8109): it
    // waits for one, after the picks it still needs; no overlap of the sides.
    const bool waits = distanceIsZero(state) &&
                       (direction != kTwoSides || distanceIsZero(state, QStringLiteral("distance2")));
    const QJsonObject distance = sheetSide(state, QStringLiteral("distance"), QStringLiteral("taper"));
    if (direction == kTwoSides) {
      QJsonObject extent{{QStringLiteral("type"), kTwoSides},
                         {QStringLiteral("side1"), distance},
                         {QStringLiteral("side2"),
                          sheetSide(state, QStringLiteral("distance2"), QStringLiteral("taper2"))}};
      // Signed distances (mitcad#765), as the solid Extrude's panel sends
      // them (mitcad#3614; an edited signed extrusion keeps them,
      // mitcad#3592): a negative one ends on the other side's side, so 10
      // and -4 make a wall from 4 to 10 off the sketch, and the two must
      // leave a length between their ends. An edited extrusion saved
      // without them whose own distances are negative (an import's sizes,
      // `load`) keeps its meaning.
      if (!state.object(QStringLiteral("kept")).value(QStringLiteral("unsigned_two_sides")).toBool()) {
        const double d1 = state.value(QStringLiteral("distance"));
        const double d2 = state.value(QStringLiteral("distance2"));
        if (!waits && std::isfinite(d1) && std::isfinite(d2) && !(d1 + d2 > 0.0)) {
          return Built::failure(QObject::tr("The two sides overlap: Distance and Distance 2 must add up to "
                                            "more than zero (a negative distance ends on the other side)"),
                                QStringLiteral("distance2"));
        }
        extent.insert(QStringLiteral("signed"), true);
      }
      definition.insert(QStringLiteral("extent"), extent);
    } else if (direction == kSymmetric) {
      QJsonObject extent = distance;
      extent.insert(QStringLiteral("type"), kSymmetric);
      definition.insert(QStringLiteral("extent"), extent);
    } else {
      definition.insert(QStringLiteral("extent"), distance);
      if (state.checked(QStringLiteral("flip"))) {
        definition.insert(QStringLiteral("flip"), true);
      }
    }
    // What an edited extrusion has that the panel does not show, kept as
    // it is (mitcad#3572): its own direction (mitcad#543) and its curves
    // run as drawn (mitcad#3448, the FreeCAD import's spatial curves),
    // which only sketch curves of one sketch take.
    const QJsonObject kept = state.object(QStringLiteral("kept"));
    if (kept.contains(QStringLiteral("direction"))) {
      definition.insert(QStringLiteral("direction"), kept.value(QStringLiteral("direction")));
    }
    // A curve feature's curve (mitcad#5021): along the Along pick's
    // direction, or an edited extrusion's own while Along is empty.
    if (picksCurveFeature(state)) {
      if (!state.items(QStringLiteral("along")).isEmpty()) {
        const std::optional<gp_Dir> way = alongOf(state, model);
        if (!way) {
          return Built::failure(QObject::tr("The picked item gives no direction: pick a straight edge, an axis, a "
                                            "sketch line or a plane."),
                                QStringLiteral("along"));
        }
        definition.insert(QStringLiteral("direction"), QJsonArray{way->X(), way->Y(), way->Z()});
      } else if (!definition.contains(QStringLiteral("direction"))) {
        return Built::failure(QObject::tr("Select what to extrude the curve feature's curve along: a straight "
                                          "edge, an axis, a sketch line or a plane."),
                              QStringLiteral("along"));
      }
    }
    if (kept.value(QStringLiteral("curves_as_drawn")).toBool() && definition.contains(QStringLiteral("curves"))) {
      definition.insert(QStringLiteral("curves_as_drawn"), true);
    }
    // Body edges along Along's way (mitcad#5020), which edges in no one
    // plane need: the model says so without it.
    if (definition.contains(QStringLiteral("profile_edges")) && !state.items(QStringLiteral("along")).isEmpty()) {
      const std::optional<gp_Dir> way = alongOf(state, model);
      if (!way) {
        return Built::failure(QObject::tr("Along takes a straight edge, an axis or a plane."),
                              QStringLiteral("along"));
      }
      definition.insert(QStringLiteral("direction"), QJsonArray{way->X(), way->Y(), way->Z()});
    }
    if (waits) {
      return askDistance(true);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadSheetInputs(feature, state, context);
    QJsonObject kept;
    for (const QString& key : {QStringLiteral("direction"), QStringLiteral("curves_as_drawn")}) {
      if (feature.contains(key)) {
        kept.insert(key, feature.value(key));
      }
    }
    // A two-sided extrusion saved without signed distances (an import's,
    // one made before mitcad#3614) with a negative distance goes by the
    // sizes; `build` keeps that by leaving the flag out. With none negative
    // both meanings agree, and the edit makes it signed.
    const QJsonObject keptExtent = feature.value(QStringLiteral("extent")).toObject();
    if (str(keptExtent, "type") == kTwoSides && !keptExtent.value(QStringLiteral("signed")).toBool() &&
        (negativeDistance(keptExtent.value(QStringLiteral("side1")).toObject(), context) ||
         negativeDistance(keptExtent.value(QStringLiteral("side2")).toObject(), context))) {
      kept.insert(QStringLiteral("unsigned_two_sides"), true);
    }
    if (!kept.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Surface Extrude: keeps %1")
                                .arg(QString::fromUtf8(QJsonDocument(kept).toJson(QJsonDocument::Compact)));
    }
    state.setObject(QStringLiteral("kept"), kept);
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    const QString type = str(extent, "type");
    if (type == kTwoSides) {
      state.setChoice(QStringLiteral("direction"), kTwoSides);
      loadValue(state, QStringLiteral("distance"),
                extent.value(QStringLiteral("side1")).toObject().value(QStringLiteral("distance")), feature, context);
      loadValue(state, QStringLiteral("distance2"),
                extent.value(QStringLiteral("side2")).toObject().value(QStringLiteral("distance")), feature, context);
      loadValue(state, QStringLiteral("taper"),
                extent.value(QStringLiteral("side1")).toObject().value(QStringLiteral("taper")), feature, context);
      loadValue(state, QStringLiteral("taper2"),
                extent.value(QStringLiteral("side2")).toObject().value(QStringLiteral("taper")), feature, context);
    } else {
      state.setChoice(QStringLiteral("direction"), type == kSymmetric ? kSymmetric : kOneSide);
      loadValue(state, QStringLiteral("distance"), extent.value(QStringLiteral("distance")), feature, context);
      loadValue(state, QStringLiteral("taper"), extent.value(QStringLiteral("taper")), feature, context);
    }
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
  };
  // Distances with their tapers (mitcad#6980), from the profile plane; the
  // solid Extrude's panel has the other extents.
  def.canEdit = [&context](const QJsonObject& feature) {
    if (!sheetEditable(feature, context) || feature.contains(QStringLiteral("start"))) {
      return false;
    }
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    const QString type = str(extent, "type");
    const auto plain = [](const QJsonObject& side) { return str(side, "type") == QStringLiteral("distance"); };
    if (type == kTwoSides) {
      return plain(extent.value(QStringLiteral("side1")).toObject()) &&
             plain(extent.value(QStringLiteral("side2")).toObject());
    }
    return (type == QStringLiteral("distance") || type == kSymmetric) &&
           !extent.value(QStringLiteral("full_length")).toBool();
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added surface extrude of %1").arg(sheetCount(state));
  };
  return def;
}

// --- Surface Revolve

CommandDef surfaceRevolveCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.revolve", QObject::tr("Surface Revolve"), "surface-revolve",
                                  QObject::tr("Turns profiles' boundaries and sketch curves about an axis into "
                                              "surfaces"));
  def.featureType = QStringLiteral("revolve");
  const auto partial = choiceIs(QStringLiteral("type"), QStringLiteral("angle"));
  // Edges of one body too (mitcad#5020), and a curve feature's curve
  // (mitcad#5021).
  def.inputs = sheetInputs(context, true, true, true);
  def.inputs += {
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"),
                     SelectKind::SketchCurve | SelectKind::Axis | SelectKind::Edge, 1, 1)
          .withTooltip(QObject::tr("A sketch line, an origin or construction axis, or a straight edge"))
          .withAccepts([](const SelectionItem& item) { return item.kind == SelectKind::Axis || isLine(item); })
          // A straight open edge of a surface body too (mitcad#2889).
          .withFreeEdges(),
      choiceInput(QStringLiteral("type"), QObject::tr("Extent"),
                  {{QStringLiteral("full"), QStringLiteral("Full")}, {QStringLiteral("angle"), QStringLiteral("Angle")}},
                  QStringLiteral("full"))
          .withTooltip(QObject::tr("Full: a whole turn. Angle: by the angles below")),
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"), kDirections, kOneSide)
          .withTooltip(QObject::tr("One Side, Two Sides with an angle each, or Symmetric: Angle to each side"))
          .withVisible(partial),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
          .withTooltip(QObject::tr("How far the curves turn about the axis"))
          .withVisible(partial),
      valueInput(QStringLiteral("angle2"), QObject::tr("Angle 2"), ValueKind::Angle, QStringLiteral("90 deg"))
          .withTooltip(QObject::tr("How far side two turns, the other way about the axis"))
          .withVisible([partial](const CommandState& s) {
            return partial(s) && s.choice(QStringLiteral("direction")) == kTwoSides;
          }),
  };
  // A body's edges are a profile too (mitcad#5020), and a curve feature's
  // curve (mitcad#5021).
  def.enabled = [&context] {
    return hasSketches(context, true) || hasBodies(context) || hasFeatureCurves(context);
  };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("revolve")}};
    if (!addSheetInputs(definition, state, model, result, true)) {
      return result;
    }
    const Selection& axis = state.items(QStringLiteral("axis"));
    if (axis.isEmpty()) {
      return Built::failure(QObject::tr("Select the axis."), QStringLiteral("axis"));
    }
    definition.insert(QStringLiteral("axis"), axisReference(axis.first()));
    QJsonObject extent{{QStringLiteral("type"), QStringLiteral("full")}};
    if (state.choice(QStringLiteral("type")) == QStringLiteral("angle")) {
      const QString direction = state.choice(QStringLiteral("direction"));
      if (direction == kTwoSides) {
        extent = {{QStringLiteral("type"), kTwoSides},
                  {QStringLiteral("angle1"), state.expression(QStringLiteral("angle"))},
                  {QStringLiteral("angle2"), state.expression(QStringLiteral("angle2"))}};
      } else {
        extent = {{QStringLiteral("type"), direction == kSymmetric ? kSymmetric : QStringLiteral("angle")},
                  {QStringLiteral("angle"), state.expression(QStringLiteral("angle"))}};
      }
    }
    definition.insert(QStringLiteral("extent"), extent);
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadSheetInputs(feature, state, context);
    const SelectionItem axis = axisItem(feature.value(QStringLiteral("axis")), context);
    if (axis.isValid()) {
      state.setItems(QStringLiteral("axis"), {axis});
    }
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    const QString type = str(extent, "type");
    if (type == QStringLiteral("full")) {
      state.setChoice(QStringLiteral("type"), type);
      return;
    }
    state.setChoice(QStringLiteral("type"), QStringLiteral("angle"));
    state.setChoice(QStringLiteral("direction"), type == kTwoSides   ? kTwoSides
                                                 : type == kSymmetric ? kSymmetric
                                                                      : kOneSide);
    loadValue(state, QStringLiteral("angle"),
              type == kTwoSides ? extent.value(QStringLiteral("angle1")) : extent.value(QStringLiteral("angle")),
              feature, context);
    loadValue(state, QStringLiteral("angle2"), extent.value(QStringLiteral("angle2")), feature, context);
  };
  def.canEdit = [&context](const QJsonObject& feature) {
    const QString type = str(feature.value(QStringLiteral("extent")).toObject(), "type");
    return sheetEditable(feature, context) && type != QStringLiteral("to_object") &&
           !feature.value(QStringLiteral("project_axis")).toBool() &&
           isShowableAxis(feature.value(QStringLiteral("axis")), context);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added surface revolve of %1").arg(sheetCount(state));
  };
  return def;
}

// --- Surface Helix (mitcad#1777): Helix's sizes and Growth (mitcad#1797,
// helixSizeInputs) and its flat ends (mitcad#1798, helixEndInputs: the
// definition's `start` and `end`).

CommandDef surfaceHelixCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.helix", QObject::tr("Surface Helix"), "helix",
                                  QObject::tr("Turns sketch curves about an axis as they rise along it, into surfaces"));
  def.featureType = QStringLiteral("helix");
  def.inputs = sheetInputs(context);
  def.inputs.append(
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"),
                     SelectKind::SketchCurve | SelectKind::Axis | SelectKind::Edge, 1, 1)
          .withTooltip(QObject::tr("A sketch line, an origin or construction axis, or a straight edge"))
          .withAccepts([](const SelectionItem& item) { return item.kind == SelectKind::Axis || isLine(item); })
          // A straight open edge of a surface body too (mitcad#2889).
          .withFreeEdges());
  def.inputs += helixSizeInputs({QStringLiteral("4"), QStringLiteral("20 mm"), QStringLiteral("5 mm"),
                                 QObject::tr("How far the curves rise along the axis"),
                                 QObject::tr("How far the curves move out from the axis per turn, a conical "
                                             "helicoid; negative narrows it")});
  def.inputs += helixEndInputs();
  def.inputs += {
      choiceInput(QStringLiteral("hand"), QObject::tr("Handedness"),
                  {{QStringLiteral("right"), QStringLiteral("Right Hand")},
                   {QStringLiteral("left"), QStringLiteral("Left Hand")}},
                  QStringLiteral("right"))
          .withTooltip(QObject::tr("The way the curves turn about the way they rise")),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withTooltip(QObject::tr("Rise against the axis direction")),
  };
  def.enabled = [&context] { return hasSketches(context, true); };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("helix")}};
    if (!addSheetInputs(definition, state, model, result)) {
      return result;
    }
    const Selection& axis = state.items(QStringLiteral("axis"));
    if (axis.isEmpty()) {
      return Built::failure(QObject::tr("Select the axis."), QStringLiteral("axis"));
    }
    definition.insert(QStringLiteral("axis"), axisReference(axis.first()));
    addHelixSizes(definition, state);
    if (helixHasGrowth(state)) {
      definition.insert(QStringLiteral("growth"), state.expression(QStringLiteral("growth")));
    }
    addHelixEnds(definition, state);
    if (state.choice(QStringLiteral("hand")) == QStringLiteral("left")) {
      definition.insert(QStringLiteral("left_handed"), true);
    }
    if (state.checked(QStringLiteral("flip"))) {
      definition.insert(QStringLiteral("flip"), true);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadSheetInputs(feature, state, context);
    const SelectionItem axis = axisItem(feature.value(QStringLiteral("axis")), context);
    if (axis.isValid()) {
      state.setItems(QStringLiteral("axis"), {axis});
    }
    loadHelixSizes(feature, state, context);
    loadHelixEnds(feature, state, context);
    state.setChoice(QStringLiteral("hand"), feature.value(QStringLiteral("left_handed")).toBool()
                                                ? QStringLiteral("left")
                                                : QStringLiteral("right"));
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
  };
  def.canEdit = [&context](const QJsonObject& feature) {
    return sheetEditable(feature, context) && isShowableAxis(feature.value(QStringLiteral("axis")), context);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const auto [turns, pitch] = helixTurnsAndPitch(state);
    QString text =
        QStringLiteral("Added surface helix of %1, %2 turns of %3").arg(sheetCount(state), number(turns), number(pitch));
    if (helixHasGrowth(state)) {
      text += QStringLiteral(", growing %1 per turn").arg(number(state.value(QStringLiteral("growth"))));
    }
    if (helixHasEnds(state)) {
      text += QStringLiteral(", with flat ends");
    }
    return text;
  };
  return def;
}

// --- Surface Sweep

// Paths of named and free edges (mitcad#2820), below ("Free edges").
QJsonValue sheetPathOf(const Selection& items, bool chain, Built& result, const QString& input,
                       const CommandContext& context, bool reversed);
std::optional<Selection> sheetPathItems(const QJsonValue& path, const CommandContext& context,
                                        bool* chain = nullptr);

// An edited Surface Sweep's or Surface Loft's `datum_links` as saved
// (mitcad#5487): the links of an auxiliary curve the panels keep without
// showing it.
const QString kSurfaceKeptPathLinks = QStringLiteral("kept_path_links");
// An edited Surface Sweep's frame (`frame`, made through the API), kept.
const QString kSurfaceSweepKeptFrame = QStringLiteral("kept_frame");

CommandDef surfaceSweepCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.sweep", QObject::tr("Surface Sweep"), "surface-sweep",
                                  QObject::tr("Sweeps profiles' boundaries and sketch curves along a path into "
                                              "surfaces"));
  def.featureType = QStringLiteral("sweep");
  // The solid Sweep's Type with its inputs, for profiles and for sketch
  // curves (mitcad#6975).
  const auto single = choiceIs(QStringLiteral("type"), QStringLiteral("single"));
  const auto rail = choiceIs(QStringLiteral("type"), QStringLiteral("rail"));
  const auto surface = choiceIs(QStringLiteral("type"), QStringLiteral("surface"));
  // A 3D sketch's curves too, as the typed path a Pipe's is (mitcad#1550); a
  // surface body's free edges, single ones (mitcad#2820).
  const auto pathInput = [&context](const QString& id, const QString& name, int min) {
    return selectionInput(id, name, kPathKinds, min, 0)
        .withTooltip(QObject::tr("Sketch curves or edges, joined end to end"))
        .withAccepts([&context](const SelectionItem& item) { return spatialPathTakes(item, context); })
        .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
          return spatialPathRefusal(item, context);
        })
        .withFreeEdges();
  };
  def.inputs = {
      choiceInput(QStringLiteral("type"), QObject::tr("Type"),
                  {{QStringLiteral("single"), QStringLiteral("Single Path")},
                   {QStringLiteral("rail"), QStringLiteral("Path + Guide Rail")},
                   {QStringLiteral("surface"), QStringLiteral("Path + Guide Surface")}},
                  QStringLiteral("single"))
          .withTooltip(QObject::tr("Along the path alone, or also turned by a guide rail or by the faces the path "
                                   "lies on")),
  };
  def.inputs += sheetInputs(context, true);
  def.inputs += {
      pathInput(QStringLiteral("path"), QObject::tr("Path"), 1),
      pathInput(QStringLiteral("rail"), QObject::tr("Guide Rail"), 1).withVisible(rail),
      pathInput(QStringLiteral("rail2"), QObject::tr("Second Rail"), 0)
          .withTooltip(QObject::tr("Optional: a second rail the profile turns and sizes with"))
          .withVisible(rail),
      selectionInput(QStringLiteral("surfaces"), QObject::tr("Guide Surface"), SelectKind::Face, 1, 0)
          .withoutMeshes()
          .withTooltip(QObject::tr("Faces the path lies on; the profile turns with their normal"))
          .withVisible(surface),
      choiceInput(QStringLiteral("orientation"), QObject::tr("Orientation"),
                  {{QStringLiteral("perpendicular"), QStringLiteral("Perpendicular")},
                   {QStringLiteral("parallel"), QStringLiteral("Parallel")}},
                  QStringLiteral("perpendicular"))
          .withTooltip(QObject::tr("Perpendicular turns the profile with the path; Parallel keeps its direction"))
          .withVisible(single),
      valueInput(QStringLiteral("taper"), QObject::tr("Taper Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("Positive widens the profile as it goes along the path; negative narrows it"))
          .withVisible(single),
      valueInput(QStringLiteral("twist"), QObject::tr("Twist Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("How far the profile turns about the path over the swept length"))
          .withVisible(single),
      choiceInput(QStringLiteral("scaling"), QObject::tr("Profile Scaling"),
                  {{QStringLiteral("scale"), QStringLiteral("Scale")},
                   {QStringLiteral("stretch"), QStringLiteral("Stretch")},
                   {QStringLiteral("none"), QStringLiteral("None")}},
                  QStringLiteral("scale"))
          .withTooltip(QObject::tr("How the rail sizes the profile: Scale evenly, Stretch only toward the rail, "
                                   "or None"))
          .withVisible(rail),
      choiceInput(QStringLiteral("rail_point"), QObject::tr("Rail Point"),
                  {{QStringLiteral("plane"), QStringLiteral("Square to Path")},
                   {QStringLiteral("fraction"), QStringLiteral("Fraction of Length")}},
                  QStringLiteral("plane"))
          .withTooltip(QObject::tr("Where the profile meets the rail: square to the path or at the same fraction"))
          .withVisible(rail),
  };
  def.enabled = [&context] { return hasSketches(context, true); };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("sweep")}};
    if (!addSheetInputs(definition, state, model, result, true)) {
      return result;
    }
    // An edited 3D sketch's path keeps its direction (mitcad#1550); free
    // edges as `openings` (mitcad#2820).
    const QJsonValue path = sheetPathOf(state.items(QStringLiteral("path")), false, result, QStringLiteral("path"),
                                        model, keptPathReversed(state, QStringLiteral("path")));
    if (!result.error.isEmpty()) {
      return result;
    }
    if (path.isNull()) {
      return Built::failure(QObject::tr("Select the path."), QStringLiteral("path"));
    }
    definition.insert(QStringLiteral("path"), path);
    // Curves of other components the path runs along (mitcad#5487), linked
    // from where they were picked as the solid Sweep's panel links them.
    QJsonObject datumLinks;
    addPathLinks(state.items(QStringLiteral("path")), model, state.object(kSurfaceKeptPathLinks), datumLinks);
    const QString type = state.choice(QStringLiteral("type"));
    const bool single = type != QStringLiteral("rail") && type != QStringLiteral("surface");
    if (type == QStringLiteral("rail")) {
      // The guide rails (mitcad#6975), written as the path is.
      const auto addRail = [&](const QString& id, const QString& key) {
        const QJsonValue rail =
            sheetPathOf(state.items(id), false, result, id, model, keptPathReversed(state, id));
        if (!result.error.isEmpty()) {
          return false;
        }
        definition.insert(key, rail);
        addPathLinks(state.items(id), model, state.object(kSurfaceKeptPathLinks), datumLinks);
        return true;
      };
      if (state.items(QStringLiteral("rail")).isEmpty()) {
        return Built::failure(QObject::tr("Select the guide rail."), QStringLiteral("rail"));
      }
      if (!addRail(QStringLiteral("rail"), QStringLiteral("guide_rail")) ||
          (!state.items(QStringLiteral("rail2")).isEmpty() &&
           !addRail(QStringLiteral("rail2"), QStringLiteral("guide_rail2")))) {
        return result;
      }
      definition.insert(QStringLiteral("profile_scaling"), state.choice(QStringLiteral("scaling")));
      if (state.choice(QStringLiteral("rail_point")) == QStringLiteral("plane")) {
        definition.insert(QStringLiteral("rail_point"), QStringLiteral("plane"));
      }
    } else if (type == QStringLiteral("surface")) {
      QJsonArray faces;
      for (const SelectionItem& item : state.items(QStringLiteral("surfaces"))) {
        faces.append(item.reference());
      }
      if (faces.isEmpty()) {
        return Built::failure(QObject::tr("Select the guide surface."), QStringLiteral("surfaces"));
      }
      definition.insert(QStringLiteral("guide_surfaces"), faces);
    } else {
      if (nonZero(state, QStringLiteral("taper"))) {
        definition.insert(QStringLiteral("taper_angle"), state.expression(QStringLiteral("taper")));
      }
      if (nonZero(state, QStringLiteral("twist"))) {
        definition.insert(QStringLiteral("twist_angle"), state.expression(QStringLiteral("twist")));
      }
    }
    const bool parallel = single && state.choice(QStringLiteral("orientation")) == QStringLiteral("parallel");
    if (parallel) {
      definition.insert(QStringLiteral("orientation"), QStringLiteral("parallel"));
    }
    // An edited surface sweep's frame (made through the API), which the
    // panel does not show, kept while it stays perpendicular along the path
    // alone, with its auxiliary curve's link (mitcad#5487), as the solid
    // Sweep keeps it.
    const QJsonObject frame = keptFrame(state.object(kSurfaceSweepKeptFrame), single && !parallel,
                                        state.object(kSurfaceKeptPathLinks), datumLinks);
    if (!frame.isEmpty()) {
      definition.insert(QStringLiteral("frame"), frame);
    }
    if (!datumLinks.isEmpty()) {
      definition.insert(QStringLiteral("datum_links"), datumLinks);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadSheetInputs(feature, state, context);
    // Curves of other components back where they were picked, the links
    // kept for the frame's auxiliary curve (mitcad#5487).
    const QJsonObject datumLinks = feature.value(QStringLiteral("datum_links")).toObject();
    const auto loadPath = [&](const QString& id, const QString& key) {
      if (const auto path = sheetPathItems(feature.value(key), context)) {
        state.setItems(id, *path);
      }
      unlinkPath(state, id, datumLinks);
      keepPathDirection(feature.value(key), state, id);
    };
    loadPath(QStringLiteral("path"), QStringLiteral("path"));
    state.setObject(kSurfaceKeptPathLinks, datumLinks);
    state.setObject(kSurfaceSweepKeptFrame, feature.value(QStringLiteral("frame")).toObject());
    // The guide rails, guide surfaces, taper and twist (mitcad#6975). A
    // definition without `rail_point` has the fraction rule.
    if (feature.contains(QStringLiteral("guide_rail"))) {
      state.setChoice(QStringLiteral("type"), QStringLiteral("rail"));
      loadPath(QStringLiteral("rail"), QStringLiteral("guide_rail"));
      if (feature.contains(QStringLiteral("guide_rail2"))) {
        loadPath(QStringLiteral("rail2"), QStringLiteral("guide_rail2"));
      }
      state.setChoice(QStringLiteral("scaling"),
                      feature.value(QStringLiteral("profile_scaling")).toString(QStringLiteral("scale")));
      state.setChoice(QStringLiteral("rail_point"),
                      feature.value(QStringLiteral("rail_point")).toString(QStringLiteral("fraction")));
    } else if (feature.contains(QStringLiteral("guide_surfaces"))) {
      state.setChoice(QStringLiteral("type"), QStringLiteral("surface"));
      Selection faces;
      for (const QJsonValue& face : feature.value(QStringLiteral("guide_surfaces")).toArray()) {
        faces.append(itemOf(face, context));
      }
      state.setItems(QStringLiteral("surfaces"), faces);
    }
    loadValue(state, QStringLiteral("taper"), feature.value(QStringLiteral("taper_angle")), feature, context);
    loadValue(state, QStringLiteral("twist"), feature.value(QStringLiteral("twist_angle")), feature, context);
    state.setChoice(QStringLiteral("orientation"), feature.value(QStringLiteral("orientation")).toString() ==
                                                           QStringLiteral("parallel")
                                                       ? QStringLiteral("parallel")
                                                       : QStringLiteral("perpendicular"));
  };
  // What the panel shows: the end scale, the extent, a fixed binormal and
  // Flip are not in it, and a rail or guide surfaces beside a twist or a
  // taper, which the model then ignores, would hide those.
  def.canEdit = [&context](const QJsonObject& feature) {
    for (const char* key : {"end_scale", "extent", "binormal", "flip"}) {
      if (feature.contains(QString::fromLatin1(key))) {
        return false;
      }
    }
    if ((feature.contains(QStringLiteral("guide_rail")) || feature.contains(QStringLiteral("guide_surfaces"))) &&
        (feature.contains(QStringLiteral("twist_angle")) || feature.contains(QStringLiteral("taper_angle")))) {
      return false;
    }
    for (const char* key : {"path", "guide_rail", "guide_rail2"}) {
      const QJsonObject path = feature.value(QString::fromLatin1(key)).toObject();
      if (path.isEmpty() && qstrcmp(key, "path") != 0) {
        continue;
      }
      if (path.value(QStringLiteral("chain")).toBool() || !sheetPathItems(path, context).has_value()) {
        return false;
      }
    }
    return sheetEditable(feature, context);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added surface sweep of %1").arg(sheetCount(state));
  };
  return def;
}

// --- Surface Loft

const QString kLoftRails = QStringLiteral("rails");

// Tangent Edges (mitcad#2162), as the solid Loft's.
const QString kLoftTangentEdges = QStringLiteral("tangent_edges");

// --- Surface Loft's sections of edges (mitcad#2395)

// Whole Opening and the `openings` entries, as the surface features' free
// edges (below, "Free edges").
InputDef wholeOpeningInput(bool on = true);
QJsonArray openingEntries(const Selection& items);
bool pickedOpeningEntry(const QJsonObject& entry);
Selection openingEntryItems(const QString& body, const QJsonObject& entry);
bool wholeOpeningsIn(const QJsonArray& entries);

// The Whole Opening check of the Sections input (wholeOpeningInput's id).
const QString kLoftWholeOpening = QStringLiteral("whole_opening");

// Ends of edges this close meet (mm), as the model's paths join them.
constexpr double kLoftEdgesMeet = 1.0e-4;

// The body's edges (indices) an edge pick stands for: a named edge's, a
// single free edge's, a whole opening's.
std::vector<int> loftPickedEdges(const geometry::Shape& body, const SelectionItem& item) {
  if (const auto at = freeEdgePoint(item)) {
    const std::optional<int> edge = freeEdgeAt(body, openingOf(item), *at);
    return edge ? std::vector<int>{*edge} : std::vector<int>{};
  }
  if (isOpeningEdge(item)) {
    return openingEdges(body, openingOf(item));
  }
  return body.find_edges(item.name.toStdString());
}

// Whether two sets of a body's edges meet at an end.
bool loftEdgesMeet(const geometry::Shape& body, const std::vector<int>& a, const std::vector<int>& b) {
  const auto ends = [&body](int edge) {
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(body.edge(edge), first, last);
    return std::array<TopoDS_Vertex, 2>{first, last};
  };
  for (const int i : a) {
    for (const TopoDS_Vertex& v : ends(i)) {
      for (const int j : b) {
        for (const TopoDS_Vertex& w : ends(j)) {
          if (!v.IsNull() && !w.IsNull() &&
              (v.IsSame(w) || BRep_Tool::Pnt(v).Distance(BRep_Tool::Pnt(w)) <= kLoftEdgesMeet)) {
            return true;
          }
        }
      }
    }
  }
  return false;
}

// The ends of an open sketch curve in its sketch's component (the model's
// `sketch_curve_ends`); none for a closed curve or one the model cannot
// give ends of.
std::vector<gp_Pnt> loftCurveEnds(const SelectionItem& item, const CommandContext& context) {
  if (item.geometry == QStringLiteral("circle") || item.geometry == QStringLiteral("ellipse")) {
    return {};
  }
  try {
    const QJsonObject ends = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("sketch_curve_ends")}, {QStringLiteral("curve"), item.reference()}});
    std::vector<gp_Pnt> points;
    for (const QString& key : {QStringLiteral("start"), QStringLiteral("end")}) {
      const QJsonArray p = ends.value(key).toArray();
      if (p.size() != 3) {
        return {};
      }
      points.emplace_back(p.at(0).toDouble(), p.at(1).toDouble(), p.at(2).toDouble());
    }
    return points;
  } catch (const std::exception&) {
    return {}; // the model's own message comes with the preview
  }
}

// Whether ends of two sets of sketch curves meet.
bool loftCurvesMeet(const std::vector<gp_Pnt>& a, const std::vector<gp_Pnt>& b) {
  return std::any_of(a.begin(), a.end(), [&b](const gp_Pnt& p) {
    return std::any_of(b.begin(), b.end(), [&p](const gp_Pnt& q) { return p.Distance(q) <= kLoftEdgesMeet; });
  });
}

// The sections of the Sections input's picks: each pick a section of its
// own, but an edge that meets the edges of the section before it, of the
// same body, joins that section, a chain of the body's edges
// (`{"type": "edges"}`), as a path's edges make one path. Without `chain`
// (Chain Selection off, mitcad#4049) a sketch curve takes only itself, so
// a curve that meets an end of the curves of the section before it, of
// the same sketch, joins that section likewise: the picked curves of one
// sketch joined end to end; with it, each curve is a section of its own,
// which brings the curves joined to it.
QVector<Selection> loftSectionGroups(const Selection& picks, const CommandContext& context, bool chain = true) {
  QVector<Selection> groups;
  std::shared_ptr<geometry::Shape> shape; // the last section's body, for edges
  std::vector<int> edgeChain;             // the last section's edges
  std::vector<gp_Pnt> curveEnds;          // the ends of the last section's sketch curves
  for (const SelectionItem& item : picks) {
    if (item.kind == SelectKind::Edge && shape && !groups.isEmpty()) {
      const SelectionItem& before = groups.last().last();
      if (before.kind == SelectKind::Edge && before.owner == item.owner && before.occurrence == item.occurrence) {
        const std::vector<int> edges = loftPickedEdges(*shape, item);
        if (loftEdgesMeet(*shape, edgeChain, edges)) {
          groups.last().append(item);
          edgeChain.insert(edgeChain.end(), edges.begin(), edges.end());
          continue;
        }
      }
    }
    // Chain Selection off: the curve joins the section before it where
    // they meet (mitcad#4049).
    std::vector<gp_Pnt> ends;
    if (!chain && item.kind == SelectKind::SketchCurve) {
      ends = loftCurveEnds(item, context);
      if (!groups.isEmpty()) {
        const SelectionItem& before = groups.last().last();
        if (before.kind == SelectKind::SketchCurve && before.owner == item.owner &&
            before.occurrence == item.occurrence && loftCurvesMeet(curveEnds, ends)) {
          groups.last().append(item);
          curveEnds.insert(curveEnds.end(), ends.begin(), ends.end());
          continue;
        }
      }
    }
    groups.append(Selection{item});
    curveEnds = ends;
    edgeChain.clear();
    shape.reset();
    if (item.kind == SelectKind::Edge) {
      shape = context.bodyShape(item.owner);
      if (shape) {
        edgeChain = loftPickedEdges(*shape, item);
      }
    }
  }
  return groups;
}

// The picks of an `edges` section as the Sections input lists them: its
// named edges and free edges in the order of the chain (each meeting one
// before it), so that loftSectionGroups makes them one section again; none
// when the panel cannot show it (free edges other than picked ones).
std::optional<Selection> loftEdgeSectionItems(const QJsonObject& section, const CommandContext& context) {
  const QString body = str(section, "body");
  Selection items;
  if (section.contains(QStringLiteral("edges"))) {
    const auto named = pathItems(
        QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("edges"), section.value(QStringLiteral("edges"))}},
        context);
    if (!named) {
      return std::nullopt;
    }
    items += *named;
  }
  for (const QJsonValue& value : section.value(QStringLiteral("openings")).toArray()) {
    if (!pickedOpeningEntry(value.toObject())) {
      return std::nullopt;
    }
    items += openingEntryItems(body, value.toObject());
  }
  if (items.isEmpty()) {
    return std::nullopt;
  }
  const std::shared_ptr<geometry::Shape> shape = context.bodyShape(body);
  if (!shape) {
    return items;
  }
  // In chain order: each next pick one that meets those before it.
  Selection ordered{items.takeFirst()};
  std::vector<int> chain = loftPickedEdges(*shape, ordered.first());
  while (!items.isEmpty()) {
    int next = 0;
    for (int i = 0; i < items.size(); ++i) {
      if (loftEdgesMeet(*shape, chain, loftPickedEdges(*shape, items[i]))) {
        next = i;
        break;
      }
    }
    const std::vector<int> edges = loftPickedEdges(*shape, items[next]);
    chain.insert(chain.end(), edges.begin(), edges.end());
    ordered.append(items.takeAt(next));
  }
  return ordered;
}

// The picks of the definition's sections; a section the panel cannot show
// (`shows` false: a point given as coordinates, curves or a chain of edges
// it cannot list) a kept pick (mitcad#4669), written as saved while it
// stays.
QVector<Selection> loftSectionItems(const QJsonObject& feature, const CommandContext& context,
                                    const std::function<bool(const QJsonObject&)>& shows) {
  QVector<Selection> sections;
  for (const QJsonValue& value : feature.value(QStringLiteral("sections")).toArray()) {
    const QJsonObject section = value.toObject();
    const QString type = str(section, "type");
    if (shows && !shows(section)) {
      sections.append(Selection{keptSection(section)});
      qDebug().noquote() << QStringLiteral("Surface Loft: section %1 kept as saved").arg(sections.size());
    } else if (type == QStringLiteral("profile")) {
      sections.append(Selection{
          {SelectKind::Profile, str(section, "sketch"), str(section, "region"), QStringLiteral("plane")}});
    } else if (type == QStringLiteral("face")) {
      // Faces and points (mitcad#2345).
      sections.append(Selection{itemOf(QJsonObject{{QStringLiteral("body"), section.value(QStringLiteral("body"))},
                                                   {QStringLiteral("face"), section.value(QStringLiteral("face"))}},
                                       context)});
    } else if (type == QStringLiteral("point")) {
      sections.append(Selection{itemOf(section.value(QStringLiteral("point")), context)});
    } else if (type == QStringLiteral("edges")) {
      // A chain of a body's edges (mitcad#2395).
      const auto items = loftEdgeSectionItems(section, context);
      sections.append(items ? *items : Selection{keptSection(section)});
    } else if (type == QStringLiteral("feature_curve")) {
      // A curve feature's curve (mitcad#5021), as the view picks it.
      sections.append(Selection{featureCurveItem(str(section, "feature"))});
    } else if (const auto items = pathItems(section, context)) {
      sections.append(*items);
    } else {
      sections.append(Selection{keptSection(section)});
    }
  }
  return sections;
}

// Whether the Sections input holds an open edge (Whole Opening shown).
bool loftPicksOpenEdges(const CommandState& state) {
  const Selection& items = state.items(QStringLiteral("sections"));
  return std::any_of(items.begin(), items.end(), [](const SelectionItem& item) { return isOpeningEdge(item); });
}

// Reverse Edge Pairing (mitcad#4438, GitHub mitcad/Mitcad#1517): shown,
// and written, for sections of sketch curves or edges without rails and
// not Closed; rails keep their own matching.
const QString kLoftReversePairing = QStringLiteral("reverse_pairing");

// Surface Loft's Guide Type (mitcad#4669), as the solid Loft's: None, Rails
// the sections follow, or a Centerline the loft runs along.
const QString kLoftGuide = QStringLiteral("guide");

bool loftGuideIs(const CommandState& state, const char* guide) {
  return state.choice(kLoftGuide) == QLatin1String(guide);
}

// The rails the loft has: the list's rows while Guide Type is Rails.
int loftRailRows(const CommandState& state) { return loftGuideIs(state, "rails") ? state.rows(kLoftRails) : 0; }

bool loftPairsEdges(const CommandState& state) {
  const Selection& items = state.items(QStringLiteral("sections"));
  return loftRailRows(state) == 0 && !state.checked(QStringLiteral("closed")) &&
         std::any_of(items.begin(), items.end(), [](const SelectionItem& item) {
           return item.kind == SelectKind::SketchCurve || item.kind == SelectKind::Edge || isFeatureCurve(item);
         });
}

bool loftReversesPairing(const CommandState& state) {
  return loftPairsEdges(state) && state.checked(kLoftReversePairing);
}

// --- Saved surface lofts edited in the panel (mitcad#4625, LoftEdit.hpp)

// What an edited surface loft keeps that the panel's controls do not hold:
// each rail's and section's own chain flag and direction, and the saved
// sections' boundaries.
const QString kLoftKeptPaths = QStringLiteral("kept_paths");
const QString kLoftKeptSections = QStringLiteral("kept_sections");

// The centre line of a surface loft of profiles or faces, shown while
// Guide Type is Centerline (mitcad#4669; before, only for an edited loft
// saved with one), with an edited loft's frame and orientation, which the
// panel does not show, kept for `build` (kLoftKeptCenterline).
const QString kLoftCenterline = QStringLiteral("centerline");
const QString kLoftKeptCenterline = QStringLiteral("kept_centerline");

bool loftShowsCenterline(const CommandState& state) { return loftGuideIs(state, "centerline"); }

// Whether a saved path is curves or edges the panel's path inputs list.
bool loftPathListed(const QJsonObject& path) {
  return path.contains(QStringLiteral("curves")) || path.contains(QStringLiteral("curve")) ||
         path.contains(QStringLiteral("edges")) || path.contains(QStringLiteral("openings")) ||
         path.contains(QStringLiteral("feature"));
}

// What the Surface Loft panel shows of a saved loft's inputs
// (loftEditBlocker): sections of sketch curves it lists, chains of edges,
// profiles, faces and points it can pick; rails of curves, edges or free
// edges; a centre line of curves or edges.
LoftInputChecks surfaceLoftInputChecks(const CommandContext& context) {
  LoftInputChecks checks;
  checks.section = [&context](const QJsonObject& section) {
    const QString type = str(section, "type");
    if (type == QStringLiteral("curves")) {
      return !section.value(QStringLiteral("curves")).toArray().isEmpty() && pathItems(section, context).has_value();
    }
    if (type == QStringLiteral("point")) {
      return isShowable(section.value(QStringLiteral("point")), context);
    }
    if (type == QStringLiteral("edges")) {
      return loftEdgeSectionItems(section, context).has_value();
    }
    // A curve feature's curve (mitcad#5021), shown as its feature.
    if (type == QStringLiteral("feature_curve")) {
      return !str(section, "feature").isEmpty();
    }
    return type == QStringLiteral("profile") || type == QStringLiteral("face");
  };
  checks.rail = [&context](const QJsonValue& rail) {
    return loftPathListed(rail.toObject()) && sheetPathItems(rail, context).has_value();
  };
  checks.centerline = [&context](const QJsonValue& line) {
    return loftPathListed(line.toObject()) && pathItems(line, context).has_value();
  };
  return checks;
}

// The sections of the Sections picks: an edited loft's saved sections
// whole (keptSectionGroups), the rest as a new loft groups them by the
// panel's Chain Selection.
QVector<Selection> surfaceLoftSections(const CommandState& state, const CommandContext& context) {
  const bool chain = state.checked(QStringLiteral("chain"));
  return keptSectionGroups(state.items(QStringLiteral("sections")),
                           state.object(kLoftKeptSections).value(QStringLiteral("groups")).toArray(),
                           [&context, chain](const Selection& picks) {
                             return loftSectionGroups(picks, context, chain);
                           });
}

CommandDef surfaceLoftCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.loft", QObject::tr("Surface Loft"), "surface-loft",
                                  QObject::tr("A surface through sections in order: curves, profiles, faces or "
                                              "points"));
  def.featureType = QStringLiteral("loft");
  def.inputs = {
      // A 3D sketch's curves anywhere in space and its profiles (closed
      // loops in its sketch plane) too (mitcad#1550); faces of bodies and
      // surface bodies (their edges) and points at the ends as the solid
      // Loft's (mitcad#2345). Edges of bodies and free edges of surface
      // bodies too, those that meet one section's chain (mitcad#2395,
      // loftSectionGroups).
      // A curve feature's curve, clicked in the view or the Browser, a
      // section of its own among curve sections (mitcad#5021).
      selectionInput(QStringLiteral("sections"), QObject::tr("Sections"),
                     SelectKind::Profile | SelectKind::SketchCurve | SelectKind::Edge | SelectKind::Face |
                         SelectKind::Feature | kPointKinds,
                     2, 0)
          .withTooltip(QObject::tr("Sections in order: sketch curves, curve features, edge chains, profiles, faces; "
                                   "points first or last"))
          .withAccepts([&context](const SelectionItem& item) {
            return (item.kind != SelectKind::Feature || isFeatureCurve(item)) && spatialPathTakes(item, context);
          })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            // Another feature's row (a 3D sketch's too) is not a section:
            // its curves are picked in the view.
            if (item.kind == SelectKind::Feature && !isFeatureCurve(item)) {
              return QString();
            }
            return spatialPathRefusal(item, context);
          })
          .withOpenings(kLoftWholeOpening)
          .withOrdered()
          // A condition the new first or last section does not take is
          // Free again (mitcad#3822: a point's Point Tangent at an edge);
          // the sections' sketches for Section Sketches (mitcad#4669).
          .withOnChange([](CommandState& state, const CommandContext& model) {
            settleLoftEnds(state);
            noteLoftSectionSketches(state, model);
          }),
      // A section's sketch opened without leaving the panel (mitcad#4669).
      loftSectionSketchesInput(QStringLiteral("surface.loft")),
      wholeOpeningInput().withVisible(loftPicksOpenEdges),
      // Reverse Edge Pairing (mitcad#4438) below Sections, as Blend
      // Surface's: open sections meet at their other ends, for a loft the
      // matched ends would twist.
      flipInput(kLoftReversePairing, QObject::tr("Reverse Edge Pairing"))
          .withTooltip(QObject::tr("Join the sections' other ends, to untwist the loft"))
          .withVisible(loftPairsEdges),
  };
  def.preselected = [](const Selection&, CommandState& state, const CommandContext&) { settleLoftEnds(state); };
  // Start and End Condition as the solid Loft's (mitcad#2345).
  def.inputs += loftEndInputs(false);
  def.inputs += loftEndInputs(true);
  def.inputs += {
      // Guide Type as the solid Loft's (mitcad#4669): None, Rails or
      // Centerline, for new surface lofts too.
      choiceInput(kLoftGuide, QObject::tr("Guide Type"),
                  {{QStringLiteral("none"), QStringLiteral("None")},
                   {QStringLiteral("rails"), QStringLiteral("Rails")},
                   {QStringLiteral("centerline"), QStringLiteral("Centerline")}},
                  QStringLiteral("none"))
          .withTooltip(QObject::tr("None, Rails the sections follow, or a Centerline a loft of profiles and faces runs "
                                   "along")),
      // Rails guide a loft of profiles, and of closed curve sections
      // (mitcad#3051); a 3D sketch's curves in any plane too, typed as a
      // Pipe's path (mitcad#1550); a surface body's free edges, single
      // ones (mitcad#2820). Shown for Guide Type Rails (mitcad#4669).
      listInput(kLoftRails, QObject::tr("Rails"),
                {selectionInput(QStringLiteral("path"), QObject::tr("Rail"), kPathKinds | SelectKind::Sketch, 1, 0)
                     .withTooltip(QObject::tr("Sketch or 3D sketch curves or edges joined end to end, meeting "
                                              "every section"))
                     .withAccepts([&context](const SelectionItem& item) { return spatialPathTakes(item, context); })
                     .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
                       return spatialPathRefusal(item, context);
                     })
                     .withFreeEdges()
                     // A rail kept as saved gives way to curves picked in
                     // its row (mitcad#4669).
                     .withOnChange(replacingKept(QStringLiteral("path"), kLoftRails, nullptr))},
                QObject::tr("Add Rail"), QObject::tr("Rail %1"), 0)
          .withVisible([](const CommandState& state) { return loftGuideIs(state, "rails"); }),
      // The centre line (mitcad#4625), as the solid Loft's Centerline:
      // shown for Guide Type Centerline (mitcad#4669).
      selectionInput(kLoftCenterline, QObject::tr("Centerline"), kPathKinds | SelectKind::Sketch, 0, 0)
          .withTooltip(QObject::tr("Sketch curves or edges, joined end to end, an intersection curve, or a 3D "
                                   "sketch's route"))
          .withAccepts([&context](const SelectionItem& item) { return spatialPathTakes(item, context); })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            return spatialPathRefusal(item, context);
          })
          .withOnPick([](const SelectionItem& item, CommandState& state,
                         const CommandContext& model) { takeWholeRoute(item, state, model, kLoftCenterline); },
                      false)
          .withItemsText([](const Selection& items, const CommandState& state, const CommandContext& model) {
            return spatialRouteListing(items, false, keptPathReversed(state, kLoftCenterline), model,
                                       kLoftCenterline);
          })
          .withItemsWords([](const Selection& items, const CommandState& state, const CommandContext& model) {
            return spatialRouteWords(items, false, keptPathReversed(state, kLoftCenterline), model, kLoftCenterline);
          })
          .withVisible(loftShowsCenterline)
          // A centre line kept as saved gives way to curves picked
          // (mitcad#4669).
          .withOnChange(replacingKept(kLoftCenterline, QString(), nullptr)),
      // Sections of sketch curves and rails alike (mitcad#4049): off, a
      // section is the picked curves of one sketch, joined end to end.
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("Also take the curves joined to the selected ones"))
          .withVisible([](const CommandState& state) {
            const Selection& sections = state.items(QStringLiteral("sections"));
            return loftRailRows(state) > 0 ||
                   std::any_of(sections.begin(), sections.end(),
                               [](const SelectionItem& item) { return item.kind == SelectKind::SketchCurve; });
          }),
      checkInput(QStringLiteral("closed"), QObject::tr("Closed"), false)
          .withTooltip(QObject::tr("From the last section back to the first")),
      checkInput(QStringLiteral("ruled"), QObject::tr("Ruled"), false)
          .withTooltip(QObject::tr("Straight between neighboring sections")),
      choiceInput(kLoftTangentEdges, QObject::tr("Tangent Edges"),
                  {{QStringLiteral("merge"), QStringLiteral("Merge")}, {QStringLiteral("keep"), QStringLiteral("Keep")}},
                  QStringLiteral("merge"))
          .withTooltip(QObject::tr("Merge: a section's smoothly joined curves make one face; Keep: a face per curve")),
      // Which point of each section meets which, and the inner sections
      // crossed at right angles, as the solid Loft's (mitcad#4669).
      loftMatchingInput([](const CommandState& state) { return !loftGuideIs(state, "rails"); }),
      loftTangentSectionsInput(SelectKind::Profile | SelectKind::SketchCurve | SelectKind::Face,
                               [](const CommandState& state) {
                                 // Along rails too (mitcad#6198).
                                 return !loftGuideIs(state, "centerline") && !state.checked(QStringLiteral("ruled"));
                               }),
  };
  // A 3D sketch alone enables it (mitcad#1550), and bodies, whose faces it
  // takes (mitcad#2345).
  def.enabled = [&context] { return hasSketches(context, true) || hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    QJsonArray sections;
    bool curves = false;
    bool profiles = false;
    // One Chain Selection for sections and rails alike (mitcad#4049); an
    // edited loft's sections and rails each chained as saved while their
    // picks stay, and its saved sections whole (mitcad#4625).
    const bool chain = state.checked(QStringLiteral("chain"));
    const QJsonObject keptPaths = state.object(kLoftKeptPaths);
    const QVector<Selection> groups = surfaceLoftSections(state, model);
    for (const Selection& group : groups) {
      const SelectionItem& item = group.first();
      if (isKeptInput(item)) {
        // A section the panel cannot show, kept as saved (mitcad#4669).
        const QJsonObject section = keptInputValue(item).toObject();
        const QString type = str(section, "type");
        if (type == QStringLiteral("curves") || type == QStringLiteral("edges") ||
            type == QStringLiteral("feature_curve")) {
          curves = true;
        } else if (type != QStringLiteral("point")) {
          profiles = true;
        }
        sections.append(section);
      } else if (item.kind == SelectKind::Edge) {
        // A chain of a body's edges, named and free (mitcad#2395).
        curves = true;
        Selection named;
        Selection open;
        for (const SelectionItem& edge : group) {
          (isOpeningEdge(edge) ? open : named).append(edge);
        }
        QJsonObject section{{QStringLiteral("type"), QStringLiteral("edges")}, {QStringLiteral("body"), item.owner}};
        if (!named.isEmpty()) {
          section.insert(QStringLiteral("edges"), names(named, SelectKind::Edge));
        }
        if (!open.isEmpty()) {
          section.insert(QStringLiteral("openings"), openingEntries(open));
        }
        sections.append(section);
      } else if (item.kind == SelectKind::Profile) {
        profiles = true;
        sections.append(QJsonObject{{QStringLiteral("type"), QStringLiteral("profile")},
                                    {QStringLiteral("sketch"), item.owner},
                                    {QStringLiteral("region"), item.name}});
      } else if (item.kind == SelectKind::Face) {
        // A face of a body or surface body: its outer edges (mitcad#2345).
        profiles = true;
        sections.append(QJsonObject{{QStringLiteral("type"), QStringLiteral("face")},
                                    {QStringLiteral("body"), item.owner},
                                    {QStringLiteral("face"), item.name}});
      } else if (isFeatureCurve(item)) {
        // A curve feature's curve (mitcad#5021), a curve section of its
        // own.
        curves = true;
        sections.append(QJsonObject{{QStringLiteral("type"), QStringLiteral("feature_curve")},
                                    {QStringLiteral("feature"), item.owner}});
      } else if (item.kind == SelectKind::SketchCurve) {
        // A planar or a 3D sketch's curve, its chain the section; with
        // Chain Selection off the picked curves alone, joined end to end
        // (mitcad#4049).
        curves = true;
        QJsonObject section{{QStringLiteral("type"), QStringLiteral("curves")},
                            {QStringLiteral("sketch"), item.owner},
                            {QStringLiteral("curves"), names(group, SelectKind::SketchCurve)}};
        if (pathChainFlag(keptPaths, group, chain)) {
          section.insert(QStringLiteral("chain"), true);
        }
        sections.append(section);
      } else {
        // A point at the start or the end (mitcad#2345), beside profiles
        // and faces or beside sketch curves and edges (mitcad#4290): the
        // model refuses one in the middle.
        sections.append(QJsonObject{{QStringLiteral("type"), QStringLiteral("point")},
                                    {QStringLiteral("point"), item.reference()}});
      }
    }
    if (curves && profiles) {
      return Built::failure(QObject::tr("Select sketch curves and edges as sections, or profiles and faces; not "
                                        "both kinds. A point can be first or last with either."),
                            QStringLiteral("sections"));
    }
    // Curves of other components the rails and the centre line run along
    // (mitcad#5487), linked from where they were picked as the solid Loft's
    // panel links them.
    QJsonObject datumLinks;
    QJsonArray rails;
    // The saved link of the curve a kept path runs along (mitcad#4669).
    const auto keptLink = [&state, &datumLinks](const QJsonValue& path) {
      addFrameLink(
          QJsonObject{{QStringLiteral("type"), QStringLiteral("auxiliary")}, {QStringLiteral("curve"), path}},
          state.object(kSurfaceKeptPathLinks), datumLinks);
    };
    // Rails while Guide Type is Rails (mitcad#4669).
    for (int i = 0; i < loftRailRows(state); ++i) {
      const QString key = CommandState::rowKey(kLoftRails, i, QStringLiteral("path"));
      const Selection row = state.row(kLoftRails, i).items(QStringLiteral("path"));
      // A rail the panel cannot show, kept as saved while it stays alone
      // in its row (mitcad#4669).
      const QJsonValue kept = keptAlone(row);
      if (!kept.isUndefined()) {
        rails.append(kept);
        keptLink(kept);
        continue;
      }
      const Selection picked = withoutKept(row);
      if (picked.isEmpty()) {
        continue;
      }
      // A 3D sketch's curves in their typed form, running as an edited
      // rail ran; free edges as `openings` (mitcad#2820); chained and
      // turned as saved while its picks stay (mitcad#4625).
      QJsonValue rail = sheetPathOf(picked, pathChainFlag(keptPaths, picked, chain), result, key, model,
                                    keptPathReversed(state, key));
      if (!result.error.isEmpty()) {
        return result;
      }
      addKeptReversed(rail, keptPaths, picked);
      rails.append(rail);
      addPathLinks(picked, model, state.object(kSurfaceKeptPathLinks), datumLinks);
    }
    // The centre line while Guide Type is Centerline (mitcad#4669; an
    // edited loft's, mitcad#4625): with profiles and faces, as the model
    // takes it.
    QJsonValue centerline;
    const Selection line = loftShowsCenterline(state) ? state.items(kLoftCenterline) : Selection();
    if (loftShowsCenterline(state) && line.isEmpty()) {
      return Built::asking(QObject::tr("Select the centerline: sketch curves or edges the loft runs along."),
                           kLoftCenterline);
    }
    if (!line.isEmpty()) {
      if (curves) {
        return Built::failure(QObject::tr("A loft of sketch curves or edges has no centerline: choose another "
                                          "Guide Type, or select profiles and faces."),
                              kLoftCenterline);
      }
      // One the panel cannot show stays as saved while it is alone
      // (mitcad#4669).
      const QJsonValue kept = keptAlone(line);
      if (!kept.isUndefined()) {
        centerline = kept;
        keptLink(kept);
      } else {
        const Selection picked = withoutKept(line);
        centerline = pathOf(picked, pathSavedChain(keptPaths, picked), result, kLoftCenterline, model,
                            keptPathReversed(state, kLoftCenterline));
        if (!result.error.isEmpty()) {
          return result;
        }
        addKeptReversed(centerline, keptPaths, picked);
        addPathLinks(picked, model, state.object(kSurfaceKeptPathLinks), datumLinks);
      }
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("loft")},
                           {QStringLiteral("sections"), sections},
                           {QStringLiteral("surface"), true},
                           {QStringLiteral("operation"), QStringLiteral("new_body")}};
    // Start and End Condition (mitcad#2345); one Closed or Ruled excludes
    // said in the panel (mitcad#4625).
    addLoftEnds(definition, state);
    QString endInput;
    const QString endsConflict = loftEndsConflict(state, &endInput);
    if (!endsConflict.isEmpty()) {
      return Built::failure(endsConflict, endInput);
    }
    if (!rails.isEmpty()) {
      definition.insert(kLoftRails, rails);
    }
    // The centre line with its frame and orientation as saved
    // (mitcad#4625; mitcad#543, mitcad#547).
    if (!centerline.isNull() && !centerline.isUndefined()) {
      definition.insert(kLoftCenterline, centerline);
      const QJsonObject kept = state.object(kLoftKeptCenterline);
      for (const QString& key : {QStringLiteral("frame"), QStringLiteral("orientation")}) {
        if (kept.contains(key)) {
          definition.insert(key, kept.value(key));
        }
      }
      // An auxiliary curve of another component keeps its link
      // (mitcad#5487).
      addFrameLink(kept.value(QStringLiteral("frame")).toObject(), state.object(kSurfaceKeptPathLinks), datumLinks);
    }
    if (!datumLinks.isEmpty()) {
      definition.insert(QStringLiteral("datum_links"), datumLinks);
    }
    if (state.checked(QStringLiteral("closed"))) {
      definition.insert(QStringLiteral("closed"), true);
    }
    if (state.checked(QStringLiteral("ruled"))) {
      definition.insert(QStringLiteral("ruled"), true);
    }
    // Keep is the field left out (mitcad#2162).
    if (state.choice(kLoftTangentEdges) == QStringLiteral("merge")) {
      definition.insert(kLoftTangentEdges, QStringLiteral("merge"));
    }
    // Reverse Edge Pairing (mitcad#4438), where it is shown.
    if (loftReversesPairing(state)) {
      definition.insert(kLoftReversePairing, true);
    }
    // Matching points (not with rails) and the inner sections crossed at
    // right angles (not with a Centerline, nor Ruled) (mitcad#4669,
    // mitcad#6198).
    if (!addLoftMatching(definition, state, groups, !loftGuideIs(state, "rails"),
                         !loftGuideIs(state, "centerline") && !state.checked(QStringLiteral("ruled")), result)) {
      return result;
    }
    result.def = definition;
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    // Chains of edges as their picks in chain order (mitcad#2395); a
    // section the panel cannot show a kept pick (mitcad#4669).
    const LoftInputChecks checks = surfaceLoftInputChecks(context);
    Selection sections;
    const QVector<Selection> saved = loftSectionItems(feature, context, checks.section);
    for (const Selection& group : saved) {
      sections += group;
    }
    state.setItems(QStringLiteral("sections"), sections);
    // Each saved section stays one while its picks stay together
    // (mitcad#4625): neighbouring chains that meet would group as one.
    state.setObject(kLoftKeptSections, QJsonObject{{QStringLiteral("groups"), sectionGroupKeys(saved)}});
    QJsonArray entries;
    for (const QJsonValue& value : feature.value(QStringLiteral("sections")).toArray()) {
      for (const QJsonValue& entry : value.toObject().value(QStringLiteral("openings")).toArray()) {
        entries.append(entry);
      }
    }
    state.setChecked(kLoftWholeOpening, wholeOpeningsIn(entries));
    // Start and End Condition (mitcad#2345); a point's end left out, Point
    // Sharp (mitcad#4290).
    loadLoftEnds(feature, state, context);
    settleLoftEnds(state);
    // Each rail's, section's and the centre line's own chain flag and
    // direction (mitcad#4625), for `build`.
    QJsonObject keptPaths;
    // Curves of other components back in the occurrences they were picked
    // at (mitcad#5487), before their picks are kept with their flags; the
    // links kept for the frame's auxiliary curve.
    const QJsonObject datumLinks = feature.value(QStringLiteral("datum_links")).toObject();
    state.setObject(kSurfaceKeptPathLinks, datumLinks);
    const QJsonArray rails = feature.value(kLoftRails).toArray();
    state.setRows(kLoftRails, static_cast<int>(rails.size()));
    // Guide Type as saved (mitcad#4669).
    state.setChoice(kLoftGuide, !rails.isEmpty()                    ? QStringLiteral("rails")
                                : feature.contains(kLoftCenterline) ? QStringLiteral("centerline")
                                                                    : QStringLiteral("none"));
    bool chain = rails.isEmpty();
    for (int i = 0; i < rails.size(); ++i) {
      bool chained = false;
      const QString key = CommandState::rowKey(kLoftRails, i, QStringLiteral("path"));
      if (auto path = checks.rail(rails[i]) ? sheetPathItems(rails[i], context, &chained) : std::nullopt) {
        relinkPicks(*path, datumLinks);
        state.setItems(key, *path);
        keepPathFlags(keptPaths, *path, rails[i]);
      } else {
        // A rail of fixed geometry, or of curves the panel cannot show:
        // its row's kept pick (mitcad#4669).
        state.setItems(key, {keptPath(rails[i])});
        qDebug().noquote() << QStringLiteral("Surface Loft: rail %1 kept as saved").arg(i + 1);
      }
      // A 3D sketch's rail keeps its direction (mitcad#1550).
      keepPathDirection(rails[i], state, key);
      chain = chain || chained;
    }
    // One Chain Selection for sections and rails alike (mitcad#4049): the
    // first section of sketch curves tells it where there is one, else the
    // rails; each section and rail chained otherwise keeps its own flag
    // until it or Chain Selection changes (mitcad#4625).
    bool told = false;
    for (const QJsonValue& value : feature.value(QStringLiteral("sections")).toArray()) {
      const QJsonObject section = value.toObject();
      if (str(section, "type") != QStringLiteral("curves")) {
        continue;
      }
      if (!told) {
        chain = section.value(QStringLiteral("chain")).toBool();
        told = true;
      }
      if (const auto curves = pathItems(section, context)) {
        keepPathFlags(keptPaths, *curves, section);
      }
    }
    state.setChecked(QStringLiteral("chain"), chain);
    keepPanelChain(keptPaths, chain);
    // The centre line of a loft of profiles or faces (mitcad#4625), shown
    // with its frame and orientation kept.
    if (feature.contains(kLoftCenterline)) {
      const QJsonValue line = feature.value(kLoftCenterline);
      if (auto path = checks.centerline(line) ? pathItems(line, context) : std::nullopt) {
        relinkPicks(*path, datumLinks);
        state.setItems(kLoftCenterline, *path);
        keepPathFlags(keptPaths, *path, line);
      } else {
        // A centre line the panel cannot show, kept (mitcad#4669).
        state.setItems(kLoftCenterline, {keptPath(line)});
        qDebug().noquote() << QStringLiteral("Surface Loft: the centerline kept as saved");
      }
      keepPathDirection(line, state, kLoftCenterline);
      QJsonObject kept;
      for (const QString& key : {QStringLiteral("frame"), QStringLiteral("orientation")}) {
        if (feature.contains(key)) {
          kept.insert(key, feature.value(key));
        }
      }
      state.setObject(kLoftKeptCenterline, kept);
    }
    state.setObject(kLoftKeptPaths, keptPaths);
    state.setChecked(QStringLiteral("closed"), feature.value(QStringLiteral("closed")).toBool());
    state.setChecked(QStringLiteral("ruled"), feature.value(QStringLiteral("ruled")).toBool());
    // A surface loft without the field keeps its tangent edges (mitcad#2162).
    state.setChoice(kLoftTangentEdges, feature.value(kLoftTangentEdges).toString() == QStringLiteral("merge")
                                           ? QStringLiteral("merge")
                                           : QStringLiteral("keep"));
    // Reverse Edge Pairing (mitcad#4438); a loft saved before it has none.
    state.setChecked(kLoftReversePairing, feature.value(kLoftReversePairing).toBool());
    // The matches and the tangent sections, by the sections as the panel
    // groups them (mitcad#4669).
    loadLoftMatching(feature, state, context, surfaceLoftSections(state, context));
  };
  // Every surface loft opens (mitcad#4669): sections, rails and a centre
  // line the panel cannot show are kept picks of their inputs (load),
  // written as saved while they stay; sections and rails chained
  // differently, and saved sections that the picks would group as one, the
  // panel keeps as saved (load, mitcad#4625).
  def.canEdit = [](const QJsonObject& feature) { return loftPanelEdits(feature, LoftPanel::Surface); };
  // The connection lines of the preview drawn over the view (mitcad#4669).
  def.previewReported = takeLoftConnectionLines;
  def.viewLines = loftConnectionLines;
  // The sections, a chain of edges one, curves joined end to end one with
  // Chain Selection off (mitcad#2395, mitcad#4049), an edited loft's saved
  // sections whole (mitcad#4625).
  def.describe = [](const CommandState& state, const CommandContext& context) {
    const QString added =
        QStringLiteral("Added surface loft through %1 sections").arg(surfaceLoftSections(state, context).size());
    // Reverse Edge Pairing named as Blend Surface names it (mitcad#4438).
    return loftReversesPairing(state) ? added + QStringLiteral(" with reversed edge pairing") : added;
  };
  return def;
}

// --- Free edges (mitcad#1927, #1955)

const QString kWholeOpening = QStringLiteral("whole_opening");

// Whole Opening of the inputs that take openings (InputDef::withOpenings
// with this check): on, a click on a free edge takes its whole opening; off,
// the single edge. `on`: how it starts (Blend Surface's starts off,
// mitcad#4096).
InputDef wholeOpeningInput(bool on) {
  return checkInput(kWholeOpening, QObject::tr("Whole Opening"), on)
      .withTooltip(QObject::tr("On: a click on an open edge takes its whole opening. Off: only that edge"));
}

// The `openings` entries of the picked openings and free edges: a whole
// opening `{"opening": ...}`, the single free edges of one opening
// `{"opening": ..., "at": [[x, y, z], ...]}` (a point on each edge), in
// the order first picked.
QJsonArray openingEntries(const Selection& items) {
  QJsonArray entries;
  QVector<QJsonObject> singles; // the opening of each entry of single edges
  QVector<int> where;           // its place in `entries`
  for (const SelectionItem& item : items) {
    if (!isOpeningEdge(item)) {
      continue;
    }
    const QJsonObject opening = openingOf(item);
    const auto at = freeEdgePoint(item);
    if (!at) {
      entries.append(QJsonObject{{QStringLiteral("opening"), opening}});
      continue;
    }
    QJsonArray point;
    for (const double v : *at) {
      point.append(v);
    }
    const int known = static_cast<int>(singles.indexOf(opening));
    if (known < 0) {
      QJsonArray points;
      points.append(point);
      singles.append(opening);
      where.append(static_cast<int>(entries.size()));
      entries.append(QJsonObject{{QStringLiteral("opening"), opening}, {QStringLiteral("at"), points}});
    } else {
      QJsonObject entry = entries[where[known]].toObject();
      QJsonArray points = entry.value(QStringLiteral("at")).toArray();
      points.append(point);
      entry.insert(QStringLiteral("at"), points);
      entries[where[known]] = entry;
    }
  }
  return entries;
}

// An `openings` entry the panel shows as picks: a whole opening, or single
// free edges of one opening by their points.
bool pickedOpeningEntry(const QJsonObject& entry) {
  if (!entry.value(QStringLiteral("opening")).isObject() || entry.contains(QStringLiteral("faces"))) {
    return false;
  }
  return entry.size() == 1 || (entry.size() == 2 && !entry.value(QStringLiteral("at")).toArray().isEmpty());
}

// The items of such an entry of `body`: the whole opening, or a single
// free edge for each point.
Selection openingEntryItems(const QString& body, const QJsonObject& entry) {
  const QJsonObject opening = entry.value(QStringLiteral("opening")).toObject();
  const QJsonArray points = entry.value(QStringLiteral("at")).toArray();
  if (points.isEmpty()) {
    return {openingEdgeItem(body, opening)};
  }
  Selection items;
  for (const QJsonValue& value : points) {
    const QJsonArray p = value.toArray();
    if (p.size() == 3) {
      items.append(freeEdgeItem(body, opening, {p[0].toDouble(), p[1].toDouble(), p[2].toDouble()}));
    }
  }
  return items;
}

// Whole Opening as a definition's entries show it: off when an entry
// picks single free edges.
bool wholeOpeningsIn(const QJsonArray& entries) {
  return std::none_of(entries.begin(), entries.end(), [](const QJsonValue& value) {
    return !value.toObject().value(QStringLiteral("at")).toArray().isEmpty();
  });
}

// A path of a surface feature (Surface Sweep's Path, Surface Loft's Rail,
// mitcad#2820): as pathOf writes it, but with free edges among the picks,
// the body's named edges (`edges`) and its free edges (`openings`, as
// openingEntries writes them), all of one body.
QJsonValue sheetPathOf(const Selection& items, bool chain, Built& result, const QString& input,
                       const CommandContext& context, bool reversed) {
  const bool free =
      std::any_of(items.begin(), items.end(), [](const SelectionItem& item) { return isOpeningEdge(item); });
  if (!free) {
    return pathOf(items, chain, result, input, context, reversed);
  }
  Selection named;
  Selection open;
  for (const SelectionItem& item : items) {
    if (item.kind != SelectKind::Edge || item.owner != items.first().owner) {
      // Free edges with picks of another source (mitcad#4568): these
      // paths take curve features, so a Composite Curve joins them.
      result = Built::failure(mixedPathProblem(items, PathPicks::CurveFeatures), input);
      return QJsonValue();
    }
    (isOpeningEdge(item) ? open : named).append(item);
  }
  QJsonObject path{{QStringLiteral("body"), items.first().owner}};
  if (!named.isEmpty()) {
    path.insert(QStringLiteral("edges"), names(named, SelectKind::Edge));
  }
  path.insert(QStringLiteral("openings"), openingEntries(open));
  return path;
}

// The picks of such a path: as pathItems gives them, or its named edges
// and then its free edges; none when the panel cannot show it (free edges
// other than picked ones).
std::optional<Selection> sheetPathItems(const QJsonValue& path, const CommandContext& context, bool* chain) {
  const QJsonObject o = path.toObject();
  if (!o.contains(QStringLiteral("openings"))) {
    return pathItems(path, context, chain);
  }
  if (chain != nullptr) {
    *chain = false;
  }
  const QString body = str(o, "body");
  Selection items;
  if (o.contains(QStringLiteral("edges"))) {
    const auto named = pathItems(
        QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("edges"), o.value(QStringLiteral("edges"))}},
        context);
    if (!named) {
      return std::nullopt;
    }
    items += *named;
  }
  for (const QJsonValue& value : o.value(QStringLiteral("openings")).toArray()) {
    if (!pickedOpeningEntry(value.toObject())) {
      return std::nullopt;
    }
    items += openingEntryItems(body, value.toObject());
  }
  if (items.isEmpty()) {
    return std::nullopt;
  }
  return items;
}

// --- Patch, Stitch and Thicken (mitcad#456)

// Whether an opening of a surface body is picked (by one of its free edges,
// mitcad#1927).
bool picksOpening(const CommandState& state) {
  const Selection& items = state.items(QStringLiteral("boundary"));
  return std::any_of(items.begin(), items.end(), [](const SelectionItem& item) { return isOpeningEdge(item); });
}

// The `sketch_curves` entries of a patch's loop (mitcad#1972): the picked
// sketch curves, one entry per sketch in the order first picked.
QJsonArray sketchCurveEntries(const Selection& curves) {
  QStringList sketches;
  QVector<QJsonArray> picked; // the curves of each sketch
  for (const SelectionItem& item : curves) {
    int at = static_cast<int>(sketches.indexOf(item.owner));
    if (at < 0) {
      at = static_cast<int>(sketches.size());
      sketches.append(item.owner);
      picked.append(QJsonArray());
    }
    picked[at].append(item.name);
  }
  QJsonArray entries;
  for (int i = 0; i < static_cast<int>(sketches.size()); ++i) {
    entries.append(QJsonObject{{QStringLiteral("sketch"), sketches[i]}, {QStringLiteral("curves"), picked[i]}});
  }
  return entries;
}

// Whether the panel shows a `sketch_curves` entry: curves of a sketch,
// without chain or direction.
bool shownSketchCurves(const QJsonValue& value) {
  const QJsonObject entry = value.toObject();
  return entry.size() == 2 && entry.value(QStringLiteral("sketch")).isString() &&
         !entry.value(QStringLiteral("curves")).toArray().isEmpty();
}

CommandDef patchCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.patch", QObject::tr("Patch"), "patch",
                                  QObject::tr("Fills sketch profiles, or a closed loop of a body's edges, with "
                                              "surfaces"));
  def.keywords << QStringLiteral("fill") << QStringLiteral("cap");
  def.featureType = QStringLiteral("patch");
  def.inputs = {
      selectionInput(QStringLiteral("boundary"), QObject::tr("Profiles or Edges"),
                     SelectKind::Profile | SelectKind::Edge | SelectKind::SketchCurve, 1, 0)
          .withTooltip(QObject::tr("Sketch profiles, or edges of one body closing a loop: open edges and "
                                   "sketch curves too"))
          .withoutMeshes()
          .withOpenings(kWholeOpening)
          .withWholeTexts(), // mitcad#7368
      wholeOpeningInput(),
      choiceInput(QStringLiteral("continuity"), QObject::tr("Continuity"), kContinuity, QStringLiteral("g0"))
          .withTooltip(QObject::tr("How a patch of edges meets the faces beside them")),
      checkInput(QStringLiteral("stitch"), QObject::tr("Stitch"), true)
          .withTooltip(QObject::tr("Sews the patch onto the body of the opening; a solid where it closes it"))
          .withVisible(picksOpening),
  };
  def.enabled = [&context] { return hasProfiles(context) || hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    Selection profiles;
    Selection edges;
    Selection openings;
    Selection curves; // sketch curves in the loop (mitcad#1972)
    for (const SelectionItem& item : state.items(QStringLiteral("boundary"))) {
      (item.kind == SelectKind::Profile       ? profiles
       : item.kind == SelectKind::SketchCurve ? curves
       : isOpeningEdge(item)                  ? openings
                                              : edges)
          .append(item);
    }
    // Sketch curves alone (mitcad#2526, GitHub #711): a patch fills a
    // profile, or a loop of edges the curves join; a loop of curves alone
    // is Boundary Surface's Fill a Loop.
    if (!curves.isEmpty() && edges.isEmpty() && openings.isEmpty()) {
      return Built::failure(QObject::tr("Sketch curves alone do not make a patch. Select the enclosed profile for a "
                                        "flat patch, or use Boundary Surface with Type Fill a Loop for a loop "
                                        "picked as curves."),
                            QStringLiteral("boundary"));
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("patch")}};
    if (!profiles.isEmpty()) {
      if (oneSketch(profiles, result, QStringLiteral("boundary"), model).isEmpty()) {
        return result;
      }
      definition.insert(QStringLiteral("profiles"), profileRefsOf(profiles, state, model));
    }
    if (!edges.isEmpty() || !openings.isEmpty()) {
      // Whole openings (picked by a free edge with Whole Opening on) and
      // single free edges (with it off, mitcad#1955).
      const auto whole = std::count_if(openings.begin(), openings.end(),
                                       [](const SelectionItem& item) { return !isFreeEdge(item); });
      if (whole > 0 && (whole > 1 || openings.size() > 1 || !edges.isEmpty() || !curves.isEmpty())) {
        return Built::failure(QObject::tr("Select one whole opening, or edges, single open edges and sketch "
                                          "curves that close up into a loop: a patch fills one loop."),
                              QStringLiteral("boundary"));
      }
      const QString body = oneBody(edges + openings, result, QStringLiteral("boundary"));
      if (body.isEmpty()) {
        return result;
      }
      QJsonObject loop{{QStringLiteral("body"), body}};
      if (!edges.isEmpty()) {
        loop.insert(QStringLiteral("edges"), names(edges, SelectKind::Edge));
      }
      if (whole > 0) {
        loop.insert(QStringLiteral("opening"), openingOf(openings.first()));
      } else if (!openings.isEmpty()) {
        loop.insert(QStringLiteral("openings"), openingEntries(openings));
      }
      if (!curves.isEmpty()) {
        loop.insert(QStringLiteral("sketch_curves"), sketchCurveEntries(curves));
      }
      if (!openings.isEmpty() && state.checked(QStringLiteral("stitch"))) {
        loop.insert(QStringLiteral("stitch"), true);
      }
      if (state.choice(QStringLiteral("continuity")) != QStringLiteral("g0")) {
        loop.insert(QStringLiteral("continuity"), state.choice(QStringLiteral("continuity")));
      }
      definition.insert(QStringLiteral("boundary"), loop);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    Selection items = profilesOf(feature.value(QStringLiteral("profiles")).toArray());
    // Another component's regions' links (mitcad#3553).
    keepProfileLinks(state, feature.value(QStringLiteral("profiles")).toArray());
    const QJsonObject loop = feature.value(QStringLiteral("boundary")).toObject();
    if (!loop.isEmpty()) {
      const QString body = str(loop, "body");
      if (loop.contains(QStringLiteral("opening"))) {
        items.append(openingEdgeItem(body, loop.value(QStringLiteral("opening")).toObject()));
      } else {
        if (loop.contains(QStringLiteral("edges"))) {
          if (const auto edges = pathItems(QJsonObject{{QStringLiteral("body"), body},
                                                       {QStringLiteral("edges"), loop.value(QStringLiteral("edges"))}},
                                           context)) {
            items += *edges;
          }
        }
        // Single free edges beside them (mitcad#1955).
        for (const QJsonValue& entry : loop.value(QStringLiteral("openings")).toArray()) {
          items += openingEntryItems(body, entry.toObject());
        }
        // Sketch curves in the loop (mitcad#1972).
        for (const QJsonValue& entry : loop.value(QStringLiteral("sketch_curves")).toArray()) {
          if (const auto curves = pathItems(entry, context)) {
            items += *curves;
          }
        }
      }
      state.setChecked(kWholeOpening, wholeOpeningsIn(loop.value(QStringLiteral("openings")).toArray()));
      state.setChoice(QStringLiteral("continuity"),
                      loop.value(QStringLiteral("continuity")).toString(QStringLiteral("g0")));
      state.setChecked(QStringLiteral("stitch"), loop.value(QStringLiteral("stitch")).toBool());
    }
    state.setItems(QStringLiteral("boundary"), items);
  };
  // Named edges, single free edges and sketch curves, or an opening, with
  // one continuity, as the panel shows them; only a loop with free edges is
  // stitched there.
  def.canEdit = [](const QJsonObject& feature) {
    const QJsonObject loop = feature.value(QStringLiteral("boundary")).toObject();
    const QJsonArray entries = loop.value(QStringLiteral("openings")).toArray();
    const QJsonArray curves = loop.value(QStringLiteral("sketch_curves")).toArray();
    const bool openEdges = loop.contains(QStringLiteral("opening")) || !entries.isEmpty();
    const bool shown = std::all_of(entries.begin(), entries.end(),
                                   [](const QJsonValue& value) {
                                     const QJsonObject entry = value.toObject();
                                     return pickedOpeningEntry(entry) &&
                                            !entry.value(QStringLiteral("at")).toArray().isEmpty();
                                   }) &&
                       std::all_of(curves.begin(), curves.end(), shownSketchCurves);
    return loop.isEmpty() ||
           ((loop.contains(QStringLiteral("edges")) || openEdges) && shown &&
            !loop.contains(QStringLiteral("edge_continuity")) && !loop.contains(QStringLiteral("points")) &&
            (openEdges || !loop.contains(QStringLiteral("stitch"))));
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString described = QStringLiteral("Added patch of %1 items").arg(state.items(QStringLiteral("boundary")).size());
    return picksOpening(state) && state.checked(QStringLiteral("stitch")) ? described + QStringLiteral(", stitched")
                                                                           : described;
  };
  return def;
}

CommandDef stitchCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.stitch", QObject::tr("Stitch"), "stitch",
                                  QObject::tr("Sews bodies' faces together where their edges meet; a solid "
                                              "where they close up"));
  def.keywords << QStringLiteral("sew") << QStringLiteral("knit");
  def.featureType = QStringLiteral("stitch");
  def.surfaceBodiesOnly = true; // the view's context menu (mitcad#494)
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("The first keeps its name and becomes the sewn body"))
          .withoutMeshes(),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.01 mm")).withStepMinimum(0.0)
          .withTooltip(QObject::tr("Edges this close are sewn; 0 for the kernel's own precision")),
      // The faces of the other bodies keep their looks in the sewn body
      // (mitcad#5763), as Combine's Keep Appearances (mitcad#5759).
      checkInput(QStringLiteral("keep_appearances"), QObject::tr("Keep Appearances"), false)
          .withTooltip(QObject::tr("The faces of the other bodies keep their appearances; off: they take the "
                                   "first body's")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("stitch")},
                           {QStringLiteral("bodies"), bodyUids(state.items(QStringLiteral("bodies")))},
                           {QStringLiteral("tolerance"), state.expression(QStringLiteral("tolerance"))}};
    // Off, it is left out (mitcad#5763).
    if (state.checked(QStringLiteral("keep_appearances"))) {
      definition.insert(QStringLiteral("keep_appearances"), true);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(feature.value(QStringLiteral("bodies")).toArray()));
    loadValue(state, QStringLiteral("tolerance"), feature.value(QStringLiteral("tolerance")), feature, context);
    state.setChecked(QStringLiteral("keep_appearances"), feature.value(QStringLiteral("keep_appearances")).toBool());
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added stitch of %1 bodies").arg(state.items(QStringLiteral("bodies")).size());
  };
  return def;
}

// Thicken's faces and whole bodies (mitcad#8192): a face clicked in the view
// is that face alone, as in Unstitch; a body picked in the Browser (or with
// Alt in the view) is all of it. They may be of several bodies, as Silhouette
// Curve's. The chip counts the two apart.
CommandDef thickenCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.thicken", QObject::tr("Thicken"), "thicken",
                                  QObject::tr("Makes faces or whole surface bodies solid by a wall along their normals"));
  def.featureType = QStringLiteral("thicken");
  def.surfaceBodiesOnly = true; // the view's context menu (mitcad#494)
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Surfaces"), SelectKind::Face | SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("Faces picked in the view, or whole surface bodies picked in the Browser"))
          .withItemsText([](const Selection& items, const CommandState&, const CommandContext&) {
            return items.isEmpty() ? QString() : summarize(items);
          })
          .withItemsWords([](const Selection& items, const CommandState&, const CommandContext&) {
            return items.isEmpty() ? QString() : summarizeText(items);
          })
          .withoutMeshes(),
      valueInput(QStringLiteral("thickness"), QObject::tr("Thickness"), ValueKind::Length, QStringLiteral("1 mm"))
          .withTooltip(QObject::tr("Along the faces' normals; negative against them")),
      checkInput(QStringLiteral("symmetric"), QObject::tr("Symmetric"), false)
          .withTooltip(QObject::tr("Half of the thickness to each side")),
  };
  def.inputs += operationInputs();
  // Keep Appearances of a join (mitcad#5765).
  def.inputs.append(keepAppearancesInput());
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    QJsonArray bodies;
    QJsonArray faces;
    QJsonArray sources; // each body once
    for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
      if (item.kind == SelectKind::Face) {
        faces.append(item.reference());
      } else {
        bodies.append(item.owner);
      }
      if (!sources.contains(QJsonValue(item.owner))) {
        sources.append(item.owner);
      }
    }
    for (const QJsonValue& face : std::as_const(faces)) {
      if (bodies.contains(face.toObject().value(QStringLiteral("body")))) {
        return Built::failure(QObject::tr("A whole body and a face of it are both selected. Remove one of them."),
                              QStringLiteral("bodies"));
      }
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("thicken")},
                           {QStringLiteral("thickness"), state.expression(QStringLiteral("thickness"))}};
    if (!bodies.isEmpty()) {
      definition.insert(QStringLiteral("bodies"), bodies);
    }
    if (!faces.isEmpty()) {
      definition.insert(QStringLiteral("faces"), faces);
    }
    if (state.checked(QStringLiteral("symmetric"))) {
      definition.insert(QStringLiteral("symmetric"), true);
    }
    // The surfaces themselves are no targets, as in the model.
    addOperation(definition, state, sources);
    addKeepAppearances(definition, state);
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    Selection picked = bodiesOf(feature.value(QStringLiteral("bodies")).toArray());
    for (const QJsonValue& face : feature.value(QStringLiteral("faces")).toArray()) {
      const SelectionItem item = itemOf(face, context);
      if (item.isValid()) {
        picked.append(item);
      }
    }
    state.setItems(QStringLiteral("bodies"), picked);
    loadValue(state, QStringLiteral("thickness"), feature.value(QStringLiteral("thickness")), feature, context);
    state.setChecked(QStringLiteral("symmetric"), feature.value(QStringLiteral("symmetric")).toBool());
    loadOperation(feature, state);
    loadKeepAppearances(feature, state);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const Selection& items = state.items(QStringLiteral("bodies"));
    const qsizetype faces = names(items, SelectKind::Face).size();
    const qsizetype bodies = items.size() - faces;
    QStringList parts;
    if (faces > 0) {
      parts << QStringLiteral("%1 faces").arg(faces);
    }
    if (bodies > 0 || faces == 0) {
      parts << QStringLiteral("%1 bodies").arg(bodies);
    }
    return QStringLiteral("Added thicken (%1) of %2")
        .arg(label(kOperations, state.choice(QStringLiteral("operation"))), parts.join(QStringLiteral(" and ")));
  };
  return def;
}

// --- Offset Surface, Ruled Surface and Extend

// Face items for face names of a body.
Selection facesOf(const QString& body, const QJsonArray& faces, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& face : faces) {
    const SelectionItem item = itemOf(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("face"), face}}, context);
    if (item.isValid()) {
      items.append(item);
    }
  }
  return items;
}

// The edges picked (named, or openings picked by a free edge, mitcad#1927)
// and the faces whose open edges are meant, into `edges` and `openings`
// (the faces' entry first, then one entry of each opening); the body they
// are all of, empty (with the error) when they are not of one.
QString addEdgesOf(QJsonObject& def, const CommandState& state, Built& result, const QString& edgesKey,
                   const QString& facesKey) {
  Selection all = state.items(edgesKey);
  all += state.items(facesKey);
  if (all.isEmpty()) {
    result = Built::failure(QObject::tr("Select edges, or faces whose open edges are meant."), edgesKey);
    return QString();
  }
  const QString body = oneBody(all, result, edgesKey);
  if (body.isEmpty()) {
    return body;
  }
  def.insert(QStringLiteral("body"), body);
  Selection named;
  QJsonArray openings;
  const QJsonArray faces = names(state.items(facesKey), SelectKind::Face);
  if (!faces.isEmpty()) {
    openings.append(QJsonObject{{QStringLiteral("faces"), faces}});
  }
  for (const SelectionItem& item : state.items(edgesKey)) {
    if (!isOpeningEdge(item)) {
      named.append(item);
    }
  }
  // Whole openings, and single free edges by their points (mitcad#1955).
  for (const QJsonValue& entry : openingEntries(state.items(edgesKey))) {
    openings.append(entry);
  }
  const QJsonArray edges = names(named, SelectKind::Edge);
  if (!edges.isEmpty()) {
    def.insert(QStringLiteral("edges"), edges);
  }
  if (!openings.isEmpty()) {
    def.insert(QStringLiteral("openings"), openings);
  }
  return body;
}

QString addSheetEdges(QJsonObject& def, const CommandState& state, Built& result) {
  return addEdgesOf(def, state, result, QStringLiteral("edges"), QStringLiteral("open_faces"));
}

void loadEdgesOf(const QJsonObject& feature, CommandState& state, const CommandContext& context,
                 const QString& edgesKey, const QString& facesKey) {
  const QString body = str(feature, "body");
  Selection edges;
  if (const auto named = pathItems(QJsonObject{{QStringLiteral("body"), body},
                                               {QStringLiteral("edges"), feature.value(QStringLiteral("edges"))}},
                                   context)) {
    edges = *named;
  }
  const QJsonArray openings = feature.value(QStringLiteral("openings")).toArray();
  for (const QJsonValue& value : openings) {
    const QJsonObject entry = value.toObject();
    if (pickedOpeningEntry(entry)) {
      // A whole opening, or single free edges (mitcad#1955).
      edges += openingEntryItems(body, entry);
    } else if (state.items(facesKey).isEmpty()) {
      state.setItems(facesKey, facesOf(body, entry.value(QStringLiteral("faces")).toArray(), context));
    }
  }
  state.setItems(edgesKey, edges);
  // Whole Opening (on at first) off for single free edges; Blend
  // Surface's ends share it.
  if (!wholeOpeningsIn(openings)) {
    state.setChecked(kWholeOpening, false);
  }
}

void loadSheetEdges(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  loadEdgesOf(feature, state, context, QStringLiteral("edges"), QStringLiteral("open_faces"));
}

// Openings as the panel shows them: whole openings and single free edges
// picked by a free edge, and one entry of every opening of the faces.
bool sheetEdgesEditable(const QJsonObject& feature) {
  int faces = 0;
  for (const QJsonValue& value : feature.value(QStringLiteral("openings")).toArray()) {
    const QJsonObject opening = value.toObject();
    if (pickedOpeningEntry(opening)) {
      continue;
    }
    if (++faces > 1 || opening.contains(QStringLiteral("opening")) || opening.contains(QStringLiteral("at")) ||
        opening.value(QStringLiteral("faces")).toArray().isEmpty()) {
      return false;
    }
  }
  return true;
}

QVector<InputDef> sheetEdgeInputs() {
  return {
      selectionInput(QStringLiteral("edges"), QObject::tr("Edges"), SelectKind::Edge, 0, 0)
          .withTooltip(QObject::tr("Edges of one body, open edges of a surface body too"))
          .withoutMeshes()
          .withOpenings(kWholeOpening),
      wholeOpeningInput(),
      selectionInput(QStringLiteral("open_faces"), QObject::tr("Open Edges Of"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Faces of a surface body: their open edges are taken"))
          .withoutMeshes(),
  };
}

CommandDef offsetSurfaceCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.offset", QObject::tr("Offset Surface"), "offset-surface",
                                  QObject::tr("Copies faces out along their normals as a new surface"));
  def.featureType = QStringLiteral("offset_surface");
  def.keywords << QStringLiteral("offset") << QStringLiteral("copy faces");
  def.inputs = {
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face, 1, 0)
          .withTooltip(QObject::tr("Faces of one body"))
          .withoutMeshes(),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("1 mm"))
          .withTooltip(QObject::tr("Along the faces' normals; negative against them, 0 copies them"))
          .withDefaultDistance(), // mitcad#3245
      checkInput(QStringLiteral("chain"), QObject::tr("Tangent Chain"), false)
          .withTooltip(QObject::tr("Also the faces joined to them through smooth edges")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& faces = state.items(QStringLiteral("faces"));
    const QString body = oneBody(faces, result, QStringLiteral("faces"));
    if (body.isEmpty()) {
      return result;
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("offset_surface")},
                           {QStringLiteral("body"), body},
                           {QStringLiteral("faces"), names(faces, SelectKind::Face)},
                           {QStringLiteral("distance"), state.expression(QStringLiteral("distance"))}};
    if (state.checked(QStringLiteral("chain"))) {
      definition.insert(QStringLiteral("chain"), true);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("faces"),
                   facesOf(str(feature, "body"), feature.value(QStringLiteral("faces")).toArray(), context));
    loadValue(state, QStringLiteral("distance"), feature.value(QStringLiteral("distance")), feature, context);
    state.setChecked(QStringLiteral("chain"), feature.value(QStringLiteral("chain")).toBool());
  };
  // Every face of the body (no faces named) has no pick to show.
  def.canEdit = [](const QJsonObject& feature) {
    return !feature.value(QStringLiteral("faces")).toArray().isEmpty();
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added offset surface of %1 faces").arg(state.items(QStringLiteral("faces")).size());
  };
  return def;
}

// --- Reference Geometry and Reference Edges (mitcad#3200, mitcad#3360)

// The occurrence link of a pick (another component's): a whole body picked
// in an occurrence is linked as its faces and edges are.
QJsonObject referenceLinkOf(const CommandContext& context, const SelectionItem& item) {
  if (item.kind != SelectKind::Body) {
    return occurrenceLinkOf(context, item);
  }
  SelectionItem placed = item;
  placed.kind = SelectKind::Face;
  return occurrenceLinkOf(context, placed);
}

// The sources of a reference's picks, one per body and the occurrence it
// was picked in: {"body", "link" (another component's), "whole" (a body
// picked whole, mitcad#3360), "faces", "edges"}, in the order of the
// picks. A body picked whole takes no faces or edges of it besides: the
// whole body holds them.
QJsonArray referenceSources(const Selection& items, const CommandContext& context) {
  QStringList keys;
  QVector<QJsonObject> sources;
  for (const SelectionItem& item : items) {
    const QJsonObject link = referenceLinkOf(context, item);
    const QString key = item.owner + QLatin1Char('|') + link.value(QStringLiteral("source")).toString();
    auto at = keys.indexOf(key);
    if (at < 0) {
      keys.append(key);
      QJsonObject source{{QStringLiteral("body"), item.owner}};
      if (!link.isEmpty()) {
        source.insert(QStringLiteral("link"), link);
      }
      sources.append(source);
      at = keys.size() - 1;
    }
    QJsonObject& source = sources[at];
    if (item.kind == SelectKind::Body) {
      source.insert(QStringLiteral("whole"), true);
      continue;
    }
    const QString field = item.kind == SelectKind::Face ? QStringLiteral("faces") : QStringLiteral("edges");
    QJsonArray names = source.value(field).toArray();
    if (!names.contains(item.name)) {
      names.append(item.name);
    }
    source.insert(field, names);
  }
  QJsonArray array;
  for (QJsonObject& source : sources) {
    if (source.value(QStringLiteral("whole")).toBool()) {
      source.remove(QStringLiteral("faces"));
      source.remove(QStringLiteral("edges"));
    }
    array.append(source);
  }
  return array;
}

// The picks of a reference's sources, each in the occurrence its link
// names (another component's), for an edit: a body taken whole, then its
// faces and its edges.
Selection referenceItems(const QJsonObject& feature, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& value : feature.value(QStringLiteral("sources")).toArray()) {
    const QJsonObject source = value.toObject();
    const QJsonValue body = source.value(QStringLiteral("body"));
    const QString occurrence =
        source.value(QStringLiteral("link")).toObject().value(QStringLiteral("source")).toString();
    QVector<QJsonObject> refs;
    if (source.value(QStringLiteral("whole")).toBool()) {
      refs.append(QJsonObject{{QStringLiteral("body"), body}});
    }
    for (const QJsonValue& name : source.value(QStringLiteral("faces")).toArray()) {
      refs.append(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("face"), name}});
    }
    for (const QJsonValue& name : source.value(QStringLiteral("edges")).toArray()) {
      refs.append(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("edge"), name}});
    }
    for (const QJsonObject& ref : refs) {
      SelectionItem item = itemOf(ref, context);
      if (!item.isValid()) {
        continue;
      }
      if (!occurrence.isEmpty()) {
        item.occurrence = occurrence;
      }
      items.append(item);
    }
  }
  return items;
}

// A reference's command: its picks (`field` the input's id, `kinds` what
// it takes), copied into the active component linked to their sources. OK
// on a detached reference links it to the picks.
CommandDef referenceCommand(const char* id, const QString& name, const QString& tooltip, const QString& type,
                            const QString& field, SelectFilter kinds, const QString& label,
                            const QString& inputTooltip, const CommandContext& context) {
  CommandDef def = surfaceCommand(id, name, "link", tooltip);
  def.featureType = type;
  def.keywords << QStringLiteral("reference") << QStringLiteral("binder") << QStringLiteral("linked copy")
               << QStringLiteral("body from selection");
  def.inputs = {selectionInput(field, label, kinds, 1, 0).withTooltip(inputTooltip).withoutMeshes()};
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [type, field](const CommandState& state, const CommandContext& context) {
    return Built::of(QJsonObject{{QStringLiteral("type"), type},
                                 {QStringLiteral("sources"), referenceSources(state.items(field), context)}});
  };
  def.load = [field](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(field, referenceItems(feature, context));
  };
  def.describe = [type, field](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added %1 of %2 %3").arg(type).arg(state.items(field).size()).arg(field);
  };
  return def;
}

// Reference Geometry (mitcad#3360, the Reference Faces of mitcad#3200
// widened): whole bodies, faces and edges of bodies in any component as
// one body, the `reference_faces` feature.
CommandDef referenceFacesCommand(const CommandContext& context) {
  CommandDef def = referenceCommand(
      "surface.reference_faces", QObject::tr("Reference Geometry"),
      QObject::tr("Bodies, faces and edges, also of other components, as one body that follows them"),
      QStringLiteral("reference_faces"), QStringLiteral("geometry"),
      SelectKind::Body | SelectKind::Face | SelectKind::Edge, QObject::tr("Geometry"),
      QObject::tr("Whole bodies, faces and edges of one or more bodies, in any component"), context);
  def.keywords << QStringLiteral("compound") << QStringLiteral("extract") << QStringLiteral("reference faces");
  return def;
}

CommandDef referenceEdgesCommand(const CommandContext& context) {
  return referenceCommand("surface.reference_edges", QObject::tr("Reference Edges"),
                          QObject::tr("A chain of edges, also of other components, as a curve that follows them"),
                          QStringLiteral("reference_edges"), QStringLiteral("edges"), SelectFilter(SelectKind::Edge),
                          QObject::tr("Edges"), QObject::tr("Edges that meet end to end, in any component"), context);
}

CommandDef ruledSurfaceCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.ruled", QObject::tr("Ruled Surface"), "ruled-surface",
                                  QObject::tr("A strip of surface off a chain of edges"));
  def.featureType = QStringLiteral("ruled_surface");
  def.keywords << QStringLiteral("flange surface") << QStringLiteral("strip");
  const auto angled = choiceIs(QStringLiteral("mode"), QStringLiteral("angle"));
  def.inputs = sheetEdgeInputs();
  def.inputs += {
      selectionInput(QStringLiteral("face"), QObject::tr("Face Beside"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("For edges between two faces: the face the strip leaves"))
          .withoutMeshes(),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("5 mm"))
          .withTooltip(QObject::tr("How wide the strip is, from the edges out"))
          .withStepMinimum(0.0, true),
      choiceInput(QStringLiteral("mode"), QObject::tr("Direction"),
                  {{QStringLiteral("normal"), QStringLiteral("Normal")},
                   {QStringLiteral("tangent"), QStringLiteral("Tangent")},
                   {QStringLiteral("angle"), QStringLiteral("Angle")}},
                  QStringLiteral("normal"))
          .withTooltip(QObject::tr("Along the face's normal, continuing the face, or at an angle from the "
                                   "normal")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("45 deg"))
          .withTooltip(QObject::tr("The strip's angle from the normal of the face beside"))
          .withVisible(angled),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")),
      choiceInput(QStringLiteral("corners"), QObject::tr("Corners"),
                  {{QStringLiteral("mitre"), QStringLiteral("Miter")}, {QStringLiteral("round"), QStringLiteral("Round")}},
                  QStringLiteral("mitre"))
          .withTooltip(QObject::tr("How the strips meet at the chain's corners: mitered or rounded")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("ruled_surface")}};
    const QString body = addSheetEdges(definition, state, result);
    if (body.isEmpty()) {
      return result;
    }
    const Selection& face = state.items(QStringLiteral("face"));
    if (!face.isEmpty()) {
      if (face.first().owner != body) {
        return Built::failure(QObject::tr("The face beside must be of the edges' body."), QStringLiteral("face"));
      }
      definition.insert(QStringLiteral("face"), face.first().name);
    }
    definition.insert(QStringLiteral("distance"), state.expression(QStringLiteral("distance")));
    const QString mode = state.choice(QStringLiteral("mode"));
    if (mode != QStringLiteral("normal")) {
      definition.insert(QStringLiteral("mode"), mode);
    }
    if (mode == QStringLiteral("angle")) {
      definition.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
    }
    if (state.checked(QStringLiteral("flip"))) {
      definition.insert(QStringLiteral("flip"), true);
    }
    if (state.choice(QStringLiteral("corners")) == QStringLiteral("round")) {
      definition.insert(QStringLiteral("corners"), QStringLiteral("round"));
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadSheetEdges(feature, state, context);
    if (feature.contains(QStringLiteral("face"))) {
      state.setItems(QStringLiteral("face"),
                     facesOf(str(feature, "body"), QJsonArray{feature.value(QStringLiteral("face"))}, context));
    }
    loadValue(state, QStringLiteral("distance"), feature.value(QStringLiteral("distance")), feature, context);
    const QString mode = str(feature, "mode");
    state.setChoice(QStringLiteral("mode"), mode.isEmpty() ? QStringLiteral("normal") : mode);
    loadValue(state, QStringLiteral("angle"), feature.value(QStringLiteral("angle")), feature, context);
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    const QString corners = str(feature, "corners");
    state.setChoice(QStringLiteral("corners"), corners.isEmpty() ? QStringLiteral("mitre") : corners);
  };
  // A fixed direction has no input.
  def.canEdit = [](const QJsonObject& feature) {
    return !feature.contains(QStringLiteral("direction")) && sheetEdgesEditable(feature);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added ruled surface off %1 edges and the open edges of %2 faces")
        .arg(state.items(QStringLiteral("edges")).size())
        .arg(state.items(QStringLiteral("open_faces")).size());
  };
  return def;
}

// Extend's Extent (mitcad#3666): a signed Distance, or To Object, the
// model's `to`: sketch curves of one sketch, or one edge, face, body or
// plane.
const QString kExtendToObject = QStringLiteral("to_object");

bool extendsToObject(const CommandState& state) {
  return state.choice(QStringLiteral("extent")) == kExtendToObject;
}

QJsonValue extendTargetOf(const Selection& items, Built& error, const CommandContext& context) {
  const QString input = QStringLiteral("to");
  if (items.first().kind == SelectKind::SketchCurve) {
    const QString sketch = oneSketch(items, error, input, context);
    for (const SelectionItem& item : items) {
      if (item.kind != SelectKind::SketchCurve) {
        error = Built::failure(QObject::tr("Select sketch curves, or one edge, face, body or plane."), input);
      }
    }
    return QJsonObject{{QStringLiteral("sketch"), sketch},
                       {QStringLiteral("curves"), names(items, SelectKind::SketchCurve)}};
  }
  if (items.size() != 1) {
    error = Built::failure(QObject::tr("Select one edge, face, body or plane, or sketch curves of one sketch."),
                           input);
    return QJsonValue();
  }
  return items.first().reference();
}

CommandDef extendSurfaceCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.extend", QObject::tr("Extend"), "surface-extend",
                                  QObject::tr("Extends a surface body past its open edges"));
  def.featureType = QStringLiteral("extend_surface");
  def.surfaceBodiesOnly = true; // the view's context menu (mitcad#494)
  def.keywords << QStringLiteral("extend surface") << QStringLiteral("lengthen") << QStringLiteral("shorten")
               << QStringLiteral("extend to");
  def.inputs = sheetEdgeInputs();
  def.inputs += {
      choiceInput(QStringLiteral("extent"), QObject::tr("Extent"),
                  {{QStringLiteral("distance"), QStringLiteral("Distance")},
                   {kExtendToObject, QStringLiteral("To Object")}},
                  QStringLiteral("distance"))
          .withTooltip(QObject::tr("A distance past the edges, or up to a curve, edge, face, body or plane")),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along the surface past the edges; a negative distance cuts a strip off"))
          .withDefaultDistance() // mitcad#3245
          .withVisible([](const CommandState& s) { return !extendsToObject(s); }),
      selectionInput(QStringLiteral("to"), QObject::tr("Object"),
                     SelectKind::SketchCurve | SelectKind::Edge | SelectKind::Face | SelectKind::Body |
                         SelectKind::Plane,
                     1, 0)
          .withoutMeshes()
          .withTooltip(QObject::tr("Sketch curves, an edge, a face, a body or a plane the surface runs up to"))
          .withVisible(extendsToObject),
      choiceInput(QStringLiteral("mode"), QObject::tr("Extension"),
                  {{QStringLiteral("natural"), QStringLiteral("Natural")},
                   {QStringLiteral("tangent"), QStringLiteral("Tangent")},
                   {QStringLiteral("curvature"), QStringLiteral("Curvature")}},
                  QStringLiteral("natural"))
          .withTooltip(QObject::tr("The surface continued, or leaving the edge tangent to it or also with "
                                   "its curvature")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("extend_surface")}};
    if (addSheetEdges(definition, state, result).isEmpty()) {
      return result;
    }
    if (extendsToObject(state)) {
      const Selection& to = state.items(QStringLiteral("to"));
      if (to.isEmpty()) {
        return Built::failure(QObject::tr("Select the object to extend up to."), QStringLiteral("to"));
      }
      Built error;
      const QJsonValue target = extendTargetOf(to, error, model);
      if (!error.error.isEmpty()) {
        return error;
      }
      definition.insert(QStringLiteral("to"), target);
    } else if (distanceIsZero(state)) {
      return askDistance(false); // as a new Extend starts (mitcad#8109)
    } else {
      definition.insert(QStringLiteral("distance"), state.expression(QStringLiteral("distance")));
    }
    if (state.choice(QStringLiteral("mode")) != QStringLiteral("natural")) {
      definition.insert(QStringLiteral("mode"), state.choice(QStringLiteral("mode")));
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadSheetEdges(feature, state, context);
    if (feature.contains(QStringLiteral("to"))) {
      state.setChoice(QStringLiteral("extent"), kExtendToObject);
      if (const auto items = toolItems(feature.value(QStringLiteral("to")), context)) {
        state.setItems(QStringLiteral("to"), *items);
      }
    } else {
      state.setChoice(QStringLiteral("extent"), QStringLiteral("distance"));
      loadValue(state, QStringLiteral("distance"), feature.value(QStringLiteral("distance")), feature, context);
    }
    const QString mode = str(feature, "mode");
    state.setChoice(QStringLiteral("mode"), mode.isEmpty() ? QStringLiteral("natural") : mode);
  };
  // An object that no longer resolves loads empty, to be picked again.
  def.canEdit = [](const QJsonObject& feature) { return sheetEdgesEditable(feature); };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added extend of %1 edges and the open edges of %2 faces")
        .arg(state.items(QStringLiteral("edges")).size())
        .arg(state.items(QStringLiteral("open_faces")).size());
  };
  return def;
}

// --- Trim, Untrim, Unstitch and Reverse Normal

// The state's record of a loaded trim's keep points with the surface body
// they are on, used while no new pieces are clicked.
const QString kKept = QStringLiteral("kept_points");
// Trim's Keep, as Split Body's (mitcad#8120): All Pieces or Selected.
const QString kTrimPieces = QStringLiteral("pieces");

bool trimKeepsSelected(const CommandState& state) { return state.choice(kTrimPieces) != QStringLiteral("all"); }

// A loaded trim's keep points while its surface is still the one picked.
QJsonArray savedKeepPoints(const CommandState& state) {
  const QJsonObject kept = state.object(kKept);
  const Selection& body = state.items(QStringLiteral("body"));
  if (body.isEmpty() || kept.value(QStringLiteral("body")).toString() != body.first().owner) {
    return QJsonArray();
  }
  return kept.value(QStringLiteral("points")).toArray();
}

CommandDef trimSurfaceCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.trim", QObject::tr("Trim"), "surface-trim",
                                  QObject::tr("Cuts a surface body and keeps every piece or the pieces clicked"));
  def.featureType = QStringLiteral("trim_surface");
  def.surfaceBodiesOnly = true; // the view's context menu (mitcad#494)
  def.extendedToolPreview = true; // the trimming tool as it is extended (mitcad#712)
  def.keywords << QStringLiteral("trim surface") << QStringLiteral("cut");
  def.inputs = {
      selectionInput(QStringLiteral("body"), QObject::tr("Surface"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("A surface body; a solid is cut by Split Body"))
          .withoutMeshes(),
      toolInput(QObject::tr("Trimming Tool"), true), // a curve feature's curve too (mitcad#5358)
      checkInput(QStringLiteral("extend"), QObject::tr("Extend Trimming Tool"), true)
          .withTooltip(QObject::tr("Extends a face, sketch curves or a curve on the surface so that they cut across it")),
      toolOffsetInput(),
  };
  def.inputs += directionInputs();
  def.inputs += {
      choiceInput(kTrimPieces, QObject::tr("Keep"),
                  {{QStringLiteral("all"), QStringLiteral("All Pieces")},
                   {QStringLiteral("selected"), QStringLiteral("Selected")}},
                  QStringLiteral("selected"))
          .withTooltip(QObject::tr("Every piece the tool cuts, or only the pieces clicked in the view")),
      selectionInput(QStringLiteral("keep"), QObject::tr("Pieces to Keep"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Click the surface on each piece to keep"))
          .withoutMeshes()
          .withVisible(trimKeepsSelected)
          .withActiveWhenShown()
          .withActiveAfterPreselection(), // after a surface and tool selected before (mitcad#3168)
  };
  // Not "None (all)": an empty row keeps the edited trim's saved picks, or
  // still asks for one (mitcad#8120).
  def.inputs.last().emptyShows = [](const CommandState& state) {
    const qsizetype saved = savedKeepPoints(state).size();
    return std::make_pair(saved == 0   ? QObject::tr("No pieces yet")
                          : saved == 1 ? QObject::tr("1 saved pick")
                                       : QObject::tr("%1 saved picks").arg(saved),
                          QColor());
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const Selection& body = state.items(QStringLiteral("body"));
    if (body.isEmpty()) {
      return Built::failure(QObject::tr("Select a surface body."), QStringLiteral("body"));
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("trim_surface")},
                           {QStringLiteral("body"), body.first().owner}};
    if (!addTool(definition, state, result, model)) {
      return result;
    }
    if (!trimKeepsSelected(state)) {
      definition.insert(QStringLiteral("keep_all"), true);
      return Built::of(definition);
    }
    QJsonArray keep;
    for (const SelectionItem& item : state.items(QStringLiteral("keep"))) {
      if (item.owner != body.first().owner || !item.at) {
        return Built::failure(QObject::tr("Click the surface itself on the pieces to keep."), QStringLiteral("keep"));
      }
      keep.append(QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
    }
    if (keep.isEmpty()) {
      keep = savedKeepPoints(state);
    }
    if (keep.isEmpty()) {
      return Built::asking(QObject::tr("Click the surface on the pieces to keep."), QStringLiteral("keep"));
    }
    definition.insert(QStringLiteral("keep"), keep);
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("body"), bodiesOf(QJsonArray{feature.value(QStringLiteral("body"))}));
    loadTool(feature, state, context);
    state.setChoice(kTrimPieces, feature.value(QStringLiteral("keep_all")).toBool() ? QStringLiteral("all")
                                                                                    : QStringLiteral("selected"));
    state.setObject(kKept, {{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                            {QStringLiteral("points"), feature.value(QStringLiteral("keep"))}});
  };
  def.canEdit = [&context](const QJsonObject& feature) { return toolEditable(feature, context); };
  def.describe = [](const CommandState& state, const CommandContext&) {
    if (!trimKeepsSelected(state)) {
      return QStringLiteral("Added trim keeping all pieces");
    }
    const qsizetype clicked = state.items(QStringLiteral("keep")).size();
    return QStringLiteral("Added trim keeping %1 pieces").arg(clicked > 0 ? clicked : savedKeepPoints(state).size());
  };
  return def;
}

CommandDef untrimSurfaceCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.untrim", QObject::tr("Untrim"), "surface-untrim",
                                  QObject::tr("Restores a face towards its surface: holes closed, outline put back"));
  def.featureType = QStringLiteral("untrim_surface");
  def.surfaceBodiesOnly = true; // the view's context menu (mitcad#494)
  def.keywords << QStringLiteral("untrim surface") << QStringLiteral("fill holes");
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The face to restore towards its underlying surface"))
          .withoutMeshes(),
      checkInput(QStringLiteral("holes"), QObject::tr("Close Holes"), true)
          .withTooltip(QObject::tr("Takes the face's holes away")),
      checkInput(QStringLiteral("outer"), QObject::tr("Outer Boundary"), false)
          .withTooltip(QObject::tr("Puts the outer boundary back at the surface's own bounds")),
      checkInput(QStringLiteral("in_place"), QObject::tr("In Place"), false)
          .withTooltip(QObject::tr("Changes the face of a surface body where it is, instead of a new surface")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    const Selection& face = state.items(QStringLiteral("face"));
    if (face.isEmpty()) {
      return Built::failure(QObject::tr("Select a face."), QStringLiteral("face"));
    }
    const bool holes = state.checked(QStringLiteral("holes"));
    const bool outer = state.checked(QStringLiteral("outer"));
    if (!holes && !outer) {
      return Built::failure(QObject::tr("Close the holes, put the outer boundary back, or both."),
                            QStringLiteral("holes"));
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("untrim_surface")},
                           {QStringLiteral("body"), face.first().owner},
                           {QStringLiteral("face"), face.first().name}};
    if (!holes) {
      definition.insert(QStringLiteral("holes"), false);
    }
    if (outer) {
      definition.insert(QStringLiteral("outer"), true);
    }
    if (state.checked(QStringLiteral("in_place"))) {
      definition.insert(QStringLiteral("in_place"), true);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("face"),
                   facesOf(str(feature, "body"), QJsonArray{feature.value(QStringLiteral("face"))}, context));
    state.setChecked(QStringLiteral("holes"), feature.value(QStringLiteral("holes")).toBool(true));
    state.setChecked(QStringLiteral("outer"), feature.value(QStringLiteral("outer")).toBool());
    state.setChecked(QStringLiteral("in_place"), feature.value(QStringLiteral("in_place")).toBool());
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added untrim (holes %1, outer %2)")
        .arg(state.checked(QStringLiteral("holes")) ? QStringLiteral("closed") : QStringLiteral("kept"))
        .arg(state.checked(QStringLiteral("outer")) ? QStringLiteral("restored") : QStringLiteral("kept"));
  };
  return def;
}

// Unstitch and Reverse Normal: faces of one body, or a body (every face).
CommandDef bodyFacesCommand(const char* id, const QString& name, const char* icon, const QString& tooltip,
                            const QString& type, const CommandContext& context) {
  CommandDef def = surfaceCommand(id, name, icon, tooltip);
  def.featureType = type;
  def.surfaceBodiesOnly = true; // the view's context menu (mitcad#494)
  def.inputs = {
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces/Body"), SelectKind::Face | SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("Faces of one body, or a body for all of its faces"))
          .withoutMeshes(),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [type](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& items = state.items(QStringLiteral("faces"));
    const QString body = oneBody(items, result, QStringLiteral("faces"));
    if (body.isEmpty()) {
      return result.error.isEmpty() ? Built::failure(QObject::tr("Select faces or a body."), QStringLiteral("faces"))
                                    : result;
    }
    QJsonObject definition{{QStringLiteral("type"), type}, {QStringLiteral("body"), body}};
    const QJsonArray faces = names(items, SelectKind::Face);
    if (!faces.isEmpty()) {
      definition.insert(QStringLiteral("faces"), faces);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QJsonArray faces = feature.value(QStringLiteral("faces")).toArray();
    state.setItems(QStringLiteral("faces"), faces.isEmpty()
                                                ? bodiesOf(QJsonArray{feature.value(QStringLiteral("body"))})
                                                : facesOf(str(feature, "body"), faces, context));
  };
  def.describe = [name](const CommandState& state, const CommandContext&) {
    const Selection& items = state.items(QStringLiteral("faces"));
    const qsizetype faces = names(items, SelectKind::Face).size();
    return faces > 0 ? QStringLiteral("Added %1 of %2 faces").arg(name.toLower()).arg(faces)
                     : QStringLiteral("Added %1 of a body").arg(name.toLower());
  };
  return def;
}

CommandDef unstitchCommand(const CommandContext& context) {
  CommandDef def = bodyFacesCommand("surface.unstitch", QObject::tr("Unstitch"), "unstitch",
                                    QObject::tr("Takes faces out of a body as surface bodies of their own"),
                                    QStringLiteral("unstitch"), context);
  def.keywords << QStringLiteral("explode") << QStringLiteral("separate faces");
  return def;
}

CommandDef reverseNormalCommand(const CommandContext& context) {
  CommandDef def = bodyFacesCommand("surface.reverse_normal", QObject::tr("Reverse Normal"), "reverse-normal",
                                    QObject::tr("Turns a surface body's faces over"),
                                    QStringLiteral("reverse_normal"), context);
  def.keywords << QStringLiteral("flip normal") << QStringLiteral("orientation");
  return def;
}

// --- Blend Surface, Boundary Surface, Match Surface and Fair Surface

const QString kG1 = QStringLiteral("g1");
const QString kG2 = QStringLiteral("g2");

// "<prefix>_<name>".
QString key(const QString& prefix, const char* name) { return prefix + QLatin1Char('_') + QLatin1String(name); }

// A face beside a chain into `def`; false (with the error) when it is not
// of the chain's body.
bool addFaceBeside(QJsonObject& def, const CommandState& state, const QString& input, const QString& body,
                   Built& result, const char* field = "face") {
  const Selection& face = state.items(input);
  if (face.isEmpty()) {
    return true;
  }
  if (face.first().owner != body) {
    result = Built::failure(QObject::tr("The face beside must be of the edges' body."), input);
    return false;
  }
  def.insert(QLatin1String(field), face.first().name);
  return true;
}

void loadFaceBeside(const QJsonObject& def, CommandState& state, const QString& input, const QString& body,
                    const CommandContext& context, const char* field = "face") {
  if (def.contains(QLatin1String(field))) {
    state.setItems(input, facesOf(body, QJsonArray{def.value(QLatin1String(field))}, context));
  }
}

// One end of a blend: its edges, open edges, face beside, continuity and
// bulge, the inputs "<prefix>_...".
QVector<InputDef> blendSideInputs(const QString& prefix, const QString& which) {
  return {
      selectionInput(key(prefix, "edges"), QObject::tr("%1 Edges").arg(which), SelectKind::Edge, 0, 0)
          .withTooltip(QObject::tr("Edges of one body that join into a chain"))
          .withoutMeshes()
          .withOpenings(kWholeOpening),
      selectionInput(key(prefix, "open_faces"), QObject::tr("%1 Open Edges Of").arg(which), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Faces of a surface body: their open edges are taken"))
          .withoutMeshes(),
      selectionInput(key(prefix, "face"), QObject::tr("%1 Face Beside").arg(which), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("For edges between two faces: the face the blend continues"))
          .withoutMeshes(),
      choiceInput(key(prefix, "continuity"), QObject::tr("%1 Continuity").arg(which), kContinuity, kG1)
          .withTooltip(QObject::tr("How the blend meets the faces at these edges")),
      valueInput(key(prefix, "bulge"), QObject::tr("%1 Bulge").arg(which), ValueKind::Unitless, QStringLiteral("0"))
          .withTooltip(QObject::tr("How full the blend leaves: 0 plain, more fuller, down to -0.9 flatter")),
  };
}

bool addBlendSide(QJsonObject& def, const CommandState& state, const QString& prefix, Built& result) {
  if (!blendSideOfOneBody(state, prefix, result)) {
    return false;
  }
  QJsonObject side;
  const QString body = addEdgesOf(side, state, result, key(prefix, "edges"), key(prefix, "open_faces"));
  if (body.isEmpty() || !addFaceBeside(side, state, key(prefix, "face"), body, result)) {
    return false;
  }
  const QString continuity = state.choice(key(prefix, "continuity"));
  if (continuity != kG1) {
    side.insert(QStringLiteral("continuity"), continuity);
  }
  const double bulge = state.value(key(prefix, "bulge"));
  if (!std::isfinite(bulge) || bulge < -0.9) {
    result = Built::failure(QObject::tr("The bulge must be -0.9 or more."), key(prefix, "bulge"));
    return false;
  }
  if (bulge != 0.0) {
    side.insert(QStringLiteral("bulge"), bulge);
  }
  def.insert(prefix, side);
  return true;
}

void loadBlendSide(const QJsonObject& feature, CommandState& state, const QString& prefix,
                   const CommandContext& context) {
  const QJsonObject side = feature.value(prefix).toObject();
  loadEdgesOf(side, state, context, key(prefix, "edges"), key(prefix, "open_faces"));
  loadFaceBeside(side, state, key(prefix, "face"), str(side, "body"), context);
  const QString continuity = str(side, "continuity");
  state.setChoice(key(prefix, "continuity"), continuity.isEmpty() ? kG1 : continuity);
  state.setText(key(prefix, "bulge"), number(side.value(QStringLiteral("bulge")).toDouble(0.0)));
}

CommandDef blendSurfaceCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.blend", QObject::tr("Blend Surface"), "blend-surface",
                                  QObject::tr("A surface bridging two chains of edges, tangent or curved as the "
                                              "faces it leaves"));
  def.featureType = QStringLiteral("blend_surface");
  def.keywords << QStringLiteral("bridge") << QStringLiteral("blend");
  def.inputs = blendSideInputs(QStringLiteral("from"), QObject::tr("First"));
  // Reverse Edge Pairing (mitcad#3464, GitHub mitcad/Mitcad#1165) right
  // below First Edges: two open chains meet at their other corners, for a
  // bridge the nearer corners would twist.
  def.inputs.insert(1, flipInput(QStringLiteral("reverse_pairing"), QObject::tr("Reverse Edge Pairing"))
                           .withTooltip(QObject::tr("Join the edges' other ends, to untwist the blend")));
  def.inputs += blendSideInputs(QStringLiteral("to"), QObject::tr("Second"));
  def.inputs += {
      // Both ends' (mitcad#1955); off at first (mitcad#4096, GitHub
      // mitcad/Mitcad#1389): a blend bridges the edges clicked, so that a
      // click on an open edge of a one-face surface takes that edge, not
      // the surface's whole rim.
      wholeOpeningInput(false),
      checkInput(QStringLiteral("stitch"), QObject::tr("Stitch"), false)
          .withTooltip(QObject::tr("Sews the blend onto both bodies, into the first")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  // Edges of two bodies selected before the command: a side each, in pick
  // order (mitcad#3822).
  def.preselected = [](const Selection&, CommandState& state, const CommandContext&) {
    splitBlendPreselection(state);
  };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("blend_surface")}};
    if (!addBlendSide(definition, state, QStringLiteral("from"), result) ||
        !addBlendSide(definition, state, QStringLiteral("to"), result)) {
      return result;
    }
    if (state.checked(QStringLiteral("stitch"))) {
      definition.insert(QStringLiteral("stitch"), true);
    }
    if (state.checked(QStringLiteral("reverse_pairing"))) {
      definition.insert(QStringLiteral("reverse_pairing"), true);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadBlendSide(feature, state, QStringLiteral("from"), context);
    loadBlendSide(feature, state, QStringLiteral("to"), context);
    // Whole Opening, off at first (mitcad#4096), on for a blend whose ends
    // pick whole openings and no single free edges.
    bool whole = false;
    bool single = false;
    for (const QString& side : {QStringLiteral("from"), QStringLiteral("to")}) {
      for (const QJsonValue& value : feature.value(side).toObject().value(QStringLiteral("openings")).toArray()) {
        const QJsonObject entry = value.toObject();
        if (pickedOpeningEntry(entry)) {
          (entry.value(QStringLiteral("at")).toArray().isEmpty() ? whole : single) = true;
        }
      }
    }
    state.setChecked(kWholeOpening, whole && !single);
    state.setChecked(QStringLiteral("stitch"), feature.value(QStringLiteral("stitch")).toBool());
    state.setChecked(QStringLiteral("reverse_pairing"), feature.value(QStringLiteral("reverse_pairing")).toBool());
  };
  def.canEdit = [](const QJsonObject& feature) {
    return sheetEdgesEditable(feature.value(QStringLiteral("from")).toObject()) &&
           sheetEdgesEditable(feature.value(QStringLiteral("to")).toObject());
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString added =
        QStringLiteral("Added blend surface (%1, %2)")
            .arg(state.choice(QStringLiteral("from_continuity")), state.choice(QStringLiteral("to_continuity")));
    return state.checked(QStringLiteral("reverse_pairing")) ? added + QStringLiteral(" with reversed edge pairing")
                                                            : added;
  };
  return def;
}

const QString kLoop = QStringLiteral("loop");
const QString kNetwork = QStringLiteral("network");

// Each sketch curve and each edge picked as a curve of its own, in pick
// order (a network's curves): a sketch curve `{"sketch", "curves": [c]}`,
// a named edge of a solid or a surface body `{"body", "edges": [e]}`, an
// open edge of a surface body `{"body", "openings": [{"opening", "at":
// [p]}]}` (mitcad#3534, GitHub #1192: the model's BoundaryCurveRef), the
// curve of a Blend Curve or another curve feature `{"feature"}` as a path
// names it (mitcad#3909, GitHub #1346; isFeatureCurve).
QJsonArray singleCurves(const Selection& items) {
  QJsonArray curves;
  for (const SelectionItem& item : items) {
    if (isFeatureCurve(item)) {
      curves.append(QJsonObject{{QStringLiteral("feature"), item.owner}});
    } else if (item.kind == SelectKind::SketchCurve) {
      curves.append(QJsonObject{{QStringLiteral("sketch"), item.owner},
                                {QStringLiteral("curves"), QJsonArray{item.name}}});
    } else if (item.kind == SelectKind::Edge && isFreeEdge(item)) {
      curves.append(QJsonObject{{QStringLiteral("body"), item.owner},
                                {QStringLiteral("openings"), openingEntries(Selection{item})}});
    } else if (item.kind == SelectKind::Edge && !isOpeningEdge(item)) {
      curves.append(
          QJsonObject{{QStringLiteral("body"), item.owner}, {QStringLiteral("edges"), QJsonArray{item.name}}});
    }
  }
  return curves;
}

// The picks of single-curve entries as singleCurves writes them, in their
// order; none when an entry is other (a chain, several curves or edges, a
// whole opening, a point, a face beside the edges).
std::optional<Selection> singleCurveItems(const QJsonArray& entries, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& entry : entries) {
    const QJsonObject o = entry.toObject();
    if (o.contains(QStringLiteral("feature"))) {
      // A curve feature's curve alone (mitcad#3909), as pathItems reads it.
      if (o.size() != 1) {
        return std::nullopt;
      }
      const auto found = pathItems(o, context);
      if (!found || found->size() != 1) {
        return std::nullopt;
      }
      items += *found;
      continue;
    }
    if (o.contains(QStringLiteral("body"))) {
      // A body's edge, named or open (mitcad#3534).
      const QJsonArray edges = o.value(QStringLiteral("edges")).toArray();
      const QJsonArray openings = o.value(QStringLiteral("openings")).toArray();
      if (o.contains(QStringLiteral("sketch")) || o.contains(QStringLiteral("point")) ||
          o.contains(QStringLiteral("face")) || o.contains(QStringLiteral("continuity")) ||
          edges.size() + openings.size() != 1) {
        return std::nullopt;
      }
      if (edges.size() == 1) {
        const auto found =
            pathItems(QJsonObject{{QStringLiteral("body"), o.value(QStringLiteral("body"))},
                                  {QStringLiteral("edges"), edges}},
                      context);
        if (!found || found->size() != 1) {
          return std::nullopt;
        }
        items += *found;
        continue;
      }
      const QJsonObject opening = openings.first().toObject();
      if (!pickedOpeningEntry(opening) || opening.value(QStringLiteral("at")).toArray().size() != 1) {
        return std::nullopt;
      }
      const Selection found = openingEntryItems(str(o, "body"), opening);
      if (found.size() != 1) {
        return std::nullopt;
      }
      items += found;
      continue;
    }
    const QJsonArray curves = o.value(QStringLiteral("curves")).toArray();
    if (!o.contains(QStringLiteral("sketch")) || curves.size() != 1 || o.value(QStringLiteral("chain")).toBool()) {
      return std::nullopt;
    }
    const auto found = pathItems(o, context);
    if (!found || found->size() != 1) {
      return std::nullopt;
    }
    items += *found;
  }
  return items;
}

// The sketches of the sketch curves, in the order their first curves were
// picked (mitcad#2198: a loop may run through several sketches).
QStringList curveSketches(const Selection& items) {
  QStringList sketches;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::SketchCurve && !sketches.contains(item.owner)) {
      sketches << item.owner;
    }
  }
  return sketches;
}

// The sketch curves of one sketch among the items.
Selection curvesOf(const Selection& items, const QString& sketch) {
  Selection own;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::SketchCurve && item.owner == sketch) {
      own.append(item);
    }
  }
  return own;
}

// The curve features whose curves are among the items (a Blend Curve's and
// the other curve features' picked in the view, the Browser or the
// timeline, isFeatureCurve), in pick order, each once: Fill a Loop's
// boundary curves and guides of curve features (mitcad#4714, GitHub #1623),
// each written `{"feature"}`, taken whole at G0.
QStringList curveFeatures(const Selection& items) {
  QStringList features;
  for (const SelectionItem& item : items) {
    if (isFeatureCurve(item) && !features.contains(item.owner)) {
      features << item.owner;
    }
  }
  return features;
}

// Fill a Loop's entries of curve features as Edit Feature reloads them: each
// `{"feature"}` alone, of a feature not listed before (`seen`, filled in),
// whose curve the panel can pick (pathItems). False for any other entry.
bool curveFeatureEntryEditable(const QJsonObject& entry, QStringList& seen, const CommandContext& context) {
  const QString feature = str(entry, "feature");
  if (entry.size() != 1 || feature.isEmpty() || seen.contains(feature)) {
    return false;
  }
  const auto found = pathItems(entry, context);
  if (!found || found->size() != 1) {
    return false;
  }
  seen << feature;
  return true;
}

// Whether a planar sketch's curves are among the items: Tangent to Sketch
// Plane is for those (a 3D sketch has no one plane).
bool hasPlanarCurves(const Selection& items, const CommandContext& context) {
  const QStringList sketches = curveSketches(items);
  return std::any_of(sketches.begin(), sketches.end(),
                     [&context](const QString& sketch) { return !isSpatialSketch(sketch, context); });
}

// --- Fill a Loop over the edges of several bodies, a continuity of each
// chain's own (mitcad#4146, GitHub #1393)

// The Own Continuity list: rows of a chain (an edge or a face of its body)
// and the continuity it meets the surface with in place of Edge Continuity.
const QString kOwnContinuity = QStringLiteral("own_continuity");

// The bodies of picked edges and faces, in the order first picked.
QStringList loopBodies(const Selection& items) {
  QStringList bodies;
  for (const SelectionItem& item : items) {
    if (!item.owner.isEmpty() && !bodies.contains(item.owner)) {
      bodies << item.owner;
    }
  }
  return bodies;
}

// Shown with Type `loop` while edges or faces are picked (mitcad#2198).
std::function<bool(const CommandState&)> picksEdges(const std::function<bool(const CommandState&)>& loop) {
  return [loop](const CommandState& state) {
    const CommandState all = state.whole();
    return loop(all) && (!all.items(QStringLiteral("edges")).isEmpty() ||
                         !all.items(QStringLiteral("open_faces")).isEmpty());
  };
}

QString continuityOf(const QJsonObject& entry) {
  const QString continuity = str(entry, "continuity");
  return continuity.isEmpty() ? QStringLiteral("g0") : continuity;
}

// The loop's chains of edges into `boundary`: one entry for each body's
// picks in Boundary Edges and Open Edges Of (its named edges, whole
// openings and single free edges picked by a free edge, and one entry of
// the openings of its faces), in the order the bodies were first picked,
// each with its Own Continuity row's continuity, else Edge Continuity.
// False (with the error in `result`) when a row's pick is of none of those
// bodies or two rows are of one.
bool addEdgeChains(QJsonArray& boundary, const CommandState& state, Built& result) {
  const Selection& edges = state.items(QStringLiteral("edges"));
  const Selection& faces = state.items(QStringLiteral("open_faces"));
  Selection all = edges;
  all += faces;
  const QStringList bodies = loopBodies(all);
  QHash<QString, QString> own;
  for (int i = 0; i < state.rows(kOwnContinuity); ++i) {
    const CommandState row = state.row(kOwnContinuity, i);
    const Selection& pick = row.items(QStringLiteral("chain"));
    if (pick.isEmpty()) {
      continue; // a row added but not picked yet changes nothing
    }
    const QString body = pick.first().owner;
    const QString input = CommandState::rowKey(kOwnContinuity, i, QStringLiteral("chain"));
    if (!bodies.contains(body)) {
      result = Built::failure(QObject::tr("Pick an edge or a face of one of the loop's chains in each Own "
                                          "Continuity row."),
                              input);
      return false;
    }
    if (own.contains(body)) {
      result = Built::failure(QObject::tr("Give each chain its own continuity in one row only."), input);
      return false;
    }
    own.insert(body, row.choice(QStringLiteral("continuity")));
  }
  for (const QString& body : bodies) {
    Selection named;
    Selection openings;
    for (const SelectionItem& item : edges) {
      if (item.owner == body) {
        (isOpeningEdge(item) ? openings : named).append(item);
      }
    }
    Selection bodyFaces;
    for (const SelectionItem& item : faces) {
      if (item.owner == body) {
        bodyFaces.append(item);
      }
    }
    QJsonObject entry{{QStringLiteral("body"), body}};
    QJsonArray entries;
    const QJsonArray faceNames = names(bodyFaces, SelectKind::Face);
    if (!faceNames.isEmpty()) {
      entries.append(QJsonObject{{QStringLiteral("faces"), faceNames}});
    }
    // Whole openings, and single free edges by their points (mitcad#1955).
    for (const QJsonValue& opening : openingEntries(openings)) {
      entries.append(opening);
    }
    const QJsonArray edgeNames = names(named, SelectKind::Edge);
    if (!edgeNames.isEmpty()) {
      entry.insert(QStringLiteral("edges"), edgeNames);
    }
    if (!entries.isEmpty()) {
      entry.insert(QStringLiteral("openings"), entries);
    }
    const QString continuity = own.value(body, state.choice(QStringLiteral("continuity")));
    if (continuity != QStringLiteral("g0")) {
      entry.insert(QStringLiteral("continuity"), continuity);
    }
    boundary.append(entry);
  }
  return true;
}

// The chains of edges of a loaded loop into Boundary Edges and Open Edges
// Of; Edge Continuity the continuity most of them have (the first's of a
// tie), and an Own Continuity row, picked by the chain's first edge or
// face, for each chain of another.
void loadEdgeChains(const QVector<QJsonObject>& chains, CommandState& state, const CommandContext& context) {
  Selection edges;
  Selection faces;
  QVector<SelectionItem> firsts; // each chain's first pick
  bool whole = true;
  QStringList kinds;
  QHash<QString, int> counts;
  for (const QJsonObject& chain : chains) {
    CommandState scratch;
    loadEdgesOf(chain, scratch, context, QStringLiteral("edges"), QStringLiteral("open_faces"));
    const Selection& chainEdges = scratch.items(QStringLiteral("edges"));
    const Selection& chainFaces = scratch.items(QStringLiteral("open_faces"));
    edges += chainEdges;
    faces += chainFaces;
    firsts.append(!chainEdges.isEmpty()   ? chainEdges.first()
                  : !chainFaces.isEmpty() ? chainFaces.first()
                                          : SelectionItem());
    if (scratch.hasCheck(kWholeOpening) && !scratch.checked(kWholeOpening)) {
      whole = false;
    }
    const QString continuity = continuityOf(chain);
    if (!counts.contains(continuity)) {
      kinds << continuity;
    }
    counts[continuity] += 1;
  }
  QString common = kinds.value(0, QStringLiteral("g0"));
  for (const QString& continuity : kinds) {
    if (counts.value(continuity) > counts.value(common)) {
      common = continuity;
    }
  }
  state.setItems(QStringLiteral("edges"), edges);
  state.setItems(QStringLiteral("open_faces"), faces);
  if (!whole) {
    state.setChecked(kWholeOpening, false);
  }
  state.setChoice(QStringLiteral("continuity"), common);
  int rows = 0;
  for (int i = 0; i < static_cast<int>(chains.size()); ++i) {
    const QString continuity = continuityOf(chains.at(i));
    if (continuity == common || !firsts.at(i).isValid()) {
      continue;
    }
    state.setItems(CommandState::rowKey(kOwnContinuity, rows, QStringLiteral("chain")), Selection{firsts.at(i)});
    state.setChoice(CommandState::rowKey(kOwnContinuity, rows, QStringLiteral("continuity")), continuity);
    ++rows;
  }
  state.setRows(kOwnContinuity, rows);
}

// --- A network's outer curves meeting faces (mitcad#4571, GitHub #1516)

// Network's Own Continuity list: rows of a curve of Curves One Way or
// Crossing Curves (the first or the last of its list), the face it meets
// and the continuity it meets it with.
const QString kCurveContinuity = QStringLiteral("curve_continuity");

// What such a row's curve meets (mitcad#6981, GitHub #1961): the face along
// it (beside an edge), or a plane it lies in, which the surface leaves at
// right angles as the half of a symmetric part does.
const QString kAlongFace = QStringLiteral("face");
const QString kNormalToPlane = QStringLiteral("plane");
const Choices kMeets = {{kAlongFace, QStringLiteral("Along Face")},
                        {kNormalToPlane, QStringLiteral("Normal to Plane")}};

bool leavesPlane(const CommandState& row) { return row.choice(QStringLiteral("meets")) == kNormalToPlane; }

// The Plane field of a row whose curve the surface leaves a plane along.
InputDef normalPlaneInput() {
  return selectionInput(QStringLiteral("plane"), QObject::tr("Plane"), kPlaneKinds, 0, 1)
      .withTooltip(QObject::tr("The plane or planar face the curve lies in: the surface leaves it at right angles"))
      .withAccepts(isPlanar)
      .withoutMeshes();
}

// A network's entry without what an Own Continuity row gives it: its
// continuity, an edge's face beside it, a curve's face to meet or its plane
// to leave at right angles.
QJsonObject curveOnly(QJsonObject entry) {
  entry.remove(QStringLiteral("continuity"));
  entry.remove(QStringLiteral("to_face"));
  entry.remove(QStringLiteral("normal_to"));
  if (entry.contains(QStringLiteral("body"))) {
    entry.remove(QStringLiteral("face"));
  }
  return entry;
}

QJsonArray curvesOnly(const QJsonArray& entries) {
  QJsonArray curves;
  for (const QJsonValue& entry : entries) {
    curves.append(curveOnly(entry.toObject()));
  }
  return curves;
}

// Each Own Continuity row's curve, among Curves One Way (`u`) and Crossing
// Curves (`v`), given its continuity and its face: an edge the face beside
// it (`face`, of the edge's body; none for an edge of one face), sketch
// curves or a curve feature's curve the face they meet (`to_face`) or the
// plane the surface leaves at right angles along them (`normal_to`). The
// model refuses an inner curve in words. False (with the error in
// `result`) for a row's curve that is in neither list, a curve in two rows,
// a curve without the face or the plane it meets, or an edge with a plane.
bool addCurveContinuity(QJsonArray& u, QJsonArray& v, const CommandState& state, Built& result) {
  const Selection& ways = state.items(QStringLiteral("u"));
  const Selection& crossing = state.items(QStringLiteral("v"));
  QStringList given;
  for (int i = 0; i < state.rows(kCurveContinuity); ++i) {
    const CommandState row = state.row(kCurveContinuity, i);
    const Selection& pick = row.items(QStringLiteral("curve"));
    if (pick.isEmpty()) {
      continue; // a row added but not picked yet changes nothing
    }
    const QString curveInput = CommandState::rowKey(kCurveContinuity, i, QStringLiteral("curve"));
    const QString faceInput = CommandState::rowKey(kCurveContinuity, i, QStringLiteral("face"));
    const auto inWays = ways.indexOf(pick.first());
    const auto inCrossing = crossing.indexOf(pick.first());
    if (inWays < 0 && inCrossing < 0) {
      result = Built::failure(
          QObject::tr("Pick a curve of Curves One Way or Crossing Curves in each Own Continuity row."), curveInput);
      return false;
    }
    QJsonArray& list = inWays >= 0 ? u : v;
    const int index = static_cast<int>(inWays >= 0 ? inWays : inCrossing);
    const QString key = (inWays >= 0 ? QStringLiteral("u%1") : QStringLiteral("v%1")).arg(index);
    if (given.contains(key)) {
      result = Built::failure(QObject::tr("Give each curve its own continuity in one row only."), curveInput);
      return false;
    }
    given << key;
    const QString continuity = row.choice(QStringLiteral("continuity"));
    if (continuity == QStringLiteral("g0")) {
      continue; // through the curve only, as without a row
    }
    QJsonObject entry = list.at(index).toObject();
    entry.insert(QStringLiteral("continuity"), continuity);
    if (leavesPlane(row)) {
      if (entry.contains(QStringLiteral("body"))) {
        result = Built::failure(QObject::tr("Pick a sketch curve or a curve feature to leave a plane at right "
                                            "angles. An edge meets the face beside it."),
                                curveInput);
        return false;
      }
      const Selection& plane = row.items(QStringLiteral("plane"));
      if (plane.isEmpty()) {
        result = Built::failure(QObject::tr("Pick the plane that the surface leaves at right angles."),
                                CommandState::rowKey(kCurveContinuity, i, QStringLiteral("plane")));
        return false;
      }
      entry.insert(QStringLiteral("normal_to"), plane.first().reference());
      list.replace(index, entry);
      continue;
    }
    const Selection& face = row.items(QStringLiteral("face"));
    if (entry.contains(QStringLiteral("body"))) {
      // An edge: the face beside it, needed where it lies between two.
      if (!face.isEmpty()) {
        if (face.first().owner != str(entry, "body")) {
          result = Built::failure(QObject::tr("Pick a face beside the edge, of the edge's body."), faceInput);
          return false;
        }
        entry.insert(QStringLiteral("face"), face.first().name);
      }
    } else if (face.isEmpty()) {
      result = Built::failure(QObject::tr("Pick the face that the curve meets."), faceInput);
      return false;
    } else {
      entry.insert(QStringLiteral("to_face"), QJsonObject{{QStringLiteral("body"), face.first().owner},
                                                          {QStringLiteral("face"), face.first().name}});
    }
    list.replace(index, entry);
  }
  return true;
}

// The Own Continuity rows of a loaded network: one for each entry of `u`
// and `v` with a continuity, its curve the entry's pick (`items`, as
// singleCurveItems reads the entries), its face the edge's face beside it
// or the curve's face to meet, or its plane to leave at right angles.
void loadCurveContinuity(const QJsonArray& u, const QJsonArray& v, const Selection& ways, const Selection& crossing,
                         CommandState& state, const CommandContext& context) {
  int rows = 0;
  const auto add = [&](const QJsonArray& entries, const Selection& items) {
    for (int i = 0; i < entries.size() && i < items.size(); ++i) {
      const QJsonObject entry = entries.at(i).toObject();
      const QString continuity = continuityOf(entry);
      if (continuity == QStringLiteral("g0")) {
        continue;
      }
      state.setItems(CommandState::rowKey(kCurveContinuity, rows, QStringLiteral("curve")), Selection{items.at(i)});
      Selection face;
      if (entry.contains(QStringLiteral("face"))) {
        face = facesOf(str(entry, "body"), QJsonArray{entry.value(QStringLiteral("face"))}, context);
      } else if (entry.contains(QStringLiteral("to_face"))) {
        const QJsonObject toFace = entry.value(QStringLiteral("to_face")).toObject();
        face = facesOf(str(toFace, "body"), QJsonArray{toFace.value(QStringLiteral("face"))}, context);
      }
      if (!face.isEmpty()) {
        state.setItems(CommandState::rowKey(kCurveContinuity, rows, QStringLiteral("face")), face);
      }
      const bool square = entry.contains(QStringLiteral("normal_to"));
      if (square) {
        state.setItems(CommandState::rowKey(kCurveContinuity, rows, QStringLiteral("plane")),
                       Selection{itemOf(entry.value(QStringLiteral("normal_to")), context)});
      }
      state.setChoice(CommandState::rowKey(kCurveContinuity, rows, QStringLiteral("meets")),
                      square ? kNormalToPlane : kAlongFace);
      state.setChoice(CommandState::rowKey(kCurveContinuity, rows, QStringLiteral("continuity")), continuity);
      ++rows;
    }
  };
  add(u, ways);
  add(v, crossing);
  state.setRows(kCurveContinuity, rows);
}

// Whether the panel writes a network's entries as they are: a face only
// with a continuity, a face to meet or a plane to leave at right angles
// (one the Plane field shows) only on sketch curves or a curve feature's
// curve.
bool curveContinuityEditable(const QJsonArray& entries, const CommandContext& context) {
  for (const QJsonValue& value : entries) {
    const QJsonObject entry = value.toObject();
    const bool met = continuityOf(entry) != QStringLiteral("g0");
    const bool edge = entry.contains(QStringLiteral("body"));
    if (entry.contains(QStringLiteral("normal_to"))) {
      if (!met || edge || !isShowable(entry.value(QStringLiteral("normal_to")), context)) {
        return false;
      }
      continue;
    }
    if (!met && (entry.contains(QStringLiteral("to_face")) || (edge && entry.contains(QStringLiteral("face"))))) {
      return false;
    }
    if (met && !edge && !entry.contains(QStringLiteral("to_face"))) {
      return false;
    }
  }
  return true;
}

// --- A loop's sketch curves leaving a plane at right angles (mitcad#6981)

// Fill a Loop's Normal to Plane list: rows of a sketch's curve among
// Boundary Curves, the plane that sketch's curves of the loop lie in and
// the continuity. The loop has one entry of each sketch's curves, so a row
// is for them all.
const QString kNormalPlanes = QStringLiteral("normal_planes");

// Shown with Type `loop` while sketch curves are picked.
std::function<bool(const CommandState&)> picksSketchCurves(const std::function<bool(const CommandState&)>& loop) {
  return [loop](const CommandState& state) {
    const CommandState all = state.whole();
    return loop(all) && !curveSketches(all.items(QStringLiteral("curves"))).isEmpty();
  };
}

// The Normal to Plane rows into the loop's entries of sketch curves: the
// continuity and `normal_to`, in place of Tangent to Sketch Plane. False
// (with the error in `result`) for a row whose curve is of none of the
// loop's sketches, a sketch in two rows or a row without its plane.
bool addNormalPlanes(QJsonArray& boundary, const CommandState& state, Built& result) {
  QStringList given;
  for (int i = 0; i < state.rows(kNormalPlanes); ++i) {
    const CommandState row = state.row(kNormalPlanes, i);
    const Selection& pick = row.items(QStringLiteral("curve"));
    if (pick.isEmpty()) {
      continue; // a row added but not picked yet changes nothing
    }
    const QString sketch = pick.first().owner;
    const QString curveInput = CommandState::rowKey(kNormalPlanes, i, QStringLiteral("curve"));
    int index = -1;
    for (int k = 0; k < static_cast<int>(boundary.size()); ++k) {
      if (str(boundary.at(k).toObject(), "sketch") == sketch) {
        index = k;
        break;
      }
    }
    if (index < 0) {
      result = Built::failure(QObject::tr("Pick one of the Boundary Curves in each Normal to Plane row."), curveInput);
      return false;
    }
    if (given.contains(sketch)) {
      result = Built::failure(QObject::tr("Give the curves of each sketch their plane in one row only."), curveInput);
      return false;
    }
    given << sketch;
    const Selection& plane = row.items(QStringLiteral("plane"));
    if (plane.isEmpty()) {
      result = Built::failure(QObject::tr("Pick the plane that the surface leaves at right angles."),
                              CommandState::rowKey(kNormalPlanes, i, QStringLiteral("plane")));
      return false;
    }
    QJsonObject entry = boundary.at(index).toObject();
    entry.insert(QStringLiteral("continuity"), row.choice(QStringLiteral("continuity")));
    entry.insert(QStringLiteral("normal_to"), plane.first().reference());
    boundary.replace(index, entry);
  }
  return true;
}

// The Normal to Plane row of a loaded loop's entry: its first curve
// (`curves` the entry's picks), its plane and its continuity.
void loadNormalPlane(const QJsonObject& entry, const Selection& curves, CommandState& state,
                     const CommandContext& context) {
  if (curves.isEmpty()) {
    return;
  }
  const int row = state.rows(kNormalPlanes);
  state.setItems(CommandState::rowKey(kNormalPlanes, row, QStringLiteral("curve")), Selection{curves.first()});
  state.setItems(CommandState::rowKey(kNormalPlanes, row, QStringLiteral("plane")),
                 Selection{itemOf(entry.value(QStringLiteral("normal_to")), context)});
  state.setChoice(CommandState::rowKey(kNormalPlanes, row, QStringLiteral("continuity")), continuityOf(entry));
  state.setRows(kNormalPlanes, row + 1);
}

CommandDef boundarySurfaceCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.boundary", QObject::tr("Boundary Surface"), "boundary-surface",
                                  QObject::tr("A surface filling a loop of curves, or through a network of curves"));
  def.featureType = QStringLiteral("boundary_surface");
  def.keywords << QStringLiteral("network") << QStringLiteral("fill") << QStringLiteral("coons");
  const auto loop = choiceIs(QStringLiteral("mode"), kLoop);
  const auto network = choiceIs(QStringLiteral("mode"), kNetwork);
  def.inputs = {
      choiceInput(QStringLiteral("mode"), QObject::tr("Type"),
                  {{kLoop, QStringLiteral("Fill a Loop")}, {kNetwork, QStringLiteral("Network")}}, kLoop)
          .withTooltip(QObject::tr("Fill a Loop: a face inside a closed loop. Network: through curves and "
                                   "curves crossing them")),
      // The curves of Blend Curves and other curve features too, each whole
      // at G0 (mitcad#4714, GitHub #1623: curveFeatures, isPathItem).
      selectionInput(QStringLiteral("curves"), QObject::tr("Boundary Curves"),
                     SelectKind::SketchCurve | SelectKind::Feature, 0, 0)
          .withTooltip(QObject::tr("Sketch curves round the loop, 3D sketches too, or whole curve features such as "
                                   "blend curves"))
          .withAccepts(isPathItem)
          .withVisible(loop),
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("Also take the curves joined to the selected ones"))
          .withVisible(loop),
      // Only while a planar sketch's curves are picked (mitcad#2198).
      checkInput(QStringLiteral("tangent"), QObject::tr("Tangent to Sketch Plane"), false)
          .withTooltip(QObject::tr("The surface leaves the curves of planar sketches along their sketch's plane"))
          .withVisible([loop, planar = askedWhenIdle(context, [&context](const CommandState& state) {
                          return hasPlanarCurves(state.items(QStringLiteral("curves")), context);
                        })](const CommandState& state) { return loop(state) && planar(state); }),
      // The curves in a mirror plane, left at right angles (mitcad#6981).
      listInput(kNormalPlanes, QObject::tr("Normal to Plane"),
                {selectionInput(QStringLiteral("curve"), QObject::tr("Curve"), SelectKind::SketchCurve, 0, 1)
                     .withTooltip(QObject::tr("One of the Boundary Curves: the row is for all curves of its sketch "
                                              "in the loop")),
                 normalPlaneInput(),
                 choiceInput(QStringLiteral("continuity"), QObject::tr("Continuity"),
                             {kContinuity.at(1), kContinuity.at(2)}, kG1)
                     .withTooltip(QObject::tr("In a loop both leave the plane at right angles, which mirrors the "
                                              "curvature too"))},
                QObject::tr("Add Curve"), QObject::tr("Curve %1"), 0)
          .withTooltip(QObject::tr("Curves in a mirror plane: the surface leaves it squarely and joins its image "
                                   "smoothly"))
          .withVisible(picksSketchCurves(loop)),
      // Curves inside the loop the face runs through (mitcad#2526), the
      // curves of curve features too (mitcad#4714).
      selectionInput(QStringLiteral("guides"), QObject::tr("Guide Curves"),
                     SelectKind::SketchCurve | SelectKind::Feature, 0, 0)
          .withTooltip(QObject::tr("Sketch curves or curve features inside the loop that the surface runs "
                                   "through, not bounding it"))
          .withAccepts(isPathItem)
          .withVisible(loop),
      // Where a curve's end lies on another curve, that curve is cut there
      // and the loop keeps the portions between its joins (mitcad#3212);
      // where it could close more than one way, a click on each cut curve
      // keeps the portion clicked.
      selectionInput(QStringLiteral("portions"), QObject::tr("Portions to Keep"), SelectKind::SketchCurve, 0, 0)
          .withTooltip(QObject::tr("Where the loop could close more than one way, click each cut boundary "
                                   "curve on the portion to keep"))
          .withVisible(loop),
      // Of one body or several, solids too (mitcad#4146): each body's a
      // chain of the loop.
      selectionInput(QStringLiteral("edges"), QObject::tr("Boundary Edges"), SelectKind::Edge, 0, 0)
          .withTooltip(QObject::tr("Edges round the loop, of one body or several, open edges of surface bodies too"))
          .withoutMeshes()
          .withOpenings(kWholeOpening)
          .withVisible(loop),
      wholeOpeningInput().withVisible(loop),
      selectionInput(QStringLiteral("open_faces"), QObject::tr("Open Edges Of"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Faces of surface bodies: their open edges close the loop"))
          .withoutMeshes()
          .withVisible(loop),
      // How the surface meets the faces beside the edges: only while edges
      // are picked (mitcad#2198); sketch curves have Tangent to Sketch Plane.
      choiceInput(QStringLiteral("continuity"), QObject::tr("Edge Continuity"), kContinuity,
                  QStringLiteral("g0"))
          .withTooltip(QObject::tr("How the surface meets the faces beside the edges, unless Own Continuity "
                                   "gives a chain another"))
          .withVisible(picksEdges(loop)),
      // A chain's own continuity (mitcad#4146): a row for each chain that
      // meets the surface otherwise than Edge Continuity says.
      listInput(kOwnContinuity, QObject::tr("Own Continuity"),
                {selectionInput(QStringLiteral("chain"), QObject::tr("Chain"), SelectKind::Edge | SelectKind::Face,
                                0, 1)
                     .withTooltip(QObject::tr("An edge or a face of the body whose chain this row is for"))
                     .withoutMeshes()
                     .withFreeEdges()
                     // The pointer over the field draws the whole chain in
                     // the row's colour (mitcad#4636, GitHub #1520): every
                     // Boundary Edges and Open Edges Of pick of its body.
                     .withHoverPicks([](const CommandState& row) {
                       const CommandState all = row.whole();
                       Selection chains = all.items(QStringLiteral("edges"));
                       chains += all.items(QStringLiteral("open_faces"));
                       return chainPicks(row.items(QStringLiteral("chain")), chains);
                     }),
                 choiceInput(QStringLiteral("continuity"), QObject::tr("Continuity"), kContinuity, kG1)
                     .withTooltip(QObject::tr("How the surface meets the faces beside this chain"))},
                QObject::tr("Add Chain"), QObject::tr("Chain %1"), 0)
          .withTooltip(QObject::tr("Chains of edges that meet the surface otherwise than Edge Continuity says"))
          .withVisible(picksEdges(loop)),
      // Sketch curves and edges of bodies, open edges of surface bodies
      // too, each click one curve (mitcad#3534, GitHub #1192: singleCurves);
      // the curves of Blend Curves and other curve features as paths take
      // them (mitcad#3909, GitHub #1346: kPathKinds, isPathItem).
      selectionInput(QStringLiteral("u"), QObject::tr("Curves One Way"), kPathKinds, 0, 0)
          .withTooltip(QObject::tr("Two or more sketch curves, edges or curve features, the surface lofted "
                                   "through them in order"))
          .withAccepts(isPathItem)
          .withoutMeshes()
          .withFreeEdges()
          .withVisible(network),
      selectionInput(QStringLiteral("v"), QObject::tr("Crossing Curves"), kPathKinds, 0, 0)
          .withTooltip(QObject::tr("None, or two or more sketch curves, edges or curve features crossing every "
                                   "curve one way"))
          .withAccepts(isPathItem)
          .withoutMeshes()
          .withFreeEdges()
          .withVisible(network),
      // The outer curves meeting faces (mitcad#4571, GitHub #1516) or
      // leaving planes at right angles (mitcad#6981, GitHub #1961): a row
      // for each, with the face or the plane it meets and the continuity.
      listInput(kCurveContinuity, QObject::tr("Own Continuity"),
                {selectionInput(QStringLiteral("curve"), QObject::tr("Curve"), kPathKinds, 0, 1)
                     .withTooltip(QObject::tr("The first or the last of Curves One Way or of Crossing Curves"))
                     .withAccepts(isPathItem)
                     .withoutMeshes()
                     .withFreeEdges(),
                 choiceInput(QStringLiteral("meets"), QObject::tr("Meets"), kMeets, kAlongFace)
                     .withTooltip(QObject::tr("Along Face: smoothly on from a face. Normal to Plane: at right angles "
                                              "to a mirror plane")),
                 selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 0, 1)
                     .withTooltip(QObject::tr("The face the curve meets: beside an edge, or along a sketch curve or "
                                              "curve feature"))
                     .withoutMeshes()
                     .withVisible([](const CommandState& row) { return !leavesPlane(row); }),
                 normalPlaneInput().withVisible(leavesPlane),
                 choiceInput(QStringLiteral("continuity"), QObject::tr("Continuity"), kContinuity, kG1)
                     .withTooltip(QObject::tr("How the surface meets the face along this curve; G1 and G2 both leave a "
                                              "plane at right angles"))},
                QObject::tr("Add Curve"), QObject::tr("Curve %1"), 0)
          .withTooltip(QObject::tr("Outer curves that meet a face smoothly or a plane at right angles"))
          .withVisible(network),
  };
  // Any sketch, 3D sketches too (mitcad#2198), a body, or curve features
  // alone, which its curve network takes (mitcad#4332).
  def.enabled = [&context] { return hasSketches(context, true) || hasBodies(context) || hasFeatureCurves(context); };
  def.build = [](const CommandState& state, const CommandContext& context) {
    Built result;
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("boundary_surface")}};
    if (state.choice(QStringLiteral("mode")) == kNetwork) {
      QJsonArray u = singleCurves(state.items(QStringLiteral("u")));
      QJsonArray v = singleCurves(state.items(QStringLiteral("v")));
      if (u.size() < 2) {
        return Built::failure(QObject::tr("Select two curves or more one way."), QStringLiteral("u"));
      }
      if (v.size() == 1) {
        return Built::failure(QObject::tr("Select two crossing curves or more, or none."), QStringLiteral("v"));
      }
      // The outer curves' continuity and faces (mitcad#4571).
      if (!addCurveContinuity(u, v, state, result)) {
        return result;
      }
      definition.insert(QStringLiteral("u"), u);
      if (!v.isEmpty()) {
        definition.insert(QStringLiteral("v"), v);
      }
      return Built::of(definition);
    }
    // One entry for each sketch's curves (mitcad#2198), planar or 3D; the
    // model joins them end to end in the loop's order and refuses a loop
    // that does not close. Tangent to Sketch Plane for the planar ones.
    QJsonArray boundary;
    const Selection& curves = state.items(QStringLiteral("curves"));
    for (const QString& sketch : curveSketches(curves)) {
      QJsonObject entry{{QStringLiteral("sketch"), sketch},
                        {QStringLiteral("curves"), names(curvesOf(curves, sketch), SelectKind::SketchCurve)}};
      if (state.checked(QStringLiteral("chain"))) {
        entry.insert(QStringLiteral("chain"), true);
      }
      if (state.checked(QStringLiteral("tangent")) && !isSpatialSketch(sketch, context)) {
        entry.insert(QStringLiteral("continuity"), kG1);
      }
      // The portions to keep of this sketch's cut curves (mitcad#3212):
      // where each was clicked.
      QJsonArray kept;
      for (const SelectionItem& item : state.items(QStringLiteral("portions"))) {
        if (item.owner != sketch) {
          continue;
        }
        if (!item.at) {
          return Built::failure(QObject::tr("Click each cut curve on the portion to keep."),
                                QStringLiteral("portions"));
        }
        if (!state.checked(QStringLiteral("chain")) && !curves.contains(item)) {
          return Built::failure(QObject::tr("Click the portions to keep on the boundary curves."),
                                QStringLiteral("portions"));
        }
        kept.append(QJsonObject{{QStringLiteral("curve"), item.name},
                                {QStringLiteral("at"), QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]}}});
      }
      if (!kept.isEmpty()) {
        entry.insert(QStringLiteral("portions"), kept);
      }
      boundary.append(entry);
    }
    // The sketches' curves that leave a plane at right angles (mitcad#6981).
    if (!addNormalPlanes(boundary, state, result)) {
      return result;
    }
    // A portion of a sketch none of whose curves bound the loop.
    for (const SelectionItem& item : state.items(QStringLiteral("portions"))) {
      if (!curveSketches(curves).contains(item.owner)) {
        return Built::failure(QObject::tr("Click the portions to keep on the boundary curves."),
                              QStringLiteral("portions"));
      }
    }
    // The curves of curve features, each whole at G0 and once, in pick
    // order (mitcad#4714): the model joins them to the sketches' curves
    // and the chains of edges and refuses a loop that does not close.
    const QStringList boundaryFeatures = curveFeatures(curves);
    for (const QString& feature : boundaryFeatures) {
      boundary.append(QJsonObject{{QStringLiteral("feature"), feature}});
    }
    // Each body's edges: named, whole openings picked by a free edge
    // (mitcad#1927) and the open edges of faces, one chain of the loop
    // (several bodies, each with its own continuity, mitcad#4146).
    if (!addEdgeChains(boundary, state, result)) {
      return result;
    }
    if (boundary.isEmpty()) {
      return Built::failure(QObject::tr("Select the curves or open edges round the loop."), QStringLiteral("curves"));
    }
    definition.insert(QStringLiteral("boundary"), boundary);
    // The guide curves, one entry for each sketch's (mitcad#2526): each
    // curve a guide of its own, never chained.
    const Selection& guides = state.items(QStringLiteral("guides"));
    for (const SelectionItem& item : guides) {
      // A curve feature by its feature, wherever its curve was clicked.
      if (isFeatureCurve(item) ? boundaryFeatures.contains(item.owner) : curves.contains(item)) {
        return Built::failure(QObject::tr("Select each curve as a boundary curve or as a guide curve, not both."),
                              QStringLiteral("guides"));
      }
    }
    QJsonArray guideEntries;
    for (const QString& sketch : curveSketches(guides)) {
      const QJsonArray picked = names(curvesOf(guides, sketch), SelectKind::SketchCurve);
      guideEntries.append(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curves"), picked}});
    }
    // A curve feature's curve one guide, whole (mitcad#4714).
    for (const QString& feature : curveFeatures(guides)) {
      guideEntries.append(QJsonObject{{QStringLiteral("feature"), feature}});
    }
    if (!guideEntries.isEmpty()) {
      definition.insert(QStringLiteral("guides"), guideEntries);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    if (feature.contains(QStringLiteral("u"))) {
      state.setChoice(QStringLiteral("mode"), kNetwork);
      const QJsonArray uEntries = feature.value(QStringLiteral("u")).toArray();
      const QJsonArray vEntries = feature.value(QStringLiteral("v")).toArray();
      // The curves alone; their continuity and faces into Own Continuity
      // (mitcad#4571).
      const auto u = singleCurveItems(curvesOnly(uEntries), context);
      const auto v = singleCurveItems(curvesOnly(vEntries), context);
      if (u) {
        state.setItems(QStringLiteral("u"), *u);
      }
      if (v) {
        state.setItems(QStringLiteral("v"), *v);
      }
      loadCurveContinuity(uEntries, vEntries, u.value_or(Selection()), v.value_or(Selection()), state, context);
      return;
    }
    state.setChoice(QStringLiteral("mode"), kLoop);
    state.setRows(kNormalPlanes, 0); // loadNormalPlane() adds each (mitcad#6981)
    // Every sketch's curves into Boundary Curves (mitcad#2198); canEdit
    // holds their entries to one Chain Selection and one Tangent to Sketch
    // Plane (a 3D sketch's are never tangent).
    Selection curves;
    Selection portions;
    bool tangent = false;
    QVector<QJsonObject> chains; // of edges, a body's each (mitcad#4146)
    for (const QJsonValue& value : feature.value(QStringLiteral("boundary")).toArray()) {
      const QJsonObject entry = value.toObject();
      if (entry.contains(QStringLiteral("sketch"))) {
        const bool square = entry.contains(QStringLiteral("normal_to"));
        if (const auto items = pathItems(entry, context)) {
          curves += *items;
          // The plane left at right angles (mitcad#6981).
          if (square) {
            loadNormalPlane(entry, *items, state, context);
          }
        }
        // The portions to keep (mitcad#3212), each at its point.
        for (const QJsonValue& kept : entry.value(QStringLiteral("portions")).toArray()) {
          const QJsonObject portion = kept.toObject();
          const auto found =
              pathItems(QJsonObject{{QStringLiteral("sketch"), entry.value(QStringLiteral("sketch"))},
                                    {QStringLiteral("curves"), QJsonArray{portion.value(QStringLiteral("curve"))}}},
                        context);
          const QJsonArray at = portion.value(QStringLiteral("at")).toArray();
          if (!found || found->size() != 1 || at.size() != 3) {
            continue;
          }
          SelectionItem item = found->first();
          item.at = std::array<double, 3>{at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
          portions.append(item);
        }
        state.setChecked(QStringLiteral("chain"), entry.value(QStringLiteral("chain")).toBool());
        tangent = tangent || (!square && str(entry, "continuity") == kG1);
      } else if (entry.contains(QStringLiteral("feature"))) {
        // A curve feature's curve, whole (mitcad#4714), as pathItems reads it.
        if (const auto items = pathItems(entry, context)) {
          curves += *items;
        }
      } else {
        chains.append(entry);
      }
    }
    if (!chains.isEmpty()) {
      loadEdgeChains(chains, state, context);
    }
    if (!curves.isEmpty()) {
      state.setItems(QStringLiteral("curves"), curves);
    }
    if (!portions.isEmpty()) {
      state.setItems(QStringLiteral("portions"), portions);
    }
    state.setChecked(QStringLiteral("tangent"), tangent);
    // The guide curves of every sketch into Guide Curves (mitcad#2526).
    Selection guides;
    for (const QJsonValue& value : feature.value(QStringLiteral("guides")).toArray()) {
      if (const auto items = pathItems(value, context)) {
        guides += *items;
      }
    }
    if (!guides.isEmpty()) {
      state.setItems(QStringLiteral("guides"), guides);
    }
  };
  // The panel shows the curves of one sketch or several (each sketch's in
  // one entry, all chained or none, the planar ones all tangent to their
  // planes or none, a 3D sketch's never) and one chain of edges of each
  // body, open edges of its faces and its openings, each with its own
  // continuity (loop, mitcad#4146: several bodies), or single curves and
  // edges (network, singleCurveItems: a body's named edges and single open
  // edges too since mitcad#3534).
  def.canEdit = [&context](const QJsonObject& feature) {
    if (feature.contains(QStringLiteral("u"))) {
      // Single curves, the outer ones with their continuity and faces as
      // Own Continuity writes them (mitcad#4571).
      const QJsonArray u = feature.value(QStringLiteral("u")).toArray();
      const QJsonArray v = feature.value(QStringLiteral("v")).toArray();
      return singleCurveItems(curvesOnly(u), context).has_value() &&
             singleCurveItems(curvesOnly(v), context).has_value() && curveContinuityEditable(u, context) &&
             curveContinuityEditable(v, context);
    }
    QStringList sketches;
    std::optional<bool> chain;
    std::optional<bool> tangent;
    QStringList bodies;
    QStringList features; // curve features' curves, each once (mitcad#4714)
    for (const QJsonValue& value : feature.value(QStringLiteral("boundary")).toArray()) {
      const QJsonObject entry = value.toObject();
      if (entry.contains(QStringLiteral("feature"))) {
        if (!curveFeatureEntryEditable(entry, features, context)) {
          return false;
        }
      } else if (entry.contains(QStringLiteral("sketch"))) {
        const QString sketch = str(entry, "sketch");
        const QString continuity = str(entry, "continuity");
        const bool chained = entry.value(QStringLiteral("chain")).toBool();
        const bool tangential = continuity == kG1;
        // Left at right angles to a plane its row shows (mitcad#6981), with
        // G1 or G2, whatever Tangent to Sketch Plane says of the others.
        const bool square = entry.contains(QStringLiteral("normal_to"));
        const bool shown = square ? continuityOf(entry) != QStringLiteral("g0") &&
                                        isShowable(entry.value(QStringLiteral("normal_to")), context)
                                  : continuity.isEmpty() || tangential;
        if (sketches.contains(sketch) || !shown || (chain && *chain != chained)) {
          return false;
        }
        sketches << sketch;
        chain = chained;
        if (square) {
          continue;
        }
        if (isSpatialSketch(sketch, context)) {
          if (tangential) {
            return false;
          }
        } else if (tangent && *tangent != tangential) {
          return false;
        } else {
          tangent = tangential;
        }
      } else {
        // The panel makes one entry of each body's picks.
        const QString body = str(entry, "body");
        if (entry.contains(QStringLiteral("point")) || entry.contains(QStringLiteral("face")) || body.isEmpty() ||
            bodies.contains(body) || !sheetEdgesEditable(entry)) {
          return false;
        }
        bodies << body;
      }
    }
    // Guide curves: one entry of each sketch's curves, unchained, no
    // continuity (mitcad#2526), and curve features' curves alone, each once
    // and not also a boundary curve (mitcad#4714).
    QStringList guideSketches;
    QStringList guideFeatures = features;
    for (const QJsonValue& value : feature.value(QStringLiteral("guides")).toArray()) {
      const QJsonObject entry = value.toObject();
      if (entry.contains(QStringLiteral("feature"))) {
        if (!curveFeatureEntryEditable(entry, guideFeatures, context)) {
          return false;
        }
        continue;
      }
      const QString sketch = str(entry, "sketch");
      if (sketch.isEmpty() || guideSketches.contains(sketch) || entry.value(QStringLiteral("chain")).toBool() ||
          entry.contains(QStringLiteral("continuity")) || !pathItems(entry, context).has_value()) {
        return false;
      }
      guideSketches << sketch;
    }
    return true;
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    if (state.choice(QStringLiteral("mode")) == kNetwork) {
      const QString through = QStringLiteral("Added boundary surface through %1 by %2 curves")
                                  .arg(state.items(QStringLiteral("u")).size())
                                  .arg(state.items(QStringLiteral("v")).size());
      // The outer curves' own continuity (mitcad#4571).
      QStringList own;
      for (int i = 0; i < state.rows(kCurveContinuity); ++i) {
        const CommandState row = state.row(kCurveContinuity, i);
        if (!row.items(QStringLiteral("curve")).isEmpty()) {
          own << row.choice(QStringLiteral("continuity")) +
                     (leavesPlane(row) ? QStringLiteral(" normal to plane") : QString());
        }
      }
      return own.isEmpty() ? through
                           : through + QStringLiteral(", own continuity %1").arg(own.join(QStringLiteral(", ")));
    }
    const QString filling = QStringLiteral("Added boundary surface filling %1 curves and the open edges of %2 faces")
                                .arg(state.items(QStringLiteral("curves")).size())
                                .arg(state.items(QStringLiteral("open_faces")).size());
    const auto guides = state.items(QStringLiteral("guides")).size();
    QString guided = guides == 0 ? filling : filling + QStringLiteral(" through %1 guide curves").arg(guides);
    // The planes left at right angles (mitcad#6981).
    int planes = 0;
    for (int i = 0; i < state.rows(kNormalPlanes); ++i) {
      planes += state.row(kNormalPlanes, i).items(QStringLiteral("curve")).isEmpty() ? 0 : 1;
    }
    if (planes > 0) {
      guided += QStringLiteral(", normal to %1 planes").arg(planes);
    }
    // Several bodies' chains and their own continuities (mitcad#4146).
    Selection picks = state.items(QStringLiteral("edges"));
    picks += state.items(QStringLiteral("open_faces"));
    const auto bodies = loopBodies(picks).size();
    QStringList own;
    for (int i = 0; i < state.rows(kOwnContinuity); ++i) {
      const CommandState row = state.row(kOwnContinuity, i);
      if (!row.items(QStringLiteral("chain")).isEmpty()) {
        own << row.choice(QStringLiteral("continuity"));
      }
    }
    if (bodies < 2 && own.isEmpty()) {
      return guided;
    }
    return guided + QStringLiteral(", edges of %1 bodies, Edge Continuity %2")
                        .arg(bodies)
                        .arg(state.choice(QStringLiteral("continuity"))) +
           (own.isEmpty() ? QString() : QStringLiteral(", own continuity %1").arg(own.join(QStringLiteral(", "))));
  };
  return def;
}

CommandDef matchSurfaceCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.match", QObject::tr("Match Surface"), "match-surface",
                                  QObject::tr("Rebuilds a surface's face so that a side meets another body's edges"));
  def.featureType = QStringLiteral("match_surface");
  def.surfaceBodiesOnly = true; // the view's context menu (mitcad#494)
  def.keywords << QStringLiteral("match") << QStringLiteral("align surface");
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("A face of a surface body bounded by its surface's four sides"))
          .withoutMeshes(),
      selectionInput(QStringLiteral("target_edges"), QObject::tr("Target Edges"), SelectKind::Edge, 0, 0)
          .withTooltip(QObject::tr("Edges of another body that join into a chain"))
          .withoutMeshes()
          .withOpenings(kWholeOpening)
          .withActiveAfterPreselection(), // after a face selected before (mitcad#3168)
      wholeOpeningInput(),
      selectionInput(QStringLiteral("target_open_faces"), QObject::tr("Target Open Edges Of"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Faces of the target surface body: their open edges are taken"))
          .withoutMeshes(),
      selectionInput(QStringLiteral("target_face"), QObject::tr("Target Face Beside"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("For edges between two faces: the face the match continues"))
          .withoutMeshes(),
      choiceInput(QStringLiteral("continuity"), QObject::tr("Continuity"), kContinuity, kG2)
          .withTooltip(QObject::tr("How the rebuilt face meets the target at its edges")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& face = state.items(QStringLiteral("face"));
    if (face.isEmpty()) {
      return Built::failure(QObject::tr("Select the face to match."), QStringLiteral("face"));
    }
    QJsonObject target;
    const QString body =
        addEdgesOf(target, state, result, QStringLiteral("target_edges"), QStringLiteral("target_open_faces"));
    if (body.isEmpty()) {
      return result;
    }
    if (body == face.first().owner) {
      return Built::failure(QObject::tr("The target edges must be of another body."), QStringLiteral("target_edges"));
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("match_surface")},
                           {QStringLiteral("body"), face.first().owner},
                           {QStringLiteral("face"), face.first().name},
                           {QStringLiteral("target"), body}};
    for (const char* field : {"edges", "openings"}) {
      if (target.contains(QLatin1String(field))) {
        definition.insert(QLatin1String(field), target.value(QLatin1String(field)));
      }
    }
    if (!addFaceBeside(definition, state, QStringLiteral("target_face"), body, result, "target_face")) {
      return result;
    }
    if (state.choice(QStringLiteral("continuity")) != kG2) {
      definition.insert(QStringLiteral("continuity"), state.choice(QStringLiteral("continuity")));
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("face"),
                   facesOf(str(feature, "body"), QJsonArray{feature.value(QStringLiteral("face"))}, context));
    QJsonObject target{{QStringLiteral("body"), feature.value(QStringLiteral("target"))}};
    for (const char* field : {"edges", "openings"}) {
      if (feature.contains(QLatin1String(field))) {
        target.insert(QLatin1String(field), feature.value(QLatin1String(field)));
      }
    }
    loadEdgesOf(target, state, context, QStringLiteral("target_edges"), QStringLiteral("target_open_faces"));
    loadFaceBeside(feature, state, QStringLiteral("target_face"), str(feature, "target"), context, "target_face");
    const QString continuity = str(feature, "continuity");
    state.setChoice(QStringLiteral("continuity"), continuity.isEmpty() ? kG2 : continuity);
  };
  // A match of the body's only face (none named) has no face to show.
  def.canEdit = [](const QJsonObject& feature) {
    return feature.contains(QStringLiteral("face")) && sheetEdgesEditable(feature);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added match surface (%1)").arg(state.choice(QStringLiteral("continuity")));
  };
  return def;
}

CommandDef fairSurfaceCommand(const CommandContext& context) {
  CommandDef def = surfaceCommand("surface.fair", QObject::tr("Fair Surface"), "fair-surface",
                                  QObject::tr("Smooths B-spline faces within a tolerance, their edges kept"));
  def.featureType = QStringLiteral("fair_surface");
  def.surfaceBodiesOnly = true; // the view's context menu (mitcad#494)
  def.keywords << QStringLiteral("fair") << QStringLiteral("smooth");
  def.inputs = {
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces/Body"), SelectKind::Face | SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("Faces of one surface body, or a body for all of its faces"))
          .withoutMeshes(),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.1 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The farthest a control point moves")),
      valueInput(QStringLiteral("strength"), QObject::tr("Strength"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The share of a full smoothing step each iteration takes, up to 1")),
      valueInput(QStringLiteral("iterations"), QObject::tr("Iterations"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("How many smoothing steps are run one after another")),
      checkInput(QStringLiteral("keep_edges"), QObject::tr("Keep Tangents at Edges"), true)
          .withTooltip(QObject::tr("Also holds the control points next to the edges")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& items = state.items(QStringLiteral("faces"));
    const QString body = oneBody(items, result, QStringLiteral("faces"));
    if (body.isEmpty()) {
      return result.error.isEmpty() ? Built::failure(QObject::tr("Select faces or a body."), QStringLiteral("faces"))
                                    : result;
    }
    const double strength = state.value(QStringLiteral("strength"));
    if (!(strength > 0.0 && strength <= 1.0)) {
      return Built::failure(QObject::tr("The strength must be more than 0 and at most 1."), QStringLiteral("strength"));
    }
    const double iterations = state.value(QStringLiteral("iterations"));
    if (!(iterations >= 1.0 && iterations <= 1000.0) || iterations != std::floor(iterations)) {
      return Built::failure(QObject::tr("The iterations are a whole number from 1 to 1000."),
                            QStringLiteral("iterations"));
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("fair_surface")},
                           {QStringLiteral("body"), body},
                           {QStringLiteral("tolerance"), state.expression(QStringLiteral("tolerance"))},
                           {QStringLiteral("strength"), strength},
                           {QStringLiteral("iterations"), static_cast<int>(iterations)}};
    const QJsonArray faces = names(items, SelectKind::Face);
    if (!faces.isEmpty()) {
      definition.insert(QStringLiteral("faces"), faces);
    }
    if (!state.checked(QStringLiteral("keep_edges"))) {
      definition.insert(QStringLiteral("keep_edges"), false);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QJsonArray faces = feature.value(QStringLiteral("faces")).toArray();
    state.setItems(QStringLiteral("faces"), faces.isEmpty()
                                                ? bodiesOf(QJsonArray{feature.value(QStringLiteral("body"))})
                                                : facesOf(str(feature, "body"), faces, context));
    loadValue(state, QStringLiteral("tolerance"), feature.value(QStringLiteral("tolerance")), feature, context);
    state.setText(QStringLiteral("strength"), number(feature.value(QStringLiteral("strength")).toDouble(1.0)));
    state.setText(QStringLiteral("iterations"), number(feature.value(QStringLiteral("iterations")).toDouble(1.0)));
    state.setChecked(QStringLiteral("keep_edges"), feature.value(QStringLiteral("keep_edges")).toBool(true));
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const qsizetype faces = names(state.items(QStringLiteral("faces")), SelectKind::Face).size();
    return faces > 0 ? QStringLiteral("Added fair surface of %1 faces").arg(faces)
                     : QStringLiteral("Added fair surface of a body");
  };
  return def;
}

} // namespace

// Free edges as paths and axes outside the surface commands (mitcad#2889,
// CommandSupport.hpp).

QJsonValue edgePathOf(const Selection& items, bool chain, Built& error, const QString& input,
                      const CommandContext& context, bool reversed) {
  return sheetPathOf(items, chain, error, input, context, reversed);
}

std::optional<Selection> edgePathItems(const QJsonValue& path, const CommandContext& context, bool* chain) {
  return sheetPathItems(path, context, chain);
}

QJsonValue axisReference(const SelectionItem& item) {
  if (!isOpeningEdge(item)) {
    return item.reference();
  }
  return QJsonObject{{QStringLiteral("body"), item.owner}, {QStringLiteral("openings"), openingEntries({item})}};
}

SelectionItem axisItem(const QJsonValue& axis, const CommandContext& context) {
  const QJsonObject o = axis.toObject();
  if (!o.contains(QStringLiteral("openings"))) {
    return itemOf(axis, context);
  }
  if (o.contains(QStringLiteral("edges"))) {
    return SelectionItem{};
  }
  const auto items = sheetPathItems(o, context);
  return items && items->size() == 1 && isFreeEdge(items->first()) ? items->first() : SelectionItem{};
}

bool isShowableAxis(const QJsonValue& axis, const CommandContext& context) {
  return axis.toObject().contains(QStringLiteral("openings")) ? axisItem(axis, context).isValid()
                                                              : isShowable(axis, context);
}

} // namespace mitcad::cmd

namespace mitcad {

void registerSurfaceCommands(CommandRegistry& registry, const CommandContext& context) {
  using namespace cmd;
  // Their places on the toolbar are the layout's (mitcad#1951).
  // Surfaces from sketch profiles and curves.
  registry.add(surfaceExtrudeCommand(context));
  registry.add(surfaceRevolveCommand(context));
  registry.add(surfaceSweepCommand(context));
  registry.add(surfaceLoftCommand(context));
  // A surface helix of profiles and sketch curves (mitcad#1777).
  registry.add(surfaceHelixCommand(context));
  // Surfaces from edges.
  registry.add(patchCommand(context));
  registry.add(ruledSurfaceCommand(context));
  registry.add(boundarySurfaceCommand(context));
  registry.add(blendSurfaceCommand(context));
  // Changing a surface.
  registry.add(extendSurfaceCommand(context));
  registry.add(trimSurfaceCommand(context));
  registry.add(untrimSurfaceCommand(context));
  registry.add(offsetSurfaceCommand(context));
  // Its quality and orientation.
  registry.add(matchSurfaceCommand(context));
  registry.add(fairSurfaceCommand(context));
  registry.add(reverseNormalCommand(context));
  // Surface bodies and solids.
  registry.add(stitchCommand(context));
  registry.add(unstitchCommand(context));
  registry.add(thickenCommand(context));
  // The mid-surface of a thin-walled solid (mitcad#2643).
  registry.add(midsurfaceCommand(context));
  // Faces and edge chains of bodies, also of other components, reused
  // linked to their sources (mitcad#3200).
  registry.add(referenceFacesCommand(context));
  registry.add(referenceEdgesCommand(context));
  // Faces laid flat as one surface body (mitcad#6260), after Unstitch.
  registry.add(flattenCommand(context));
  // Faces with fewer control points (mitcad#6976), after Fair Surface.
  registry.add(rebuildSurfaceCommand(context));
}

} // namespace mitcad
