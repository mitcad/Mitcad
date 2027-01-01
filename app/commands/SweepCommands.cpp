// SPDX-License-Identifier: MIT
// Sweep, Loft, Rib, Web, Coil and Pipe (reference/sweeps-surfaces.md, "sweep",
// "loft", "pipe", "coil", "rib, web"), with all of their panel options, and
// Helix (mitcad#27; reference/sweeps-surfaces.md, "helix"); the curve tools Intersection
// Curve, Helix Curve, Isoparametric Curve and Blend Curve.
#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <initializer_list>
#include <iterator>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QDebug>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStringList>

#include <BRep_Tool.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../browser/DocumentSnapshot.hpp"
#include "../framework/ParameterSuggest.hpp"
#include "../mcp/LogNames.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "CurveOnFaceInsert.hpp"
#include "LoftEdit.hpp"
#include "LoftEnds.hpp"
#include "LoftPanelExtras.hpp"
#include "PathLinks.hpp"
#include "PlaceInputs.hpp"
#include "RibDraft.hpp"
#include "SketchNormal.hpp"
#include "SpatialPaths.hpp"

namespace mitcad::cmd {
namespace {

std::function<bool(const CommandState&)> choiceIs(const QString& id, const QString& value) {
  return [id, value](const CommandState& state) { return state.choice(id) == value; };
}

// ---------------------------------------------------------------------------
// Paths along 3D sketches (mitcad#1527; app/COMMANDS.md, "Pipe and Sweep
// along 3D sketches"): a 3D sketch's curves picked in the view, or the
// sketch whole from the Browser or the timeline, its one open route.

// Whether the path of input `id` runs against its first curve: Pipe's
// Reverse (`<id>_reverse`), or the direction an edited path keeps
// (`<id>_direction`) while its first curve stays first.
bool pathReversed(const CommandState& state, const QString& id) {
  return state.checked(id + QStringLiteral("_reverse")) || keptPathReversed(state, id);
}

// The panel's listing of a 3D sketch's curves as a path: the route the
// model finds (the `sketch3d` query's `route`); empty for other picks,
// which show their count. `chain` names the input's Chain Selection check,
// none when the input has none (a loft's centre line).
QString routeListing(const Selection& items, const CommandState& state, const CommandContext& context,
                     const QString& id, const QString& chain = QStringLiteral("chain")) {
  return spatialRouteListing(items, !chain.isEmpty() && state.checked(chain), pathReversed(state, id), context, id);
}

// The listings of the path inputs again, after Chain Selection or Reverse
// changed how their picks run (a pick lists them by itself).
void relistRoutes(CommandState& state, const CommandContext& context, const QStringList& ids) {
  for (const QString& id : ids) {
    const QString text = routeListing(state.items(id), state, context, id);
    state.setItemsWords(id, spatialRouteWords(state.items(id), state.checked(QStringLiteral("chain")),
                                              pathReversed(state, id), context, id));
    if (text != state.itemsText(id)) {
      state.setItemsText(id, text);
      if (!text.isEmpty()) {
        qDebug().noquote() << QStringLiteral("Path %1 listed again: %2").arg(id, text);
      }
    }
  }
}

// Whether a path input takes an item, and why a click is not taken
// (CommandSupport: a 3D sketch's curves and whole route, mitcad#1550).
bool pathTakes(const SelectionItem& item, const CommandContext& context) { return spatialPathTakes(item, context); }

QString pathRefusal(const SelectionItem& item, const CommandContext& context) {
  return spatialPathRefusal(item, context);
}

// A path input (mitcad#1527: also a 3D sketch's curves or, from the
// Browser or the timeline, the sketch whole), with Chain Selection: the
// check `chain` names, none for an input that does not chain (a loft's
// centre line, mitcad#1550). `openEdges`: a surface body's free edges too
// (mitcad#8171), with Chain Selection on a clicked one's whole opening, the
// loop of open edges joined to it, as Whole Opening takes it; off, and
// without Chain Selection, the single edge.
QVector<InputDef> pathInputs(const QString& id, const QString& name, const CommandContext& context,
                             std::function<bool(const CommandState&)> shown = {},
                             const QString& chain = QStringLiteral("chain"), bool openEdges = true) {
  QVector<InputDef> inputs = {
      selectionInput(id, name, kPathKinds | SelectKind::Sketch, 1, 0)
          .withTooltip(QObject::tr("Sketch curves or edges, joined end to end, an intersection curve, or a 3D "
                                   "sketch's route"))
          .withAccepts([&context](const SelectionItem& item) { return pathTakes(item, context); })
          .withRefusedHint(
              [&context](const SelectionItem& item, const CommandState&) { return pathRefusal(item, context); })
          .withOnPick(
              [id](const SelectionItem& item, CommandState& state, const CommandContext& model) {
                takeWholeRoute(item, state, model, id);
              },
              false) // a click on a picked curve still takes it out
          .withItemsText([id, chain](const Selection& items, const CommandState& state, const CommandContext& model) {
            return routeListing(items, state, model, id, chain);
          })
          .withItemsWords([id, chain](const Selection& items, const CommandState& state, const CommandContext& model) {
            return spatialRouteWords(items, !chain.isEmpty() && state.checked(chain), pathReversed(state, id), model, id);
          })
          // The curves of a 3D sketch Chain Selection joins to the picked
          // ones, drawn beside them: the whole path (mitcad#5639).
          .withAddedPicks([chain](const Selection& items, const CommandState& state, const CommandContext& model) {
            return spatialRouteAdded(items, !chain.isEmpty() && state.checked(chain), model);
          })
          .withOnChange([id](CommandState& state, const CommandContext& model) {
            // Pipe's Reverse is offered for a 3D sketch's path.
            state.setChecked(id + QStringLiteral("_spatial"), !spatialOwner(state.items(id), model).isEmpty());
          }),
  };
  if (openEdges) {
    if (chain.isEmpty()) {
      inputs.first().withFreeEdges();
    } else {
      inputs.first().withOpenings(chain);
    }
  }
  if (shown) {
    inputs.first().withVisible(shown);
  }
  return inputs;
}

// The distances along a path are shown directly (mitcad#795): Distance 1,
// the part beyond the profile, always; Distance 2, the part before it,
// when the preview found the profile past the start of an open path (inside
// it, or at its end, where Distance 2 is all there is), or when the edited
// sweep has one of its own. The preview's place of the profile is kept in
// the state as "sweep_path" (reference/sweeps-surfaces.md, "sweep").
bool distance2Shown(const CommandState& state) {
  const QJsonObject place = state.object(QStringLiteral("sweep_path"));
  // A point as a profile at the path's start (mitcad#4115): the part
  // before the profile is swept whole, to the point.
  if (place.value(QStringLiteral("start_tip")).toBool()) {
    return false;
  }
  if (state.checked(QStringLiteral("fraction2_kept"))) {
    return true;
  }
  const QString at = place.value(QStringLiteral("profile_at")).toString();
  return !place.value(QStringLiteral("closed")).toBool(true) && !at.isEmpty() && at != QStringLiteral("start");
}

// Distance 1 is hidden while a point is a profile at the path's end
// (mitcad#4115): the part beyond the profile is swept whole, to the point.
bool distance1Shown(const CommandState& state) {
  return !state.object(QStringLiteral("sweep_path")).value(QStringLiteral("end_tip")).toBool();
}

// A distance typed as a plain 1 (not an expression that happens to be 1,
// which stays the expression).
bool wholeDistance(const CommandState& state, const QString& id) {
  bool number = false;
  const double fraction = state.expression(id).toDouble(&number);
  return number && fraction == 1.0;
}

// The extent of a path: `full` for 1 / 1 (the design format of before),
// else `partial` with Distance 1 and, when shown, Distance 2.
QJsonObject pathExtent(const CommandState& state, bool second) {
  // A hidden Distance 1 (a point at the path's end, mitcad#4115) is the
  // whole part.
  const bool first = distance1Shown(state);
  const bool both = second && distance2Shown(state);
  if ((!first || wholeDistance(state, QStringLiteral("fraction"))) &&
      (!both || wholeDistance(state, QStringLiteral("fraction2")))) {
    return {{QStringLiteral("type"), QStringLiteral("full")}};
  }
  QJsonObject extent{{QStringLiteral("type"), QStringLiteral("partial")},
                     {QStringLiteral("fraction"),
                      first ? state.expression(QStringLiteral("fraction")) : QStringLiteral("1")}};
  if (both) {
    extent.insert(QStringLiteral("fraction2"), state.expression(QStringLiteral("fraction2")));
  }
  return extent;
}

// `full` leaves both distances at 1; a `partial` one keeps a Distance 2
// of its own shown.
void loadPathExtent(const QJsonObject& extent, CommandState& state, const QJsonObject& feature,
                    const CommandContext& context) {
  if (str(extent, "type") != QStringLiteral("partial")) {
    return;
  }
  loadValue(state, QStringLiteral("fraction"), extent.value(QStringLiteral("fraction")), feature, context);
  if (extent.contains(QStringLiteral("fraction2"))) {
    loadValue(state, QStringLiteral("fraction2"), extent.value(QStringLiteral("fraction2")), feature, context);
    state.setChecked(QStringLiteral("fraction2_kept"), true);
  }
}

// The preview's place of the profile on the path (mitcad#795): true when
// Distance 2 is shown or hidden by it now, so that the panel and the
// preview follow.
bool takeSweepPath(const QJsonObject& report, CommandState& state) {
  const QJsonObject place = report.value(QStringLiteral("sweep_path")).toObject();
  if (place.isEmpty() || place == state.object(QStringLiteral("sweep_path"))) {
    return false;
  }
  const bool shown = distance2Shown(state);
  const bool shown1 = distance1Shown(state);
  state.setObject(QStringLiteral("sweep_path"), place);
  const bool now = distance2Shown(state);
  const bool now1 = distance1Shown(state);
  const QString at = place.value(QStringLiteral("profile_at")).toString();
  const QString where = at == QStringLiteral("start") ? QStringLiteral("at the start of")
                        : at == QStringLiteral("end") ? QStringLiteral("at the end of")
                                                      : QStringLiteral("inside");
  qDebug().noquote() << QStringLiteral("Sweep: the profile lies %1 %2 path; Distance 2 %3")
                            .arg(where,
                                 place.value(QStringLiteral("closed")).toBool() ? QStringLiteral("a closed")
                                                                                 : QStringLiteral("an open"),
                                 now ? QStringLiteral("shown") : QStringLiteral("hidden"));
  // Points as profiles at the path's ends (mitcad#4115).
  const bool atStart = place.value(QStringLiteral("start_tip")).toBool();
  const bool atEnd = place.value(QStringLiteral("end_tip")).toBool();
  if (atStart || atEnd) {
    qDebug().noquote() << QStringLiteral("Sweep: a point is a profile at the path's %1; Distance 1 %2")
                              .arg(atStart && atEnd ? QStringLiteral("start and end")
                                   : atStart        ? QStringLiteral("start")
                                                    : QStringLiteral("end"),
                                   now1 ? QStringLiteral("shown") : QStringLiteral("hidden"));
  }
  return shown != now || shown1 != now1;
}

// Connected curves of several sources as Sweep's path (mitcad#8169): the
// model's `{"joined": [...]}`, each pick as a Composite Curve keeps it. Only
// Sweep's own Path takes them; the other path inputs name Composite Curve
// (mixedPathProblem).
QJsonObject compositePick(const SelectionItem& item);
SelectionItem compositeItem(const QJsonObject& pick, const CommandContext& context);
const QString kJoinedPath = QStringLiteral("joined");

// Whether Sweep's path joins the picks itself: several sources, each pick a
// curve (a whole sketch among them is left to pathOf's words).
bool joinsSources(const Selection& items) {
  return !isOneSourcePath(items) && std::all_of(items.begin(), items.end(), [](const SelectionItem& item) {
           return item.kind == SelectKind::SketchCurve || item.kind == SelectKind::Edge || isFeatureCurve(item);
         });
}

QJsonObject joinedPathOf(const Selection& items, bool chain) {
  QJsonArray picks;
  for (const SelectionItem& item : items) {
    picks.append(compositePick(item));
  }
  QJsonObject path{{kJoinedPath, picks}};
  if (chain) {
    path.insert(QStringLiteral("chain"), true);
  }
  return path;
}

// The picks of a saved path of several sources, in their order; none for
// another path, and when the panel cannot show one of them.
std::optional<Selection> joinedPathItems(const QJsonValue& path, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& pick : path.toObject().value(kJoinedPath).toArray()) {
    const SelectionItem item = compositeItem(pick.toObject(), context);
    if (!item.isValid()) {
      return std::nullopt;
    }
    items.append(item);
  }
  return items.isEmpty() ? std::nullopt : std::optional<Selection>(items);
}

bool pathEditable(const QJsonValue& path) {
  const QJsonObject o = path.toObject();
  // A 3D sketch's typed path has `curves` too (mitcad#1527).
  return o.contains(QStringLiteral("curves")) || o.contains(QStringLiteral("curve")) ||
         o.contains(QStringLiteral("edges")) || o.contains(QStringLiteral("feature"));
}

// Whether a saved path has free edges of a surface body (mitcad#8171).
bool hasOpenEdges(const QJsonValue& path) { return path.toObject().contains(QStringLiteral("openings")); }

// pathEditable for the inputs that take free edges: those the panel can
// show as picks.
bool openPathEditable(const QJsonValue& path, const CommandContext& context) {
  return hasOpenEdges(path) ? edgePathItems(path, context).has_value() : pathEditable(path);
}

// A path into input `id`. A 3D sketch's (mitcad#1527) keeps its direction:
// Pipe's Reverse (`reverse`: its `<id>_reverse` check) shows it, other
// inputs keep it while their first curve stays first.
bool loadPath(const QJsonValue& path, CommandState& state, const QString& id, const CommandContext& context,
              bool reverse = false) {
  bool chain = false;
  bool reversed = false;
  const auto items = pathItems(path, context, &chain, &reversed);
  if (!items) {
    return false;
  }
  state.setItems(id, *items);
  state.setChecked(QStringLiteral("chain"), chain);
  if (const auto parts = spatialPathParts(path)) {
    state.setChecked(id + QStringLiteral("_spatial"), true);
    if (reverse) {
      state.setChecked(id + QStringLiteral("_reverse"), reversed);
    } else {
      state.setObject(id + QStringLiteral("_direction"), keptDirection(*parts));
    }
  }
  return true;
}

// loadPath for the inputs that take free edges (mitcad#8171). Chain
// Selection has no field of its own there: it shows on where whole openings
// are saved alone, as it writes them.
bool loadOpenPath(const QJsonValue& path, CommandState& state, const QString& id, const CommandContext& context,
                  bool reverse = false) {
  if (!hasOpenEdges(path)) {
    return loadPath(path, state, id, context, reverse);
  }
  const auto items = edgePathItems(path, context);
  if (!items) {
    return false;
  }
  state.setItems(id, *items);
  state.setChecked(QStringLiteral("chain"), std::all_of(items->begin(), items->end(), [](const SelectionItem& item) {
                     return isOpeningEdge(item) && !isFreeEdge(item);
                   }));
  return true;
}

// The one Chain Selection of a Sweep saved with rails: that of its paths
// that have the field (`chain`), one of them chained; none when they differ,
// which the panel cannot show. Free edges are saved as picked, whole
// openings or single edges, whatever the check says; of them alone it is
// `openEdges`.
std::optional<bool> sweepChain(const QJsonObject& feature, bool openEdges) {
  std::optional<bool> chain;
  for (const char* key : {"path", "guide_rail", "guide_rail2"}) {
    const QJsonValue path = feature.value(QLatin1String(key));
    if (!path.isObject() || hasOpenEdges(path)) {
      continue;
    }
    const bool own = path.toObject().value(QStringLiteral("chain")).toBool();
    if (chain && *chain != own) {
      return std::nullopt;
    }
    chain = own;
  }
  return chain ? chain : std::optional<bool>(openEdges);
}

// The model's path of input `id`: a 3D sketch's curves as its typed path,
// running as pathReversed says (mitcad#1527); free edges as `openings`
// (mitcad#8171).
QJsonValue pathOfInput(const CommandState& state, const QString& id, bool chain, Built& result,
                       const CommandContext& context) {
  return edgePathOf(state.items(id), chain, result, id, context, pathReversed(state, id));
}

// An edited Sweep's, Loft's or Pipe's `datum_links` as saved (mitcad#5456):
// the links of what the panel keeps without showing it, an auxiliary curve,
// and the target the links keep (mitcad#6471).
const QString kKeptPathLinks = QStringLiteral("kept_path_links");

} // namespace

// The links of a path's curves of another component than the active one
// (mitcad#5438; CommandSupport.hpp, shared with the Surface Sweep and
// Surface Loft panels since mitcad#5487).
void addPathLinks(const Selection& items, const CommandContext& context, const QJsonObject& keptLinks,
                  QJsonObject& datumLinks) {
  QJsonObject components;
  try {
    components = componentsOf(context);
  } catch (const std::exception&) {
    // The root then.
  }
  const PathLinkHome home = pathLinkHome(components, keptLinks);
  addPickLinks(
      items, home.component, home.occurrence,
      [&context](const QString& path) { return occurrenceComponent(path, context); }, datumLinks);
}

// The picks of input `id` back in the occurrences their links were made
// from (mitcad#5438; CommandSupport.hpp).
void unlinkPath(CommandState& state, const QString& id, const QJsonObject& datumLinks) {
  if (datumLinks.isEmpty()) {
    return;
  }
  Selection items = state.items(id);
  if (relinkPicks(items, datumLinks)) {
    state.setItems(id, items);
  }
}

// ---------------------------------------------------------------------------
// Sweep

CommandDef sweepCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.sweep");
  def.name = QObject::tr("Sweep");
  def.icon = QStringLiteral("sweep");
  def.tooltip = QObject::tr("Sweeps profiles along a path, optionally guided by a rail or a surface");
  def.keywords = {QStringLiteral("path"), QStringLiteral("rail"), QStringLiteral("guide surface")};
  def.featureType = QStringLiteral("sweep");
  const auto rail = choiceIs(QStringLiteral("type"), QStringLiteral("rail"));
  const auto single = choiceIs(QStringLiteral("type"), QStringLiteral("single"));
  const auto surface = choiceIs(QStringLiteral("type"), QStringLiteral("surface"));
  def.inputs = {
      choiceInput(QStringLiteral("type"), QObject::tr("Type"),
                  {{QStringLiteral("single"), QStringLiteral("Single Path")},
                   {QStringLiteral("rail"), QStringLiteral("Path + Guide Rail")},
                   {QStringLiteral("surface"), QStringLiteral("Path + Guide Surface")}},
                  QStringLiteral("single"))
          .withTooltip(QObject::tr("Along the path alone, or also turned by a guide rail or by the faces the path "
                                   "lies on")),
      // Sketch curves alone too, of one sketch or several, that close: a
      // profile of curves (mitcad#3447, `profile_curves`); a curve clicked
      // leaves out the profiles held and a profile the curves
      // (keepCurvesOrProfiles). A 3D sketch's curves in its sketch plane.
      // Points too (mitcad#4115): at an end of the path, the sweep ends in
      // a tip there.
      selectionInput(QStringLiteral("profiles"), QObject::tr("Profiles"),
                     SelectKind::Profile | SelectKind::SketchCurve | kPointKinds, 1, 0)
          .withTooltip(QObject::tr("Profiles of one sketch, or sketch curves that close; points at the path's "
                                   "ends make tips"))
          .withAccepts([&context](const SelectionItem& item) { return planeCurveTakes(item, context); })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            return profileCurveRefusal(item, context);
          })
          // A 3D sketch's closed flat loops out of its sketch plane too, by
          // a click inside (mitcad#7383).
          .withSpatialLoops()
          // A region under the cursor before a curve across it: the path
          // through the profile.
          .withCurvesBehindProfiles()
          .withOnPick([](const SelectionItem& picked, CommandState& state,
                         const CommandContext&) { keepCurvesOrProfiles(state, picked, QStringLiteral("Sweep")); },
                      false)
          .withWholeTexts(), // mitcad#7368
  };
  def.inputs += pathInputs(QStringLiteral("path"), QObject::tr("Path"), context);
  // Of several sources too (mitcad#8169).
  def.inputs.last().withTooltip(QObject::tr("Sketch curves, edges and curve features, joined end to end; of several "
                                            "sketches or bodies too"));
  def.inputs += pathInputs(QStringLiteral("rail"), QObject::tr("Guide Rail"), context, rail);
  // A second rail (mitcad#464): the profile moves with the first rail and
  // turns and sizes with the line across to the second.
  InputDef rail2 = pathInputs(QStringLiteral("rail2"), QObject::tr("Second Rail"), context, rail).first();
  rail2.min = 0;
  def.inputs += rail2.withTooltip(QObject::tr("Optional: a second rail the profile turns and sizes with"));
  // Guide surfaces (mitcad#157): faces the path lies on.
  def.inputs += selectionInput(QStringLiteral("surfaces"), QObject::tr("Guide Surface"), SelectKind::Face, 1, 0)
                    .withoutMeshes()
                    .withTooltip(QObject::tr("Faces the path lies on; the profile turns with their normal"))
                    .withVisible(surface);
  def.inputs += {
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("Also take the curves joined to the selected ones"))
          .withOnChange([](CommandState& state, const CommandContext& model) {
            relistRoutes(state, model,
                         {QStringLiteral("path"), QStringLiteral("rail"), QStringLiteral("rail2")});
          }),
      valueInput(QStringLiteral("fraction"), QObject::tr("Distance 1"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The part of the path beyond the profile, 0 to 1"))
          .withVisible(distance1Shown),
      valueInput(QStringLiteral("fraction2"), QObject::tr("Distance 2"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The part of the path before the profile, 0 to 1"))
          .withVisible(distance2Shown),
      choiceInput(QStringLiteral("orientation"), QObject::tr("Orientation"),
                  {{QStringLiteral("perpendicular"), QStringLiteral("Perpendicular")},
                   {QStringLiteral("parallel"), QStringLiteral("Parallel")}},
                  QStringLiteral("perpendicular"))
          .withTooltip(QObject::tr("Perpendicular: the profile keeps its angle to the path. Parallel: it keeps "
                                   "its direction"))
          .withVisible(single),
      valueInput(QStringLiteral("taper"), QObject::tr("Taper Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("Positive widens the profile as it goes along the path; negative narrows it"))
          .withVisible(single),
      valueInput(QStringLiteral("twist"), QObject::tr("Twist Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("How far the profile turns about the path over the swept length"))
          .withVisible(single),
      // mitcad#464.
      valueInput(QStringLiteral("end_scale"), QObject::tr("End Scale"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The profile's size at the end of the sweep, from 0.01 to 100, reached "
                                   "evenly along the path"))
          .withVisible(single),
      choiceInput(QStringLiteral("scaling"), QObject::tr("Profile Scaling"),
                  {{QStringLiteral("scale"), QStringLiteral("Scale")},
                   {QStringLiteral("stretch"), QStringLiteral("Stretch")},
                   {QStringLiteral("none"), QStringLiteral("None")}},
                  QStringLiteral("scale"))
          .withTooltip(QObject::tr("How the rail sizes the profile: Scale evenly, Stretch only toward the rail, "
                                   "or None"))
          .withVisible(rail),
      // mitcad#469: new sweeps take the plane rule; a loaded definition
      // without `rail_point` keeps the fraction rule.
      choiceInput(QStringLiteral("rail_point"), QObject::tr("Rail Point"),
                  {{QStringLiteral("plane"), QStringLiteral("Square to Path")},
                   {QStringLiteral("fraction"), QStringLiteral("Fraction of Length")}},
                  QStringLiteral("plane"))
          .withTooltip(QObject::tr("Where the profile meets the rail: square to the path or at the same fraction"))
          .withVisible(rail),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withTooltip(QObject::tr("Run the path the other way")),
  };
  def.inputs += operationInputs();
  // Keep Appearances of a join (mitcad#5765).
  def.inputs.append(keepAppearancesInput());
  def.init = newestProfile;
  // Sketch curves selected before Sweep go to the path, as before Profiles
  // took curves (mitcad#3447): a profile of curves is clicked in Profiles.
  def.preselected = [](const Selection&, CommandState& state, const CommandContext&) {
    Selection& profiles = state.items(QStringLiteral("profiles"));
    Selection& path = state.items(QStringLiteral("path"));
    for (const SelectionItem& item : std::as_const(profiles)) {
      if (item.kind == SelectKind::SketchCurve && !path.contains(item)) {
        path.append(item);
      }
    }
    const auto moved = profiles.removeIf([](const SelectionItem& item) { return item.kind == SelectKind::SketchCurve; });
    if (moved > 0) {
      qDebug().noquote() << QStringLiteral("Sweep: %1 sketch curves selected before taken as the path")
                                .arg(static_cast<qlonglong>(moved));
    }
  };
  // Sketches of curves alone too: a profile of curves of several sketches
  // (mitcad#3447).
  def.enabled = [&context] { return hasProfiles(context) || hasSketches(context, true); };
  def.previewReported = takeSweepPath;

  def.build = [](const CommandState& state, const CommandContext& context) {
    Built result;
    // Points as profiles (mitcad#4115) apart from the profiles and curves.
    Selection profiles;
    QJsonArray points;
    for (const SelectionItem& item : state.items(QStringLiteral("profiles"))) {
      if (kPointKinds.testFlag(item.kind)) {
        points.append(item.reference());
      } else {
        profiles.append(item);
      }
    }
    if (profiles.isEmpty()) {
      return Built::asking(QObject::tr("Select a profile beside the points: a point is a profile only at an end "
                                       "of the path."),
                           QStringLiteral("profiles"));
    }
    // Sketch curves alone, of one sketch or several (mitcad#3447): a
    // profile of curves, which the model joins and cuts at their joins.
    const bool ofCurves = sketchCurvesAlone(profiles);
    if (!ofCurves && std::any_of(profiles.begin(), profiles.end(), [](const SelectionItem& item) {
          return item.kind == SelectKind::SketchCurve;
        })) {
      return Built::failure(QObject::tr("Select profiles or sketch curves, not both."), QStringLiteral("profiles"));
    }
    if (!ofCurves && oneSketch(profiles, result, QStringLiteral("profiles"), context).isEmpty()) {
      return result;
    }
    // A 3D sketch's loops out of its sketch plane (mitcad#7383): a profile
    // of their curves.
    QJsonArray loops;
    if (!ofCurves) {
      if (const QString refused = spatialLoopEntries(profiles, state, context, loops); !refused.isEmpty()) {
        return Built::failure(refused, QStringLiteral("profiles"));
      }
    }
    const bool chain = state.checked(QStringLiteral("chain"));
    const Selection& along = state.items(QStringLiteral("path"));
    const QJsonValue path = joinsSources(along)
                                ? QJsonValue(joinedPathOf(along, chain))
                                : pathOfInput(state, QStringLiteral("path"), chain, result, context);
    if (!result.error.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sweep")},
                  {QStringLiteral("path"), path},
                  {QStringLiteral("extent"), pathExtent(state, true)}};
    // Curves of other components the path and the rails run along
    // (mitcad#5438).
    QJsonObject datumLinks;
    addPathLinks(state.items(QStringLiteral("path")), context, state.object(kKeptPathLinks), datumLinks);
    // Each sketch's curves as picked, unchained (mitcad#3447).
    if (!loops.isEmpty()) {
      result.def.insert(QStringLiteral("profile_curves"), loops);
    } else {
      result.def.insert(ofCurves ? QStringLiteral("profile_curves") : QStringLiteral("profiles"),
                        ofCurves ? profileCurvesOf(profiles, false) : profileRefsOf(profiles, state, context));
    }
    if (!points.isEmpty()) {
      result.def.insert(QStringLiteral("profile_points"), points);
    }
    if (state.choice(QStringLiteral("type")) == QStringLiteral("rail")) {
      const QJsonValue rail = pathOfInput(state, QStringLiteral("rail"), chain, result, context);
      if (!result.error.isEmpty()) {
        return result;
      }
      result.def.insert(QStringLiteral("guide_rail"), rail);
      addPathLinks(state.items(QStringLiteral("rail")), context, state.object(kKeptPathLinks), datumLinks);
      result.def.insert(QStringLiteral("profile_scaling"), state.choice(QStringLiteral("scaling")));
      if (state.choice(QStringLiteral("rail_point")) == QStringLiteral("plane")) {
        result.def.insert(QStringLiteral("rail_point"), QStringLiteral("plane"));
      }
      if (!state.items(QStringLiteral("rail2")).isEmpty()) {
        const QJsonValue rail2 = pathOfInput(state, QStringLiteral("rail2"), chain, result, context);
        if (!result.error.isEmpty()) {
          return result;
        }
        result.def.insert(QStringLiteral("guide_rail2"), rail2);
        addPathLinks(state.items(QStringLiteral("rail2")), context, state.object(kKeptPathLinks), datumLinks);
      }
    } else if (state.choice(QStringLiteral("type")) == QStringLiteral("surface")) {
      QJsonArray faces;
      for (const SelectionItem& item : state.items(QStringLiteral("surfaces"))) {
        faces.append(item.reference());
      }
      result.def.insert(QStringLiteral("guide_surfaces"), faces);
    } else {
      result.def.insert(QStringLiteral("orientation"), state.choice(QStringLiteral("orientation")));
      if (nonZero(state, QStringLiteral("taper"))) {
        result.def.insert(QStringLiteral("taper_angle"), state.expression(QStringLiteral("taper")));
      }
      if (nonZero(state, QStringLiteral("twist"))) {
        result.def.insert(QStringLiteral("twist_angle"), state.expression(QStringLiteral("twist")));
      }
      const double scale = state.value(QStringLiteral("end_scale"));
      if (std::isfinite(scale) && scale != 1.0) {
        result.def.insert(QStringLiteral("end_scale"), state.expression(QStringLiteral("end_scale")));
      }
      // An edited sweep's frame and fixed binormal (mitcad#543: the
      // imports' pipe modes), which the panel does not show, kept as they
      // are while it stays perpendicular.
      const QJsonObject kept = state.object(QStringLiteral("kept"));
      if (state.choice(QStringLiteral("orientation")) == QStringLiteral("perpendicular")) {
        for (const QString& key : {QStringLiteral("frame"), QStringLiteral("binormal")}) {
          if (kept.contains(key)) {
            result.def.insert(key, kept.value(key));
          }
        }
        // An auxiliary curve of another component keeps its link
        // (mitcad#5456).
        addFrameLink(kept.value(QStringLiteral("frame")).toObject(), state.object(kKeptPathLinks), datumLinks);
      }
    }
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    if (!datumLinks.isEmpty()) {
      result.def.insert(QStringLiteral("datum_links"), datumLinks);
    }
    addOperation(result.def, state);
    addKeepAppearances(result.def, state);
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadProfiles(state, QStringLiteral("profiles"), feature.value(QStringLiteral("profiles")).toArray());
    // A 3D sketch's loops out of its sketch plane (mitcad#7383), else a
    // profile of curves (mitcad#3447).
    const QJsonValue profileCurves = feature.value(QStringLiteral("profile_curves"));
    if (const auto loops = spatialLoopItems(profileCurves, context)) {
      state.setItems(QStringLiteral("profiles"), *loops);
      keepProfileLinks(state, profileCurves.toArray());
    } else if (const auto curves = profileCurvesItems(profileCurves, context)) {
      state.setItems(QStringLiteral("profiles"), *curves);
    }
    // Points as profiles (mitcad#4115), after the profiles.
    const QJsonArray points = feature.value(QStringLiteral("profile_points")).toArray();
    if (!points.isEmpty()) {
      Selection picks = state.items(QStringLiteral("profiles"));
      for (const QJsonValue& point : points) {
        picks.append(itemOf(point, context));
      }
      state.setItems(QStringLiteral("profiles"), picks);
    }
    const QJsonValue path = feature.value(QStringLiteral("path"));
    if (const auto joined = joinedPathItems(path, context)) {
      state.setItems(QStringLiteral("path"), *joined);
      state.setChecked(QStringLiteral("chain"), path.toObject().value(QStringLiteral("chain")).toBool());
    } else {
      loadOpenPath(path, state, QStringLiteral("path"), context);
    }
    // Curves of other components back where they were picked (mitcad#5438).
    const QJsonObject datumLinks = feature.value(QStringLiteral("datum_links")).toObject();
    unlinkPath(state, QStringLiteral("path"), datumLinks);
    if (feature.contains(QStringLiteral("guide_rail"))) {
      state.setChoice(QStringLiteral("type"), QStringLiteral("rail"));
      const bool openEdges = state.checked(QStringLiteral("chain"));
      loadOpenPath(feature.value(QStringLiteral("guide_rail")), state, QStringLiteral("rail"), context);
      unlinkPath(state, QStringLiteral("rail"), datumLinks);
      state.setChoice(QStringLiteral("scaling"),
                      feature.value(QStringLiteral("profile_scaling")).toString(QStringLiteral("scale")));
      state.setChoice(QStringLiteral("rail_point"),
                      feature.value(QStringLiteral("rail_point")).toString(QStringLiteral("fraction")));
      if (feature.contains(QStringLiteral("guide_rail2"))) {
        loadOpenPath(feature.value(QStringLiteral("guide_rail2")), state, QStringLiteral("rail2"), context);
        unlinkPath(state, QStringLiteral("rail2"), datumLinks);
      }
      state.setChecked(QStringLiteral("chain"), sweepChain(feature, openEdges).value_or(true));
    }
    if (feature.contains(QStringLiteral("end_scale"))) {
      loadCount(state, QStringLiteral("end_scale"), feature.value(QStringLiteral("end_scale")), feature, context);
    }
    if (feature.contains(QStringLiteral("guide_surfaces"))) {
      state.setChoice(QStringLiteral("type"), QStringLiteral("surface"));
      Selection faces;
      for (const QJsonValue& face : feature.value(QStringLiteral("guide_surfaces")).toArray()) {
        faces.append(itemOf(face, context));
      }
      state.setItems(QStringLiteral("surfaces"), faces);
    }
    state.setChoice(QStringLiteral("orientation"),
                    feature.value(QStringLiteral("orientation")).toString(QStringLiteral("perpendicular")));
    loadValue(state, QStringLiteral("taper"), feature.value(QStringLiteral("taper_angle")), feature, context);
    loadValue(state, QStringLiteral("twist"), feature.value(QStringLiteral("twist_angle")), feature, context);
    loadPathExtent(feature.value(QStringLiteral("extent")).toObject(), state, feature, context);
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    loadOperation(feature, state);
    loadKeepAppearances(feature, state);
    // The frame and the fixed binormal, kept for `build` (mitcad#543).
    QJsonObject kept;
    for (const QString& key : {QStringLiteral("frame"), QStringLiteral("binormal")}) {
      if (feature.contains(key)) {
        kept.insert(key, feature.value(key));
      }
    }
    state.setObject(QStringLiteral("kept"), kept);
    // The links, for the kept frame's auxiliary curve (mitcad#5456).
    state.setObject(kKeptPathLinks, datumLinks);
    if (!kept.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Sweep: keeps %1")
                                .arg(QString::fromUtf8(QJsonDocument(kept).toJson(QJsonDocument::Compact)));
    }
  };

  // A rail with twist or taper (ignored by the model) and a chained path
  // with an unchained rail cannot be shown with one Chain Selection.
  def.canEdit = [&context](const QJsonObject& feature) {
    // A surface is the SURFACE group's to edit (mitcad#455).
    if (feature.value(QStringLiteral("surface")).toBool()) {
      return false;
    }
    // A body face as the profile (mitcad#543, the imports') is not in the
    // panel, whose profiles are a sketch's.
    if (feature.contains(QStringLiteral("profile_face"))) {
      return false;
    }
    // A profile of curves (mitcad#3447): its curves as picked, unchained
    // and without portions to keep, which only the model's commands set; or
    // a 3D sketch's loops out of its sketch plane (mitcad#7383).
    if (feature.contains(QStringLiteral("profile_curves")) &&
        !spatialLoopItems(feature.value(QStringLiteral("profile_curves")), context)) {
      bool chained = false;
      const auto curves = profileCurvesItems(feature.value(QStringLiteral("profile_curves")), context, &chained);
      if (!curves || chained) {
        return false;
      }
    }
    const QJsonValue path = feature.value(QStringLiteral("path"));
    if (!openPathEditable(path, context) && !joinedPathItems(path, context)) {
      return false;
    }
    if (feature.contains(QStringLiteral("guide_rail"))) {
      const QJsonValue second = feature.value(QStringLiteral("guide_rail2"));
      if (second.isObject() && !openPathEditable(second, context)) {
        return false;
      }
      return openPathEditable(feature.value(QStringLiteral("guide_rail")), context) && sweepChain(feature, true).has_value() &&
             !feature.contains(QStringLiteral("twist_angle")) && !feature.contains(QStringLiteral("taper_angle"));
    }
    // Guide surfaces ignore twist and taper, which the panel would hide.
    if (feature.contains(QStringLiteral("guide_surfaces"))) {
      return !feature.contains(QStringLiteral("twist_angle")) && !feature.contains(QStringLiteral("taper_angle"));
    }
    return true;
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    // A profile of curves (mitcad#3447) says so.
    return QStringLiteral("Added sweep (%1) along %2 curve(s)%3")
        .arg(label(kOperations, state.choice(QStringLiteral("operation"))))
        .arg(state.items(QStringLiteral("path")).size())
        .arg(sketchCurvesAlone(state.items(QStringLiteral("profiles"))) ? QStringLiteral(", of sketch curves")
                                                                        : QString());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Loft

namespace {

// End conditions as the first or last section takes them
// (loftEndChoices, LoftEnds.cpp; at a chain of a body's edges since
// mitcad#3822); before any section, a profile's.
const QString kPerpendicular = QStringLiteral("perpendicular");
const Choices kProfileEnds = {{QStringLiteral("free"), QStringLiteral("Free")},
                              {QStringLiteral("direction"), QStringLiteral("Direction")},
                              {kPerpendicular, QStringLiteral("Perpendicular to Face")}};

const QString kRails = QStringLiteral("rails");

// Tangent Edges (mitcad#2162): a section's edges that meet tangentially
// joined into one smooth face (Merge, a new loft's default) or each its own
// face (Keep, a loft saved before the choice).
const QString kTangentEdges = QStringLiteral("tangent_edges");
const Choices kTangentEdgesChoices = {{QStringLiteral("merge"), QStringLiteral("Merge")},
                                      {QStringLiteral("keep"), QStringLiteral("Keep")}};

QString endKey(bool last, const char* field) {
  return QStringLiteral("%1_%2").arg(last ? QStringLiteral("end") : QStringLiteral("start"),
                                     QLatin1String(field));
}

// The conditions the first (or the last) section takes.
const Choices& endChoices(const CommandState& state, bool last) { return loftEndChoices(state, last); }

// The condition chosen at an end if its section takes it, else empty.
QString endCondition(const CommandState& state, bool last) {
  const QString chosen = state.choice(endKey(last, "condition"));
  for (const auto& [value, label] : endChoices(state, last)) {
    if (value == chosen) {
      return chosen;
    }
  }
  return {};
}

bool imposes(const QString& condition) {
  return !condition.isEmpty() && condition != QStringLiteral("free") && condition != QStringLiteral("point_sharp");
}

// The condition, its takeoff angle and weight at one end.
QVector<InputDef> endInputs(bool last) {
  const auto is = [last](auto test) {
    return [last, test](const CommandState& state) { return test(endCondition(state, last)); };
  };
  return {
      choiceInput(endKey(last, "condition"), last ? QObject::tr("End Condition") : QObject::tr("Start Condition"),
                  kProfileEnds, QStringLiteral("free"))
          // In the interface language (mitcad#3938).
          .withChoices([last](const CommandState& state) { return shownChoices(endChoices(state, last)); })
          .withTooltip(QObject::tr("How the loft leaves the section: free, a direction, tangent, smooth, perpendicular "
                                   "or a tip")),
      // Perpendicular to Face (mitcad#2345): the face to leave at right
      // angles; none, the face or plane the section lies on. Tangent to
      // Face at a chain of edges (mitcad#4438): the face to continue across
      // them; none, the face the edges bound.
      selectionInput(endKey(last, "face"), QObject::tr("Face"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("The face to leave at right angles or to continue; none: the section's own "
                                   "face"))
          .withVisible([last](const CommandState& state) {
            return loftEndTakesFace(state, last, endCondition(state, last));
          }),
      valueInput(endKey(last, "angle"), QObject::tr("Takeoff Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("From the profile's normal, outwards for a positive angle"))
          .withVisible(is([](const QString& c) { return c == QStringLiteral("direction"); })),
      valueInput(endKey(last, "weight"), QObject::tr("Takeoff Weight"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("How far the takeoff reaches, from 0 to 10; 1 leaves at about the pace the "
                                   "sections are apart"))
          .withVisible(is([](const QString& c) { return imposes(c); })),
  };
}

// The sections of Loft's Profiles (mitcad#3447): each pick a section of
// its own, but sketch curves picked one after another are one section, a
// profile of curves, while their sketches lie on one plane
// (sketchesOnOnePlane: the same sketch, or planar sketches on one plane);
// a curve of a sketch on another plane starts the next section.
QVector<Selection> loftProfileGroups(const Selection& picks, const CommandContext& context) {
  QVector<Selection> groups;
  for (const SelectionItem& item : picks) {
    if (item.kind == SelectKind::SketchCurve && !groups.isEmpty()) {
      const SelectionItem& first = groups.last().first();
      if (first.kind == SelectKind::SketchCurve && sketchesOnOnePlane(first.owner, item.owner, context)) {
        groups.last().append(item);
        continue;
      }
    }
    groups.append(Selection{item});
  }
  return groups;
}

// The picks of a section of a loft's definition, as Profiles list them: a
// profile, a face or a point, or a profile of curves' curves (mitcad#3447);
// none for a profile of curves the panel cannot show (chained, or with
// portions to keep).
std::optional<Selection> loftSectionPicks(const QJsonObject& section, const CommandContext& context) {
  const QString type = str(section, "type");
  if (type == QStringLiteral("profile")) {
    // Another component's region where its link saw it (mitcad#3553).
    return profilesOf(QJsonArray{section});
  }
  if (type == QStringLiteral("face")) {
    return Selection{itemOf(QJsonObject{{QStringLiteral("body"), section.value(QStringLiteral("body"))},
                                        {QStringLiteral("face"), section.value(QStringLiteral("face"))}},
                            context)};
  }
  if (type == QStringLiteral("profile_curves")) {
    // A 3D sketch's loop out of its sketch plane, one pick (mitcad#7383).
    if (const auto loops = spatialLoopItems(section.value(QStringLiteral("entries")), context);
        loops && loops->size() == 1) {
      return loops;
    }
    bool chained = false;
    const auto curves = profileCurvesItems(section.value(QStringLiteral("entries")), context, &chained);
    if (!curves || chained) {
      return std::nullopt;
    }
    return curves;
  }
  return Selection{itemOf(section.value(QStringLiteral("point")), context)};
}

// What an edited loft keeps that the panel's controls do not hold
// (mitcad#4625, LoftEdit.hpp): each rail's and the centre line's own chain
// flag and direction, and the saved sections' boundaries.
const QString kKeptPaths = QStringLiteral("kept_paths");
const QString kKeptSections = QStringLiteral("kept_sections");

// What the Loft panel shows of a saved loft's inputs (loftEditBlocker):
// sections whose picks it lists, a point it can pick among them, and rails
// and a centre line of curves or edges it lists.
LoftInputChecks loftInputChecks(const CommandContext& context) {
  LoftInputChecks checks;
  checks.section = [&context](const QJsonObject& section) {
    if (str(section, "type") == QStringLiteral("point") &&
        !isShowable(section.value(QStringLiteral("point")), context)) {
      return false;
    }
    // A profile of curves (mitcad#3447): its curves as picked, unchained
    // and without portions to keep, which only the model's commands set.
    return loftSectionPicks(section, context).has_value();
  };
  // A rail's row takes no free edges: one with them is kept as saved.
  checks.rail = [&context](const QJsonValue& path) {
    return !hasOpenEdges(path) && pathEditable(path) && pathItems(path, context).has_value();
  };
  checks.centerline = [&context](const QJsonValue& path) {
    return openPathEditable(path, context) && edgePathItems(path, context).has_value();
  };
  return checks;
}

// The sections of the Profiles picks: an edited loft's saved sections
// whole (keptSectionGroups), the rest as a new loft groups them.
QVector<Selection> loftSections(const CommandState& state, const CommandContext& context) {
  return keptSectionGroups(state.items(QStringLiteral("sections")),
                           state.object(kKeptSections).value(QStringLiteral("groups")).toArray(),
                           [&context](const Selection& picks) { return loftProfileGroups(picks, context); });
}

// Keep Opening (mitcad#5928): two faces' openings lofted through as well.
const QString kKeepOpening = QStringLiteral("keep_opening");

// Whether the panel offers Keep Opening: two sections, each a face (the
// panel takes planar ones), no guide, not Closed, and free ends or a
// Tangent end at one of them. Whether each face has one opening the model
// tells, naming the section.
bool keepOpeningOffered(const CommandState& state, const CommandContext& context) {
  const QVector<Selection> groups = loftSections(state, context);
  if (groups.size() != 2) {
    return false;
  }
  for (const Selection& group : groups) {
    if (group.size() != 1 || group.first().kind != SelectKind::Face) {
      return false;
    }
  }
  if (state.choice(QStringLiteral("guide")) != QStringLiteral("none") || state.checked(QStringLiteral("closed"))) {
    return false;
  }
  const QString start = endCondition(state, false);
  const QString end = endCondition(state, true);
  const auto freeEnd = [](const QString& condition) {
    return condition.isEmpty() || condition == QStringLiteral("free");
  };
  const auto tangentEnd = [](const QString& condition) { return condition == QStringLiteral("tangent"); };
  return (freeEnd(start) && freeEnd(end)) || (freeEnd(start) && tangentEnd(end)) ||
         (tangentEnd(start) && freeEnd(end));
}

// Loft's Centerline: a path input without Chain Selection of its own
// (mitcad#1550), whose centre line kept as saved gives way to curves picked
// (mitcad#4669).
InputDef loftCenterlineInput(const CommandContext& context, std::function<bool(const CommandState&)> shown) {
  InputDef input = pathInputs(QStringLiteral("centerline"), QObject::tr("Centerline"), context, std::move(shown),
                              QString())
                       .first();
  input.onChange = replacingKept(QStringLiteral("centerline"), QString(), input.onChange);
  return input;
}

// The saved link of the curve a kept path runs along (mitcad#4669), from
// the edited loft's `datum_links`, as a kept auxiliary curve's.
void addKeptPathLink(const QJsonValue& path, const QJsonObject& keptLinks, QJsonObject& datumLinks) {
  addFrameLink(QJsonObject{{QStringLiteral("type"), QStringLiteral("auxiliary")}, {QStringLiteral("curve"), path}},
               keptLinks, datumLinks);
}

} // namespace

// --- A loft's end conditions, shared with Surface Loft (mitcad#2345)

QVector<InputDef> loftEndInputs(bool last) { return endInputs(last); }

void addLoftEnds(QJsonObject& def, const CommandState& state) {
  for (const bool last : {false, true}) {
    const QString condition = endCondition(state, last);
    if (!imposes(condition)) {
      continue;
    }
    QJsonObject end{{QStringLiteral("type"), condition},
                    {QStringLiteral("weight"), state.expression(endKey(last, "weight"))}};
    if (condition == QStringLiteral("direction")) {
      end.insert(QStringLiteral("angle"), state.expression(endKey(last, "angle")));
    }
    // The face picked for Perpendicular to Face, and for Tangent to Face at
    // a chain of edges (mitcad#4438); none, the section's own.
    const Selection& face = state.items(endKey(last, "face"));
    if (loftEndTakesFace(state, last, condition) && !face.isEmpty()) {
      end.insert(QStringLiteral("face"),
                 QJsonObject{{QStringLiteral("body"), face.first().owner}, {QStringLiteral("face"), face.first().name}});
    }
    // An edited end's keys the panel does not show, such as a Direction
    // end's fit to the imported surface, while it keeps its condition
    // (mitcad#2885).
    addKeptLoftEnd(end, state, endKey(last, "condition"));
    def.insert(endKey(last, "condition"), end);
  }
}

QString loftEndsConflict(const CommandState& state, QString* input) {
  for (const bool last : {false, true}) {
    if (!imposes(endCondition(state, last))) {
      continue;
    }
    if (input != nullptr) {
      *input = endKey(last, "condition");
    }
    if (state.checked(QStringLiteral("closed"))) {
      return QObject::tr("A closed loft takes no start or end condition: choose Free, or clear Closed.");
    }
    if (state.checked(QStringLiteral("ruled"))) {
      return QObject::tr("A ruled loft takes no start or end condition: choose Free, or clear Ruled.");
    }
  }
  return QString();
}

void loadLoftEnds(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  for (const bool last : {false, true}) {
    const QJsonObject end = feature.value(endKey(last, "condition")).toObject();
    // The whole end, for `addLoftEnds` to keep what the panel does not show
    // (mitcad#2885).
    keepLoftEnd(state, endKey(last, "condition"), end);
    const QString type = str(end, "type");
    if (type.isEmpty()) {
      continue;
    }
    state.setChoice(endKey(last, "condition"), type);
    loadValue(state, endKey(last, "weight"), end.value(QStringLiteral("weight")), feature, context);
    loadValue(state, endKey(last, "angle"), end.value(QStringLiteral("angle")), feature, context);
    const QJsonObject face = end.value(QStringLiteral("face")).toObject();
    if (!face.isEmpty()) {
      state.setItems(endKey(last, "face"), {itemOf(face, context)});
    }
  }
}

CommandDef loftCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.loft");
  def.name = QObject::tr("Loft");
  def.icon = QStringLiteral("loft");
  def.tooltip = QObject::tr("A solid through sections in order: profiles, faces, and points at "
                            "the ends");
  def.keywords = {QStringLiteral("blend"), QStringLiteral("sections"), QStringLiteral("transition")};
  def.featureType = QStringLiteral("loft");
  const auto guide = [](const char* type) { return choiceIs(QStringLiteral("guide"), QString::fromLatin1(type)); };
  def.inputs = {
      // Sketch curves too (mitcad#3447): those picked one after another on
      // one plane are one section, a profile of curves of one sketch or
      // several (loftProfileGroups). A 3D sketch's curves in its sketch
      // plane.
      // A curve feature's curve clicked is refused with what to use
      // instead (mitcad#5021, solidCurveFeatureHint).
      selectionInput(QStringLiteral("sections"), QObject::tr("Profiles"),
                     SelectKind::Profile | SelectKind::SketchCurve | SelectKind::Face | SelectKind::Feature |
                         kPointKinds,
                     2, 0)
          .withTooltip(QObject::tr("Sections in order; curves picked together on one plane are one section; "
                                   "points first or last"))
          .withAccepts([&context](const SelectionItem& item) {
            return item.kind != SelectKind::Feature &&
                   (item.kind != SelectKind::Face || item.geometry == QStringLiteral("plane")) &&
                   planeCurveTakes(item, context);
          })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            if (item.kind == SelectKind::Feature) {
              return isFeatureCurve(item) ? solidCurveFeatureHint(QObject::tr("Surface Loft")) : QString();
            }
            return profileCurveRefusal(item, context);
          })
          // A 3D sketch's closed flat loops out of its sketch plane too,
          // each a section of its own (mitcad#7383).
          .withSpatialLoops()
          // A region under the cursor before a curve across it: a rail
          // through the sections.
          .withCurvesBehindProfiles()
          .withOrdered()
          // The sections' sketches for Section Sketches (mitcad#4669).
          .withOnChange([](CommandState& state, const CommandContext& model) { noteLoftSectionSketches(state, model); }),
      // Keep Opening (mitcad#5928), below Profiles: offered for two faces
      // with free ends or one Tangent end (keepOpeningOffered).
      checkInput(kKeepOpening, QObject::tr("Keep Opening"), false)
          .withTooltip(QObject::tr("Loft the opening of each face through as well, so that the loft is hollow"))
          .withVisible(askedWhenIdle(
              context, [&context](const CommandState& state) { return keepOpeningOffered(state, context); })),
      // A section's sketch opened without leaving the panel (mitcad#4669).
      loftSectionSketchesInput(QStringLiteral("solid.loft")),
  };
  def.inputs += endInputs(false);
  def.inputs += endInputs(true);
  def.inputs += {
      choiceInput(QStringLiteral("guide"), QObject::tr("Guide Type"),
                  {{QStringLiteral("none"), QStringLiteral("None")},
                   {QStringLiteral("rails"), QStringLiteral("Rails")},
                   {QStringLiteral("centerline"), QStringLiteral("Centerline")}},
                  QStringLiteral("none"))
          .withTooltip(QObject::tr("None, Rails the sections follow, or a Centerline the loft runs along")),
      // A 3D sketch's curves too, or its route whole from the Browser
      // (mitcad#1550).
      listInput(kRails, QObject::tr("Rails"),
                {selectionInput(QStringLiteral("path"), QObject::tr("Rail"), kPathKinds | SelectKind::Sketch, 1, 0)
                     .withTooltip(QObject::tr("Sketch or 3D sketch curves or edges joined end to end, meeting "
                                              "every section"))
                     .withAccepts([&context](const SelectionItem& item) { return pathTakes(item, context); })
                     .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
                       return pathRefusal(item, context);
                     })
                     // A rail kept as saved gives way to curves picked in
                     // its row (mitcad#4669).
                     .withOnChange(replacingKept(QStringLiteral("path"), kRails, nullptr))},
                QObject::tr("Add Rail"), QObject::tr("Rail %1"))
          .withVisible(guide("rails")),
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("Also take the curves joined to the selected ones"))
          .withVisible(guide("rails")),
      loftCenterlineInput(context, guide("centerline")),
      checkInput(QStringLiteral("closed"), QObject::tr("Closed"), false)
          .withTooltip(QObject::tr("From the last section back to the first")),
      checkInput(QStringLiteral("ruled"), QObject::tr("Ruled"), false)
          .withTooltip(QObject::tr("Straight between neighboring sections")),
      choiceInput(kTangentEdges, QObject::tr("Tangent Edges"), kTangentEdgesChoices, QStringLiteral("merge"))
          .withTooltip(QObject::tr("Merge: a section's smoothly joined edges make one face; Keep: a face per edge")),
      // Which point of each section meets which (mitcad#4669): rails match
      // the sections themselves.
      loftMatchingInput([](const CommandState& state) { return state.choice(QStringLiteral("guide")) != kRails; }),
      // The inner sections crossed at right angles (mitcad#4669): not along
      // a center line, nor ruled; along rails that cross them so
      // (mitcad#6198).
      loftTangentSectionsInput(SelectKind::Profile | SelectKind::SketchCurve | SelectKind::Face,
                               [](const CommandState& state) {
                                 return state.choice(QStringLiteral("guide")) != QStringLiteral("centerline") &&
                                        !state.checked(QStringLiteral("ruled"));
                               })
          .withSpatialLoops(),
  };
  def.inputs += operationInputs();
  // Keep Appearances of a join (mitcad#5765).
  def.inputs.append(keepAppearancesInput());
  // Sketches of curves alone too: sections of curves of several sketches
  // (mitcad#3447).
  def.enabled = [&context] { return hasProfiles(context) || hasSketches(context, true) || hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext& context) {
    Built result;
    QJsonArray sections;
    // Curves of one section count as one (mitcad#3447): a loft needs two.
    // An edited loft's sections stay as saved (mitcad#4625).
    const QVector<Selection> groups = loftSections(state, context);
    if (groups.size() < 2) {
      return Built::asking(QObject::tr("Select the next section: a profile, a face, a point, or sketch curves "
                                       "on another plane."),
                           QStringLiteral("sections"));
    }
    for (const Selection& group : groups) {
      const SelectionItem& item = group.first();
      // A section the panel cannot show, kept as saved (mitcad#4669).
      if (isKeptInput(item)) {
        sections.append(keptInputValue(item));
        continue;
      }
      switch (item.kind) {
      case SelectKind::SketchCurve:
        // A profile of curves (mitcad#3447): each sketch's curves as
        // picked, unchained.
        sections.append(QJsonObject{{QStringLiteral("type"), QStringLiteral("profile_curves")},
                                    {QStringLiteral("entries"), profileCurvesOf(group, false)}});
        break;
      case SelectKind::Profile: {
        // A 3D sketch's loop out of its sketch plane: a section of its
        // curves (mitcad#7383).
        QJsonArray loops;
        if (const QString refused = spatialLoopEntries(Selection{item}, state, context, loops); !refused.isEmpty()) {
          return Built::failure(refused, QStringLiteral("sections"));
        }
        if (!loops.isEmpty()) {
          sections.append(QJsonObject{{QStringLiteral("type"), QStringLiteral("profile_curves")},
                                      {QStringLiteral("entries"), loops}});
          break;
        }
        QJsonObject section{{QStringLiteral("type"), QStringLiteral("profile")},
                            {QStringLiteral("sketch"), item.owner},
                            {QStringLiteral("region"), item.name}};
        // A region of another component's sketch by its link (mitcad#3553).
        const QJsonObject ref = profileRefsOf(Selection{item}, state, context).first().toObject();
        if (ref.contains(QStringLiteral("link"))) {
          section.insert(QStringLiteral("link"), ref.value(QStringLiteral("link")));
        }
        sections.append(section);
        break;
      }
      case SelectKind::Face:
        sections.append(QJsonObject{{QStringLiteral("type"), QStringLiteral("face")},
                                    {QStringLiteral("body"), item.owner},
                                    {QStringLiteral("face"), item.name}});
        break;
      default:
        sections.append(QJsonObject{{QStringLiteral("type"), QStringLiteral("point")},
                                    {QStringLiteral("point"), item.reference()}});
        break;
      }
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("loft")}, {QStringLiteral("sections"), sections}};
    addLoftEnds(result.def, state);
    // A condition Closed or Ruled excludes, said in the panel (mitcad#4625).
    QString endInput;
    const QString endsConflict = loftEndsConflict(state, &endInput);
    if (!endsConflict.isEmpty()) {
      return Built::failure(endsConflict, endInput);
    }
    const QString guide = state.choice(QStringLiteral("guide"));
    const QJsonObject keptPaths = state.object(kKeptPaths);
    // Curves of other components the rails or the centre line run along
    // (mitcad#5456), as the Pipe and Sweep panels write them.
    QJsonObject datumLinks;
    if (guide == QStringLiteral("rails")) {
      const bool chain = state.checked(QStringLiteral("chain"));
      QJsonArray rails;
      for (int i = 0; i < state.rows(kRails); ++i) {
        const QString key = CommandState::rowKey(kRails, i, QStringLiteral("path"));
        const Selection row = state.row(kRails, i).items(QStringLiteral("path"));
        // A rail the panel cannot show, kept as saved while it stays alone
        // in its row; picks beside it replace it (mitcad#4669).
        const QJsonValue kept = keptAlone(row);
        if (!kept.isUndefined()) {
          rails.append(kept);
          addKeptPathLink(kept, state.object(kKeptPathLinks), datumLinks);
          continue;
        }
        const Selection picks = withoutKept(row);
        // A 3D sketch's curves in their typed form (mitcad#1550), running
        // as an edited rail ran; an edited rail chained and turned as it
        // was saved while its picks stay (mitcad#4625).
        QJsonValue rail =
            pathOf(picks, pathChainFlag(keptPaths, picks, chain), result, key, context, keptPathReversed(state, key));
        if (!result.error.isEmpty()) {
          return result;
        }
        addKeptReversed(rail, keptPaths, picks);
        rails.append(rail);
        addPathLinks(picks, context, state.object(kKeptPathLinks), datumLinks);
      }
      result.def.insert(kRails, rails);
    } else if (guide == QStringLiteral("centerline")) {
      const QString id = QStringLiteral("centerline");
      // No Chain Selection of its own: unchained, or as an edited centre
      // line was saved while its picks stay (mitcad#4625). One the panel
      // cannot show stays as saved while it is alone (mitcad#4669).
      const QJsonValue keptLine = keptAlone(state.items(id));
      if (!keptLine.isUndefined()) {
        result.def.insert(QStringLiteral("centerline"), keptLine);
        addKeptPathLink(keptLine, state.object(kKeptPathLinks), datumLinks);
      } else {
        const Selection picks = withoutKept(state.items(id));
        QJsonValue line =
            edgePathOf(picks, pathSavedChain(keptPaths, picks), result, id, context, pathReversed(state, id));
        if (!result.error.isEmpty()) {
          return result;
        }
        addKeptReversed(line, keptPaths, picks);
        result.def.insert(QStringLiteral("centerline"), line);
        addPathLinks(picks, context, state.object(kKeptPathLinks), datumLinks);
      }
      // An edited loft's frame and orientation along the centre line
      // (mitcad#543, mitcad#547: the imports' pipe modes), which the panel
      // does not show, kept as they are.
      const QJsonObject kept = state.object(QStringLiteral("kept"));
      for (const QString& key : {QStringLiteral("frame"), QStringLiteral("orientation")}) {
        if (kept.contains(key)) {
          result.def.insert(key, kept.value(key));
        }
      }
      // An auxiliary curve of another component keeps its link.
      addFrameLink(kept.value(QStringLiteral("frame")).toObject(), state.object(kKeptPathLinks), datumLinks);
    }
    if (!datumLinks.isEmpty()) {
      result.def.insert(QStringLiteral("datum_links"), datumLinks);
    }
    if (state.checked(QStringLiteral("closed"))) {
      result.def.insert(QStringLiteral("closed"), true);
    }
    if (state.checked(QStringLiteral("ruled"))) {
      result.def.insert(QStringLiteral("ruled"), true);
    }
    // Keep is the field left out (mitcad#2162).
    if (state.choice(kTangentEdges) == QStringLiteral("merge")) {
      result.def.insert(kTangentEdges, QStringLiteral("merge"));
    }
    // Keep Opening (mitcad#5928), only where the panel offers it; off is
    // the field left out.
    if (state.checked(kKeepOpening) && keepOpeningOffered(state, context)) {
      result.def.insert(kKeepOpening, true);
    }
    // Matching Points where shown, Tangent Sections where shown
    // (mitcad#4669).
    if (!addLoftMatching(result.def, state, groups, guide != kRails,
                         guide != QStringLiteral("centerline") && !state.checked(QStringLiteral("ruled")), result)) {
      return result;
    }
    addOperation(result.def, state);
    addKeepAppearances(result.def, state);
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    // A profile of curves as its curves (mitcad#3447); one the panel
    // cannot show (a point given as coordinates, a profile of curves
    // chained or with portions) a kept pick, written as saved while it
    // stays (mitcad#4669).
    const LoftInputChecks checks = loftInputChecks(context);
    Selection sections;
    QVector<Selection> saved;
    for (const QJsonValue& value : feature.value(QStringLiteral("sections")).toArray()) {
      const QJsonObject section = value.toObject();
      const auto items = checks.section(section) ? loftSectionPicks(section, context) : std::nullopt;
      const Selection picks = items ? *items : Selection{keptSection(section)};
      if (!items) {
        qDebug().noquote() << QStringLiteral("Loft: profile %1 kept as saved").arg(saved.size() + 1);
      }
      sections += picks;
      saved.append(picks);
    }
    state.setItems(QStringLiteral("sections"), sections);
    // Each saved section stays one while its picks stay together
    // (mitcad#4625): two of curves on one plane would group as one.
    state.setObject(kKeptSections, QJsonObject{{QStringLiteral("groups"), sectionGroupKeys(saved)}});
    // Another component's regions' links (mitcad#3553); a 3D sketch's
    // loop out of its sketch plane names its sketch in its entry (mitcad#7383).
    QJsonArray refs;
    for (const QJsonValue& value : feature.value(QStringLiteral("sections")).toArray()) {
      const QJsonValue entries = value.toObject().value(QStringLiteral("entries"));
      refs.append(spatialLoopItems(entries, context) ? entries.toArray().at(0) : value);
    }
    keepProfileLinks(state, refs);
    loadLoftEnds(feature, state, context);
    // Each rail's, and the centre line's, own chain flag and direction
    // (mitcad#4625), for `build`.
    QJsonObject keptPaths;
    // Curves of other components back in the occurrences they were picked
    // at (mitcad#5456), before their picks are kept with their flags; the
    // links kept for the frame's auxiliary curve.
    const QJsonObject datumLinks = feature.value(QStringLiteral("datum_links")).toObject();
    state.setObject(kKeptPathLinks, datumLinks);
    const QJsonArray rails = feature.value(kRails).toArray();
    if (!rails.isEmpty()) {
      state.setChoice(QStringLiteral("guide"), QStringLiteral("rails"));
      state.setRows(kRails, static_cast<int>(rails.size()));
      bool chain = false;
      for (int i = 0; i < rails.size(); ++i) {
        bool chained = false;
        const QString key = CommandState::rowKey(kRails, i, QStringLiteral("path"));
        if (auto path = checks.rail(rails[i]) ? pathItems(rails[i], context, &chained) : std::nullopt) {
          relinkPicks(*path, datumLinks);
          state.setItems(key, *path);
          keepPathFlags(keptPaths, *path, rails[i]);
        } else {
          // A rail of fixed geometry, or of curves the panel cannot show:
          // its row's kept pick (mitcad#4669).
          state.setItems(key, {keptPath(rails[i])});
          qDebug().noquote() << QStringLiteral("Loft: rail %1 kept as saved").arg(i + 1);
        }
        // A 3D sketch's rail keeps its direction (mitcad#1550).
        keepPathDirection(rails[i], state, key);
        chain = chain || chained;
      }
      // Rails chained and not (mitcad#4625): Chain Selection on, each rail
      // written as saved until it or Chain Selection changes.
      state.setChecked(QStringLiteral("chain"), chain);
      keepPanelChain(keptPaths, chain);
    } else if (feature.contains(QStringLiteral("centerline"))) {
      state.setChoice(QStringLiteral("guide"), QStringLiteral("centerline"));
      const QJsonValue line = feature.value(QStringLiteral("centerline"));
      if (auto path = checks.centerline(line) ? edgePathItems(line, context) : std::nullopt) {
        relinkPicks(*path, datumLinks);
        state.setItems(QStringLiteral("centerline"), *path);
        keepPathFlags(keptPaths, *path, line);
      } else {
        // A centre line the panel cannot show, kept (mitcad#4669).
        state.setItems(QStringLiteral("centerline"), {keptPath(line)});
        qDebug().noquote() << QStringLiteral("Loft: the centerline kept as saved");
      }
      keepPathDirection(line, state, QStringLiteral("centerline"));
    }
    state.setObject(kKeptPaths, keptPaths);
    state.setChecked(QStringLiteral("closed"), feature.value(QStringLiteral("closed")).toBool());
    state.setChecked(QStringLiteral("ruled"), feature.value(QStringLiteral("ruled")).toBool());
    // Keep Opening (mitcad#5928); a loft without the field fills its faces.
    state.setChecked(kKeepOpening, feature.value(kKeepOpening).toBool());
    // A loft without the field keeps its tangent edges, as it was built.
    state.setChoice(kTangentEdges, feature.value(kTangentEdges).toString() == QStringLiteral("merge")
                                       ? QStringLiteral("merge")
                                       : QStringLiteral("keep"));
    loadOperation(feature, state);
    loadKeepAppearances(feature, state);
    // The frame and the orientation along the centre line, kept for
    // `build` (mitcad#547).
    QJsonObject kept;
    for (const QString& key : {QStringLiteral("frame"), QStringLiteral("orientation")}) {
      if (feature.contains(key)) {
        kept.insert(key, feature.value(key));
      }
    }
    state.setObject(QStringLiteral("kept"), kept);
    // The matches and the tangent sections, by the sections as the panel
    // groups them (mitcad#4669).
    loadLoftMatching(feature, state, context, loftSections(state, context));
  };

  // A surface is the SURFACE group's to edit (mitcad#455). Fixed points or
  // paths, and profiles of curves chained or with portions, are kept picks
  // of their inputs (load, mitcad#4669), so every solid loft opens. Rails
  // chained and not, and sections of curves next to each other on one
  // plane, the panel keeps as saved (load, mitcad#4625).
  def.canEdit = [](const QJsonObject& feature) { return loftPanelEdits(feature, LoftPanel::Solid); };

  // The connection lines of the preview drawn over the view (mitcad#4669).
  def.previewReported = takeLoftConnectionLines;
  def.viewLines = loftConnectionLines;

  def.describe = [](const CommandState& state, const CommandContext& model) {
    return QStringLiteral("Added loft (%1) through %2 sections")
        .arg(label(kOperations, state.choice(QStringLiteral("operation"))))
        .arg(loftSections(state, model).size());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Rib and Web

namespace {

// A rib's Direction Normal to Curves chosen while Depth Type is To Next
// (mitcad#2398): it runs a depth, so the rib then grows as Perpendicular to
// Chord.
bool ribNormalToNext(const CommandState& state) {
  return state.choice(QStringLiteral("direction")) == QStringLiteral("normal") &&
         state.choice(QStringLiteral("depth_type")) != QStringLiteral("depth");
}

CommandDef ribOrWeb(const CommandContext& context, bool web) {
  CommandDef def;
  def.id = web ? QStringLiteral("solid.web") : QStringLiteral("solid.rib");
  def.name = web ? QObject::tr("Web") : QObject::tr("Rib");
  def.icon = web ? QStringLiteral("web") : QStringLiteral("rib");
  // A web takes every kind of curve, a closed one as a ring (mitcad#2364).
  def.tooltip = web ? QObject::tr("Thin walls along sketch curves, grown along the sketch normal")
                    : QObject::tr("A thin wall from an open sketch curve to the faces it reaches");
  def.keywords = {QStringLiteral("stiffener"), QStringLiteral("wall"), QStringLiteral("gusset")};
  def.featureType = web ? QStringLiteral("web") : QStringLiteral("rib");
  def.inputs = {
      // Or the curve of an Intersection Curve lying in one plane
      // (mitcad#1417), picked in the view, the Browser or the timeline.
      selectionInput(QStringLiteral("curves"), QObject::tr("Curves"), SelectKind::SketchCurve | SelectKind::Feature,
                     1, 0)
          .withTooltip(web ? QObject::tr("Sketch curves of one sketch, open or closed, or a flat intersection curve")
                           : QObject::tr("Open sketch curves of one sketch, or a flat intersection curve"))
          // A 3D sketch's curves in its sketch plane too (mitcad#1550).
          .withAccepts([&context](const SelectionItem& item) {
            return (item.kind != SelectKind::Feature || isFeatureCurve(item)) && planeCurveTakes(item, context);
          })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            return planeCurveRefusal(item, context);
          }),
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), false)
          .withTooltip(QObject::tr("Also take the curves joined to the selected ones")),
      choiceInput(QStringLiteral("location"), QObject::tr("Thickness Side"),
                  {{QStringLiteral("symmetric"), QStringLiteral("Symmetric")},
                   {QStringLiteral("side1"), QStringLiteral("Side 1")},
                   {QStringLiteral("side2"), QStringLiteral("Side 2")}},
                  QStringLiteral("symmetric"))
          .withTooltip(QObject::tr("Symmetric: the wall centered on the curves; Side 1 or Side 2: all of it on "
                                   "that side")),
      valueInput(QStringLiteral("thickness"), QObject::tr("Thickness"), ValueKind::Length, QStringLiteral("2 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How thick the wall is, across its curves")),
      choiceInput(QStringLiteral("depth_type"), QObject::tr("Depth Type"),
                  {{QStringLiteral("to_next"), QStringLiteral("To Next")},
                   {QStringLiteral("depth"), QStringLiteral("Depth")}},
                  QStringLiteral("to_next"))
          .withTooltip(QObject::tr("To Next: the wall grows up to the faces it reaches. Depth: as far as Depth")),
      valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QStringLiteral("10 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the wall grows from its curves"))
          .withVisible(choiceIs(QStringLiteral("depth_type"), QStringLiteral("depth"))),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")),
      selectionInput(QStringLiteral("objects"), QObject::tr("Objects"), SelectKind::Body, 0, 0)
          .withTooltip(QObject::tr("The bodies it joins and stops at; none: all"))
          .withTargetScope(), // none picked: every eligible body (mitcad#3545)
  };
  if (!web) {
    // A rib's Direction (mitcad#1746), before Flip, which turns it:
    // Perpendicular to Chord, the sketch's x or y, or along a picked line,
    // edge or axis in the sketch plane.
    const auto flipAt = def.inputs.size() - 2;
    def.inputs.insert(flipAt,
                      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"),
                                  {{QStringLiteral("perpendicular"), QStringLiteral("Perpendicular to Chord")},
                                   {QStringLiteral("sketch_x"), QStringLiteral("Sketch X")},
                                   {QStringLiteral("sketch_y"), QStringLiteral("Sketch Y")},
                                   {QStringLiteral("along"), QStringLiteral("Along Line")},
                                   {QStringLiteral("normal"), QStringLiteral("Normal to Curves")}},
                                  QStringLiteral("perpendicular"))
                          .withTooltip(QObject::tr("The way the rib grows in the sketch plane; Flip turns it"))
                          // Normal to Curves runs a depth (mitcad#2398): with
                          // To Next the rib grows as Perpendicular to Chord,
                          // and the panel says so.
                          .withRowNote([](const CommandState& s, const CommandContext&) {
                            return ribNormalToNext(s)
                                       ? QObject::tr("With To Next the rib grows at right angles to the chord; "
                                                     "Normal to Curves needs Depth Type Depth.")
                                       : QString();
                          }));
    def.inputs.insert(flipAt + 1,
                      selectionInput(QStringLiteral("direction_line"), QObject::tr("Direction Line"),
                                     SelectKind::Axis | SelectKind::Edge | SelectKind::SketchCurve, 0, 1)
                          .withTooltip(QObject::tr("A straight line, edge or axis in or parallel to the sketch plane"))
                          .withAccepts([](const SelectionItem& item) { return isStraightLine(item); })
                          .withVisible([](const CommandState& s) {
                            return s.choice(QStringLiteral("direction")) == QStringLiteral("along");
                          }));
    // How the far side of a rib grown Normal to Curves joins where the
    // curves turn away from it, as the sketch's Offset joins its copies
    // (mitcad#2398); shown for Normal to Curves by a depth.
    def.inputs.insert(flipAt + 2,
                      choiceInput(QStringLiteral("corners"), QObject::tr("Corners"),
                                  {{QStringLiteral("sharp"), QStringLiteral("Sharp")},
                                   {QStringLiteral("round"), QStringLiteral("Round")}},
                                  QStringLiteral("sharp"))
                          .withTooltip(QObject::tr("How the far side joins where the curves turn away from it"))
                          .withVisible([](const CommandState& s) {
                            return s.choice(QStringLiteral("direction")) == QStringLiteral("normal") &&
                                   !ribNormalToNext(s);
                          }));
  }
  // The ends continued to the bodies' faces (a rib's mitcad#1746, a web's
  // free ends mitcad#1968), before Objects: on for a new rib or web; one
  // saved without it loads it off.
  const auto inputCount = def.inputs.size();
  def.inputs.insert(inputCount - 1,
                    checkInput(QStringLiteral("extend_ends"), QObject::tr("Extend Ends"), true)
                        .withTooltip(web ? QObject::tr("Continue the curves' free ends to the bodies' faces; "
                                                       "an end past a wall is cut back to it")
                                         : QObject::tr("Continue the curves' open ends along their direction until "
                                                       "the rib meets the bodies' faces")));
  def.inputs.insert(inputCount,
                    valueInput(QStringLiteral("end_offset"), QObject::tr("End Offset"), ValueKind::Length,
                               QStringLiteral("0 mm"))
                        .withTooltip(QObject::tr("How much further the ends go into the faces they meet; "
                                                 "negative stops them short"))
                        .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("extend_ends")); }));
  // The Draft Angle (mitcad#2102), right after Thickness.
  insertRibDraft(def.inputs);
  // Keep Appearances (mitcad#5765) below Objects: a rib or web always
  // joins.
  def.inputs.append(keepAppearancesInput([](const CommandState&) { return true; }));
  def.enabled = [&context] { return hasSketches(context, true); };
  const QString type = def.featureType;

  def.build = [type](const CommandState& state, const CommandContext& model) {
    Built result;
    const Selection& curves = state.items(QStringLiteral("curves"));
    QJsonObject path;
    if (std::any_of(curves.cbegin(), curves.cend(), isFeatureCurve)) {
      // An Intersection Curve (mitcad#1417), alone.
      if (curves.size() > 1) {
        return Built::failure(QObject::tr("Select one intersection curve, or sketch curves."),
                              QStringLiteral("curves"));
      }
      path.insert(QStringLiteral("feature"), curves.first().owner);
    } else {
      const QString sketch = oneSketch(curves, result, QStringLiteral("curves"), model);
      if (sketch.isEmpty()) {
        return result;
      }
      path = QJsonObject{{QStringLiteral("sketch"), sketch},
                         {QStringLiteral("curves"), names(curves, SelectKind::SketchCurve)}};
      if (state.checked(QStringLiteral("chain"))) {
        path.insert(QStringLiteral("chain"), true);
      }
    }
    QJsonObject extent{{QStringLiteral("type"), state.choice(QStringLiteral("depth_type"))}};
    if (state.choice(QStringLiteral("depth_type")) == QStringLiteral("depth")) {
      extent.insert(QStringLiteral("depth"), state.expression(QStringLiteral("depth")));
    }
    result.def = {{QStringLiteral("type"), type},
                  {QStringLiteral("curves"), path},
                  {QStringLiteral("thickness"), state.expression(QStringLiteral("thickness"))},
                  {QStringLiteral("thickness_location"), state.choice(QStringLiteral("location"))},
                  {QStringLiteral("extent"), extent}};
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    // Only when not 0, as ribs and webs made before it (mitcad#2102).
    writeRibDraft(state, result.def);
    if (state.checked(QStringLiteral("extend_ends"))) {
      result.def.insert(QStringLiteral("extend_ends"), true);
      result.def.insert(QStringLiteral("end_offset"), state.expression(QStringLiteral("end_offset")));
    }
    // A rib's Direction (mitcad#1746); Perpendicular to Chord is written as
    // nothing, as ribs made before it.
    const QString direction = state.choice(QStringLiteral("direction"));
    if (type == QStringLiteral("rib") && direction == QStringLiteral("along")) {
      const Selection& line = state.items(QStringLiteral("direction_line"));
      if (line.isEmpty()) {
        return Built::failure(QObject::tr("Select a line, edge or axis for the direction."),
                              QStringLiteral("direction_line"));
      }
      result.def.insert(QStringLiteral("direction"), QJsonObject{{QStringLiteral("along"), line.first().reference()}});
    } else if (type == QStringLiteral("rib") &&
               (direction == QStringLiteral("sketch_x") || direction == QStringLiteral("sketch_y"))) {
      result.def.insert(QStringLiteral("direction"), direction);
    } else if (type == QStringLiteral("rib") && direction == QStringLiteral("normal") && !ribNormalToNext(state)) {
      // Normal to Curves by a depth (mitcad#2398); Corners Sharp is written
      // as nothing. With To Next nothing: Perpendicular to Chord.
      result.def.insert(QStringLiteral("direction"), direction);
      if (state.choice(QStringLiteral("corners")) == QStringLiteral("round")) {
        result.def.insert(QStringLiteral("corners"), QStringLiteral("round"));
      }
    }
    const Selection& objects = state.items(QStringLiteral("objects"));
    if (!objects.isEmpty()) {
      result.def.insert(QStringLiteral("participants"), bodyUids(objects));
    }
    addKeepAppearances(result.def, state, true);
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadPath(feature.value(QStringLiteral("curves")), state, QStringLiteral("curves"), context);
    loadValue(state, QStringLiteral("thickness"), feature.value(QStringLiteral("thickness")), feature, context);
    // Absent: 0, no draft (mitcad#2102).
    loadValue(state, QStringLiteral("draft_angle"), feature.value(QStringLiteral("draft_angle")), feature, context);
    state.setChoice(QStringLiteral("location"),
                    feature.value(QStringLiteral("thickness_location")).toString(QStringLiteral("symmetric")));
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    state.setChoice(QStringLiteral("depth_type"), str(extent, "type"));
    loadValue(state, QStringLiteral("depth"), extent.value(QStringLiteral("depth")), feature, context);
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    // A rib or web saved without Extend Ends keeps its ends as drawn
    // (mitcad#1746, mitcad#1968).
    state.setChecked(QStringLiteral("extend_ends"), feature.value(QStringLiteral("extend_ends")).toBool());
    loadValue(state, QStringLiteral("end_offset"), feature.value(QStringLiteral("end_offset")), feature, context);
    // Its Direction: absent is Perpendicular to Chord.
    const QJsonValue direction = feature.value(QStringLiteral("direction"));
    if (direction.isString()) {
      state.setChoice(QStringLiteral("direction"), direction.toString());
    } else if (direction.isObject()) {
      state.setChoice(QStringLiteral("direction"), QStringLiteral("along"));
      const SelectionItem line = itemOf(direction.toObject().value(QStringLiteral("along")), context);
      if (line.isValid()) {
        state.setItems(QStringLiteral("direction_line"), {line});
      }
    } else {
      state.setChoice(QStringLiteral("direction"), QStringLiteral("perpendicular"));
    }
    // Normal to Curves' Corners (mitcad#2398): absent is Sharp.
    state.setChoice(QStringLiteral("corners"),
                    feature.value(QStringLiteral("corners")).toString(QStringLiteral("sharp")));
    state.setItems(QStringLiteral("objects"), bodiesOf(feature.value(QStringLiteral("participants")).toArray()));
    loadKeepAppearances(feature, state);
  };

  def.describe = [type](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added %1 on %2 curve(s), thickness %3")
        .arg(type)
        .arg(state.items(QStringLiteral("curves")).size())
        .arg(number(state.value(QStringLiteral("thickness"))));
  };
  return def;
}

} // namespace

CommandDef ribCommand(const CommandContext& context) { return ribOrWeb(context, false); }
CommandDef webCommand(const CommandContext& context) { return ribOrWeb(context, true); }

// ---------------------------------------------------------------------------
// Setbacks (mitcad#8169): how far Coil and Helix Curve are cut back from each
// of their original ends, given in one of four ways; the rest of the winding
// stays where it is. The model's `start_setback` and `end_setback`, each an
// object of the way chosen and its value.

namespace {

bool plainZero(const QString& expression);

struct SetbackWay {
  const char* key; // the model's, and the end of the value input's id
  const char* label;
  ValueKind kind;
  const char* zero;
};
constexpr SetbackWay kSetbackWays[] = {
    {"angle", QT_TRANSLATE_NOOP("Choice", "Angle"), ValueKind::Angle, "0 deg"},
    {"arc_length", QT_TRANSLATE_NOOP("Choice", "Arc Length"), ValueKind::Length, "0 mm"},
    {"fraction", QT_TRANSLATE_NOOP("Choice", "Ratio"), ValueKind::Unitless, "0"},
    {"axial_distance", QT_TRANSLATE_NOOP("Choice", "Axial Distance"), ValueKind::Length, "0 mm"},
};
const QString kSetbacks[] = {QStringLiteral("start_setback"), QStringLiteral("end_setback")};

QString setbackChoice(const QString& end) { return end + QStringLiteral("_by"); }
QString setbackValue(const QString& end, const SetbackWay& way) {
  return end + QLatin1Char('_') + QLatin1String(way.key);
}

// For each end the way it is measured and the value, zero by default.
QVector<InputDef> setbackInputs() {
  Choices ways;
  for (const SetbackWay& way : kSetbackWays) {
    ways.append({QString::fromLatin1(way.key), QString::fromLatin1(way.label)});
  }
  QVector<InputDef> inputs;
  for (const QString& end : kSetbacks) {
    const bool start = end == kSetbacks[0];
    inputs += choiceInput(setbackChoice(end), start ? QObject::tr("Start Setback By") : QObject::tr("End Setback By"),
                          ways, QStringLiteral("angle"))
                  .withTooltip(QObject::tr("What measures the setback: turn, length, share of the whole or rise along the axis"));
    for (const SetbackWay& way : kSetbackWays) {
      inputs += valueInput(setbackValue(end, way), start ? QObject::tr("Start Setback") : QObject::tr("End Setback"),
                           way.kind, QString::fromLatin1(way.zero))
                    .withStepMinimum(0.0)
                    .withTooltip(start ? QObject::tr("How much is left out at the start; the rest stays where it is")
                                       : QObject::tr("How much is left out at the end; the rest stays where it is"))
                    .withVisible(choiceIs(setbackChoice(end), QString::fromLatin1(way.key)));
    }
  }
  return inputs;
}

// The setbacks that are not plain zeros.
void addSetbacks(QJsonObject& definition, const CommandState& state) {
  for (const QString& end : kSetbacks) {
    for (const SetbackWay& way : kSetbackWays) {
      const QString value = state.expression(setbackValue(end, way));
      if (state.choice(setbackChoice(end)) == QLatin1String(way.key) && !plainZero(value)) {
        definition.insert(end, QJsonObject{{QString::fromLatin1(way.key), value}});
      }
    }
  }
}

void loadSetbacks(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  for (const QString& end : kSetbacks) {
    const QJsonObject setback = feature.value(end).toObject();
    for (const SetbackWay& way : kSetbackWays) {
      const QString key = QString::fromLatin1(way.key);
      if (setback.contains(key)) {
        state.setChoice(setbackChoice(end), key);
        loadValue(state, setbackValue(end, way), setback.value(key), feature, context);
      }
    }
  }
}

} // namespace

// ---------------------------------------------------------------------------
// Coil

CommandDef coilCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.coil");
  def.name = QObject::tr("Coil");
  def.icon = QStringLiteral("coil");
  def.tooltip = QObject::tr("A helical or spiral coil about an axis, a point or a spot on a face");
  def.keywords = {QStringLiteral("spring"), QStringLiteral("helix"), QStringLiteral("spiral")};
  def.featureType = QStringLiteral("coil");
  const auto typeHas = [](const char* field) {
    return [field = QString::fromLatin1(field)](const CommandState& state) {
      return state.choice(QStringLiteral("type")).contains(field) ||
             (field == QStringLiteral("revolutions") && state.choice(QStringLiteral("type")) == QStringLiteral("spiral")) ||
             (field == QStringLiteral("pitch") && state.choice(QStringLiteral("type")) == QStringLiteral("spiral"));
    };
  };
  // Placed by a pick (mitcad#656, PlaceInputs.hpp).
  PlacePanel place;
  place.command = def.name;
  def.inputs = placeInputs(place);
  def.handlesSeenAt = [](const CommandState& state, const CommandContext& model) { return placeSeenAt(state, model); };
  def.inputs += {
      choiceInput(QStringLiteral("type"), QObject::tr("Type"),
                  {{QStringLiteral("revolutions_and_height"), QStringLiteral("Revolution and Height")},
                   {QStringLiteral("revolutions_and_pitch"), QStringLiteral("Revolution and Pitch")},
                   {QStringLiteral("height_and_pitch"), QStringLiteral("Height and Pitch")},
                   {QStringLiteral("spiral"), QStringLiteral("Spiral")}},
                  QStringLiteral("revolutions_and_height"))
          .withTooltip(QObject::tr("Which two of revolutions, height and pitch size the coil; Spiral: a flat "
                                   "spiral")),
      valueInput(QStringLiteral("diameter"), QObject::tr("Diameter"), ValueKind::Length, QStringLiteral("40 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The coil's diameter; Section Position puts the section inside, on or outside it")),
      choiceInput(QStringLiteral("rotation"), QObject::tr("Rotation"),
                  {{QStringLiteral("ccw"), QStringLiteral("Counterclockwise")},
                   {QStringLiteral("cw"), QStringLiteral("Clockwise")}},
                  QStringLiteral("ccw"))
          .withTooltip(QObject::tr("Which way the coil winds about its axis")),
      valueInput(QStringLiteral("revolutions"), QObject::tr("Revolutions"), ValueKind::Unitless, QStringLiteral("3")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The turns; need not be whole"))
          .withVisible(typeHas("revolutions")),
      valueInput(QStringLiteral("height"), QObject::tr("Height"), ValueKind::Length, QStringLiteral("30 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How high the coil rises along its axis, at the section's center"))
          .withVisible(typeHas("height"))
          .withManipulator([place](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
            const auto frame = placeFrame(state, model, place);
            if (!frame) {
              return std::nullopt;
            }
            Manipulator m = arrow(frame->origin, frame->normal);
            m.valueBox = true;
            m.boxAtTip = true;
            // Stepped by the coil's diameter (mitcad#1431).
            const double diameter = state.value(QStringLiteral("diameter"));
            m.scale = std::isfinite(diameter) && diameter > 0.0 ? diameter : 0.0;
            return m;
          }),
      valueInput(QStringLiteral("pitch"), QObject::tr("Pitch"), ValueKind::Length, QStringLiteral("10 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the coil rises per turn; a spiral: how much its radius grows per turn"))
          .withVisible(typeHas("pitch")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("A cone: positive widens the coil as it rises"))
          .withVisible([](const CommandState& s) { return s.choice(QStringLiteral("type")) != QStringLiteral("spiral"); }),
  };
  // Flat ends (mitcad#3361): Helix's four angles and their keys
  // (helixEndInputs), zero by default, hidden for a spiral.
  {
    const auto helical = [](const CommandState& s) { return s.choice(QStringLiteral("type")) != QStringLiteral("spiral"); };
    const QString zero = QStringLiteral("0 deg");
    def.inputs += {
        valueInput(QStringLiteral("flat_start"), QObject::tr("Flat Start"), ValueKind::Angle, zero)
            .withStepMinimum(0.0)
            .withTooltip(QObject::tr("How far the coil turns on the plane without rising, before the start transition"))
            .withVisible(helical),
        valueInput(QStringLiteral("start_transition"), QObject::tr("Start Transition"), ValueKind::Angle, zero)
            .withStepMinimum(0.0)
            .withTooltip(QObject::tr("How far the coil turns while its pitch grows from zero to the pitch"))
            .withVisible(helical),
        valueInput(QStringLiteral("end_transition"), QObject::tr("End Transition"), ValueKind::Angle, zero)
            .withStepMinimum(0.0)
            .withTooltip(QObject::tr("How far the coil turns while its pitch falls from the pitch to zero"))
            .withVisible(helical),
        valueInput(QStringLiteral("flat_end"), QObject::tr("Flat End"), ValueKind::Angle, zero)
            .withStepMinimum(0.0)
            .withTooltip(QObject::tr("How far the coil turns without rising at its end, after the end transition"))
            .withVisible(helical),
    };
  }
  def.inputs += setbackInputs();
  def.inputs += {
      choiceInput(QStringLiteral("section"), QObject::tr("Section"),
                  {{QStringLiteral("circular"), QStringLiteral("Circular")},
                   {QStringLiteral("square"), QStringLiteral("Square")},
                   {QStringLiteral("triangular_external"), QStringLiteral("Triangular (External)")},
                   {QStringLiteral("triangular_internal"), QStringLiteral("Triangular (Internal)")}},
                  QStringLiteral("circular"))
          .withTooltip(QObject::tr("The coil's cross section: a circle, a square, or a triangle with a corner "
                                   "pointing out or in")),
      choiceInput(QStringLiteral("position"), QObject::tr("Section Position"),
                  {{QStringLiteral("inside"), QStringLiteral("Inside")},
                   {QStringLiteral("on_center"), QStringLiteral("On Center")},
                   {QStringLiteral("outside"), QStringLiteral("Outside")}},
                  QStringLiteral("on_center"))
          .withTooltip(QObject::tr("Where the section lies against Diameter: inside it, centered on it or "
                                   "outside it")),
      valueInput(QStringLiteral("size"), QObject::tr("Section Size"), ValueKind::Length, QStringLiteral("4 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The circle's diameter, the square's side or the triangle's height")),
  };
  def.inputs += operationInputs();
  // Keep Appearances of a join (mitcad#5765).
  def.inputs.append(keepAppearancesInput());
  def.init = [place](CommandState& state, const CommandContext& model) { initPlace(state, model, place); };

  def.build = [place](const CommandState& state, const CommandContext& model) {
    Built result;
    const QString type = state.choice(QStringLiteral("type"));
    QJsonObject helix{{QStringLiteral("type"), type}};
    if (type.contains(QStringLiteral("revolutions")) || type == QStringLiteral("spiral")) {
      helix.insert(QStringLiteral("revolutions"), state.expression(QStringLiteral("revolutions")));
    }
    if (type.contains(QStringLiteral("height"))) {
      helix.insert(QStringLiteral("height"), state.expression(QStringLiteral("height")));
    }
    if (type.contains(QStringLiteral("pitch")) || type == QStringLiteral("spiral")) {
      helix.insert(QStringLiteral("pitch"), state.expression(QStringLiteral("pitch")));
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("coil")},
                  {QStringLiteral("diameter"), state.expression(QStringLiteral("diameter"))},
                  {QStringLiteral("helix"), helix},
                  {QStringLiteral("section"), state.choice(QStringLiteral("section"))},
                  {QStringLiteral("section_position"), state.choice(QStringLiteral("position"))},
                  {QStringLiteral("section_size"), state.expression(QStringLiteral("size"))}};
    if (type != QStringLiteral("spiral") && nonZero(state, QStringLiteral("angle"))) {
      result.def.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
    }
    if (state.choice(QStringLiteral("rotation")) == QStringLiteral("cw")) {
      result.def.insert(QStringLiteral("clockwise"), true);
    }
    // Flat ends (mitcad#3361): each end whose angles are not plain zeros.
    if (type != QStringLiteral("spiral")) {
      addHelixEnds(result.def, state);
    }
    addSetbacks(result.def, state);
    if (!addPlace(result.def, state, model, place, result)) {
      return result;
    }
    addOperation(result.def, state);
    addKeepAppearances(result.def, state);
    return result;
  };

  def.load = [place](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadPlace(feature, state, context, place);
    loadValue(state, QStringLiteral("diameter"), feature.value(QStringLiteral("diameter")), feature, context);
    const QJsonObject helix = feature.value(QStringLiteral("helix")).toObject();
    state.setChoice(QStringLiteral("type"), str(helix, "type"));
    loadValue(state, QStringLiteral("revolutions"), helix.value(QStringLiteral("revolutions")), feature, context);
    loadValue(state, QStringLiteral("height"), helix.value(QStringLiteral("height")), feature, context);
    loadValue(state, QStringLiteral("pitch"), helix.value(QStringLiteral("pitch")), feature, context);
    loadValue(state, QStringLiteral("angle"), feature.value(QStringLiteral("angle")), feature, context);
    state.setChoice(QStringLiteral("rotation"),
                    feature.value(QStringLiteral("clockwise")).toBool() ? QStringLiteral("cw") : QStringLiteral("ccw"));
    state.setChoice(QStringLiteral("section"), feature.value(QStringLiteral("section")).toString(QStringLiteral("circular")));
    state.setChoice(QStringLiteral("position"),
                    feature.value(QStringLiteral("section_position")).toString(QStringLiteral("on_center")));
    loadValue(state, QStringLiteral("size"), feature.value(QStringLiteral("section_size")), feature, context);
    loadHelixEnds(feature, state, context);
    loadSetbacks(feature, state, context);
    loadOperation(feature, state);
    loadKeepAppearances(feature, state);
  };

  def.canEdit = [&context](const QJsonObject& feature) { return placeShowable(feature, context); };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added coil (%1), diameter %2")
        .arg(label(kOperations, state.choice(QStringLiteral("operation"))),
             number(state.value(QStringLiteral("diameter"))));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Pipe

namespace {

// The Pipe panel's Corners (mitcad#1448): shown when the preview found
// sharp corners on the path (the `corners` of its "sweep_path"), or when
// the edited pipe has a kind of its own.
bool pipeCornersShown(const CommandState& state) {
  return state.checked(QStringLiteral("corners_kept")) ||
         state.object(QStringLiteral("sweep_path")).value(QStringLiteral("corners")).toInt() > 0;
}

// The preview's corners of the path: true when Corners is shown or hidden
// by them now, so that the panel and the preview follow.
bool takePipePath(const QJsonObject& report, CommandState& state) {
  const QJsonObject place = report.value(QStringLiteral("sweep_path")).toObject();
  if (place.isEmpty() || place == state.object(QStringLiteral("sweep_path"))) {
    return false;
  }
  const bool shown = pipeCornersShown(state);
  state.setObject(QStringLiteral("sweep_path"), place);
  const bool now = pipeCornersShown(state);
  qDebug().noquote() << QStringLiteral("Pipe: the path has %1 sharp corners; Corners %2")
                            .arg(place.value(QStringLiteral("corners")).toInt())
                            .arg(now ? QStringLiteral("shown") : QStringLiteral("hidden"));
  return shown != now;
}

} // namespace

CommandDef pipeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.pipe");
  def.name = QObject::tr("Pipe");
  def.icon = QStringLiteral("pipe");
  def.tooltip = QObject::tr("A round, square or triangular section swept along a path, solid or hollow");
  def.keywords = {QStringLiteral("tube"), QStringLiteral("wire")};
  def.featureType = QStringLiteral("pipe");
  def.inputs = pathInputs(QStringLiteral("path"), QObject::tr("Path"), context);
  def.inputs += {
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("Also take the curves joined to the selected ones"))
          .withOnChange([](CommandState& state, const CommandContext& model) {
            relistRoutes(state, model, {QStringLiteral("path")});
          }),
      // A 3D sketch's route the other way (mitcad#1527): the section at its
      // other end. Other paths start where their pick order says.
      flipInput(QStringLiteral("path_reverse"), QObject::tr("Reverse"))
          .withTooltip(QObject::tr("Run the 3D sketch's route the other way, from its other end"))
          .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("path_spatial")); })
          .withOnChange([](CommandState& state, const CommandContext& model) {
            relistRoutes(state, model, {QStringLiteral("path")});
          }),
      // Shown directly (mitcad#795); the section is at the path's start,
      // so there is no part before it.
      valueInput(QStringLiteral("fraction"), QObject::tr("Distance 1"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The part of the path from its start, 0 to 1")),
      choiceInput(QStringLiteral("section"), QObject::tr("Section"),
                  {{QStringLiteral("circular"), QStringLiteral("Circular")},
                   {QStringLiteral("square"), QStringLiteral("Square")},
                   {QStringLiteral("triangular"), QStringLiteral("Triangular")}},
                  QStringLiteral("circular"))
          .withTooltip(QObject::tr("The pipe's cross section, square to the path at its start")),
      valueInput(QStringLiteral("size"), QObject::tr("Section Size"), ValueKind::Length, QStringLiteral("8 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The circle's diameter, the square's side or the triangle's height")),
      checkInput(QStringLiteral("hollow"), QObject::tr("Hollow"), false)
          .withTooltip(QObject::tr("A tube with a wall of Section Thickness; off: a solid bar")),
      valueInput(QStringLiteral("thickness"), QObject::tr("Section Thickness"), ValueKind::Length, QStringLiteral("1 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How thick the hollow pipe's wall is, inward from the outside"))
          .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("hollow")); }),
      // mitcad#1448: the joints at the path's sharp corners; a bend or a
      // bevel at one corner is a fillet or a chamfer in the path's sketch.
      choiceInput(QStringLiteral("corners"), QObject::tr("Corners"),
                  {{QStringLiteral("mitered"), QStringLiteral("Mitered")},
                   {QStringLiteral("rounded"), QStringLiteral("Rounded")}},
                  QStringLiteral("mitered"))
          .withTooltip(QObject::tr("The joints at the path's sharp corners: mitered, or rounded about the corner"))
          .withVisible(pipeCornersShown),
  };
  def.inputs += operationInputs();
  // Keep Appearances of a join (mitcad#5765).
  def.inputs.append(keepAppearancesInput());
  // A 3D sketch's route alone is a path (mitcad#1527), and so is a feature
  // curve alone (mitcad#3222).
  def.enabled = [&context] {
    return hasSketches(context, true) || hasBodies(context) || hasFeatureCurves(context);
  };
  def.previewReported = takePipePath;

  def.build = [](const CommandState& state, const CommandContext& context) {
    Built result;
    const QJsonValue path =
        pathOfInput(state, QStringLiteral("path"), state.checked(QStringLiteral("chain")), result, context);
    if (!result.error.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("pipe")},
                  {QStringLiteral("path"), path},
                  {QStringLiteral("section"), state.choice(QStringLiteral("section"))},
                  {QStringLiteral("size"), state.expression(QStringLiteral("size"))},
                  {QStringLiteral("extent"), pathExtent(state, false)}};
    if (state.checked(QStringLiteral("hollow"))) {
      result.def.insert(QStringLiteral("thickness"), state.expression(QStringLiteral("thickness")));
    }
    // Mitered is left out (a pipe as before the choice).
    if (pipeCornersShown(state) && state.choice(QStringLiteral("corners")) == QStringLiteral("rounded")) {
      result.def.insert(QStringLiteral("corners"), QStringLiteral("rounded"));
    }
    // A curve of another component the path runs along (mitcad#5438).
    QJsonObject datumLinks;
    addPathLinks(state.items(QStringLiteral("path")), context, state.object(kKeptPathLinks), datumLinks);
    if (!datumLinks.isEmpty()) {
      result.def.insert(QStringLiteral("datum_links"), datumLinks);
    }
    addOperation(result.def, state);
    addKeepAppearances(result.def, state);
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadOpenPath(feature.value(QStringLiteral("path")), state, QStringLiteral("path"), context, true);
    const QJsonObject datumLinks = feature.value(QStringLiteral("datum_links")).toObject();
    unlinkPath(state, QStringLiteral("path"), datumLinks);
    state.setObject(kKeptPathLinks, datumLinks);
    state.setChoice(QStringLiteral("section"), feature.value(QStringLiteral("section")).toString(QStringLiteral("circular")));
    if (feature.contains(QStringLiteral("corners"))) {
      state.setChoice(QStringLiteral("corners"), feature.value(QStringLiteral("corners")).toString(QStringLiteral("mitered")));
      state.setChecked(QStringLiteral("corners_kept"), true);
    }
    loadValue(state, QStringLiteral("size"), feature.value(QStringLiteral("size")), feature, context);
    if (feature.contains(QStringLiteral("thickness"))) {
      state.setChecked(QStringLiteral("hollow"), true);
      loadValue(state, QStringLiteral("thickness"), feature.value(QStringLiteral("thickness")), feature, context);
    }
    loadPathExtent(feature.value(QStringLiteral("extent")).toObject(), state, feature, context);
    loadOperation(feature, state);
    loadKeepAppearances(feature, state);
  };

  // The part before the start of a closed path has no input.
  def.canEdit = [&context](const QJsonObject& feature) {
    return openPathEditable(feature.value(QStringLiteral("path")), context) &&
           !feature.value(QStringLiteral("extent")).toObject().contains(QStringLiteral("fraction2"));
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added pipe (%1), size %2")
        .arg(label(kOperations, state.choice(QStringLiteral("operation"))),
             number(state.value(QStringLiteral("size"))));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Helix (mitcad#27): the model's helix holds a pitch and revolutions; a
// height goes in as their ratio ("30 mm / 10 mm" turns, "30 mm / 3" a
// pitch), as the FreeCAD import writes it, and is read back from it.

namespace {

const QString kRevolutionsAndPitch = QStringLiteral("revolutions_and_pitch");
const QString kRevolutionsAndHeight = QStringLiteral("revolutions_and_height");
const QString kHeightAndPitch = QStringLiteral("height_and_pitch");

// Whether "(…)" closes only at its end.
bool closesAtEnd(const QString& text) {
  int depth = 0;
  for (int i = 0; i < text.size(); ++i) {
    if (text[i] == QLatin1Char('(')) {
      ++depth;
    } else if (text[i] == QLatin1Char(')') && --depth == 0 && i + 1 < text.size()) {
      return false;
    }
  }
  return depth == 0;
}

// An expression as an operand of a division: as it is when it is a name, a
// number with its unit or a call, else in parentheses.
QString operand(const QString& expression) {
  const QString t = expression.trimmed();
  const auto word = [](const QString& w) {
    return !w.isEmpty() && std::all_of(w.begin(), w.end(), [](QChar c) {
             return c.isLetterOrNumber() || c == QLatin1Char('_') || c == QLatin1Char('.');
           });
  };
  const QStringList parts = t.split(QLatin1Char(' '), Qt::SkipEmptyParts);
  bool number = false;
  if (parts.size() == 2) {
    const double value = parts[0].toDouble(&number);
    number = number && std::isfinite(value);
  }
  const bool simple = word(t) || (number && (word(parts[1]) || parts[1] == QString(QChar(0x00B0))));
  const int open = t.indexOf(QLatin1Char('('));
  const bool call = t.endsWith(QLatin1Char(')')) && open > 0 && word(t.left(open)) &&
                    !t.left(open).contains(QLatin1Char('.')) && closesAtEnd(t.mid(open));
  return simple || call ? t : QStringLiteral("(%1)").arg(t);
}

QString ratio(const QString& dividend, const QString& divisor) {
  return operand(dividend) + QStringLiteral(" / ") + operand(divisor);
}

// The dividend of an expression that is ratio(dividend, divisor); empty
// when it is not.
QString dividendOf(const QString& expression, const QString& divisor) {
  const QString suffix = QStringLiteral(" / ") + operand(divisor);
  const QString t = expression.trimmed();
  if (divisor.trimmed().isEmpty() || !t.endsWith(suffix)) {
    return QString();
  }
  const QString head = t.left(t.size() - suffix.size()).trimmed();
  QString dividend = head;
  if (head.startsWith(QLatin1Char('(')) && head.endsWith(QLatin1Char(')')) && closesAtEnd(head)) {
    dividend = head.mid(1, head.size() - 2).trimmed();
  }
  return !dividend.isEmpty() && operand(dividend) == head ? dividend : QString();
}

// Where the helix's handles start: the profiles' middle, the way they rise
// along the axis.
std::optional<std::pair<gp_Pnt, gp_Dir>> helixRise(const CommandState& state, const CommandContext& context) {
  const Selection& axisItems = state.items(QStringLiteral("axis"));
  const auto center = centerOf(state.items(QStringLiteral("profiles")), context);
  if (axisItems.isEmpty() || !center) {
    return std::nullopt;
  }
  const auto axis = axisOf(axisItems.first(), context);
  if (!axis) {
    return std::nullopt;
  }
  return std::make_pair(*center, state.checked(QStringLiteral("flip")) ? axis->second.Reversed() : axis->second);
}

// Whether a value's text is empty or a plain zero ("0", "0 mm", "0 deg",
// "0°").
bool plainZero(const QString& expression) {
  QString text = expression.trimmed();
  if (text.endsWith(QChar(0x00B0))) {
    text.chop(1);
  }
  if (text.isEmpty()) {
    return true;
  }
  bool number = false;
  const double value = text.section(QLatin1Char(' '), 0, 0).toDouble(&number);
  return number && value == 0.0 && text.count(QLatin1Char(' ')) <= 1;
}

// Whether the helix has a growth: anything but a plain zero.
bool helixGrows(const CommandState& state) { return !plainZero(state.expression(QStringLiteral("growth"))); }

// A helix's flat ends (mitcad#1798): the definition's `start` and `end`,
// each of a flat part and a transition, and the inputs that give them.
struct HelixEndKeys {
  const char* side;
  const char* flat;
  const char* transition;
};
constexpr HelixEndKeys kHelixEnds[] = {
    {"start", "flat_start", "start_transition"},
    {"end", "flat_end", "end_transition"},
};

// Whether one end has a flat part or a transition.
bool helixEndGiven(const CommandState& state, const HelixEndKeys& end) {
  return !plainZero(state.expression(QString::fromLatin1(end.flat))) ||
         !plainZero(state.expression(QString::fromLatin1(end.transition)));
}

} // namespace

// Helix's sizes, shared by Surface Helix (mitcad#1797; CommandFactories.hpp).

QVector<InputDef> helixSizeInputs(const HelixSizeTexts& texts) {
  const auto typeHas = [](const char* field) {
    return [field = QString::fromLatin1(field)](const CommandState& state) {
      return state.choice(QStringLiteral("type")).contains(field);
    };
  };
  return {
      choiceInput(QStringLiteral("type"), QObject::tr("Type"),
                  {{kRevolutionsAndHeight, QStringLiteral("Revolution and Height")},
                   {kRevolutionsAndPitch, QStringLiteral("Revolution and Pitch")},
                   {kHeightAndPitch, QStringLiteral("Height and Pitch")}},
                  kRevolutionsAndPitch)
          .withTooltip(QObject::tr("Which two of revolutions, height and pitch you give; the third follows")),
      valueInput(QStringLiteral("revolutions"), QObject::tr("Revolutions"), ValueKind::Unitless, texts.revolutions)
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The turns; need not be whole"))
          .withVisible(typeHas("revolutions")),
      valueInput(QStringLiteral("height"), QObject::tr("Height"), ValueKind::Length, texts.height)
          .withStepMinimum(0.0, true)
          .withTooltip(texts.heightTooltip)
          .withVisible(typeHas("height"))
          .withManipulator([](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
            const auto rise = helixRise(state, model);
            return rise ? std::optional<Manipulator>(arrow(rise->first, rise->second)) : std::nullopt;
          }),
      valueInput(QStringLiteral("pitch"), QObject::tr("Pitch"), ValueKind::Length, texts.pitch)
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The rise per turn"))
          .withVisible(typeHas("pitch"))
          .withManipulator([](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
            // With the turns given, its knob is at the top: pitch times turns.
            const auto rise = helixRise(state, model);
            const double turns = state.value(QStringLiteral("revolutions"));
            if (!rise || state.choice(QStringLiteral("type")) != kRevolutionsAndPitch || !(turns > 0.0)) {
              return std::nullopt;
            }
            Manipulator handle = arrow(rise->first, rise->second);
            handle.factor = turns;
            return handle;
          }),
      valueInput(QStringLiteral("growth"), QObject::tr("Growth"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(texts.growthTooltip),
  };
}

void addHelixSizes(QJsonObject& definition, const CommandState& state) {
  const QString type = state.choice(QStringLiteral("type"));
  QString pitch = state.expression(QStringLiteral("pitch"));
  QString revolutions = state.expression(QStringLiteral("revolutions"));
  if (type == kHeightAndPitch) {
    revolutions = ratio(state.expression(QStringLiteral("height")), pitch);
  } else if (type == kRevolutionsAndHeight) {
    pitch = ratio(state.expression(QStringLiteral("height")), revolutions);
  }
  definition.insert(QStringLiteral("pitch"), pitch);
  definition.insert(QStringLiteral("revolutions"), revolutions);
}

// A height comes back from the ratio it went in as (also the FreeCAD
// import's): revolutions "<height> / <pitch>" or a pitch
// "<height> / <revolutions>".
void loadHelixSizes(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QString uid = feature.value(QStringLiteral("uid")).toString();
  const QString pitch = context.valueText(feature.value(QStringLiteral("pitch")), uid);
  const QString revolutions = context.valueText(feature.value(QStringLiteral("revolutions")), uid);
  if (const QString height = dividendOf(revolutions, pitch); !height.isEmpty()) {
    state.setChoice(QStringLiteral("type"), kHeightAndPitch);
    state.setText(QStringLiteral("height"), height);
    state.setText(QStringLiteral("pitch"), pitch);
  } else if (const QString rise = dividendOf(pitch, revolutions); !rise.isEmpty()) {
    state.setChoice(QStringLiteral("type"), kRevolutionsAndHeight);
    state.setText(QStringLiteral("height"), rise);
    state.setText(QStringLiteral("revolutions"), revolutions);
  } else {
    state.setChoice(QStringLiteral("type"), kRevolutionsAndPitch);
    state.setText(QStringLiteral("pitch"), pitch);
    state.setText(QStringLiteral("revolutions"), revolutions);
  }
  if (feature.contains(QStringLiteral("growth"))) {
    state.setText(QStringLiteral("growth"), context.valueText(feature.value(QStringLiteral("growth")), uid));
  }
}

std::pair<double, double> helixTurnsAndPitch(const CommandState& state) {
  const QString type = state.choice(QStringLiteral("type"));
  const double height = state.value(QStringLiteral("height"));
  double pitch = state.value(QStringLiteral("pitch"));
  double turns = state.value(QStringLiteral("revolutions"));
  if (type == kHeightAndPitch) {
    turns = height / pitch;
  } else if (type == kRevolutionsAndHeight) {
    pitch = height / turns;
  }
  return {turns, pitch};
}

bool helixHasGrowth(const CommandState& state) { return helixGrows(state); }

// Helix's flat ends, shared by Surface Helix (mitcad#1798; CommandFactories.hpp).

QVector<InputDef> helixEndInputs() {
  const QString zero = QStringLiteral("0 deg");
  return {
      valueInput(QStringLiteral("flat_start"), QObject::tr("Flat Start"), ValueKind::Angle, zero)
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the helix turns without rising at its start, before the start "
                                   "transition")),
      valueInput(QStringLiteral("start_transition"), QObject::tr("Start Transition"), ValueKind::Angle, zero)
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the helix turns while its pitch grows from zero to the pitch")),
      valueInput(QStringLiteral("end_transition"), QObject::tr("End Transition"), ValueKind::Angle, zero)
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the helix turns while its pitch falls from the pitch to zero")),
      valueInput(QStringLiteral("flat_end"), QObject::tr("Flat End"), ValueKind::Angle, zero)
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the helix turns without rising at its end, after the end "
                                   "transition")),
  };
}

void addHelixEnds(QJsonObject& definition, const CommandState& state) {
  for (const HelixEndKeys& end : kHelixEnds) {
    if (!helixEndGiven(state, end)) {
      continue;
    }
    definition.insert(QString::fromLatin1(end.side),
                      QJsonObject{
                          {QStringLiteral("transition_angle"), state.expression(QString::fromLatin1(end.transition))},
                          {QStringLiteral("flat_angle"), state.expression(QString::fromLatin1(end.flat))},
                      });
  }
}

void loadHelixEnds(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QString uid = feature.value(QStringLiteral("uid")).toString();
  for (const HelixEndKeys& end : kHelixEnds) {
    const QJsonObject angles = feature.value(QString::fromLatin1(end.side)).toObject();
    if (angles.isEmpty()) {
      continue;
    }
    state.setText(QString::fromLatin1(end.flat), context.valueText(angles.value(QStringLiteral("flat_angle")), uid));
    state.setText(QString::fromLatin1(end.transition),
                  context.valueText(angles.value(QStringLiteral("transition_angle")), uid));
  }
}

bool helixHasEnds(const CommandState& state) {
  return std::any_of(std::begin(kHelixEnds), std::end(kHelixEnds),
                     [&state](const HelixEndKeys& end) { return helixEndGiven(state, end); });
}

CommandDef helixCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.helix");
  def.name = QObject::tr("Helix");
  def.icon = QStringLiteral("helix");
  def.tooltip = QObject::tr("Turns sketch profiles about an axis while they rise along it, as a screw moves");
  def.keywords = {QStringLiteral("screw"), QStringLiteral("thread"), QStringLiteral("spiral"),
                  QStringLiteral("twist")};
  def.featureType = QStringLiteral("helix");
  def.inputs = {
      selectionInput(QStringLiteral("profiles"), QObject::tr("Profiles"), SelectKind::Profile, 1, 0)
          .withTooltip(QObject::tr("The sketch profiles that turn about the axis as they rise along it"))
          .withWholeTexts(), // mitcad#7368
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"),
                     SelectKind::SketchCurve | SelectKind::Axis | SelectKind::Edge | SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("A sketch line, an origin or construction axis, a straight "
                                   "edge, or a cylindrical face"))
          .withAccepts([](const SelectionItem& item) {
            return item.kind == SelectKind::Axis || isLine(item) ||
                   (item.kind == SelectKind::Face && isAxial(item));
          }),
  };
  def.inputs += helixSizeInputs({QStringLiteral("3"), QStringLiteral("30 mm"), QStringLiteral("10 mm"),
                                 QObject::tr("How far the profiles rise along the axis"),
                                 QObject::tr("How far the profiles move out from the axis per turn; negative narrows "
                                             "the helix")});
  def.inputs += helixEndInputs();
  def.inputs += {
      choiceInput(QStringLiteral("hand"), QObject::tr("Handedness"),
                  {{QStringLiteral("right"), QStringLiteral("Right Hand")},
                   {QStringLiteral("left"), QStringLiteral("Left Hand")}},
                  QStringLiteral("right"))
          .withTooltip(QObject::tr("The way the profiles turn about the way they rise")),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Rise against the axis direction")),
  };
  def.inputs += operationInputs();
  // Keep Appearances of a join (mitcad#5765).
  def.inputs.append(keepAppearancesInput());
  def.init = newestProfile;
  def.enabled = [&context] { return hasProfiles(context); };

  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const Selection& profiles = state.items(QStringLiteral("profiles"));
    if (oneSketch(profiles, result, QStringLiteral("profiles"), model).isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("helix")},
                  {QStringLiteral("profiles"), profileRefsOf(profiles, state, model)},
                  {QStringLiteral("axis"), state.items(QStringLiteral("axis")).first().reference()}};
    addHelixSizes(result.def, state);
    addHelixEnds(result.def, state);
    if (helixHasEnds(state)) {
      // Only Mitcad's construction builds flat ends (mitcad#1798); said
      // outright, since an edit would keep FreeCAD's otherwise.
      result.def.insert(QStringLiteral("construction"), QStringLiteral("mitcad"));
    }
    if (helixGrows(state)) {
      result.def.insert(QStringLiteral("growth"), state.expression(QStringLiteral("growth")));
      // An edited helix keeps its construction (FreeCAD's for the FreeCAD
      // import's); a new one is Mitcad's.
      const QString construction = state.choice(QStringLiteral("construction"));
      if (!construction.isEmpty() && !result.def.contains(QStringLiteral("construction"))) {
        result.def.insert(QStringLiteral("construction"), construction);
      }
    }
    if (state.choice(QStringLiteral("hand")) == QStringLiteral("left")) {
      result.def.insert(QStringLiteral("left_handed"), true);
    }
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    addOperation(result.def, state);
    addKeepAppearances(result.def, state);
    return result;
  };

  // The sizes as they went in (loadHelixSizes: a height from its ratio),
  // and the flat ends (loadHelixEnds), so that an edit keeps them.
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadProfiles(state, QStringLiteral("profiles"), feature.value(QStringLiteral("profiles")).toArray());
    const SelectionItem axis = itemOf(feature.value(QStringLiteral("axis")), context);
    if (axis.isValid()) {
      state.setItems(QStringLiteral("axis"), {axis});
    }
    loadHelixSizes(feature, state, context);
    loadHelixEnds(feature, state, context);
    state.setChoice(QStringLiteral("construction"), feature.value(QStringLiteral("construction")).toString());
    state.setChoice(QStringLiteral("hand"), feature.value(QStringLiteral("left_handed")).toBool()
                                                ? QStringLiteral("left")
                                                : QStringLiteral("right"));
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    loadOperation(feature, state);
    loadKeepAppearances(feature, state);
  };

  // A fixed axis (the importer's) cannot be shown; a surface helix is
  // Surface Helix's to edit (mitcad#1777).
  def.canEdit = [&context](const QJsonObject& feature) {
    return !feature.value(QStringLiteral("surface")).toBool() &&
           isShowable(feature.value(QStringLiteral("axis")), context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const auto [turns, pitch] = helixTurnsAndPitch(state);
    QString text = QStringLiteral("Added helix (%1), %2 turns of %3, %4")
                       .arg(label(kOperations, state.choice(QStringLiteral("operation"))), number(turns),
                            number(pitch),
                            state.choice(QStringLiteral("hand")) == QStringLiteral("left")
                                ? QStringLiteral("left-handed")
                                : QStringLiteral("right-handed"));
    if (helixGrows(state)) {
      text += QStringLiteral(", growing %1 per turn").arg(number(state.value(QStringLiteral("growth"))));
    }
    if (helixHasEnds(state)) {
      text += QStringLiteral(", with flat ends");
    }
    return text;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Intersection Curve (mitcad#1405): the 3D curve of the curves of two
// sketches, each swept along its own sketch's normal; the features after it
// take it as a path (picked in the view or on the timeline).

namespace {

// Keep Point (mitcad#6788, GitHub mitcad/Mitcad#1950), of Intersection Curve
// and Projected Curve: a click near one run of a curve in several runs
// apart keeps that run only (the model's `keep`). Defined after isoHome().
const QString kKeepPoint = QStringLiteral("keep");
InputDef keepPointInput();
void addKeepPoint(Built& result, const CommandState& state);
void loadKeepPoint(const QJsonObject& feature, CommandState& state, const CommandContext& context);

} // namespace

CommandDef intersectionCurveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.intersection_curve");
  def.name = QObject::tr("Intersection Curve");
  def.icon = QStringLiteral("sketch-intersect");
  def.tooltip = QObject::tr("A 3D curve where two sketches' curves meet, swept along their normals");
  def.keywords = {QStringLiteral("3d curve"), QStringLiteral("curve"), QStringLiteral("path")};
  def.featureType = QStringLiteral("intersection_curve");
  // Also in Sketch › Create › Project / Intersect (mitcad#4713, GitHub
  // mitcad/Mitcad#1621): from an open 2D sketch it finishes the sketch first.
  def.finishesSketch = true;
  // Curves of a 3D sketch too, swept along its support plane's normal
  // (mitcad#1550); its reference curves are none.
  // Or faces, surface bodies and solid bodies, which meet as they are
  // (mitcad#1777); or an origin or construction plane, which cuts the
  // other input's faces and bodies: a section curve (mitcad#3532).
  const auto takes = [&context](const SelectionItem& item) {
    return item.kind == SelectKind::Face || item.kind == SelectKind::Body || item.kind == SelectKind::Plane ||
           pathTakes(item, context);
  };
  def.inputs = {
      selectionInput(QStringLiteral("first"), QObject::tr("First Curves"),
                     SelectKind::SketchCurve | SelectKind::Face | SelectKind::Body | SelectKind::Plane, 1, 0)
          .withTooltip(QObject::tr("Curves of one sketch or 3D sketch, swept along its normal; or faces, bodies "
                                   "or a plane"))
          .withAccepts(takes)
          .withRefusedHint(
              [&context](const SelectionItem& item, const CommandState&) { return pathRefusal(item, context); }),
      selectionInput(QStringLiteral("second"), QObject::tr("Second Curves"),
                     SelectKind::SketchCurve | SelectKind::Face | SelectKind::Body | SelectKind::Plane, 1, 0)
          .withTooltip(QObject::tr("Curves of another sketch at an angle to the first; or faces, bodies or a plane"))
          .withAccepts(takes)
          .withRefusedHint(
              [&context](const SelectionItem& item, const CommandState&) { return pathRefusal(item, context); }),
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("Also take the curves joined to the selected ones")),
      keepPointInput(),
  };
  def.enabled = [&context] { return hasSketches(context, true) || hasBodies(context); };

  // An input of faces and bodies as the model takes it: {"geometry": [...]}
  // (mitcad#1777); else the sketch curves as a path.
  const auto sideOf = [](const Selection& items, bool chain, Built& result, const QString& input) -> QJsonValue {
    const auto shape = [](const SelectionItem& item) {
      return item.kind == SelectKind::Face || item.kind == SelectKind::Body || item.kind == SelectKind::Plane;
    };
    const auto shapes = std::count_if(items.cbegin(), items.cend(), shape);
    if (shapes == 0) {
      return pathOf(items, chain, result, input);
    }
    if (shapes != items.size()) {
      result = Built::failure(QObject::tr("Select sketch curves, or faces and bodies, not both."), input);
      return QJsonValue();
    }
    // A plane cuts the other input alone (mitcad#3532).
    const bool plane = std::any_of(items.cbegin(), items.cend(),
                                   [](const SelectionItem& item) { return item.kind == SelectKind::Plane; });
    if (plane && items.size() > 1) {
      result = Built::failure(QObject::tr("Select one plane by itself, or faces and bodies."), input);
      return QJsonValue();
    }
    QJsonArray geometry;
    for (const SelectionItem& item : items) {
      geometry.append(item.reference());
    }
    return QJsonObject{{QStringLiteral("geometry"), geometry}};
  };
  def.build = [sideOf](const CommandState& state, const CommandContext&) {
    Built result;
    const bool chain = state.checked(QStringLiteral("chain"));
    const QJsonValue first = sideOf(state.items(QStringLiteral("first")), chain, result, QStringLiteral("first"));
    if (!result.error.isEmpty()) {
      return result;
    }
    const QJsonValue second =
        sideOf(state.items(QStringLiteral("second")), chain, result, QStringLiteral("second"));
    if (!result.error.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("intersection_curve")},
                  {QStringLiteral("first"), first},
                  {QStringLiteral("second"), second}};
    addKeepPoint(result, state);
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    for (const QString& id : {QStringLiteral("first"), QStringLiteral("second")}) {
      const QJsonValue side = feature.value(id);
      // Faces and bodies (mitcad#1777).
      if (side.toObject().contains(QStringLiteral("geometry"))) {
        Selection items;
        for (const QJsonValue& ref : side.toObject().value(QStringLiteral("geometry")).toArray()) {
          const SelectionItem item = itemOf(ref, context);
          if (item.isValid()) {
            items.append(item);
          }
        }
        state.setItems(id, items);
        continue;
      }
      loadPath(side, state, id, context);
    }
    loadKeepPoint(feature, state, context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    QString text = QStringLiteral("Added intersection curve of %1 and %2 curve(s)")
                       .arg(state.items(QStringLiteral("first")).size())
                       .arg(state.items(QStringLiteral("second")).size());
    if (!state.items(kKeepPoint).isEmpty()) {
      text += QStringLiteral(", the run at the keep point");
    }
    return text;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Projected Curve (mitcad#4962, GitHub mitcad/Mitcad#1669): a sketch's
// curves projected onto faces or bodies along the sketch's normal or a
// picked direction, one way or both: the model's intersection_curve with
// one input sketch curves and the other faces or bodies. A curve feature
// as Intersection Curve's, a path for the features after it. A curve
// feature's curve too, and normal to the faces instead of along a direction
// (mitcad#6977, GitHub mitcad/Mitcad#1958).

namespace {

const QString kProjection = QStringLiteral("projection");

// Whether each point of the curves goes to the faces' nearest point
// (mitcad#6977), not along a direction.
bool projectsNormal(const CommandState& state) { return state.choice(kProjection) == QStringLiteral("normal"); }

bool projectsAlong(const CommandState& state) { return !projectsNormal(state); }

// Whether an intersection_curve definition is a Projected Curve: one input
// sketch curves or a curve feature's curve, the other faces or bodies.
bool isProjectedCurve(const QJsonObject& feature) {
  if (feature.value(QStringLiteral("type")).toString() != QStringLiteral("intersection_curve")) {
    return false;
  }
  const bool firstShapes = feature.value(QStringLiteral("first")).toObject().contains(QStringLiteral("geometry"));
  const bool secondShapes = feature.value(QStringLiteral("second")).toObject().contains(QStringLiteral("geometry"));
  return firstShapes != secondShapes;
}

} // namespace

CommandDef projectedCurveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.projected_curve");
  def.name = QObject::tr("Projected Curve");
  def.icon = QStringLiteral("projected-curve");
  def.tooltip = QObject::tr("A 3D curve where curves fall onto faces, along a direction or normal to them");
  def.keywords = {QStringLiteral("3d curve"), QStringLiteral("curve"), QStringLiteral("path"),
                  QStringLiteral("project"), QStringLiteral("projection")};
  def.featureType = QStringLiteral("intersection_curve");
  def.inputs = {
      // Curves of a planar or a 3D sketch, as Intersection Curve takes them,
      // or a curve feature's curve (mitcad#6977).
      selectionInput(QStringLiteral("curves"), QObject::tr("Curves"), SelectKind::SketchCurve | SelectKind::Feature,
                     1, 0)
          .withTooltip(QObject::tr("Curves of one sketch or 3D sketch, joined end to end, or a curve feature's curve"))
          .withAccepts([&context](const SelectionItem& item) {
            return (item.kind != SelectKind::Feature || isFeatureCurve(item)) && pathTakes(item, context);
          })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            if (item.kind == SelectKind::Feature && !isFeatureCurve(item)) {
              return QObject::tr("This feature makes no curve: pick sketch curves or a curve feature's curve.");
            }
            return pathRefusal(item, context);
          }),
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("Also take the curves joined to the selected ones")),
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face | SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("The faces or bodies the curves are projected onto")),
      choiceInput(kProjection, QObject::tr("Projection"),
                  {{QStringLiteral("direction"), QStringLiteral("Along Direction")},
                   {QStringLiteral("normal"), QStringLiteral("Normal to Faces")}},
                  QStringLiteral("direction"))
          .withTooltip(QObject::tr("Move the curves along one direction, or each point to the nearest point of the "
                                   "faces")),
      selectionInput(QStringLiteral("direction"), QObject::tr("Direction"),
                     SelectKind::Axis | SelectKind::Edge | SelectKind::SketchCurve | SelectKind::Face |
                         SelectKind::Plane,
                     0, 1)
          .withTooltip(QObject::tr("An axis, a straight edge, a sketch line or a plane's normal; none: the "
                                   "sketch's normal"))
          .withAccepts([](const SelectionItem& item) { return isAxial(item) || isPlanar(item); })
          .withVisible(projectsAlong),
      checkInput(QStringLiteral("both_sides"), QObject::tr("Both Sides"), false)
          .withTooltip(QObject::tr("Project both ways along the direction"))
          .withVisible(projectsAlong),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Project against the direction"))
          .withVisible([](const CommandState& state) {
            return projectsAlong(state) && !state.checked(QStringLiteral("both_sides"));
          }),
      // Normal to the faces the curve is always in one run.
      keepPointInput().withVisible(projectsAlong),
  };
  def.enabled = [&context] {
    return (hasSketches(context, true) || hasFeatureCurves(context)) && hasBodies(context);
  };
  // Its own definitions open here, not in Intersection Curve's panel.
  def.editsMade = isProjectedCurve;
  // Named by what it makes of its picks, a projected curve (mitcad#6699);
  // an edit is one already.
  def.nameQuery = [](const CommandState&, bool) { return QJsonObject(); };

  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& curves = state.items(QStringLiteral("curves"));
    if (curves.isEmpty()) {
      return Built::failure(QObject::tr("Select the curves to project."), QStringLiteral("curves"));
    }
    const QJsonValue path = pathOf(curves, state.checked(QStringLiteral("chain")), result, QStringLiteral("curves"),
                                   PathPicks::CurveFeatures);
    if (!result.error.isEmpty()) {
      return result;
    }
    const Selection& faces = state.items(QStringLiteral("faces"));
    if (faces.isEmpty()) {
      return Built::failure(QObject::tr("Select the faces or bodies to project onto."), QStringLiteral("faces"));
    }
    QJsonArray geometry;
    for (const SelectionItem& item : faces) {
      geometry.append(item.reference());
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("intersection_curve")},
                  {QStringLiteral("first"), path},
                  {QStringLiteral("second"), QJsonObject{{QStringLiteral("geometry"), geometry}}}};
    // Normal to the faces: no direction, side or flip, and one run.
    if (projectsNormal(state)) {
      result.def.insert(QStringLiteral("normal"), true);
      return result;
    }
    const Selection& direction = state.items(QStringLiteral("direction"));
    if (!direction.isEmpty()) {
      result.def.insert(QStringLiteral("direction"), direction.first().reference());
    } else if (isFeatureCurve(curves.first())) {
      // It has no sketch whose normal it could be projected along.
      return Built::failure(QObject::tr("Select the direction to project the curve along."),
                            QStringLiteral("direction"));
    }
    // Both ways is the model's default; one way is written out.
    if (!state.checked(QStringLiteral("both_sides"))) {
      result.def.insert(QStringLiteral("both_sides"), false);
      if (state.checked(QStringLiteral("flip"))) {
        result.def.insert(QStringLiteral("flip"), true);
      }
    }
    addKeepPoint(result, state);
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const bool curvesFirst = !feature.value(QStringLiteral("first")).toObject().contains(QStringLiteral("geometry"));
    const QJsonValue curves = feature.value(curvesFirst ? QStringLiteral("first") : QStringLiteral("second"));
    const QJsonValue onto = feature.value(curvesFirst ? QStringLiteral("second") : QStringLiteral("first"));
    loadPath(curves, state, QStringLiteral("curves"), context);
    Selection faces;
    for (const QJsonValue& ref : onto.toObject().value(QStringLiteral("geometry")).toArray()) {
      const SelectionItem item = itemOf(ref, context);
      if (item.isValid()) {
        faces.append(item);
      }
    }
    state.setItems(QStringLiteral("faces"), faces);
    const bool normal = feature.value(QStringLiteral("normal")).toBool();
    state.setChoice(kProjection, normal ? QStringLiteral("normal") : QStringLiteral("direction"));
    const SelectionItem direction = itemOf(feature.value(QStringLiteral("direction")), context);
    if (direction.isValid()) {
      state.setItems(QStringLiteral("direction"), {direction});
    }
    state.setChecked(QStringLiteral("both_sides"), !normal && feature.value(QStringLiteral("both_sides")).toBool(true));
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    loadKeepPoint(feature, state, context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    QString text = QStringLiteral("Added projected curve of %1 curve(s) onto %2 face(s) or bod(ies)")
                       .arg(state.items(QStringLiteral("curves")).size())
                       .arg(state.items(QStringLiteral("faces")).size());
    if (projectsNormal(state)) {
      return text + QStringLiteral(", normal to the faces");
    }
    if (!state.items(QStringLiteral("direction")).isEmpty()) {
      text += QStringLiteral(", along the picked direction");
    }
    if (state.checked(QStringLiteral("both_sides"))) {
      text += QStringLiteral(", both ways");
    } else if (state.checked(QStringLiteral("flip"))) {
      text += QStringLiteral(", flipped");
    }
    if (!state.items(kKeepPoint).isEmpty()) {
      text += QStringLiteral(", the run at the keep point");
    }
    return text;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Helix Curve (mitcad#1777): a helical 3D curve about an axis, a path for
// the features after it as an Intersection Curve's curve is. On a
// cylindrical or conical face it starts at the face's low end and, with
// Radius from Face, lies on the face. Its pitch and turns go in as Helix's
// do (a height as their ratio).

namespace {

// Whether the axis picked is a face (its radius can come from it).
bool helixCurveOnFace(const CommandState& state) {
  const Selection& axis = state.items(QStringLiteral("axis"));
  return !axis.isEmpty() && axis.first().kind == SelectKind::Face;
}

// Whether the radius is the picked face's.
bool radiusFromFace(const CommandState& state) {
  return helixCurveOnFace(state) && state.checked(QStringLiteral("face_radius"));
}

} // namespace

CommandDef helixCurveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.helix_curve");
  def.name = QObject::tr("Helix Curve");
  def.icon = QStringLiteral("helix");
  def.tooltip = QObject::tr("A helical 3D curve about an axis, a path for Sweep and Pipe");
  def.keywords = {QStringLiteral("3d curve"), QStringLiteral("curve"), QStringLiteral("path"),
                  QStringLiteral("spiral"), QStringLiteral("thread")};
  def.featureType = QStringLiteral("helix_curve");
  const auto typeHas = [](const char* field) {
    return [field = QString::fromLatin1(field)](const CommandState& state) {
      return state.choice(QStringLiteral("type")).contains(field);
    };
  };
  def.inputs = {
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"),
                     SelectKind::SketchCurve | SelectKind::Axis | SelectKind::Edge | SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("An origin or construction axis, a straight edge, a sketch line, or a "
                                   "cylindrical or conical face"))
          .withAccepts([](const SelectionItem& item) {
            return item.kind == SelectKind::Axis || isLine(item) ||
                   (item.kind == SelectKind::Face && isAxial(item));
          }),
      checkInput(QStringLiteral("face_radius"), QObject::tr("Radius from Face"), true)
          .withTooltip(QObject::tr("Take the picked face's radius, so that the curve lies on the face"))
          .withVisible(helixCurveOnFace),
      valueInput(QStringLiteral("radius"), QObject::tr("Radius"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The distance from the axis where the curve starts"))
          .withVisible([](const CommandState& state) { return !radiusFromFace(state); }),
      choiceInput(QStringLiteral("type"), QObject::tr("Type"),
                  {{kRevolutionsAndHeight, QStringLiteral("Revolution and Height")},
                   {kRevolutionsAndPitch, QStringLiteral("Revolution and Pitch")},
                   {kHeightAndPitch, QStringLiteral("Height and Pitch")}},
                  kRevolutionsAndPitch)
          .withTooltip(QObject::tr("Which two of revolutions, height and pitch you give; the third follows")),
      valueInput(QStringLiteral("revolutions"), QObject::tr("Revolutions"), ValueKind::Unitless, QStringLiteral("4"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The turns; need not be whole"))
          .withVisible(typeHas("revolutions")),
      valueInput(QStringLiteral("height"), QObject::tr("Height"), ValueKind::Length, QStringLiteral("20 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the curve rises along the axis"))
          .withVisible(typeHas("height")),
      valueInput(QStringLiteral("pitch"), QObject::tr("Pitch"), ValueKind::Length, QStringLiteral("5 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The rise per turn"))
          .withVisible(typeHas("pitch")),
      valueInput(QStringLiteral("start_angle"), QObject::tr("Start Angle"), ValueKind::Angle,
                 QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("Where the curve starts round the axis")),
      valueInput(QStringLiteral("growth"), QObject::tr("Growth"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the curve moves out from the axis per turn, a conical helix; "
                                   "negative narrows it"))
          .withVisible([](const CommandState& state) { return !radiusFromFace(state); }),
      choiceInput(QStringLiteral("hand"), QObject::tr("Handedness"),
                  {{QStringLiteral("right"), QStringLiteral("Right Hand")},
                   {QStringLiteral("left"), QStringLiteral("Left Hand")}},
                  QStringLiteral("right"))
          .withTooltip(QObject::tr("The way the curve turns about the way it rises")),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withTooltip(QObject::tr("Rise against the axis direction")),
  };
  def.inputs += setbackInputs();
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& axis = state.items(QStringLiteral("axis"));
    if (axis.isEmpty()) {
      return Built::failure(QObject::tr("Select an axis."), QStringLiteral("axis"));
    }
    const QString type = state.choice(QStringLiteral("type"));
    QString pitch = state.expression(QStringLiteral("pitch"));
    QString revolutions = state.expression(QStringLiteral("revolutions"));
    if (type == kHeightAndPitch) {
      revolutions = ratio(state.expression(QStringLiteral("height")), pitch);
    } else if (type == kRevolutionsAndHeight) {
      pitch = ratio(state.expression(QStringLiteral("height")), revolutions);
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("helix_curve")},
                  {QStringLiteral("axis"), axis.first().reference()},
                  {QStringLiteral("pitch"), pitch},
                  {QStringLiteral("revolutions"), revolutions}};
    if (!radiusFromFace(state)) {
      result.def.insert(QStringLiteral("radius"), state.expression(QStringLiteral("radius")));
      if (!plainZero(state.expression(QStringLiteral("growth")))) {
        result.def.insert(QStringLiteral("growth"), state.expression(QStringLiteral("growth")));
      }
    }
    if (!plainZero(state.expression(QStringLiteral("start_angle")))) {
      result.def.insert(QStringLiteral("start_angle"), state.expression(QStringLiteral("start_angle")));
    }
    if (state.choice(QStringLiteral("hand")) == QStringLiteral("left")) {
      result.def.insert(QStringLiteral("left_handed"), true);
    }
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    addSetbacks(result.def, state);
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const SelectionItem axis = itemOf(feature.value(QStringLiteral("axis")), context);
    if (axis.isValid()) {
      state.setItems(QStringLiteral("axis"), {axis});
    }
    loadSetbacks(feature, state, context);
    const QString uid = feature.value(QStringLiteral("uid")).toString();
    const QString pitch = context.valueText(feature.value(QStringLiteral("pitch")), uid);
    const QString revolutions = context.valueText(feature.value(QStringLiteral("revolutions")), uid);
    if (const QString height = dividendOf(revolutions, pitch); !height.isEmpty()) {
      state.setChoice(QStringLiteral("type"), kHeightAndPitch);
      state.setText(QStringLiteral("height"), height);
      state.setText(QStringLiteral("pitch"), pitch);
    } else if (const QString rise = dividendOf(pitch, revolutions); !rise.isEmpty()) {
      state.setChoice(QStringLiteral("type"), kRevolutionsAndHeight);
      state.setText(QStringLiteral("height"), rise);
      state.setText(QStringLiteral("revolutions"), revolutions);
    } else {
      state.setChoice(QStringLiteral("type"), kRevolutionsAndPitch);
      state.setText(QStringLiteral("pitch"), pitch);
      state.setText(QStringLiteral("revolutions"), revolutions);
    }
    state.setChecked(QStringLiteral("face_radius"), !feature.contains(QStringLiteral("radius")));
    if (feature.contains(QStringLiteral("radius"))) {
      state.setText(QStringLiteral("radius"), context.valueText(feature.value(QStringLiteral("radius")), uid));
    }
    if (feature.contains(QStringLiteral("growth"))) {
      state.setText(QStringLiteral("growth"), context.valueText(feature.value(QStringLiteral("growth")), uid));
    }
    if (feature.contains(QStringLiteral("start_angle"))) {
      state.setText(QStringLiteral("start_angle"),
                    context.valueText(feature.value(QStringLiteral("start_angle")), uid));
    }
    state.setChoice(QStringLiteral("hand"), feature.value(QStringLiteral("left_handed")).toBool()
                                                ? QStringLiteral("left")
                                                : QStringLiteral("right"));
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
  };

  // A fixed axis (a script's) cannot be shown.
  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(feature.value(QStringLiteral("axis")), context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString type = state.choice(QStringLiteral("type"));
    const double height = state.value(QStringLiteral("height"));
    double pitch = state.value(QStringLiteral("pitch"));
    double turns = state.value(QStringLiteral("revolutions"));
    if (type == kHeightAndPitch) {
      turns = height / pitch;
    } else if (type == kRevolutionsAndHeight) {
      pitch = height / turns;
    }
    return QStringLiteral("Added helix curve, %1 turns of %2, %3, %4")
        .arg(number(turns), number(pitch),
             radiusFromFace(state) ? QStringLiteral("radius from the face")
                                   : QStringLiteral("radius %1").arg(number(state.value(QStringLiteral("radius")))),
             state.choice(QStringLiteral("hand")) == QStringLiteral("left") ? QStringLiteral("left-handed")
                                                                             : QStringLiteral("right-handed"));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Isoparametric Curve (mitcad#2522): a face's u or v curve as a 3D curve
// that follows the face, a path for the features after it as a Helix
// Curve's is. At Point: through the face's point nearest to where the face
// was clicked; At Position: a fraction of the face's range; Evenly Spaced:
// that many curves across the face.

namespace {

const QString kIsoFace = QStringLiteral("face");
const QString kIsoFacePick = QStringLiteral("face_pick");
const QString kIsoPlace = QStringLiteral("place");
const QString kIsoAtPoint = QStringLiteral("point");
const QString kIsoAtPosition = QStringLiteral("position");
const QString kIsoEvenly = QStringLiteral("count");
// An edited curve's component and its links' target, kept for isoHome().
const QString kIsoHome = QStringLiteral("face_home");

// The choices' labels, for the catalogues (their lists are made before the
// language is installed).
[[maybe_unused]] const char* const kIsoChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "U Direction"), QT_TRANSLATE_NOOP("Choice", "V Direction"),
    QT_TRANSLATE_NOOP("Choice", "At Point"), QT_TRANSLATE_NOOP("Choice", "At Position"),
    QT_TRANSLATE_NOOP("Choice", "Evenly Spaced")};

// Where the face input's item was clicked, kept with the item it was
// clicked on: {item, point} (the point in the item's component).
QJsonObject isoPick(const SelectionItem& item, const QJsonArray& point) {
  return {{QStringLiteral("item"), item.logDescription()}, {QStringLiteral("point"), point}};
}

// The point kept for the face picked now; empty when it was not clicked.
QJsonArray isoPickedPoint(const CommandState& state) {
  const Selection& face = state.items(kIsoFace);
  const QJsonObject pick = state.object(kIsoFacePick);
  if (face.isEmpty() || pick.value(QStringLiteral("item")).toString() != face.first().logDescription()) {
    return {};
  }
  const QJsonArray point = pick.value(QStringLiteral("point")).toArray();
  return point.size() == 3 ? point : QJsonArray();
}

// Where the curve goes (mitcad#2554): its component (an edited curve's
// own, else the active one) and the occurrence that component is seen at
// (an edited curve's links' target while it still places the component,
// else where the view shows the component, seenOccurrence(); empty in the
// root).
struct IsoHome {
  QString component = QStringLiteral("C0");
  QString occurrence;
};

// `key`: the state's object that keeps an edited curve's home (a Blend
// Curve keeps its own, mitcad#3118).
IsoHome isoHome(const CommandState& state, const CommandContext& context, const QString& key = kIsoHome) {
  IsoHome home;
  const QJsonObject kept = state.object(key);
  if (kept.contains(QStringLiteral("component"))) {
    home.component = str(kept, "component");
  } else {
    try {
      home.component = componentsOf(context).value(QStringLiteral("active")).toString(QStringLiteral("C0"));
    } catch (const std::exception&) {
      // The root then.
    }
  }
  if (home.component == QStringLiteral("C0")) {
    return home;
  }
  const QString target = str(kept, "target");
  if (!target.isEmpty() && occurrenceComponent(target, context) == home.component) {
    home.occurrence = target;
    return home;
  }
  home.occurrence = seenOccurrence(home.component, context);
  return home;
}

// A face picked in an occurrence of another component than the curve's:
// its body's link, {"source": <the occurrence it was picked at>,
// "target": <where the curve's component is seen>}, the root's empty path
// left out (the model's `links`, reference/sketch-3d.md "Isoparametric Curve"); an
// empty object for a face of the curve's own component. The model moves
// the face and the clicked point, which the view gives in the face's own
// component, into the curve's coordinates by it.
QJsonObject isoFaceLinks(const SelectionItem& face, const IsoHome& home, const CommandContext& context) {
  const QString component = occurrenceComponent(face.occurrence, context);
  if (component.isEmpty() || component == home.component) {
    return {};
  }
  QJsonObject link;
  if (!face.occurrence.isEmpty()) {
    link.insert(QStringLiteral("source"), face.occurrence);
  }
  if (!home.occurrence.isEmpty()) {
    link.insert(QStringLiteral("target"), home.occurrence);
  }
  return {{face.owner, link}};
}

// An edited Intersection or Projected Curve's component, for isoHome()
// (mitcad#6788).
const QString kKeepHome = QStringLiteral("keep_home");

// A click kept as the point where it hit, in the coordinates of the curve's
// component, as the model's `keep` has it. A click on a body is in the
// body's component already (SelectionItem::at); sketches and construction
// geometry are drawn placed, so one on them is a point of the design. An
// item without a click (a Browser row's) stays as it is; addKeepPoint asks
// for a click then.
SelectionItem keepPointItem(const SelectionItem& item, const CommandState& state, const CommandContext& context) {
  if (!item.at || isFixedPoint(item)) {
    return item;
  }
  const IsoHome home = isoHome(state, context, kKeepHome);
  const bool onBody =
      item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
  const QString from = onBody ? item.occurrence : QString();
  if (from == home.occurrence || (onBody && occurrenceComponent(from, context) == home.component)) {
    return fixedPointItem(*item.at, home.occurrence);
  }
  const QJsonArray occurrences = componentsOf(context).value(QStringLiteral("occurrences")).toArray();
  const std::optional<gp_Pnt> seen = clickInDesign(*item.at, occurrences, from);
  const std::optional<gp_Trsf> world = occurrenceWorldIn(occurrences, home.occurrence);
  if (!seen || !world) {
    return item;
  }
  const gp_Pnt own = seen->Transformed(world->Inverted());
  return fixedPointItem({own.X(), own.Y(), own.Z()}, home.occurrence);
}

InputDef keepPointInput() {
  return selectionInput(kKeepPoint, QObject::tr("Keep Point"),
                        SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::SketchCurve |
                            SelectKind::SketchPoint | SelectKind::Point,
                        0, 1)
      .withTooltip(QObject::tr("For a curve in several separate runs: click near a run to keep only that one"))
      .withEmptyText(QObject::tr("Every run"))
      .withoutMeshes()
      .withConvertNow(keepPointItem);
}

// The keep point, if any, into the definition; a failure for an item that
// has no place.
void addKeepPoint(Built& result, const CommandState& state) {
  const Selection& picked = state.items(kKeepPoint);
  if (picked.isEmpty()) {
    return;
  }
  const std::optional<std::array<double, 3>> at = fixedPointOf(picked.first());
  if (!at) {
    result = Built::failure(QObject::tr("Click in the view near the run to keep."), kKeepPoint);
    return;
  }
  result.def.insert(QStringLiteral("keep"), QJsonArray{(*at)[0], (*at)[1], (*at)[2]});
}

void loadKeepPoint(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  QJsonObject home;
  try {
    home.insert(QStringLiteral("component"),
                context
                    .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                  {QStringLiteral("uid"), feature.value(QStringLiteral("uid")).toString()}})
                    .value(QStringLiteral("component"))
                    .toString(QStringLiteral("C0")));
  } catch (const std::exception&) {
    // Not known: the active component, as for a new curve.
  }
  state.setObject(kKeepHome, home);
  const QJsonArray keep = feature.value(QStringLiteral("keep")).toArray();
  if (keep.size() == 3) {
    state.setItems(kKeepPoint, {fixedPointItem({keep.at(0).toDouble(), keep.at(1).toDouble(), keep.at(2).toDouble()},
                                               isoHome(state, context, kKeepHome).occurrence)});
  }
}

} // namespace

CommandDef isoparametricCurveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.isoparametric_curve");
  def.name = QObject::tr("Isoparametric Curve");
  def.icon = QStringLiteral("isoparametric-curve");
  def.tooltip = QObject::tr("A face's u or v curve as a 3D curve that follows the face");
  def.keywords = {QStringLiteral("iso curve"), QStringLiteral("isocurve"), QStringLiteral("uv curve"),
                  QStringLiteral("3d curve"), QStringLiteral("curve"), QStringLiteral("extract")};
  def.featureType = QStringLiteral("isoparametric_curve");
  const auto placeIs = [](const QString& place) {
    return [place](const CommandState& state) { return state.choice(kIsoPlace) == place; };
  };
  def.inputs = {
      selectionInput(kIsoFace, QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The face whose curve it is; At Point, where you click it"))
          .withOnPick(
              [](const SelectionItem& item, CommandState& state, const CommandContext&) {
                if (item.at) {
                  state.setObject(kIsoFacePick,
                                  isoPick(item, QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]}));
                }
              },
              false),
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"),
                  {{QStringLiteral("u"), QStringLiteral("U Direction")},
                   {QStringLiteral("v"), QStringLiteral("V Direction")}},
                  QStringLiteral("u"))
          .withTooltip(QObject::tr("Which way the curve runs: U holds the face's u parameter, V its v parameter")),
      choiceInput(kIsoPlace, QObject::tr("Place"),
                  {{kIsoAtPoint, QStringLiteral("At Point")},
                   {kIsoAtPosition, QStringLiteral("At Position")},
                   {kIsoEvenly, QStringLiteral("Evenly Spaced")}},
                  kIsoAtPoint)
          .withTooltip(QObject::tr("Through the point clicked on the face, at a position across it, or several "
                                   "curves evenly spaced")),
      valueInput(QStringLiteral("position"), QObject::tr("Position"), ValueKind::Unitless, QStringLiteral("0.5"))
          .withSlider(0.0, 1.0, 2)
          .withTooltip(QObject::tr("Where the curve lies across the face, from 0 to 1"))
          .withVisible(placeIs(kIsoAtPosition)),
      valueInput(QStringLiteral("count"), QObject::tr("Count"), ValueKind::Unitless, QStringLiteral("3"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("How many curves, evenly spaced across the face"))
          .withVisible(placeIs(kIsoEvenly)),
  };
  def.build = [](const CommandState& state, const CommandContext& context) {
    Built result;
    const Selection& face = state.items(kIsoFace);
    if (face.isEmpty()) {
      return Built::failure(QObject::tr("Select a face."), kIsoFace);
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("isoparametric_curve")},
                  {QStringLiteral("face"), face.first().reference()}};
    // A face of another component, linked from where it was picked
    // (mitcad#2554).
    const QJsonObject links = isoFaceLinks(face.first(), isoHome(state, context), context);
    if (!links.isEmpty()) {
      result.def.insert(QStringLiteral("links"), links);
    }
    if (state.choice(QStringLiteral("direction")) == QStringLiteral("v")) {
      result.def.insert(QStringLiteral("direction"), QStringLiteral("v"));
    }
    const QString place = state.choice(kIsoPlace);
    if (place == kIsoEvenly) {
      result.def.insert(QStringLiteral("count"), state.expression(QStringLiteral("count")));
    } else if (place == kIsoAtPosition) {
      result.def.insert(QStringLiteral("position"), state.expression(QStringLiteral("position")));
    } else {
      const QJsonArray point = isoPickedPoint(state);
      if (point.isEmpty()) {
        return Built::failure(QObject::tr("Click the face where the curve goes, or choose At Position."), kIsoFace);
      }
      result.def.insert(QStringLiteral("point"), point);
    }
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    // A linked face back in the occurrence it was picked at (mitcad#2554),
    // before its click point is kept with it.
    const QJsonObject links = feature.value(QStringLiteral("links")).toObject();
    SelectionItem face = itemOf(feature.value(QStringLiteral("face")), context);
    linkObject(face, links);
    if (face.isValid()) {
      state.setItems(kIsoFace, {face});
    }
    const QString uid = feature.value(QStringLiteral("uid")).toString();
    // The curve's component and its links' target, for isoHome().
    QJsonObject home;
    try {
      home.insert(QStringLiteral("component"),
                  context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}})
                      .value(QStringLiteral("component"))
                      .toString(QStringLiteral("C0")));
    } catch (const std::exception&) {
      // Not known: the active component, as for a new curve.
    }
    if (!links.isEmpty()) {
      home.insert(QStringLiteral("target"), str(links.constBegin().value().toObject(), "target"));
    }
    state.setObject(kIsoHome, home);
    state.setChoice(QStringLiteral("direction"), feature.value(QStringLiteral("direction")).toString() ==
                                                         QStringLiteral("v")
                                                     ? QStringLiteral("v")
                                                     : QStringLiteral("u"));
    if (feature.contains(QStringLiteral("count"))) {
      state.setChoice(kIsoPlace, kIsoEvenly);
      state.setText(QStringLiteral("count"), context.valueText(feature.value(QStringLiteral("count")), uid));
    } else if (feature.contains(QStringLiteral("position"))) {
      state.setChoice(kIsoPlace, kIsoAtPosition);
      state.setText(QStringLiteral("position"),
                    context.valueText(feature.value(QStringLiteral("position")), uid));
    } else {
      state.setChoice(kIsoPlace, kIsoAtPoint);
      const QJsonArray point = feature.value(QStringLiteral("point")).toArray();
      if (face.isValid() && point.size() == 3) {
        state.setObject(kIsoFacePick, isoPick(face, point));
      }
    }
  };

  // A fixed face (a script's) cannot be shown.
  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(feature.value(QStringLiteral("face")), context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString direction =
        state.choice(QStringLiteral("direction")) == QStringLiteral("v") ? QStringLiteral("V") : QStringLiteral("U");
    const QString place = state.choice(kIsoPlace);
    const QString where =
        place == kIsoEvenly
            ? QStringLiteral("%1 evenly spaced").arg(number(state.value(QStringLiteral("count"))))
            : place == kIsoAtPosition
                  ? QStringLiteral("at position %1").arg(number(state.value(QStringLiteral("position"))))
                  : QStringLiteral("through the picked point");
    return QStringLiteral("Added isoparametric curve, %1 direction, %2").arg(direction, where);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Blend Curve (mitcad#3116, GitHub mitcad/Mitcad#1078): a 3D curve between an
// end of a curve of one sketch and an end of a curve of another (planar or
// 3D, skew in space), Tangent or Curvature continuous at each end, each end
// with its own choice. Each curve is picked near the end to join, as the
// Sketch tab's Blend Curve takes them; the model's `sketch_curve_ends`
// query tells which end is nearer the click and where it is, for its mark.
// An end may also be an end of a model edge (mitcad#3118, GitHub
// mitcad/Mitcad#1087), in a placed component too: its body linked from
// where it was picked, as an Isoparametric Curve's face.

namespace {

const QString kBlendCurve1 = QStringLiteral("curve1");
const QString kBlendCurve2 = QStringLiteral("curve2");
// The end chosen on each pick, kept with the item it was chosen on: {item,
// end ("start" or "end"), point (the end in the curve's component, when
// the model gave it), seen (the same end in the design, where the
// occurrence the item was picked in shows it: its marker's place,
// mitcad#3467)}.
const QString kBlendEnd1 = QStringLiteral("end1");
const QString kBlendEnd2 = QStringLiteral("end2");
// An edited curve's component and its links' target, kept for isoHome().
const QString kBlendHome = QStringLiteral("blend_home");

// The choices' labels, for the catalogues (their lists are made before the
// language is installed).
[[maybe_unused]] const char* const kBlendChoiceNames[] = {QT_TRANSLATE_NOOP("Choice", "Tangent"),
                                                        QT_TRANSLATE_NOOP("Choice", "Curvature")};

// A picked open edge of a surface body (isOpeningEdge), which has no name,
// as the model's free edges entry, `{"body", "free_edges": {"opening",
// "at"}}`: a single free edge by its opening and its point, a whole
// opening by its opening alone. The model's `at` is a list of points; the
// item's name has the one point bare (freeEdgeItem), so it goes in a list
// of its own (Blend Curve's ends, mitcad#4096; Composite Curve's picks,
// mitcad#4169).
QJsonObject freeEdgesRef(const SelectionItem& item) {
  QJsonObject entry{{QStringLiteral("opening"), openingOf(item)}};
  if (const std::optional<std::array<double, 3>> at = freeEdgePoint(item)) {
    entry.insert(QStringLiteral("at"), QJsonArray{QJsonArray{(*at)[0], (*at)[1], (*at)[2]}});
  }
  return QJsonObject{{QStringLiteral("body"), item.owner}, {QStringLiteral("free_edges"), entry}};
}

// The reference of a picked curve as the model's blend_curve keeps an end
// (mitcad#4096): a free edge of a surface body as its free edges entry
// (freeEdgesRef, as a Composite Curve's pick); a curve feature's curve as
// `{"feature"}`, as a path names it (mitcad#4332); any other item by its
// reference.
QJsonValue blendCurveRef(const SelectionItem& item) {
  if (isFeatureCurve(item)) {
    return QJsonObject{{QStringLiteral("feature"), item.owner}};
  }
  if (!isOpeningEdge(item)) {
    return item.reference();
  }
  return freeEdgesRef(item);
}

// The item of a kept end's curve, as the view picks it: a free edge by its
// opening and point (mitcad#4096), a curve feature as its curve
// (mitcad#4332); invalid for a script's free edge entry the panel cannot
// show (not one point on one opening).
SelectionItem blendCurveItem(const QJsonValue& curve, const CommandContext& context) {
  const QJsonObject ref = curve.toObject();
  if (ref.contains(QStringLiteral("feature"))) {
    return featureCurveItem(str(ref, "feature"));
  }
  if (!ref.contains(QStringLiteral("free_edges"))) {
    return itemOf(curve, context);
  }
  const QJsonObject entry = ref.value(QStringLiteral("free_edges")).toObject();
  const QJsonArray at = entry.value(QStringLiteral("at")).toArray();
  if (!entry.contains(QStringLiteral("opening")) || entry.contains(QStringLiteral("faces")) || at.size() != 1 ||
      at.first().toArray().size() != 3) {
    return SelectionItem();
  }
  const QJsonArray p = at.first().toArray();
  return freeEdgeItem(str(ref, "body"), entry.value(QStringLiteral("opening")).toObject(),
                      {p[0].toDouble(), p[1].toDouble(), p[2].toDouble()});
}

// Whether a picked sketch curve can have ends (a circle or an ellipse has
// none; a closed spline is refused by the model). Any edge of a body is
// taken, a free edge of a surface body too (mitcad#4096), and a curve
// feature's curve (mitcad#4332, a Helix Curve): the model refuses a closed
// one (a whole circle, a closed chain) in words. Not a timeline feature
// that makes no curve.
bool blendCurveOpen(const SelectionItem& item) {
  if (item.kind == SelectKind::Edge || isFeatureCurve(item)) {
    return true;
  }
  return item.kind == SelectKind::SketchCurve && item.geometry != QStringLiteral("circle") &&
         item.geometry != QStringLiteral("ellipse");
}

// The end of `item` to join, as kept for it: `given` ("start" or "end"),
// or without one the end nearer where the curve was clicked (its end when
// it was not clicked or the model cannot tell), with the end's place. Of a
// curve feature's curve in several runs apart (mitcad#8128) an end of the
// run clicked, with the `run` the definition keeps for it, or `no_ends`
// when that run is closed; `run`: the one kept with `given`. The
// pointer's hover asks the same for its provisional marker (mitcad#3467),
// so that the marker shows the end the click then takes. `seenAt`: the
// occurrence that shows an item that names none (an edited curve's own
// component placed in the design, isoHome()). `quiet`: a curve without
// ends not logged (the hover asks at every move).
QJsonObject blendEndOf(const SelectionItem& item, const QString& given, const CommandContext& context,
                       const QString& seenAt = QString(), bool quiet = false, const QJsonObject& run = QJsonObject()) {
  QString end = given.isEmpty() ? QStringLiteral("end") : given;
  QJsonArray point;
  QJsonObject onRun = run;
  bool noEnds = false;
  try {
    QJsonObject question{{QStringLiteral("query"), QStringLiteral("sketch_curve_ends")},
                         {QStringLiteral("curve"), blendCurveRef(item)}};
    if (!run.isEmpty()) {
      question.insert(QStringLiteral("run"), run);
    } else if (given.isEmpty() && item.at && isFeatureCurve(item)) {
      question.insert(QStringLiteral("at"), QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
    }
    const QJsonObject ends = context.queryObject(question);
    onRun = ends.value(QStringLiteral("run")).toObject();
    noEnds = ends.value(QStringLiteral("no_ends")).toBool();
    const QJsonArray start = ends.value(QStringLiteral("start")).toArray();
    const QJsonArray finish = ends.value(QStringLiteral("end")).toArray();
    if (given.isEmpty() && item.at && start.size() == 3 && finish.size() == 3) {
      const auto squared = [&item](const QJsonArray& p) {
        double sum = 0.0;
        for (int i = 0; i < 3; ++i) {
          const double d = p.at(i).toDouble() - (*item.at)[static_cast<size_t>(i)];
          sum += d * d;
        }
        return sum;
      };
      end = squared(start) < squared(finish) ? QStringLiteral("start") : QStringLiteral("end");
    }
    point = end == QStringLiteral("start") ? start : finish;
  } catch (const std::exception& error) {
    // A curve the model cannot give ends of: the model's own message comes
    // with the preview.
    if (!quiet) {
      qDebug().noquote() << QStringLiteral("sketch_curve_ends of %1: %2")
                                .arg(item.logDescription(), logname::text(QString::fromUtf8(error.what())));
    }
  }
  QJsonObject pick{{QStringLiteral("item"), item.logDescription()}, {QStringLiteral("end"), end}};
  if (!onRun.isEmpty()) {
    pick.insert(QStringLiteral("run"), onRun);
  }
  if (noEnds) {
    pick.insert(QStringLiteral("no_ends"), true);
  }
  if (point.size() == 3) {
    pick.insert(QStringLiteral("point"), point);
    // Where the view shows it (mitcad#3467): an edge of a placed component
    // moved by the occurrence it was picked in, as the click's place is.
    std::optional<gp_Pnt> seen = gp_Pnt(point.at(0).toDouble(), point.at(1).toDouble(), point.at(2).toDouble());
    const QString occurrence = item.occurrence.isEmpty() ? seenAt : item.occurrence;
    if (!occurrence.isEmpty()) {
      try {
        seen = clickInDesign({seen->X(), seen->Y(), seen->Z()},
                             componentsOf(context).value(QStringLiteral("occurrences")).toArray(), occurrence);
      } catch (const std::exception&) {
        seen.reset(); // the occurrences unknown: no marker rather than a wrong one
      }
    }
    if (seen) {
      pick.insert(QStringLiteral("seen"), QJsonArray{seen->X(), seen->Y(), seen->Z()});
    }
  }
  return pick;
}

// Whether a click on the curve feature picked already in an input takes
// another end of its runs than the one kept under `key` (mitcad#8128): the
// pick then moves there, as the hover's marker shows, and is not taken out.
std::function<bool(const SelectionItem&, const CommandState&, const CommandContext&)> takesOtherRunEnd(
    const QString& key) {
  return [key](const SelectionItem& item, const CommandState& state, const CommandContext& context) {
    if (!isFeatureCurve(item)) {
      return false;
    }
    const QJsonObject now = blendEndOf(item, QString(), context, QString(), true);
    const QJsonObject kept = state.object(key);
    return now.contains(QStringLiteral("no_ends")) ||
           (now.contains(QStringLiteral("run")) &&
            (now.value(QStringLiteral("run")) != kept.value(QStringLiteral("run")) || str(now, "end") != str(kept, "end")));
  };
}

// The refusal of a click on a closed run of a curve in several
// (mitcad#8128).
QString closedRunText() {
  return QObject::tr("That part of the curve is closed and has no end to join: pick an open part.");
}

// A marker of an end kept or offered for `input` (mitcad#3467): End 1 or
// End 2 where the view shows the end; none without its place.
std::optional<PreviewMarker> blendEndMarker(const QString& input, const QJsonObject& end) {
  const QJsonArray seen = end.value(QStringLiteral("seen")).toArray();
  if (seen.size() != 3) {
    return std::nullopt;
  }
  PreviewMarker marker{input == kBlendCurve1 ? QObject::tr("End 1") : QObject::tr("End 2"),
                       gp_Pnt(seen.at(0).toDouble(), seen.at(1).toDouble(), seen.at(2).toDouble())};
  marker.input = input;
  return marker;
}

// The end kept for the curve picked now in `input`; empty when none was
// kept for it.
QJsonObject keptBlendEnd(const CommandState& state, const QString& input, const QString& key) {
  const Selection& items = state.items(input);
  const QJsonObject kept = state.object(key);
  if (items.size() != 1 || str(kept, "item") != items.first().logDescription()) {
    return QJsonObject();
  }
  return kept;
}

} // namespace

CommandDef blendCurveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.blend_curve");
  def.name = QObject::tr("Blend Curve");
  def.icon = QStringLiteral("blend-curve");
  def.tooltip = QObject::tr("A 3D curve that joins the ends of two curves or edges smoothly");
  def.keywords = {QStringLiteral("blend"),    QStringLiteral("connect"),   QStringLiteral("smooth"),
                  QStringLiteral("3d curve"), QStringLiteral("curve"),     QStringLiteral("path"),
                  QStringLiteral("tangent"),  QStringLiteral("curvature continuous")};
  def.featureType = QStringLiteral("blend_curve");
  const auto curveInput = [](const QString& id, const QString& key, const QString& label) {
    // A curve feature too (mitcad#4332): a Helix Curve, a 3D Equation
    // Curve, another Blend Curve, picked in the view, the Browser or the
    // timeline.
    return selectionInput(id, label, SelectKind::SketchCurve | SelectKind::Edge | SelectKind::Feature, 1, 1)
        .withTooltip(QObject::tr("A sketch curve, a model edge or a curve feature, picked near the end to join"))
        .withAccepts(blendCurveOpen)
        .withRefusedHint([](const SelectionItem&, const CommandState&) {
          return QObject::tr("A closed curve has no end to join: pick a line, an arc or an open spline.");
        })
        .withOnPick(
            [key](const SelectionItem& item, CommandState& state, const CommandContext& context) {
              state.setObject(key, blendEndOf(item, QString(), context));
            },
            false)
        .withRepickChooses(takesOtherRunEnd(key))
        // A curve selected before the command, near the end to join: its
        // end chosen and marked as a click's (mitcad#3467).
        .withOnPickPreselected()
        // An open edge of a surface body (an edge of one face only, which
        // has no name), picked as that single edge (mitcad#4096).
        .withFreeEdges();
  };
  const QVector<QPair<QString, QString>> continuity = {{QStringLiteral("tangent"), QStringLiteral("Tangent")},
                                                       {QStringLiteral("curvature"), QStringLiteral("Curvature")}};
  def.inputs = {
      curveInput(kBlendCurve1, kBlendEnd1, QObject::tr("Curve 1")),
      choiceInput(QStringLiteral("continuity1"), QObject::tr("Continuity 1"), continuity, QStringLiteral("tangent"))
          .withTooltip(QObject::tr("At the first end: Tangent keeps the curve's direction, Curvature its curvature "
                                   "too")),
      curveInput(kBlendCurve2, kBlendEnd2, QObject::tr("Curve 2")),
      choiceInput(QStringLiteral("continuity2"), QObject::tr("Continuity 2"), continuity, QStringLiteral("tangent"))
          .withTooltip(QObject::tr("At the second end: Tangent keeps the curve's direction, Curvature its "
                                   "curvature too")),
  };
  // A design of curve features alone too (mitcad#4332).
  def.enabled = [&context] { return hasSketches(context, true) || hasBodies(context) || hasFeatureCurves(context); };

  def.build = [](const CommandState& state, const CommandContext& context) {
    Built result;
    const std::array<std::array<QString, 4>, 2> ends = {
        std::array<QString, 4>{kBlendCurve1, kBlendEnd1, QStringLiteral("continuity1"), QStringLiteral("first")},
        std::array<QString, 4>{kBlendCurve2, kBlendEnd2, QStringLiteral("continuity2"), QStringLiteral("second")}};
    QJsonObject feature{{QStringLiteral("type"), QStringLiteral("blend_curve")}};
    QJsonObject links;
    for (const auto& [input, key, choice, field] : ends) {
      const Selection& items = state.items(input);
      if (items.size() != 1) {
        return Built::failure(input == kBlendCurve1
                                  ? QObject::tr("Pick the first curve or edge near the end to join.")
                                  : QObject::tr("Pick the second curve or edge near the end to join."),
                              input);
      }
      QJsonObject kept = keptBlendEnd(state, input, key);
      if (kept.isEmpty()) {
        // Selected before the command started: the end nearer its click.
        kept = blendEndOf(items.first(), QString(), context);
      }
      if (kept.value(QStringLiteral("no_ends")).toBool()) {
        return Built::failure(closedRunText(), input);
      }
      QJsonObject joined{{QStringLiteral("curve"), blendCurveRef(items.first())},
                         {QStringLiteral("end"), str(kept, "end")},
                         {QStringLiteral("continuity"), state.choice(choice)}};
      if (kept.contains(QStringLiteral("run"))) {
        joined.insert(QStringLiteral("run"), kept.value(QStringLiteral("run")));
      }
      feature.insert(field, joined);
      // An edge of another component, linked from where it was picked
      // (mitcad#3118).
      if (items.first().kind == SelectKind::Edge) {
        const QJsonObject link = isoFaceLinks(items.first(), isoHome(state, context, kBlendHome), context);
        for (auto it = link.constBegin(); it != link.constEnd(); ++it) {
          links.insert(it.key(), it.value());
        }
      }
    }
    if (!links.isEmpty()) {
      feature.insert(QStringLiteral("links"), links);
    }
    result.def = feature;
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const std::array<std::array<QString, 4>, 2> ends = {
        std::array<QString, 4>{kBlendCurve1, kBlendEnd1, QStringLiteral("continuity1"), QStringLiteral("first")},
        std::array<QString, 4>{kBlendCurve2, kBlendEnd2, QStringLiteral("continuity2"), QStringLiteral("second")}};
    // Linked edges back in the occurrences they were picked at
    // (mitcad#3118), and the curve's component and its links' target for
    // isoHome().
    const QJsonObject links = feature.value(QStringLiteral("links")).toObject();
    QJsonObject home;
    try {
      home.insert(QStringLiteral("component"),
                  context
                      .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                    {QStringLiteral("uid"), feature.value(QStringLiteral("uid")).toString()}})
                      .value(QStringLiteral("component"))
                      .toString(QStringLiteral("C0")));
    } catch (const std::exception&) {
      // Not known: the active component, as for a new curve.
    }
    if (!links.isEmpty()) {
      home.insert(QStringLiteral("target"), str(links.constBegin().value().toObject(), "target"));
    }
    state.setObject(kBlendHome, home);
    // Where the curve's own component is seen: its ends' markers there
    // (mitcad#3467), for the items that name no occurrence.
    const QString homeAt = isoHome(state, context, kBlendHome).occurrence;
    for (const auto& [input, key, choice, field] : ends) {
      const QJsonObject end = feature.value(field).toObject();
      SelectionItem item = blendCurveItem(end.value(QStringLiteral("curve")), context);
      if (item.kind == SelectKind::Edge && links.contains(item.owner)) {
        item.occurrence = str(links.value(item.owner).toObject(), "source");
      }
      if (item.isValid()) {
        state.setItems(input, {item});
        // The stored end, marked as soon as the panel opens.
        state.setObject(key, blendEndOf(item, end.value(QStringLiteral("end")).toString(QStringLiteral("end")),
                                        context, homeAt, false, end.value(QStringLiteral("run")).toObject()));
      }
      state.setChoice(choice, end.value(QStringLiteral("continuity")).toString() == QStringLiteral("curvature")
                                  ? QStringLiteral("curvature")
                                  : QStringLiteral("tangent"));
    }
  };

  // The ends joined, marked while the panel is open (mitcad#3467): each
  // from its pick on, in its input's colour, whether the other curve is
  // picked yet and whatever the preview does; the end kept for the pick is
  // the one the build joins (keptBlendEnd), where the view shows it.
  def.pickMarkers = [](const CommandState& state, const CommandContext&) {
    std::vector<PreviewMarker> markers;
    const std::array<std::pair<QString, QString>, 2> picks = {std::pair<QString, QString>{kBlendCurve1, kBlendEnd1},
                                                             std::pair<QString, QString>{kBlendCurve2, kBlendEnd2}};
    for (const auto& [input, key] : picks) {
      if (const auto marker = blendEndMarker(input, keptBlendEnd(state, input, key))) {
        markers.push_back(*marker);
      }
    }
    return markers;
  };
  // The end a click on the curve or edge under the pointer would join: the
  // same choice as the click's, from where the pointer is on it.
  def.hoverMarker = [](const QString& input, const SelectionItem& item, const CommandState&,
                       const CommandContext& context) -> std::optional<PreviewMarker> {
    if (!item.at || (input != kBlendCurve1 && input != kBlendCurve2)) {
      return std::nullopt;
    }
    return blendEndMarker(input, blendEndOf(item, QString(), context, QString(), true));
  };
  // What to pick next under the title (mitcad#3467).
  def.pickPromptAbove = true;

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added blend curve, %1 at the first end and %2 at the second")
        .arg(state.choice(QStringLiteral("continuity1")), state.choice(QStringLiteral("continuity2")));
  };
  return def;
}

// ---------------------------------------------------------------------------
// 3D Equation Curve (mitcad#3222): a feature curve of the formulas x(t),
// y(t) and z(t) of the parameters over a range of t, in a frame the user
// picks (the origin when none), a path for the features after it as a Helix
// Curve's curve is. Its formulas and range are the Sketch tab's Equation
// Curve's parametric ones in space; the curve is previewed as they are
// typed.

namespace {

const QString kEquationFrame = QStringLiteral("frame");
const QString kEquationUnit = QStringLiteral("variable_unit");

// The suffix of the range inputs the Variable uses: `_t` for a plain t,
// `_x` for a length, `_a` for an angle.
QString equationCurveRange(const CommandState& state) {
  const QString unit = state.choice(kEquationUnit);
  if (unit == QLatin1String("length")) {
    return QStringLiteral("_x");
  }
  return unit == QLatin1String("angle") ? QStringLiteral("_a") : QStringLiteral("_t");
}

std::function<bool(const CommandState&)> equationCurveRangeIs(const char* suffix) {
  return [suffix](const CommandState& state) { return equationCurveRange(state) == QLatin1String(suffix); };
}

} // namespace

CommandDef equationCurve3dCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.equation_curve");
  def.name = QObject::tr("3D Equation Curve");
  def.icon = QStringLiteral("equation-curve");
  def.tooltip = QObject::tr("A 3D curve of formulas x(t), y(t) and z(t), a path for Sweep and Pipe");
  def.keywords = {QStringLiteral("formula"), QStringLiteral("equation"), QStringLiteral("parametric"),
                  QStringLiteral("3d curve"), QStringLiteral("curve"),   QStringLiteral("path"),
                  QStringLiteral("spring"),   QStringLiteral("spiral")};
  def.featureType = QStringLiteral("equation_curve");
  const QVector<QPair<QString, QString>> units = {{QStringLiteral("none"), QStringLiteral("Plain number")},
                                                  {QStringLiteral("length"), QStringLiteral("Length")},
                                                  {QStringLiteral("angle"), QStringLiteral("Angle")}};
  const QString ofT = QObject::tr("A formula of t and the parameters, giving a length; angles in radians");
  def.inputs = {
      textInput(QStringLiteral("x"), QObject::tr("x(t)"), QStringLiteral("10*cos(t)"))
          .withFormulaVariable(QStringLiteral("t"), kEquationUnit)
          .withTooltip(ofT),
      textInput(QStringLiteral("y"), QObject::tr("y(t)"), QStringLiteral("10*sin(t)"))
          .withFormulaVariable(QStringLiteral("t"), kEquationUnit)
          .withTooltip(ofT),
      textInput(QStringLiteral("z"), QObject::tr("z(t)"), QStringLiteral("5*t/(2*PI)"))
          .withFormulaVariable(QStringLiteral("t"), kEquationUnit)
          .withTooltip(ofT),
      choiceInput(kEquationUnit, QObject::tr("Variable"), units, QStringLiteral("none"))
          .withTooltip(QObject::tr("What t is in the formulas and the range: a plain number, a length or an angle")),
      valueInput(QStringLiteral("start_t"), QObject::tr("Start"), ValueKind::Unitless, QStringLiteral("0"))
          .withVisible(equationCurveRangeIs("_t"))
          .withTooltip(QObject::tr("Where t starts, a plain number")),
      valueInput(QStringLiteral("end_t"), QObject::tr("End"), ValueKind::Unitless, QStringLiteral("8*PI"))
          .withVisible(equationCurveRangeIs("_t"))
          .withTooltip(QObject::tr("Where t ends, beyond its start")),
      valueInput(QStringLiteral("start_x"), QObject::tr("Start"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible(equationCurveRangeIs("_x"))
          .withTooltip(QObject::tr("Where t starts, a length")),
      valueInput(QStringLiteral("end_x"), QObject::tr("End"), ValueKind::Length, QStringLiteral("20 mm"))
          .withVisible(equationCurveRangeIs("_x"))
          .withTooltip(QObject::tr("Where t ends, beyond its start")),
      valueInput(QStringLiteral("start_a"), QObject::tr("Start"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withVisible(equationCurveRangeIs("_a"))
          .withTooltip(QObject::tr("The angle t starts at")),
      valueInput(QStringLiteral("end_a"), QObject::tr("End"), ValueKind::Angle, QStringLiteral("1440 deg"))
          .withVisible(equationCurveRangeIs("_a"))
          .withTooltip(QObject::tr("The angle t ends at, beyond its start")),
      selectionInput(kEquationFrame, QObject::tr("Frame"), SelectKind::Plane | SelectKind::Face, 0, 1)
          .withAccepts([](const SelectionItem& item) { return item.kind != SelectKind::Face || isPlanar(item); })
          .withoutMeshes()
          .withTooltip(QObject::tr("The frame of x, y and z: a plane, a Coordinate System or a planar face; the "
                                   "origin when none")),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.01 mm"))
          .withExactDefault()
          .withTooltip(QObject::tr("How far the curve may be from its formulas; a smaller tolerance places more "
                                   "points")),
  };

  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    QJsonObject feature{{QStringLiteral("type"), QStringLiteral("equation_curve")}};
    for (const QString& field : {QStringLiteral("x"), QStringLiteral("y"), QStringLiteral("z")}) {
      const QString text = state.text(field).trimmed();
      if (text.isEmpty()) {
        return Built::failure(QObject::tr("Type the formula %1(t).").arg(field), field);
      }
      feature.insert(field, text);
    }
    const QString range = equationCurveRange(state);
    const QString start = state.expression(QStringLiteral("start") + range).trimmed();
    if (start.isEmpty()) {
      return Built::failure(QObject::tr("Give the start of the range."), QStringLiteral("start") + range);
    }
    const QString end = state.expression(QStringLiteral("end") + range).trimmed();
    if (end.isEmpty()) {
      return Built::failure(QObject::tr("Give the end of the range."), QStringLiteral("end") + range);
    }
    feature.insert(QStringLiteral("start"), start);
    feature.insert(QStringLiteral("end"), end);
    const QString unit = state.choice(kEquationUnit);
    if (!unit.isEmpty() && unit != QLatin1String("none")) {
      feature.insert(kEquationUnit, unit);
    }
    // A copied curve keeps the units its formulas are read in (mitcad#6908).
    const QString ownUnits = QLatin1String(InputDef::kFormulaUnits);
    if (const QJsonObject copied = state.object(ownUnits); !copied.isEmpty()) {
      feature.insert(ownUnits, copied);
    }
    const Selection& frame = state.items(kEquationFrame);
    if (!frame.isEmpty()) {
      feature.insert(kEquationFrame, frame.first().reference());
    }
    const double tolerance = state.value(QStringLiteral("tolerance"));
    if (!(tolerance > 0.0)) {
      return Built::failure(QObject::tr("The tolerance must be greater than zero."), QStringLiteral("tolerance"));
    }
    if (std::abs(tolerance - 0.01) > 1e-12) {
      feature.insert(QStringLiteral("tolerance"), tolerance);
    }
    result.def = feature;
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    for (const QString& field : {QStringLiteral("x"), QStringLiteral("y"), QStringLiteral("z")}) {
      state.setText(field, feature.value(field).toString());
    }
    const QString unit = feature.value(kEquationUnit).toString(QStringLiteral("none"));
    state.setChoice(kEquationUnit, unit);
    const QString range = equationCurveRange(state);
    // A bare number of a copied curve's range is in its own units
    // (mitcad#6908), a bare one in the field in the design's.
    const QString ownUnits = QLatin1String(InputDef::kFormulaUnits);
    const QJsonObject copied = feature.value(ownUnits).toObject();
    state.setObject(ownUnits, copied);
    const QString own = range == QLatin1String("_x")   ? copied.value(QStringLiteral("length")).toString()
                        : range == QLatin1String("_a") ? copied.value(QStringLiteral("angle")).toString()
                                                       : QString();
    state.setText(QStringLiteral("start") + range,
                  numberWithUnit(feature.value(QStringLiteral("start")).toString(), own));
    state.setText(QStringLiteral("end") + range, numberWithUnit(feature.value(QStringLiteral("end")).toString(), own));
    if (feature.contains(QStringLiteral("tolerance"))) {
      state.setText(QStringLiteral("tolerance"),
                    QStringLiteral("%1 mm").arg(number(feature.value(QStringLiteral("tolerance")).toDouble())));
    }
    if (feature.contains(kEquationFrame)) {
      const SelectionItem frame = itemOf(feature.value(kEquationFrame), context);
      if (frame.isValid()) {
        state.setItems(kEquationFrame, {frame});
      }
    }
  };

  // A fixed frame (a script's) cannot be shown.
  def.canEdit = [&context](const QJsonObject& feature) {
    return !feature.contains(kEquationFrame) || isShowable(feature.value(kEquationFrame), context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString range = equationCurveRange(state);
    return QStringLiteral("Added 3D equation curve, x(t) = %1, y(t) = %2, z(t) = %3, t from %4 to %5%6")
        .arg(state.text(QStringLiteral("x")).trimmed(), state.text(QStringLiteral("y")).trimmed(),
             state.text(QStringLiteral("z")).trimmed(), state.expression(QStringLiteral("start") + range),
             state.expression(QStringLiteral("end") + range),
             state.items(kEquationFrame).isEmpty() ? QStringLiteral(", at the origin")
                                                   : QStringLiteral(", in the picked frame"));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Curve on Face (mitcad#3532, GitHub mitcad/Mitcad#1166): a free curve on
// one face through fit points clicked on it, in the Surface tab's Curves
// group. The first click chooses the face and places no point (mitcad#8105);
// each click on it then adds a point at the end; a click on a point taken
// already takes it out again; a click on another body's face starts again
// with that face and no point. The model lays the curve on the face through the points and says
// so when it would leave the face between them (the preview's error). An
// edit shows the points and takes clicks the same way.
//
// Edited like a spline (mitcad#4145, GitHub mitcad/Mitcad#1380): the points
// are marked on the face, numbered; a point dragged moves along the face
// (the item under the pointer, CommandDef::itemDragged), the preview
// following; a click on the curve between two points inserts a point there
// (the preview's polyline, kept by previewReported); each change of the
// points is one step of the panel's Undo. Each end may be held, Free,
// Coincident, Tangent or Curvature (Blend Curve's words), at a curve, an
// edge or (Coincident) a point it meets, with a Flip of the direction.

namespace {

const QString kCurveFace = QStringLiteral("face");
// The panel's Undo of the points (mitcad#4145): {"steps": [<fit_points>,
// ...]}, each the points before a change.
const QString kFitHistory = QStringLiteral("fit_history");
// A point being dragged: {"index": i, "before": <fit_points>}.
const QString kFitDrag = QStringLiteral("fit_drag");
// The preview's curve as a polyline, {"points": [...], "for": <the points
// it was made through>}, in the curve's component's coordinates.
const QString kFitCurve = QStringLiteral("fit_curve");
// The most changes the panel's Undo keeps.
constexpr qsizetype kFitHistorySteps = 200;
// Where the preview's curve meets what holds its ends (mitcad#4413), from
// the report's `curve_on_face`: {"start": [x, y, z], "end": [...]} in the
// curve's component's coordinates, each with what held that end then
// ("start_for", "end_for": heldFor), so that a held end is marked there
// only while it is held so.
const QString kFitHeld = QStringLiteral("fit_held");
// What the drag of the first or the last point was over at its last move
// with the model free to pick (mitcad#4413): a curve, an edge or a point
// it may snap onto, as items; none over the face.
const QString kFitSnap = QStringLiteral("fit_snap");
// The panel's Undo of a snap (mitcad#4413): the targets an end had before,
// kept as items under this prefix and a number, counted here; of a face
// pick (mitcad#8105) the faces before it.
const QString kFitUndoTargets = QStringLiteral("fit_undo_target_");
const QString kFitUndoCount = QStringLiteral("fit_undo_count");

// The choices of each end, for the catalogues (their lists are made before
// the language is installed; Tangent and Curvature are Blend Curve's).
[[maybe_unused]] const char* const kCurveEndChoiceNames[] = {QT_TRANSLATE_NOOP("Choice", "Free"),
                                                             QT_TRANSLATE_NOOP("Choice", "Coincident")};
// The fit points: {"face": <the face's key>, "points": [[x, y, z], ...]},
// in the coordinates of the face's body, where the view's clicks give them.
const QString kFitPoints = QStringLiteral("fit_points");
// The Face input's faces as they were after its last change: what a click
// finds chosen, since the input has the clicked face already when its
// onPick runs (mitcad#8105).
const QString kFitFaces = QStringLiteral("fit_faces");
// An edited curve's component and its links' target, for isoHome().
const QString kCurveHome = QStringLiteral("curve_home");
// How near (in pixels) a click must be to a point to take it out.
constexpr double kFitPointPixels = 8.0;

QJsonArray fitPoints(const CommandState& state) {
  return state.object(kFitPoints).value(QStringLiteral("points")).toArray();
}

// The body the points were clicked on, as one key: the faces of one body,
// as they are seen at one occurrence, take points of one curve
// (mitcad#4640).
QString fitFaceKey(const SelectionItem& face) { return face.owner + QLatin1Char('|') + face.occurrence; }

// Whether `item` is one of the faces chosen for the curve (mitcad#4640): a
// point dragged or clicked on it is on the curve's faces.
bool isCurveFace(const SelectionItem& item, const CommandState& state) {
  const Selection& faces = state.items(kCurveFace);
  return std::any_of(faces.begin(), faces.end(), [&item](const SelectionItem& face) {
    return face.owner == item.owner && face.name == item.name && face.occurrence == item.occurrence;
  });
}

void setCurveFaces(CommandState& state, const Selection& faces) {
  state.setItems(kCurveFace, faces);
  state.setItems(kFitFaces, faces);
}

void setFitPoints(CommandState& state, const QJsonArray& points, const QString& face) {
  state.setObject(kFitPoints, {{QStringLiteral("face"), face}, {QStringLiteral("points"), points}});
}

std::optional<gp_Pnt> fitPoint(const QJsonValue& value) {
  const QJsonArray p = value.toArray();
  if (p.size() != 3) {
    return std::nullopt;
  }
  return gp_Pnt(p.at(0).toDouble(), p.at(1).toDouble(), p.at(2).toDouble());
}

// The points as they are before a change, kept for the panel's Undo
// (mitcad#4145).
void keepForUndo(CommandState& state, const QJsonObject& before) {
  QJsonArray steps = state.object(kFitHistory).value(QStringLiteral("steps")).toArray();
  steps.append(before);
  while (steps.size() > kFitHistorySteps) {
    steps.removeFirst();
  }
  state.setObject(kFitHistory, {{QStringLiteral("steps"), steps}});
}

// Items as they are before a change, kept for a step of the panel's Undo
// (mitcad#4413): the key they are under.
QString keepItemsForUndo(CommandState& state, const Selection& items) {
  const qint64 count = state.object(kFitUndoCount).value(QStringLiteral("n")).toInteger() + 1;
  state.setObject(kFitUndoCount, {{QStringLiteral("n"), count}});
  const QString key = kFitUndoTargets + QString::number(count);
  state.setItems(key, items);
  return key;
}

// How near (mm) a click at `at` must be to a point or to the curve to take
// it: kFitPointPixels on the screen there; 0 without a view.
double fitPointReach(const gp_Pnt& at, const CommandContext& context) {
  const double pixel = context.pixelSize(at);
  return std::isfinite(pixel) && pixel > 0.0 ? kFitPointPixels * pixel : 0.0;
}

// The point within reach of `at`, if any; not those `skipped` (a held
// end's, shown where the model holds it, mitcad#4413).
std::optional<qsizetype> fitPointNear(const QJsonArray& points, const gp_Pnt& at, double reach,
                                      const std::array<qsizetype, 2>& skipped = {-1, -1}) {
  for (qsizetype i = 0; i < points.size(); ++i) {
    if (i == skipped[0] || i == skipped[1]) {
      continue;
    }
    const std::optional<gp_Pnt> taken = fitPoint(points.at(i));
    if (taken && taken->Distance(at) <= reach) {
      return i;
    }
  }
  return std::nullopt;
}

// The input ids and the model's field of each end (mitcad#4145).
struct CurveEndInputs {
  QString condition;
  QString target;
  QString flip;
  QString field;
};

const std::array<CurveEndInputs, 2> kCurveEnds = {
    CurveEndInputs{QStringLiteral("start_condition"), QStringLiteral("start_target"), QStringLiteral("start_flip"),
                   QStringLiteral("start")},
    CurveEndInputs{QStringLiteral("end_condition"), QStringLiteral("end_target"), QStringLiteral("end_flip"),
                   QStringLiteral("end")}};

bool isPointTarget(const SelectionItem& item) {
  return item.kind == SelectKind::SketchPoint || item.kind == SelectKind::Vertex;
}

// The end of the curve picked as an end's target, with its run, kept as
// Blend Curve keeps its picks' (mitcad#8128, blendEndOf).
QString targetEndKey(const CurveEndInputs& end) { return end.target + QStringLiteral("_end"); }

// What an end is held by now, as the preview's held places are kept for
// (kFitHeld, mitcad#4413): its condition and its target; empty when free.
QString heldFor(const CurveEndInputs& end, const CommandState& state) {
  const QString condition = state.choice(end.condition);
  if (condition.isEmpty() || condition == QStringLiteral("free")) {
    return QString();
  }
  QStringList words{condition};
  for (const SelectionItem& item : state.items(end.target)) {
    words << item.logDescription();
  }
  const QJsonObject kept = keptBlendEnd(state, end.target, targetEndKey(end));
  if (kept.contains(QStringLiteral("run"))) {
    words << str(kept, "end")
          << QString::fromUtf8(
                 QJsonDocument(kept.value(QStringLiteral("run")).toObject()).toJson(QJsonDocument::Compact));
  }
  return words.join(QLatin1Char('|'));
}

// Where the model holds end `which` (0 the start, 1 the end), in the
// curve's component's coordinates (mitcad#4413): from the last preview made
// with that end held as it is now; none for a free end, before such a
// preview, and with fewer than two points.
std::optional<gp_Pnt> heldPlace(const CommandState& state, std::size_t which) {
  if (fitPoints(state).size() < 2 || which >= kCurveEnds.size()) {
    return std::nullopt;
  }
  const CurveEndInputs& end = kCurveEnds[which];
  const QString now = heldFor(end, state);
  const QJsonObject held = state.object(kFitHeld);
  if (now.isEmpty() || held.value(end.field + QStringLiteral("_for")).toString() != now) {
    return std::nullopt;
  }
  return fitPoint(held.value(end.field));
}

// The points shown at the place the model holds them, not where they were
// clicked (mitcad#4413): the first and the last while held and placed by
// the preview; -1 for none. They are not dragged, taken out or snapped.
std::array<qsizetype, 2> heldIndices(const CommandState& state) {
  const qsizetype count = fitPoints(state).size();
  return {heldPlace(state, 0) ? qsizetype(0) : qsizetype(-1), heldPlace(state, 1) ? count - 1 : qsizetype(-1)};
}

// The occurrences the view shows the points and the curve at (mitcad#4183,
// mitcad#4413): the face's for the points (where it was clicked); for the
// preview's curve and the held ends, which are in the curve's component's
// coordinates, the same when the face is the curve's component's, else the
// occurrence the curve's component is seen at (`home`, as Blend Curve's
// ends are shown); with the components' tree when any is placed. Without
// `curve`, the face's alone (the points' markers without a held end or a
// snap: no question of the curve's component).
struct CurveFrames {
  QString face;
  QString curve;
  QString home;
  QJsonArray occurrences;
};

CurveFrames curveFrames(const CommandState& state, const CommandContext& context, bool curve = true) {
  CurveFrames frames;
  const Selection& face = state.items(kCurveFace);
  if (!face.isEmpty()) {
    frames.face = face.first().occurrence;
    frames.curve = frames.face;
  }
  if (curve) {
    const IsoHome home = isoHome(state, context, kCurveHome);
    frames.home = home.occurrence;
    if (!face.isEmpty() && !isoFaceLinks(face.first(), home, context).isEmpty()) {
      frames.curve = home.occurrence;
    }
  }
  if (!frames.face.isEmpty() || !frames.curve.isEmpty() || !frames.home.isEmpty()) {
    frames.occurrences = componentsOf(context).value(QStringLiteral("occurrences")).toArray();
  }
  return frames;
}

// A point of a component seen at `occurrence` in the design, and back.
std::optional<gp_Pnt> toDesign(const gp_Pnt& p, const CurveFrames& frames, const QString& occurrence) {
  if (occurrence.isEmpty()) {
    return p;
  }
  return clickInDesign({p.X(), p.Y(), p.Z()}, frames.occurrences, occurrence);
}

std::optional<gp_Pnt> fromDesign(const gp_Pnt& p, const CurveFrames& frames, const QString& occurrence) {
  if (occurrence.isEmpty()) {
    return p;
  }
  const std::optional<gp_Trsf> world = occurrenceWorldIn(frames.occurrences, occurrence);
  if (!world) {
    return std::nullopt;
  }
  return p.Transformed(world->Inverted());
}

// Where the view shows each held end (mitcad#4413); none for a free end or
// one the preview has not placed.
std::array<std::optional<gp_Pnt>, 2> heldSeen(const CommandState& state, const CurveFrames& frames) {
  std::array<std::optional<gp_Pnt>, 2> seen;
  for (std::size_t which = 0; which < seen.size(); ++which) {
    if (const std::optional<gp_Pnt> place = heldPlace(state, which)) {
      seen[which] = toDesign(*place, frames, frames.curve);
    }
  }
  return seen;
}

// What the first or the last point snaps onto (mitcad#4413): `item`, a
// curve, an edge or a point under the pointer, and the place in the design
// it is held at, the curve's end nearer where the pointer is on it or the
// point itself, when that lies within kFitPointPixels of the pointer.
struct FitSnap {
  SelectionItem item;
  gp_Pnt seen;
  // The curve's end as blendEndOf gives it, with its run (mitcad#8128);
  // empty for a point.
  QJsonObject end;
};

std::optional<FitSnap> fitSnapOf(const SelectionItem& item, const CurveFrames& frames,
                                 const CommandContext& context) {
  if (!item.isValid() || !item.at || item.kind == SelectKind::Face) {
    return std::nullopt;
  }
  // Where the pointer is on it, placed as its end or point is below: a
  // point by its own occurrence (as the view's shape of it), a curve's end
  // as Blend Curve's (an item naming none seen at the curve's home).
  const QString occurrence = item.occurrence.isEmpty() && !isPointTarget(item) ? frames.home : item.occurrence;
  const std::optional<gp_Pnt> pointer =
      toDesign(gp_Pnt((*item.at)[0], (*item.at)[1], (*item.at)[2]), frames, occurrence);
  if (!pointer) {
    return std::nullopt;
  }
  std::optional<gp_Pnt> seen;
  QJsonObject end;
  if (isPointTarget(item)) {
    // The point as the view shows it, placed by its occurrence.
    const TopoDS_Shape shape = context.itemShape(item);
    if (!shape.IsNull()) {
      const TopExp_Explorer vertex(shape, TopAbs_VERTEX);
      if (vertex.More()) {
        seen = BRep_Tool::Pnt(TopoDS::Vertex(vertex.Current()));
      }
    }
  } else {
    // The end the model takes, as a Blend Curve's end is chosen.
    end = blendEndOf(item, QString(), context, frames.home, true);
    seen = fitPoint(end.value(QStringLiteral("seen")));
  }
  if (!seen || seen->Distance(*pointer) > fitPointReach(*seen, context)) {
    return std::nullopt;
  }
  return FitSnap{item, *seen, end};
}

// Where the points, the click and the preview's curve are compared for an
// insert (mitcad#4183): none for a face of the curve's own component (the
// points' coordinates are the curve's); for a face of another component,
// linked, the occurrence the face was clicked in (the points and the click
// are in its component's coordinates) and the one the curve's component
// is seen at (the preview's curve is in the curve's), each taken into the
// design.
struct InsertFrames {
  QString face;
  QString curve;
  QJsonArray occurrences;
};

// A point of the face's (`from` the face's occurrence) or of the curve's
// component in the design; as it is without frames.
std::optional<gp_Pnt> inInsertFrame(const gp_Pnt& p, const std::optional<InsertFrames>& frames, bool ofFace) {
  if (!frames) {
    return p;
  }
  return clickInDesign({p.X(), p.Y(), p.Z()}, frames->occurrences, ofFace ? frames->face : frames->curve);
}

// A click at `at` on the preview's curve between two points (mitcad#4145):
// the place the new point takes there; none when the click is not within
// `reach` of the curve shown for these points. On a face of another
// component (mitcad#4183) the points, the click and the curve are compared
// in the design (`frames`).
std::optional<qsizetype> insertionIndex(const CommandState& state, const QJsonArray& points, const gp_Pnt& at,
                                        double reach, const std::optional<InsertFrames>& frames) {
  const QJsonObject curve = state.object(kFitCurve);
  if (points.size() < 2 || curve.value(QStringLiteral("for")).toArray() != points) {
    return std::nullopt;
  }
  std::vector<gp_Pnt> line;
  for (const QJsonValue& value : curve.value(QStringLiteral("points")).toArray()) {
    const std::optional<gp_Pnt> p = fitPoint(value);
    const std::optional<gp_Pnt> seen = p ? inInsertFrame(*p, frames, false) : std::nullopt;
    if (!seen) {
      return std::nullopt; // the occurrences unknown: added at the end rather than in a wrong place
    }
    line.push_back(*seen);
  }
  std::vector<gp_Pnt> taken;
  const std::array<qsizetype, 2> held = heldIndices(state);
  for (qsizetype i = 0; i < points.size(); ++i) {
    // A held end where the curve meets what holds it (mitcad#4413), in
    // the curve's coordinates as the curve is.
    const std::optional<gp_Pnt> heldAt = i == held[0]   ? heldPlace(state, 0)
                                         : i == held[1] ? heldPlace(state, 1)
                                                        : std::nullopt;
    const std::optional<gp_Pnt> p = heldAt ? heldAt : fitPoint(points.at(i));
    const std::optional<gp_Pnt> seen = p ? inInsertFrame(*p, frames, !heldAt) : std::nullopt;
    if (!seen) {
      return std::nullopt;
    }
    taken.push_back(*seen);
  }
  const std::optional<gp_Pnt> clicked = inInsertFrame(at, frames, true);
  if (!clicked) {
    return std::nullopt;
  }
  const std::optional<std::size_t> index = fitPointInsertion(line, taken, *clicked, reach);
  if (!index) {
    return std::nullopt;
  }
  return static_cast<qsizetype>(*index);
}

// A click on the face: a point added at the end, inserted between two on
// the curve (mitcad#4145), or the point clicked taken out. A click on
// another face of the same body adds that face to the curve's faces and the
// point to the points (mitcad#4640). With no face of its body chosen before
// it, the click chooses the face and places no point (mitcad#8105): the first
// one, one after Face was cleared (the points on that body stay) and one on
// another body (the faces and the points start again). Each change is one
// step of the panel's Undo.
void pickFitPoint(const SelectionItem& item, CommandState& state, const CommandContext& context) {
  if (!item.at) {
    return;
  }
  const gp_Pnt at((*item.at)[0], (*item.at)[1], (*item.at)[2]);
  const QJsonObject before = state.object(kFitPoints);
  QJsonArray points = fitPoints(state);
  const QString face = fitFaceKey(item);
  if (before.value(QStringLiteral("face")).toString() != face) {
    points = QJsonArray();
    Selection kept;
    for (const SelectionItem& chosen : state.items(kCurveFace)) {
      if (fitFaceKey(chosen) == face) {
        kept.append(chosen);
      }
    }
    if (kept.size() != state.items(kCurveFace).size()) {
      state.setItems(kCurveFace, kept);
    }
  }
  const Selection chosen = state.items(kFitFaces);
  if (picksFaceOnly(chosen, item)) {
    QJsonObject step = before;
    step.insert(QStringLiteral("faces"), keepItemsForUndo(state, chosen));
    keepForUndo(state, step);
    setFitPoints(state, points, face);
    qDebug().noquote() << QStringLiteral("Curve on Face: face picked, %1")
                              .arg(points.isEmpty() ? QStringLiteral("no points")
                                                    : QStringLiteral("%1 points kept").arg(points.size()));
    return;
  }
  const double reach = fitPointReach(at, context);
  const std::array<qsizetype, 2> held = heldIndices(state);
  if (!points.isEmpty() && (held[0] >= 0 || held[1] >= 0)) {
    // A click on a held end's marker (mitcad#4413): it stays where what
    // holds it puts it; nothing changes.
    try {
      const CurveFrames shown = curveFrames(state, context);
      const std::array<std::optional<gp_Pnt>, 2> seen = heldSeen(state, shown);
      const std::optional<gp_Pnt> clicked = toDesign(at, shown, shown.face);
      for (std::size_t which = 0; which < seen.size(); ++which) {
        if (clicked && seen[which] && seen[which]->Distance(*clicked) <= fitPointReach(*seen[which], context)) {
          qDebug().noquote() << QStringLiteral("Curve on Face: point %1 is held by the %2's target")
                                    .arg(held[which] + 1)
                                    .arg(kCurveEnds[which].field);
          return;
        }
      }
    } catch (const std::exception&) {
      // The occurrences unknown: the click as before.
    }
  }
  keepForUndo(state, before);
  if (const std::optional<qsizetype> taken = fitPointNear(points, at, reach, held)) {
    points.removeAt(*taken);
    setFitPoints(state, points, face);
    qDebug().noquote() << QStringLiteral("Curve on Face: point %1 taken out, %2 left").arg(*taken + 1).arg(points.size());
    return;
  }
  const QJsonArray place{at.X(), at.Y(), at.Z()};
  // The preview's curve is in the curve's component: in the points' own
  // coordinates unless the face is another component's (linked); then all
  // three are compared in the design (mitcad#4183).
  bool known = true;
  std::optional<InsertFrames> frames;
  try {
    const IsoHome home = isoHome(state, context, kCurveHome);
    if (!isoFaceLinks(item, home, context).isEmpty()) {
      frames = InsertFrames{item.occurrence, home.occurrence,
                            componentsOf(context).value(QStringLiteral("occurrences")).toArray()};
    }
  } catch (const std::exception&) {
    known = false;
  }
  if (const std::optional<qsizetype> between =
          known ? insertionIndex(state, points, at, reach, frames) : std::optional<qsizetype>()) {
    points.insert(*between, place);
    setFitPoints(state, points, face);
    qDebug().noquote() << QStringLiteral("Curve on Face: point %1 inserted at %2, %3, %4, %5 in all")
                              .arg(*between + 1)
                              .arg(number(at.X()), number(at.Y()), number(at.Z()))
                              .arg(points.size());
    return;
  }
  points.append(place);
  setFitPoints(state, points, face);
  qDebug().noquote() << QStringLiteral("Curve on Face: point %1 at %2, %3, %4")
                            .arg(points.size())
                            .arg(number(at.X()), number(at.Y()), number(at.Z()));
}

// The first or the last point let go on `item` (mitcad#4413): when it
// lies within reach of the end of a curve or an edge, or of a point
// (fitSnapOf), the point goes there and that end becomes Coincident with
// it, its Start Target or End Target; the condition can then be changed.
// One step of the panel's Undo, which gives the end its condition and
// target back too. False when it snaps onto nothing.
bool snapFitPoint(qsizetype index, const SelectionItem& item, const QJsonObject& before, CommandState& state,
                  const CommandContext& context) {
  QJsonArray points = fitPoints(state);
  if (points.size() < 2 || (index != 0 && index != points.size() - 1)) {
    return false;
  }
  const CurveEndInputs& end = kCurveEnds[index == 0 ? std::size_t{0} : std::size_t{1}];
  std::optional<FitSnap> snap;
  CurveFrames frames;
  try {
    frames = curveFrames(state, context);
    snap = fitSnapOf(item, frames, context);
  } catch (const std::exception&) {
    return false; // the model cannot place it: no snap
  }
  if (!snap) {
    return false;
  }
  // The point at the end it meets, in the face's coordinates, so that it
  // picks that end of the curve (the nearer one) and shows there when the
  // end is set Free again.
  if (const std::optional<gp_Pnt> place = fromDesign(snap->seen, frames, frames.face)) {
    points.replace(index, QJsonArray{place->X(), place->Y(), place->Z()});
  }
  setFitPoints(state, points, before.value(QStringLiteral("face")).toString());
  // The panel's Undo: the points and the end as they were.
  const Selection targetsBefore = state.items(end.target);
  const QString targets = keepItemsForUndo(state, targetsBefore);
  QJsonObject step = before;
  step.insert(QStringLiteral("held_end"), QJsonObject{{QStringLiteral("field"), end.field},
                                                      {QStringLiteral("condition"), state.choice(end.condition)},
                                                      {QStringLiteral("flip"), state.checked(end.flip)},
                                                      {QStringLiteral("target_end"), state.object(targetEndKey(end))},
                                                      {QStringLiteral("targets"), targets}});
  keepForUndo(state, step);
  state.setChoice(end.condition, QStringLiteral("coincident"));
  state.setItems(end.target, {snap->item});
  state.setObject(targetEndKey(end), snap->end);
  qDebug().noquote() << QStringLiteral("Curve on Face: point %1 snapped onto %2 at %3, %4, %5, %6 coincident")
                            .arg(index + 1)
                            .arg(snap->item.logDescription())
                            .arg(number(snap->seen.X()), number(snap->seen.Y()), number(snap->seen.Z()))
                            .arg(end.field);
  return true;
}

// A point dragged along the face (mitcad#4145, CommandDef::itemDragged):
// pressed within reach of a point of the face under the pointer, it
// follows the pointer over that face and over the curve's other faces
// (mitcad#4640; off them it stays where it was last on one); let go, it
// stays there as one step of the panel's Undo;
// cut off, it goes back. A held end's point, shown where the model holds
// it, is not dragged (mitcad#4413). The first and the last point snap:
// over a curve, an edge or a point (itemDragKinds) the point waits and the
// marker offers the curve's nearer end or the point when it is within
// reach (pickMarkers); let go there, it snaps onto it (snapFitPoint).
bool dragFitPoint(const SelectionItem& under, PlaneDragPhase phase, CommandState& state,
                  const CommandContext& context) {
  const QJsonObject kept = state.object(kFitPoints);
  const QString face = kept.value(QStringLiteral("face")).toString();
  const bool onFace = under.isValid() && under.kind == SelectKind::Face && under.at && fitFaceKey(under) == face &&
                      isCurveFace(under, state);
  const std::optional<gp_Pnt> at =
      onFace ? std::optional<gp_Pnt>(gp_Pnt((*under.at)[0], (*under.at)[1], (*under.at)[2])) : std::nullopt;
  QJsonArray points = fitPoints(state);
  if (phase == PlaneDragPhase::Pressed) {
    state.setObject(kFitDrag, QJsonObject());
    state.setItems(kFitSnap, {});
    if (!at) {
      return false;
    }
    const std::optional<qsizetype> index =
        fitPointNear(points, *at, fitPointReach(*at, context), heldIndices(state));
    if (!index) {
      return false;
    }
    const bool snaps = points.size() >= 2 && (*index == 0 || *index == points.size() - 1);
    state.setObject(kFitDrag, {{QStringLiteral("index"), static_cast<qint64>(*index)},
                               {QStringLiteral("before"), kept},
                               {QStringLiteral("snaps"), snaps}});
    return true;
  }
  const QJsonObject drag = state.object(kFitDrag);
  if (drag.isEmpty()) {
    return false;
  }
  const auto index = static_cast<qsizetype>(drag.value(QStringLiteral("index")).toInteger(-1));
  if (index < 0 || index >= points.size()) {
    state.setObject(kFitDrag, QJsonObject());
    state.setItems(kFitSnap, {});
    return false;
  }
  const Selection offered = state.items(kFitSnap);
  if (phase == PlaneDragPhase::Cancelled) {
    state.setObject(kFitDrag, QJsonObject());
    state.setItems(kFitSnap, {});
    state.setObject(kFitPoints, drag.value(QStringLiteral("before")).toObject());
    return true;
  }
  const bool snaps = drag.value(QStringLiteral("snaps")).toBool();
  // Over something to snap onto: the point waits where it was; over the
  // face, none is offered. Off the items (or while the model computes,
  // when the view picks nothing) the last one stays.
  const bool over = snaps && under.isValid() && under.kind != SelectKind::Face && under.at.has_value();
  bool changed = false;
  if (over && (offered.size() != 1 || offered.first() != under || offered.first().at != under.at)) {
    state.setItems(kFitSnap, {under});
    changed = true;
  } else if (snaps && under.isValid() && !over && !offered.isEmpty()) {
    state.setItems(kFitSnap, {});
    changed = true;
  }
  if (at) {
    points.replace(index, QJsonArray{at->X(), at->Y(), at->Z()});
    setFitPoints(state, points, face);
    changed = true;
  }
  if (phase == PlaneDragPhase::Moved) {
    return changed;
  }
  // Let go: one change for the panel's Undo.
  state.setObject(kFitDrag, QJsonObject());
  state.setItems(kFitSnap, {});
  const QJsonObject before = drag.value(QStringLiteral("before")).toObject();
  if (snaps) {
    // On what the pointer is over now, else what it was last over.
    const SelectionItem onto = under.isValid() ? (over ? under : SelectionItem())
                                               : (offered.isEmpty() ? SelectionItem() : offered.first());
    if (onto.isValid() && snapFitPoint(index, onto, before, state, context)) {
      return true;
    }
  }
  if (state.object(kFitPoints) == before) {
    return false;
  }
  keepForUndo(state, before);
  if (const std::optional<gp_Pnt> moved = fitPoint(points.at(index))) {
    qDebug().noquote() << QStringLiteral("Curve on Face: point %1 dragged to %2, %3, %4")
                              .arg(index + 1)
                              .arg(number(moved->X()), number(moved->Y()), number(moved->Z()));
  }
  return true;
}

// An end's definition, none for a free end (left out of the curve's), or
// the failure of the panel's inputs.
std::optional<QJsonObject> curveEndOf(const CurveEndInputs& end, const CommandState& state, Built& result,
                                      const CommandContext& context) {
  const QString condition = state.choice(end.condition);
  if (condition.isEmpty() || condition == QStringLiteral("free")) {
    return std::nullopt;
  }
  const bool start = end.field == QStringLiteral("start");
  const Selection& items = state.items(end.target);
  if (items.size() != 1) {
    result = Built::failure(start ? QObject::tr("Pick the curve, edge or point the start meets.")
                                  : QObject::tr("Pick the curve, edge or point the end meets."),
                            end.target);
    return std::nullopt;
  }
  QJsonObject held{{QStringLiteral("condition"), condition}};
  if (isPointTarget(items.first())) {
    if (condition != QStringLiteral("coincident")) {
      result = Built::failure(start ? QObject::tr("A point has no direction: pick a curve or an edge for a Tangent "
                                                  "or Curvature start.")
                                    : QObject::tr("A point has no direction: pick a curve or an edge for a Tangent "
                                                  "or Curvature end."),
                              end.target);
      return std::nullopt;
    }
    held.insert(QStringLiteral("point"), items.first().reference());
    return held;
  }
  const QJsonValue curve = pathOf(items, false, result, end.target, context);
  if (!result.error.isEmpty()) {
    return std::nullopt;
  }
  held.insert(QStringLiteral("curve"), curve);
  if (isFeatureCurve(items.first())) {
    // The end picked of a curve in several runs apart (mitcad#8128); of any
    // other curve the model takes the end nearer the curve's own.
    QJsonObject kept = keptBlendEnd(state, end.target, targetEndKey(end));
    if (kept.isEmpty()) {
      kept = blendEndOf(items.first(), QString(), context);
    }
    if (kept.value(QStringLiteral("no_ends")).toBool()) {
      result = Built::failure(closedRunText(), end.target);
      return std::nullopt;
    }
    if (kept.contains(QStringLiteral("run"))) {
      held.insert(QStringLiteral("run"), kept.value(QStringLiteral("run")));
      held.insert(QStringLiteral("end"), str(kept, "end"));
    }
  }
  if (condition != QStringLiteral("coincident") && state.checked(end.flip)) {
    held.insert(QStringLiteral("flip"), true);
  }
  return held;
}

bool isBodyTarget(const SelectionItem& item) {
  return item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
}

// What an end meets in another component than the curve's (mitcad#4183),
// linked from the occurrence it was picked at: an edge's or a vertex's body
// into `links` (the model's, as the face's body), a sketch's, a 3D
// sketch's or a curve feature's into `datumLinks` (the model's
// `datum_links`). Nothing for what the curve's own component holds.
void linkCurveEnd(const SelectionItem& item, const IsoHome& home, QJsonObject& links, QJsonObject& datumLinks,
                  const CommandContext& context) {
  if (isBodyTarget(item)) {
    const QJsonObject link = isoFaceLinks(item, home, context);
    for (auto it = link.constBegin(); it != link.constEnd(); ++it) {
      links.insert(it.key(), it.value());
    }
    return;
  }
  QString component;
  try {
    component = context
                    .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                  {QStringLiteral("uid"), item.owner}})
                    .value(QStringLiteral("component"))
                    .toString(QStringLiteral("C0"));
  } catch (const std::exception&) {
    return; // not a feature the model knows: left to the model
  }
  if (component == home.component) {
    return;
  }
  const QString source = linkSource(item, component, context);
  QJsonObject link;
  if (!source.isEmpty()) {
    link.insert(QStringLiteral("source"), source);
  }
  if (!home.occurrence.isEmpty()) {
    link.insert(QStringLiteral("target"), home.occurrence);
  }
  datumLinks.insert(item.owner, link);
}

// An end's target back in the occurrence its link was made from
// (mitcad#4183), so that it shows and is linked again as it was.
void unlinkCurveEnd(SelectionItem& item, const QJsonObject& links, const QJsonObject& datumLinks) {
  const QJsonObject& map = isBodyTarget(item) ? links : datumLinks;
  if (map.contains(item.owner)) {
    item.occurrence = str(map.value(item.owner).toObject(), "source");
  }
}

// An end's definition into the panel's inputs; `links` and `datumLinks`
// the curve's, for a target of another component.
void loadCurveEnd(const CurveEndInputs& end, const QJsonObject& held, CommandState& state,
                  const CommandContext& context, const QJsonObject& links, const QJsonObject& datumLinks) {
  const QString condition = held.value(QStringLiteral("condition")).toString(QStringLiteral("free"));
  state.setChoice(end.condition, condition);
  state.setChecked(end.flip, held.value(QStringLiteral("flip")).toBool());
  if (held.contains(QStringLiteral("point"))) {
    SelectionItem item = itemOf(held.value(QStringLiteral("point")), context);
    if (item.isValid()) {
      unlinkCurveEnd(item, links, datumLinks);
      state.setItems(end.target, {item});
    }
  } else if (held.contains(QStringLiteral("curve"))) {
    if (auto items = pathItems(held.value(QStringLiteral("curve")), context)) {
      for (SelectionItem& item : *items) {
        unlinkCurveEnd(item, links, datumLinks);
      }
      state.setItems(end.target, *items);
      // The run its end is on, as it was kept (mitcad#8128).
      if (held.contains(QStringLiteral("run")) && items->size() == 1) {
        state.setObject(targetEndKey(end), {{QStringLiteral("item"), items->first().logDescription()},
                                            {QStringLiteral("end"), str(held, "end")},
                                            {QStringLiteral("run"), held.value(QStringLiteral("run"))}});
      }
    }
  }
}

// An end's words for the log: "start tangent", none when free.
QString curveEndWords(const CurveEndInputs& end, const CommandState& state) {
  const QString condition = state.choice(end.condition);
  if (condition.isEmpty() || condition == QStringLiteral("free")) {
    return QString();
  }
  return QStringLiteral("%1 %2%3")
      .arg(end.field, condition,
           condition != QStringLiteral("coincident") && state.checked(end.flip) ? QStringLiteral(" flipped")
                                                                                : QString());
}

} // namespace

CommandDef curveOnFaceCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("surface.curve_on_face");
  def.name = QObject::tr("Curve on Face");
  def.icon = QStringLiteral("curve-on-face");
  def.tooltip = QObject::tr("A free curve on one face or several that meet, through points picked on them");
  def.keywords = {QStringLiteral("freeform curve"), QStringLiteral("spline on face"), QStringLiteral("curve on surface"),
                  QStringLiteral("3d curve"), QStringLiteral("curve"), QStringLiteral("draw")};
  def.featureType = QStringLiteral("curve_on_face");
  def.inputs = {
      // One face or several of one body meeting at edges (mitcad#4640).
      selectionInput(kCurveFace, QObject::tr("Face"), SelectKind::Face, 1, 0)
          .withTooltip(QObject::tr("One face, or several of one body meeting at edges: pick the face, then click the "
                                   "curve's points"))
          .withoutMeshes()
          .withOnPick(pickFitPoint)
          .withOnChange([](CommandState& state, const CommandContext&) {
            const Selection faces = state.items(kCurveFace);
            state.setItems(kFitFaces, faces);
          })
          .withItemsWords([](const Selection& items, const CommandState& state, const CommandContext&) {
            if (items.isEmpty()) {
              return QString();
            }
            return QObject::tr("%1, %2").arg(
                QObject::tr("%n face(s)", nullptr, static_cast<int>(items.size())),
                QObject::tr("%n point(s)", nullptr, static_cast<int>(fitPoints(state).size())));
          }),
  };
  // Each end held (mitcad#4145): its condition, what it meets (a curve or
  // an edge, at its end nearer the curve's; a point for Coincident) and,
  // for Tangent and Curvature, Flip.
  const QVector<QPair<QString, QString>> conditions = {{QStringLiteral("free"), QStringLiteral("Free")},
                                                       {QStringLiteral("coincident"), QStringLiteral("Coincident")},
                                                       {QStringLiteral("tangent"), QStringLiteral("Tangent")},
                                                       {QStringLiteral("curvature"), QStringLiteral("Curvature")}};
  for (const CurveEndInputs& end : kCurveEnds) {
    const bool start = end.field == QStringLiteral("start");
    const QString condition = end.condition;
    def.inputs += {
        choiceInput(end.condition, start ? QObject::tr("Start") : QObject::tr("End"), conditions,
                    QStringLiteral("free"))
            .withTooltip(start ? QObject::tr("How the start meets another curve: at its end, along it, or with its "
                                             "curvature too")
                               : QObject::tr("How the end meets another curve: at its end, along it, or with its "
                                             "curvature too")),
        selectionInput(end.target, start ? QObject::tr("Start Target") : QObject::tr("End Target"),
                       kPathKinds | SelectKind::SketchPoint | SelectKind::Vertex, 1, 1)
            .withTooltip(start ? QObject::tr("The curve or edge the start meets at its nearer end, or a point it "
                                             "lies on")
                               : QObject::tr("The curve or edge the end meets at its nearer end, or a point it lies "
                                             "on"))
            .withAccepts([&context](const SelectionItem& item) { return isPointTarget(item) || pathTakes(item, context); })
            // Of a curve in several runs apart the end clicked, on its run
            // (mitcad#8128).
            .withOnPick(
                [end](const SelectionItem& item, CommandState& state, const CommandContext& context) {
                  state.setObject(targetEndKey(end),
                                  isFeatureCurve(item) ? blendEndOf(item, QString(), context) : QJsonObject());
                },
                false)
            .withRepickChooses(takesOtherRunEnd(targetEndKey(end)))
            .withVisible([condition](const CommandState& state) {
              const QString chosen = state.choice(condition);
              return !chosen.isEmpty() && chosen != QStringLiteral("free");
            }),
        flipInput(end.flip, start ? QObject::tr("Flip Start") : QObject::tr("Flip End"))
            .withTooltip(start ? QObject::tr("Leave the other curve the other way at the start")
                               : QObject::tr("Arrive the other way at the end"))
            .withVisible([condition](const CommandState& state) {
              const QString chosen = state.choice(condition);
              return chosen == QStringLiteral("tangent") || chosen == QStringLiteral("curvature");
            }),
    };
  }
  // A face selected before the command is chosen: the first click on it
  // places point 1.
  def.preselected = [](const Selection&, CommandState& state, const CommandContext&) {
    const Selection faces = state.items(kCurveFace);
    state.setItems(kFitFaces, faces);
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext& context) {
    const Selection& face = state.items(kCurveFace);
    if (face.isEmpty()) {
      return Built::failure(QObject::tr("Select a face."), kCurveFace);
    }
    const QJsonArray points = fitPoints(state);
    if (points.size() < 2) {
      return Built::failure(QObject::tr("Click the face at two points or more where the curve runs."), kCurveFace);
    }
    // Several faces (mitcad#4640): of one body, the first in `face`, the
    // others in `faces`; whether they meet at edges the model says.
    QJsonArray more;
    for (qsizetype i = 1; i < face.size(); ++i) {
      if (fitFaceKey(face.at(i)) != fitFaceKey(face.first())) {
        return Built::failure(QObject::tr("Pick faces of one body: the curve lies on faces that meet at edges."),
                              kCurveFace);
      }
      more.append(face.at(i).reference());
    }
    Built result;
    result.def = {{QStringLiteral("type"), QStringLiteral("curve_on_face")},
                  {QStringLiteral("face"), face.first().reference()},
                  {QStringLiteral("points"), points}};
    if (!more.isEmpty()) {
      result.def.insert(QStringLiteral("faces"), more);
    }
    // A face of another component, linked from where it was picked, as an
    // Isoparametric Curve's; the points stay in that component's
    // coordinates, where the clicks gave them.
    const IsoHome home = isoHome(state, context, kCurveHome);
    QJsonObject links = isoFaceLinks(face.first(), home, context);
    QJsonObject datumLinks;
    // The ends held (mitcad#4145); a free one is left out. What one meets
    // in another component is linked from where it was picked
    // (mitcad#4183).
    for (const CurveEndInputs& end : kCurveEnds) {
      Built failed;
      const std::optional<QJsonObject> held = curveEndOf(end, state, failed, context);
      if (!failed.error.isEmpty()) {
        return failed;
      }
      if (held) {
        result.def.insert(end.field, *held);
        for (const SelectionItem& item : state.items(end.target)) {
          linkCurveEnd(item, home, links, datumLinks, context);
        }
      }
    }
    if (!links.isEmpty()) {
      result.def.insert(QStringLiteral("links"), links);
    }
    if (!datumLinks.isEmpty()) {
      result.def.insert(QStringLiteral("datum_links"), datumLinks);
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    // A linked face back in the occurrence it was picked at.
    const QJsonObject links = feature.value(QStringLiteral("links")).toObject();
    SelectionItem face = itemOf(feature.value(QStringLiteral("face")), context);
    linkObject(face, links);
    if (!face.isValid()) {
      return;
    }
    // The curve's component and its links' target, for isoHome().
    QJsonObject home;
    try {
      home.insert(QStringLiteral("component"),
                  context
                      .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                    {QStringLiteral("uid"), feature.value(QStringLiteral("uid")).toString()}})
                      .value(QStringLiteral("component"))
                      .toString(QStringLiteral("C0")));
    } catch (const std::exception&) {
      // Not known: the active component, as for a new curve.
    }
    // Its ends' targets in other components (mitcad#4183) give the target
    // too when the face is the curve's own.
    const QJsonObject datumLinks = feature.value(QStringLiteral("datum_links")).toObject();
    if (!links.isEmpty()) {
      home.insert(QStringLiteral("target"), str(links.constBegin().value().toObject(), "target"));
    } else if (!datumLinks.isEmpty()) {
      home.insert(QStringLiteral("target"), str(datumLinks.constBegin().value().toObject(), "target"));
    }
    state.setObject(kCurveHome, home);
    // A face of the curve's own component has no link (isoFaceLinks):
    // it is seen where the curve's component is (mitcad#4559), the
    // occurrence the view's picks of it carry, so that the markers show
    // on it and a drag or a click on it is on the points' face. In the
    // root, or when the occurrences are unknown, none.
    if (!links.contains(face.owner)) {
      try {
        face.occurrence = isoHome(state, context, kCurveHome).occurrence;
      } catch (const std::exception&) {
        face.occurrence.clear();
      }
    }
    // Its further faces (mitcad#4640), of the same body: seen where the
    // first face is.
    Selection faces{face};
    for (const QJsonValue& value : feature.value(QStringLiteral("faces")).toArray()) {
      SelectionItem more = itemOf(value, context);
      if (more.isValid()) {
        more.occurrence = face.occurrence;
        faces.append(more);
      }
    }
    setCurveFaces(state, faces);
    QJsonArray points;
    for (const QJsonValue& point : feature.value(QStringLiteral("points")).toArray()) {
      if (fitPoint(point)) {
        points.append(point);
      }
    }
    setFitPoints(state, points, fitFaceKey(face));
    // The ends held (mitcad#4145); the panel's Undo starts again.
    QStringList held;
    for (const CurveEndInputs& end : kCurveEnds) {
      loadCurveEnd(end, feature.value(end.field).toObject(), state, context, links, datumLinks);
      const QString words = curveEndWords(end, state);
      held << (words.isEmpty() ? end.field + QStringLiteral(" free") : words);
    }
    state.setObject(kFitHistory, QJsonObject());
    qDebug().noquote() << QStringLiteral("Curve on Face: loaded %1 points, %2")
                              .arg(points.size())
                              .arg(held.join(QStringLiteral(", ")));
  };
  // A fixed face (a script's) cannot be shown.
  def.canEdit = [&context](const QJsonObject& feature) {
    const QJsonArray faces = feature.value(QStringLiteral("faces")).toArray();
    return isShowable(feature.value(QStringLiteral("face")), context) &&
           std::all_of(faces.begin(), faces.end(),
                       [&context](const QJsonValue& face) { return isShowable(face, context); });
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const qsizetype faces = state.items(kCurveFace).size();
    QString text = faces > 1 ? QStringLiteral("Added curve on %1 faces through %2 points")
                                   .arg(faces)
                                   .arg(fitPoints(state).size())
                             : QStringLiteral("Added curve on face through %1 points").arg(fitPoints(state).size());
    for (const CurveEndInputs& end : kCurveEnds) {
      const QString words = curveEndWords(end, state);
      if (!words.isEmpty()) {
        text += QStringLiteral(", ") + words;
      }
    }
    return text;
  };

  // The points marked on the face, numbered in their order (mitcad#4145),
  // in the Face input's colour, where the view shows them (a face of a
  // placed component moved by its occurrence, as the clicks' places are).
  // A held end's point where the preview's curve meets what holds it, not
  // where it was clicked (mitcad#4413); the first or the last point being
  // dragged over what it would snap onto as the pick's provisional marker
  // there.
  def.pickMarkers = [](const CommandState& state, const CommandContext& context) {
    std::vector<PreviewMarker> markers;
    const Selection& face = state.items(kCurveFace);
    if (face.isEmpty()) {
      return markers;
    }
    const QJsonArray points = fitPoints(state);
    const QJsonObject drag = state.object(kFitDrag);
    const auto dragged = static_cast<qsizetype>(drag.isEmpty() ? -1 : drag.value(QStringLiteral("index")).toInteger(-1));
    const bool snapping =
        dragged >= 0 && drag.value(QStringLiteral("snaps")).toBool() && !state.items(kFitSnap).isEmpty();
    const CurveFrames frames = curveFrames(state, context, snapping || heldPlace(state, 0) || heldPlace(state, 1));
    const std::array<std::optional<gp_Pnt>, 2> held = heldSeen(state, frames);
    const qsizetype last = points.size() - 1;
    std::optional<FitSnap> snap;
    if (snapping) {
      snap = fitSnapOf(state.items(kFitSnap).first(), frames, context);
    }
    for (qsizetype i = 0; i < points.size(); ++i) {
      std::optional<gp_Pnt> seen;
      if (points.size() >= 2 && i == 0 && held[0]) {
        seen = held[0];
      } else if (points.size() >= 2 && i == last && held[1]) {
        seen = held[1];
      } else if (const std::optional<gp_Pnt> clicked = fitPoint(points.at(i))) {
        seen = toDesign(*clicked, frames, frames.face);
      }
      if (snap && i == dragged) {
        seen = snap->seen;
      }
      if (!seen) {
        continue;
      }
      PreviewMarker marker{QString::number(i + 1), *seen};
      marker.input = kCurveFace;
      marker.provisional = snap.has_value() && i == dragged;
      markers.push_back(marker);
    }
    return markers;
  };
  // A point dragged along its face (mitcad#4145); the first and the last
  // also over curves, edges and points, which they snap onto (mitcad#4413):
  // a curve with ends (not a whole circle or ellipse), an edge, a curve
  // feature's curve, a sketch point or a vertex.
  def.itemDragged = dragFitPoint;
  def.itemDragKinds = [](const CommandState& state) {
    return state.object(kFitDrag).value(QStringLiteral("snaps")).toBool()
               ? kPathKinds | SelectKind::SketchPoint | SelectKind::Vertex
               : SelectFilter();
  };
  def.itemDragTakes = [](const SelectionItem& item, const CommandState&) {
    return isPointTarget(item) || blendCurveOpen(item);
  };
  // The preview's curve kept, for a click on it between two points, and
  // where it meets what holds its ends (mitcad#4413), for their markers.
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const QJsonArray line = report.value(QStringLiteral("curve")).toObject().value(QStringLiteral("points")).toArray();
    state.setObject(kFitCurve, line.isEmpty() ? QJsonObject()
                                              : QJsonObject{{QStringLiteral("points"), line},
                                                            {QStringLiteral("for"), fitPoints(state)}});
    const QJsonObject ends = report.value(QStringLiteral("curve_on_face")).toObject();
    QJsonObject held;
    for (const CurveEndInputs& end : kCurveEnds) {
      if (ends.contains(end.field)) {
        held.insert(end.field, ends.value(end.field));
        held.insert(end.field + QStringLiteral("_for"), heldFor(end, state));
      }
    }
    state.setObject(kFitHeld, held);
    return false;
  };
  // The panel's Undo (mitcad#4145): the points before their last change
  // (a click, a drag, an insert, a snap); after a snap also the end's
  // condition and target as they were (mitcad#4413), after a click that only
  // chose a face the faces before it (mitcad#8105). The model's history is
  // not touched.
  def.undo = [](CommandState& state, const CommandContext&) {
    QJsonArray steps = state.object(kFitHistory).value(QStringLiteral("steps")).toArray();
    if (steps.isEmpty()) {
      return false;
    }
    QJsonObject step = steps.last().toObject();
    const QJsonObject heldEnd = step.take(QStringLiteral("held_end")).toObject();
    const QString facesBefore = step.take(QStringLiteral("faces")).toString();
    if (!facesBefore.isEmpty()) {
      const Selection faces = state.items(facesBefore);
      setCurveFaces(state, faces);
    }
    state.setObject(kFitPoints, step);
    for (const CurveEndInputs& end : kCurveEnds) {
      if (!heldEnd.isEmpty() && str(heldEnd, "field") == end.field) {
        state.setChoice(end.condition, heldEnd.value(QStringLiteral("condition")).toString(QStringLiteral("free")));
        state.setChecked(end.flip, heldEnd.value(QStringLiteral("flip")).toBool());
        state.setItems(end.target, state.items(str(heldEnd, "targets")));
        state.setObject(targetEndKey(end), heldEnd.value(QStringLiteral("target_end")).toObject());
      }
    }
    steps.removeLast();
    state.setObject(kFitHistory, {{QStringLiteral("steps"), steps}});
    qDebug().noquote() << QStringLiteral("Curve on Face: undo, %1 points").arg(fitPoints(state).size());
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Offset Curve (mitcad#3532, GitHub mitcad/Mitcad#1166): a curve at a
// distance from a source curve or edge, measured along one face it lies
// on, in the Surface tab's Curves group. The source is a path (edges,
// sketch curves, a curve feature's curve), Flip the other side; the model
// says when the face cannot hold the offset. Planar offsets in a sketch
// stay the sketch's Offset.

CommandDef offsetCurveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("surface.offset_curve");
  def.name = QObject::tr("Offset Curve");
  // Under its button: whole in English (Offset is Offset Plane's label on
  // the same tab), the name's short form where it is longer than the room
  // under an icon (mitcad#4842).
  def.shortLabel = QCoreApplication::translate("RibbonLabel", "Offset Curve");
  def.icon = QStringLiteral("offset-curve");
  def.tooltip = QObject::tr("A curve at a distance from a curve or edge, measured along a face");
  def.keywords = {QStringLiteral("offset"), QStringLiteral("parallel curve"), QStringLiteral("geodesic offset"),
                  QStringLiteral("3d curve"), QStringLiteral("curve")};
  def.featureType = QStringLiteral("offset_curve");
  // No free edges: the model's offset takes none.
  def.inputs = pathInputs(QStringLiteral("source"), QObject::tr("Source Curve"), context, {}, QStringLiteral("chain"),
                          false);
  def.inputs += {
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("Also take the curves joined to the selected ones")),
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The face the source lies on, along which the distance is measured"))
          .withoutMeshes(),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("5 mm"))
          .withTooltip(QObject::tr("How far from the source along the face")),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withTooltip(QObject::tr("Offset to the other side")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const QJsonValue source =
        pathOfInput(state, QStringLiteral("source"), state.checked(QStringLiteral("chain")), result, model);
    if (!result.error.isEmpty()) {
      return result;
    }
    if (source.isNull() || source.isUndefined()) {
      return Built::failure(QObject::tr("Select the curve or edge to offset."), QStringLiteral("source"));
    }
    const Selection& face = state.items(QStringLiteral("face"));
    if (face.isEmpty()) {
      return Built::failure(QObject::tr("Select the face to measure along."), QStringLiteral("face"));
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("offset_curve")},
                  {QStringLiteral("source"), source},
                  {QStringLiteral("face"), face.first().reference()},
                  {QStringLiteral("distance"), state.expression(QStringLiteral("distance"))}};
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadPath(feature.value(QStringLiteral("source")), state, QStringLiteral("source"), context);
    const SelectionItem face = itemOf(feature.value(QStringLiteral("face")), context);
    if (face.isValid()) {
      state.setItems(QStringLiteral("face"), {face});
    }
    state.setText(QStringLiteral("distance"),
                  context.valueText(feature.value(QStringLiteral("distance")),
                                    feature.value(QStringLiteral("uid")).toString()));
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
  };
  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(feature.value(QStringLiteral("face")), context);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added offset curve, %1 along the face%2")
        .arg(number(state.value(QStringLiteral("distance"))),
             state.checked(QStringLiteral("flip")) ? QStringLiteral(", flipped") : QString());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Composite Curve (mitcad#3866, GitHub mitcad/Mitcad#1327): curves of planar
// and 3D sketches, edges of bodies (single free edges of surface bodies
// too) and whole curve features joined end to end into one curve feature,
// a path, rail or centre line for the features after it. Curves keeps the
// picks in their order (the first sets where the curve starts and which
// way it runs); Chain Selection adds, within each pick's own sketch, body
// or curve, what joins it there; Reverse runs it the other way. The
// model's preview reports the chain's length, whether it closes, its start
// and its direction there (`composite_curve`): the panel's result line
// and the view's Start marker and Direction arrow.

namespace {

const QString kCompositeCurves = QStringLiteral("curves");
const QString kCompositeChain = QStringLiteral("chain");
const QString kCompositeReverse = QStringLiteral("reverse");
// The chain of the last preview (the report's `composite_curve`).
const QString kCompositeRun = QStringLiteral("composite_run");

// A pick of Curves as the model's composite_curve keeps it: a sketch's
// curve, a body's named edge, a single free edge or a whole opening of a
// surface body by its opening (freeEdgesRef: a single free edge with its
// point in a list, mitcad#4169), or a curve feature.
QJsonObject compositePick(const SelectionItem& item) {
  if (item.kind == SelectKind::Feature) {
    return {{QStringLiteral("feature"), item.owner}};
  }
  if (item.kind == SelectKind::SketchCurve) {
    return {{QStringLiteral("sketch"), item.owner}, {QStringLiteral("curve"), item.name}};
  }
  if (isOpeningEdge(item)) {
    return freeEdgesRef(item);
  }
  return {{QStringLiteral("body"), item.owner}, {QStringLiteral("edge"), item.name}};
}

// The item of a kept pick, as the view picks it; invalid for a pick the
// panel cannot show.
SelectionItem compositeItem(const QJsonObject& pick, const CommandContext& context) {
  if (pick.contains(QStringLiteral("feature"))) {
    return featureCurveItem(str(pick, "feature"));
  }
  if (pick.contains(QStringLiteral("free_edges"))) {
    const QJsonObject entry = pick.value(QStringLiteral("free_edges")).toObject();
    const QJsonObject opening = entry.value(QStringLiteral("opening")).toObject();
    const QJsonArray at = entry.value(QStringLiteral("at")).toArray();
    if (at.size() == 1 && at.first().toArray().size() == 3) {
      const QJsonArray p = at.first().toArray();
      return freeEdgeItem(str(pick, "body"), opening, {p[0].toDouble(), p[1].toDouble(), p[2].toDouble()});
    }
    if (!at.isEmpty() || entry.contains(QStringLiteral("faces"))) {
      return SelectionItem(); // a script's narrower entry
    }
    return openingEdgeItem(str(pick, "body"), opening);
  }
  return itemOf(pick, context);
}

std::optional<gp_Pnt> compositePoint(const QJsonValue& value) {
  const QJsonArray p = value.toArray();
  if (p.size() != 3) {
    return std::nullopt;
  }
  return gp_Pnt(p[0].toDouble(), p[1].toDouble(), p[2].toDouble());
}

} // namespace

CommandDef compositeCurveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.composite_curve");
  def.name = QObject::tr("Composite Curve");
  def.icon = QStringLiteral("composite-curve");
  def.tooltip = QObject::tr("One curve of sketch curves, edges and curve features joined end to end");
  def.keywords = {QStringLiteral("composite"), QStringLiteral("join"),     QStringLiteral("chain"),
                  QStringLiteral("path"),      QStringLiteral("3d curve"), QStringLiteral("curve"),
                  QStringLiteral("route"),     QStringLiteral("wire")};
  def.featureType = QStringLiteral("composite_curve");
  def.inputs = {
      selectionInput(kCompositeCurves, QObject::tr("Curves"), kPathKinds, 1, 0)
          .withTooltip(QObject::tr("Sketch curves, edges and curve features that meet end to end; the first "
                                   "sets the start"))
          .withAccepts(
              [&context](const SelectionItem& item) { return !wholeSketchPick(item) && spatialPathTakes(item, context); })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            return spatialPathRefusal(item, context);
          })
          .withFreeEdges()
          .withOrdered(),
      checkInput(kCompositeChain, QObject::tr("Chain Selection"), false)
          .withTooltip(QObject::tr("Also take what joins each pick in its own sketch, body or curve")),
      checkInput(kCompositeReverse, QObject::tr("Reverse"), false)
          .withTooltip(QObject::tr("Run the curve the other way")),
  };
  // A design of curve features alone too (mitcad#4332).
  def.enabled = [&context] { return hasSketches(context, true) || hasBodies(context) || hasFeatureCurves(context); };

  def.build = [](const CommandState& state, const CommandContext&) {
    const Selection& items = state.items(kCompositeCurves);
    if (items.isEmpty()) {
      return Built::failure(QObject::tr("Pick the curves to join."), kCompositeCurves);
    }
    QJsonArray picks;
    for (const SelectionItem& item : items) {
      picks.append(compositePick(item));
    }
    QJsonObject feature{{QStringLiteral("type"), QStringLiteral("composite_curve")},
                        {QStringLiteral("curves"), picks}};
    if (state.checked(kCompositeChain)) {
      feature.insert(QStringLiteral("chain"), true);
    }
    if (state.checked(kCompositeReverse)) {
      feature.insert(QStringLiteral("reversed"), true);
    }
    return Built::of(feature);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    Selection items;
    for (const QJsonValue& value : feature.value(QStringLiteral("curves")).toArray()) {
      const SelectionItem item = compositeItem(value.toObject(), context);
      if (item.isValid()) {
        items.append(item);
      }
    }
    state.setItems(kCompositeCurves, items);
    state.setChecked(kCompositeChain, feature.value(QStringLiteral("chain")).toBool());
    state.setChecked(kCompositeReverse, feature.value(QStringLiteral("reversed")).toBool());
  };

  // Every pick shown, so that an edit keeps them all, in their order.
  def.canEdit = [&context](const QJsonObject& feature) {
    const QJsonArray picks = feature.value(QStringLiteral("curves")).toArray();
    return std::all_of(picks.begin(), picks.end(), [&context](const QJsonValue& value) {
      return compositeItem(value.toObject(), context).isValid();
    });
  };

  // The chain the preview found, for the result line and the markers.
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const QJsonObject run = report.value(QStringLiteral("composite_curve")).toObject();
    if (run == state.object(kCompositeRun)) {
      return false;
    }
    state.setObject(kCompositeRun, run);
    return true;
  };

  // The result line after a preview: the length in the document's unit
  // and whether the chain is open or closed.
  def.note = [](const CommandState& state, const CommandContext& model) {
    const QJsonObject run = state.object(kCompositeRun);
    if (run.isEmpty()) {
      return QString();
    }
    const QString length = lengthText(run.value(QStringLiteral("length")).toDouble(), model);
    return run.value(QStringLiteral("closed")).toBool() ? QObject::tr("Length %1 · closed").arg(length)
                                                        : QObject::tr("Length %1 · open").arg(length);
  };

  // Where the chain starts and which way it runs; an open chain's end.
  def.previewMarkersIn = [](const QJsonObject& report, const CommandState&) {
    std::vector<PreviewMarker> markers;
    const QJsonObject run = report.value(QStringLiteral("composite_curve")).toObject();
    const std::optional<gp_Pnt> start = compositePoint(run.value(QStringLiteral("start")));
    if (!start) {
      return markers;
    }
    markers.push_back({QObject::tr("Start"), *start});
    const QJsonArray along = run.value(QStringLiteral("direction")).toArray();
    const gp_Vec direction = along.size() == 3
                                 ? gp_Vec(along[0].toDouble(), along[1].toDouble(), along[2].toDouble())
                                 : gp_Vec();
    if (direction.Magnitude() > 1e-9) {
      PreviewMarker arrow{QObject::tr("Direction"), *start};
      arrow.direction = gp_Dir(direction);
      arrow.captioned = true;
      markers.push_back(arrow);
    }
    const std::optional<gp_Pnt> end = compositePoint(run.value(QStringLiteral("end")));
    if (end && !run.value(QStringLiteral("closed")).toBool()) {
      markers.push_back({QObject::tr("End"), *end});
    }
    return markers;
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added composite curve of %1 pick(s)%2%3")
        .arg(state.items(kCompositeCurves).size())
        .arg(state.checked(kCompositeChain) ? QStringLiteral(", chained") : QString(),
             state.checked(kCompositeReverse) ? QStringLiteral(", reversed") : QString());
  };
  return def;
}

} // namespace mitcad::cmd
