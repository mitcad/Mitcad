// SPDX-License-Identifier: MIT
// Place Component (mitcad#525; app/COMMANDS.md, "Component libraries"; the
// model's side in reference/linked-designs.md, "Mount frames"). Insert from
// Library starts it for every component. One without a mount frame
// (mitcad#6923) shows at the origin, where Place puts it and closes the
// card; the inputs of a mount frame are not shown. For a part whose
// manifest lists mount frames: a click on a face, a
// hole (its round face or rim) or a grid snaps the chosen frame to it, face
// to face, and the preview shows the part there (`mount_preview`, its shape
// `analysis_shape` `mount_preview`); Place (Enter) or Shift + click makes
// it (`insert_component` with `mount`: the part and the joint its frame
// asks for, in one undo step), and the panel stays for the next one. A
// selection made before Insert from Library that Place On takes is the
// pick (mitcad#1197: a hole's rim selected, the screw shown in it). Enter
// without a pick drops the part in at the origin as Insert from Library
// always did, to be joined later with Joint (its frames are joint origins
// of its component); before a pick the preview shows it there, following
// the card's options (mitcad#2868). Every frame but a hole's or a shaft's
// takes a flat face or a plane as any command does (the origin's planes,
// shown during the command, among them); a foot not over a baseplate grid
// stands there as a face frame. With Mount Frame left Automatic, a part
// with a grid clicked on the edge side face of a part with a grid of its
// pitch goes beside it by its facing edge frame (mitcad#3997: boards edge
// to edge, fronts flush, on the clicked cell); the edge is highlighted.
// On a grid a foot stands on, clicks choose several cells at once
// (mitcad#3997): a click on a free cell adds it, a click on a chosen one
// takes it out, a drag over a block of cells (the command's own, on the
// grid's plane) and Fill Free Cells add the free cells the footprint fits
// on, and Place makes them all in one undo step (GridCells.hpp); the cell
// under the pointer shows where the next one would go, and before a click
// the preview follows the pointer on the grid's plane whatever face is
// under it. Shift + click still places one at once. A pin clicked into a
// hole that has a mount frame goes on that frame (mitcad#6398). A pin, a
// screw or a threaded pipe end takes the size the hole clicked asks for, by
// its thread, else by its diameter (mitcad#6920), until the size is set by
// hand; Mount Frame's By Diameter makes it follow the hole again. With Mount
// Frame on Automatic the model takes the end that fits what is clicked
// (mitcad#7310: `frame_choice`), a thread before a diameter, and the card says
// why.
#include "MountCommands.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <exception>
#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QColor>
#include <QObject>
#include <QStringList>
#include <QtLogging>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRep_Builder.hxx>
#include <GeomAbs_CurveType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../browser/DocumentHost.hpp"
#include "../build/BuildModel.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/KeyNames.hpp"
#include "../framework/ModelShapes.hpp"
#include "../library/KeptThreads.hpp"
#include "../library/ModeledThreadsPreview.hpp"
#include "../library/MountFrames.hpp"
#include "../library/PlacedLooks.hpp"
#include "ActivePlace.hpp"
#include "CommandSupport.hpp"
#include "GridCells.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

const QString kAt = QStringLiteral("at");
const QString kFrame = QStringLiteral("frame");
const QString kToward = QStringLiteral("at_toward");
// The active component's occurrence path from the root, kept as the
// command starts ({path}): its own planes are Place On's.
const QString kActive = QStringLiteral("at_active");
// The design's shaft grooves ({features: their uids}, mitcad#6397), read
// when the command starts: their faces take a ring's or a key's frame.
const QString kGrooves = QStringLiteral("at_grooves");
// Mount Frame's first choice (mitcad#3997): the model chooses the frame,
// the one that fits what was picked (mitcad#7310) or, on a grid part's
// edge, the facing edge frame. No frame
// can be named so (parentheses are no frame name's).
const QString kAutoFrame = QStringLiteral("(auto)");
// Mount Frame's choice of a frame with the size by the hole it goes in, its
// thread or its diameter (mitcad#6398, mitcad#6920): this, then the frame's
// name.
const QString kByDiameter = QStringLiteral("(by_diameter)");
// The face under the pointer before a click (mitcad#3997): kept with its
// place ("at_hover_pick", as a pick's), and what that face is ({item,
// edge: the plan's `edge` when it is an edge a grid component goes beside,
// cell: the cell last previewed}).
const QString kHover = QStringLiteral("at_hover");
const QString kHoverEdge = QStringLiteral("at_hover_edge");
// The new component's origins shown (mitcad#3997): off, a library
// component's origin and mount frames are hidden in the design.
const QString kShowOrigins = QStringLiteral("show_origins");
// The options of the last placement in this panel (mitcad#6717): the next
// copy is not drawn at the origin, over what stands there, until a place is
// pointed at or picked, or an option changes.
const QString kPlacedWith = QStringLiteral("placed_with");
// The component's threads modeled (mitcad#6716).
const QString kModeledThreads = QStringLiteral("modeled_threads");
// The note under it: the threads that stay cosmetic (mitcad#7715).
const QString kThreadsKept = QStringLiteral("threads_kept");
// The cells chosen on a grid a foot stands on (mitcad#3997, several at
// once): {"at": the pick's `mount.at` without where it was clicked (the
// grid's component), "zones": the grid's `zones` as the model gave them
// last (in the design), "cells": [[x, y], ...] the first cell of each
// placement chosen, from 0, in the order chosen, "click": [x, y] the cell
// the last click added (while it is the only one, that click places as
// before)}. Empty: no grid chosen, Place On's pick places as before.
const QString kCells = QStringLiteral("at_cells");
// The grid the pointer was last over ({at, zones}, as kCells'): before a
// click, a drag over it chooses its cells.
const QString kGrid = QStringLiteral("at_grid");
// A face under the pointer that places nothing ({item}, mitcad#3997): the
// model was asked once, and the preview stays where it was shown last.
const QString kHoverMiss = QStringLiteral("at_hover_miss");
// The pointer over the grid of the chosen cells (mitcad#3997): {cell: the
// first cell of the footprint a click there would add, or of the chosen
// placement under it, fit: "fits", "taken", "overlaps", "outside",
// "other_system" or "chosen"}; drawn over the view (viewZones), no preview.
const QString kPointer = QStringLiteral("at_pointer");
// A drag over the grid (mitcad#3997): {first, size} the block of cells
// between the cell under the press and the cell under the pointer, drawn
// over the view while the button is held.
const QString kDrag = QStringLiteral("at_drag");
// A Shift + click ({item}): it places its pick at once and leaves the
// chosen cells as they are.
const QString kOnce = QStringLiteral("at_once");
// The hidden input the card's Fill Free Cells and Clear Cells set
// ("fill", "clear"; their note row's actions, through
// DocumentHost::chooseInCommand), and that note row.
const QString kCellsAction = QStringLiteral("cells_action");
const QString kCellsActions = QStringLiteral("cells_actions");

using cmd::Active;
using cmd::activeOf;
using cmd::pathFromActive;
using gridcells::Cell;

QJsonArray xyzJson(double x, double y, double z) { return QJsonArray{x, y, z}; }

// The part's frames as the manifest lists them.
QVector<MountFrameInfo> framesOf(const MountPart& part) { return mountFramesOf(part.frames); }

// Whether it is placed by a mount frame; else it goes in at the origin, and
// the card has none of a mount frame's inputs (mitcad#6923).
bool placesByFrame(const MountPart& part) { return !framesOf(part).isEmpty(); }

// Whether Mount Frame's choice sizes the component by its hole
// (mitcad#6398): refused where no size fits.
bool byDiameter(const CommandState& state) { return state.choice(kFrame).startsWith(kByDiameter); }

// The name of the frame Mount Frame chose.
QString frameName(const CommandState& state) {
  const QString chosen = state.choice(kFrame);
  return byDiameter(state) ? chosen.mid(kByDiameter.size()) : chosen;
}

// Whether the component comes in sizes the card can choose: a table of
// options or of more than one row, or a form.
bool hasSizes(const MountPart& part) {
  const QJsonObject table = part.component.value(QStringLiteral("configurations")).toObject();
  return !part.formConfig.isEmpty() || !part.formValues.isEmpty() || !part.parameters.isEmpty() ||
         !table.value(QStringLiteral("options")).toArray().isEmpty() ||
         table.value(QStringLiteral("rows")).toArray().size() > 1;
}

// The frame chosen (the first when none is, or Automatic).
MountFrameInfo chosenFrame(const MountPart& part, const CommandState& state) {
  const QVector<MountFrameInfo> frames = framesOf(part);
  for (const MountFrameInfo& frame : frames) {
    if (frame.name == frameName(state)) {
      return frame;
    }
  }
  return frames.isEmpty() ? MountFrameInfo() : frames.first();
}

// Whether the component has a grid frame (a board): Automatic may then
// place it beside another by its edge frames (mitcad#3997).
bool hasGrid(const MountPart& part) {
  for (const MountFrameInfo& frame : framesOf(part)) {
    if (frame.kind == QStringLiteral("grid")) {
      return true;
    }
  }
  return false;
}

// A frame chosen by hand in Mount Frame (not Automatic): the placement
// goes by it (mitcad#3997: no edge placement).
bool frameByHand(const MountPart& part, const CommandState& state) {
  const QString chosen = frameName(state);
  if (chosen.isEmpty() || chosen == kAutoFrame) {
    return false;
  }
  for (const MountFrameInfo& frame : framesOf(part)) {
    if (frame.name == chosen) {
      return true;
    }
  }
  return false;
}

// The frames a pick may be for (mitcad#7310): the one chosen by hand, with
// Automatic any of the component's.
QVector<MountFrameInfo> framesNow(const MountPart& part, const CommandState& state) {
  return frameByHand(part, state) ? QVector<MountFrameInfo>{chosenFrame(part, state)} : framesOf(part);
}

// Whether one of them goes on an axis, and whether one lies on a face.
bool goesOnAxes(const MountPart& part, const CommandState& state) {
  const QVector<MountFrameInfo> frames = framesNow(part, state);
  return std::any_of(frames.begin(), frames.end(),
                     [](const MountFrameInfo& frame) { return mountTakesAxes(frame.kind); });
}

bool goesOnFaces(const MountPart& part, const CommandState& state) {
  const QVector<MountFrameInfo> frames = framesNow(part, state);
  return std::any_of(frames.begin(), frames.end(),
                     [](const MountFrameInfo& frame) { return !mountTakesAxes(frame.kind); });
}

// The frames whose size a hole can choose, as asked (mitcad#6920); none
// before.
QJsonObject sizedFrames(const MountPart& part) {
  if (!part.sizes) {
    return {};
  }
  const std::lock_guard<std::mutex> lock(part.sizes->guard);
  return part.sizes->frames;
}

// Asks for them once for the component.
void askSizes(const MountPart& part, const CommandContext& context) {
  if (!part.sizes || part.library.isEmpty() || !hasSizes(part)) {
    return;
  }
  {
    const std::lock_guard<std::mutex> lock(part.sizes->guard);
    if (part.sizes->known) {
      return;
    }
  }
  QJsonObject frames;
  try {
    frames = context
                 .queryObject({{QStringLiteral("query"), QStringLiteral("mount_preview")},
                               {QStringLiteral("library"), part.library},
                               {QStringLiteral("link"), part.link},
                               {QStringLiteral("sizes"), true}})
                 .value(QStringLiteral("sizes"))
                 .toObject();
  } catch (const std::exception& error) {
    // Asked again by the next inspection (a cancelled one among them).
    qWarning().noquote() << QStringLiteral("Place Component: the sizes of %1 are not known: %2")
                                .arg(part.name, logname::text(modelText(error)));
    return;
  }
  QStringList told;
  for (auto it = frames.constBegin(); it != frames.constEnd(); ++it) {
    QStringList options;
    for (const QJsonValue& option : it.value().toObject().value(QStringLiteral("options")).toArray()) {
      options << option.toString();
    }
    told << QStringLiteral("%1 (%2)").arg(it.key(), options.isEmpty() ? QStringLiteral("the row")
                                                                      : options.join(QStringLiteral(", ")));
  }
  qInfo().noquote() << QStringLiteral("Place Component %1: sized by the hole: %2")
                           .arg(part.name, told.isEmpty() ? QStringLiteral("no frame") : told.join(QStringLiteral(", ")));
  const std::lock_guard<std::mutex> lock(part.sizes->guard);
  part.sizes->known = true;
  part.sizes->frames = frames;
}

cmd::Choices frameChoices(const MountPart& part) {
  cmd::Choices choices;
  if (!framesOf(part).isEmpty()) {
    choices.append({kAutoFrame, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Automatic"))});
  }
  const QJsonObject sized = sizedFrames(part);
  for (const MountFrameInfo& frame : framesOf(part)) {
    choices.append({frame.name, mountFrameLabel(frame)});
    // A pin that gives its diameter, or any frame whose size a hole can
    // choose, in the size its hole asks for (mitcad#6398, mitcad#6920).
    const bool pin = frame.kind == QStringLiteral("shaft") && frame.raw.contains(QStringLiteral("diameter"));
    if ((pin && hasSizes(part)) || sized.contains(frame.name)) {
      choices.append({kByDiameter + frame.name, QObject::tr("%1, By Diameter").arg(mountFrameLabel(frame))});
    }
  }
  return choices;
}

// What a click takes for the frame chosen, with Automatic for any of the
// component's (mitcad#7310): an axis (a hole's round face or
// rim, an axis) for a hole or shaft frame; else a flat face, or a plane of
// the active component itself (its origin's, construction planes). A foot
// takes any face (a baseplate's grid is under its cells' faces). The frames
// of the components already placed leave the click to the face under them:
// joint origins that lie in a grid's cells, and a board's edge frames, which
// lie in its side faces (mitcad#3997: a click there took the frame every
// other time and laid the new board on it as on a plane).
SelectFilter takesFor(const MountPart& part, const CommandState& state) {
  SelectFilter filter(SelectKind::Face);
  if (goesOnAxes(part, state)) {
    filter |= SelectFilter(SelectKind::Edge | SelectKind::Axis);
  }
  if (goesOnFaces(part, state)) {
    filter |= SelectFilter(SelectKind::Plane);
  }
  return filter;
}

// Whether a frame of the part is made for a shaft groove (mitcad#6397: a
// retaining ring's, a key's; the manifest's `groove`).
bool hasGrooveFrame(const MountPart& part) {
  for (const MountFrameInfo& frame : framesOf(part)) {
    if (frame.raw.value(QStringLiteral("groove")).isObject()) {
      return true;
    }
  }
  return false;
}

// Whether the pick is a face of a shaft groove such a part goes into: any
// of them, its flat walls too, since the model puts the frame at the
// groove's own (mitcad#6397).
bool isGroovePick(const MountPart& part, const SelectionItem& item, const CommandState& state) {
  if (item.kind != SelectKind::Face || !hasGrooveFrame(part)) {
    return false;
  }
  const QJsonArray grooves = state.object(kGrooves).value(QStringLiteral("features")).toArray();
  return grooves.contains(QJsonValue(item.creatingFeature()));
}

// Whether the pick is an axis or round: what a hole's or a shaft's frame
// goes on.
bool isRound(const SelectionItem& item) {
  return item.kind == SelectKind::Axis || (item.kind == SelectKind::Edge && cmd::isCircular(item)) ||
         (item.kind == SelectKind::Face && cmd::isAxial(item));
}

// Whether the pick is the flat ring at the end of a pipe or a collar
// (mitcad#7310): a flat face between circles of two sizes. The model tells
// whether they are one end's outside and its hole.
bool isRing(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Face || !cmd::isPlanar(item)) {
    return false;
  }
  double least = 0.0;
  double most = 0.0;
  for (TopExp_Explorer edges(context.itemShape(item), TopAbs_EDGE); edges.More(); edges.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
    if (curve.GetType() != GeomAbs_Circle) {
      return false;
    }
    const double radius = curve.Circle().Radius();
    least = most > 0.0 ? std::min(least, radius) : radius;
    most = std::max(most, radius);
  }
  return most - least > 1e-6;
}

// Whether a frame of the kind takes the pick.
bool kindTakes(const QString& kind, const SelectionItem& item, const CommandState& state) {
  if (mountTakesAxes(kind)) {
    return isRound(item);
  }
  const bool ownPlane = item.kind == SelectKind::Plane &&
                        item.occurrence == state.object(kActive).value(QStringLiteral("path")).toString();
  if (kind == QStringLiteral("foot")) {
    return item.kind == SelectKind::Face || ownPlane;
  }
  return (item.kind == SelectKind::Face || ownPlane) && cmd::isPlanar(item);
}

bool takes(const MountPart& part, const SelectionItem& item, const CommandState& state,
           const CommandContext& context) {
  if (isGroovePick(part, item, state)) {
    return true;
  }
  const QVector<MountFrameInfo> frames = framesNow(part, state);
  return std::any_of(frames.begin(), frames.end(),
                     [&](const MountFrameInfo& frame) { return kindTakes(frame.kind, item, state); }) ||
         (!frameByHand(part, state) && goesOnAxes(part, state) && isRing(item, context));
}

// `mount.at` of the pick: the item's path from the active component, the
// geometry, where it was clicked and the way towards the viewer then, both
// in the active component's coordinates. None without a pick (a drop-in);
// with `problem` set when the pick is not inside the active component. The
// face under the pointer before a click with `key` kHover (mitcad#3997).
std::optional<QJsonObject> atOf(const MountPart& /*part*/, const CommandState& state, const CommandContext& context,
                                QString& problem, const QString& key = kAt) {
  const Selection& items = state.items(key);
  if (items.isEmpty()) {
    return std::nullopt;
  }
  const SelectionItem& item = items.first();
  const Active active = activeOf(context);
  const std::optional<QString> path = pathFromActive(item, active);
  if (!path) {
    problem = QObject::tr("%1 is not in %2, where the component goes.").arg(context.itemText(item), active.name);
    return std::nullopt;
  }
  QJsonObject at{{QStringLiteral("geometry"), item.reference()}};
  if (!path->isEmpty()) {
    at.insert(QStringLiteral("occurrence"), *path);
  }
  const gp_Trsf back = active.world.Inverted();
  if (const std::optional<gp_Pnt> point = build::pickPoint(key, state, context)) {
    const gp_Pnt local = point->Transformed(back);
    at.insert(QStringLiteral("point"), xyzJson(local.X(), local.Y(), local.Z()));
  }
  // The way towards the viewer where it was clicked, or where the pointer
  // is (mitcad#3997: a foot's cell is where that way meets the grid).
  const QJsonObject toward = state.object(key == kAt ? kToward : key + QStringLiteral("_toward"));
  const QJsonArray xyz = toward.value(QStringLiteral("toward")).toArray();
  if (str(toward, "item") == item.logDescription() && xyz.size() == 3) {
    const gp_Vec way = gp_Vec(xyz[0].toDouble(), xyz[1].toDouble(), xyz[2].toDouble()).Transformed(back);
    if (way.Magnitude() > 1e-12) {
      at.insert(QStringLiteral("toward"), xyzJson(way.X(), way.Y(), way.Z()));
    }
  }
  return at;
}

// Whether the component is placed with its threads modeled (mitcad#6716).
bool modelsThreads(const MountPart& part, const CommandState& state) {
  return part.offersThreads && state.checked(kModeledThreads);
}

// insert_component's fields but for its threads (also mount_preview's): the
// part, and with a pick its placement by the frame chosen.
QJsonObject fieldsOf(const MountPart& part, const CommandState& state, const std::optional<QJsonObject>& at) {
  QJsonObject fields{{QStringLiteral("library"), part.library}, {QStringLiteral("link"), part.link}};
  if (!part.parameters.isEmpty()) {
    fields.insert(QStringLiteral("parameters"), part.parameters); // mitcad#810
  }
  // Its origin and mount frames shown in the design (mitcad#3997); left
  // out, the model hides a library component's.
  if (placesByFrame(part) && state.checked(kShowOrigins)) {
    fields.insert(QStringLiteral("show_origins"), true);
  }
  if (!at) {
    return fields;
  }
  QJsonObject mount{{QStringLiteral("at"), *at}};
  // The size by the hole (mitcad#6398) as chosen in Mount Frame, else while
  // no person has set it (mitcad#6920).
  const QJsonObject sized = sizedFrames(part);
  if (frameByHand(part, state)) {
    mount.insert(QStringLiteral("frame"), frameName(state));
    if (byDiameter(state)) {
      mount.insert(QStringLiteral("size"), QStringLiteral("by_diameter"));
    } else if (mountSizeFollows(sized, frameName(state), part.byHand)) {
      mount.insert(QStringLiteral("size"), QStringLiteral("by_hole"));
    }
  } else {
    // Automatic leaves the frame to the model (mitcad#3997): the one that
    // fits (mitcad#7310), or a grid part's facing edge frame on another's
    // edge. The ends whose size a person set keep it.
    mount.insert(QStringLiteral("frame_choice"), QStringLiteral("fit"));
    const QStringList kept = mountSizesKept(sized, part.byHand);
    if (kept.size() < sized.size()) {
      mount.insert(QStringLiteral("size"), QStringLiteral("by_hole"));
      if (!kept.isEmpty()) {
        mount.insert(QStringLiteral("size_kept"), QJsonArray::fromStringList(kept));
      }
    }
  }
  if (cmd::nonZero(state, QStringLiteral("rotate"))) {
    mount.insert(QStringLiteral("rotate"), state.expression(QStringLiteral("rotate")));
  }
  if (cmd::nonZero(state, QStringLiteral("offset"))) {
    mount.insert(QStringLiteral("offset"), state.expression(QStringLiteral("offset")));
  }
  if (state.checked(QStringLiteral("flip"))) {
    mount.insert(QStringLiteral("flip"), true);
  }
  fields.insert(QStringLiteral("mount"), mount);
  return fields;
}

// The command that places it so.
QJsonObject insertOf(const MountPart& part, const CommandState& state, const std::optional<QJsonObject>& at) {
  QJsonObject command = fieldsOf(part, state, at);
  command.insert(QStringLiteral("cmd"), QStringLiteral("insert_component"));
  if (modelsThreads(part, state)) {
    command.insert(QStringLiteral("modeled_threads"), true);
  }
  return command;
}

// The component and its options as chosen now.
QJsonObject optionsOf(const MountPart& part) {
  return {{QStringLiteral("library"), part.library}, {QStringLiteral("parameters"), part.parameters}};
}

// The bodies of `shape` (`mount_preview`'s shape for `fields`) in their own
// looks (mitcad#6717), the looks asked once for each choice of options;
// `size`: the size the picked hole gave, which chooses the options too;
// `placement`: where `shape` has the component in the design.
// None when the model does not say.
std::vector<PlacedBody> bodiesInOwnLook(const MountPart& part, QJsonObject fields, const QJsonValue& size,
                                        const TopoDS_Shape& shape, const gp_Trsf& placement,
                                        const CommandContext& context) {
  if (shape.IsNull() || !part.looks) {
    return {};
  }
  QJsonObject options = optionsOf(part);
  options.insert(QStringLiteral("size"), size);
  const QByteArray key = compactJson(options);
  QJsonArray looks;
  {
    const std::lock_guard<std::mutex> lock(part.looks->guard);
    if (part.looks->key == key) {
      looks = part.looks->looks;
    }
  }
  if (looks.isEmpty()) {
    fields.remove(QStringLiteral("shape"));
    fields.insert(QStringLiteral("query"), QStringLiteral("mount_preview"));
    fields.insert(QStringLiteral("looks"), true);
    try {
      looks = context.queryObject(fields).value(QStringLiteral("looks")).toArray();
    } catch (const std::exception& error) {
      qWarning().noquote() << QStringLiteral("Place Component: no appearances of %1: %2")
                                  .arg(part.name, logname::text(modelText(error)));
      return {};
    }
    const std::lock_guard<std::mutex> lock(part.looks->guard);
    part.looks->key = key;
    part.looks->looks = looks;
  }
  return placedBodiesOf(looks, shape, placement);
}

// The size that `fields` place, with the one `answer` (`mount_preview`'s) says
// the hole or the groove picked gives it: the options as they are once the
// card shows that size, so that a size has one name.
QByteArray sizeKey(const QJsonObject& fields, const QJsonObject& answer) {
  QJsonObject library = fields.value(QStringLiteral("library")).toObject();
  QJsonObject parameters = fields.value(QStringLiteral("parameters")).toObject();
  const QJsonObject size = answer.value(QStringLiteral("size")).toObject();
  if (const QString row = str(size, "config"); !row.isEmpty()) {
    library.insert(QStringLiteral("config"), row);
  }
  const QJsonObject options = size.value(QStringLiteral("options")).toObject();
  for (auto it = options.constBegin(); it != options.constEnd(); ++it) {
    parameters.insert(it.key(), it.value());
  }
  const QJsonObject groove = answer.value(QStringLiteral("groove")).toObject();
  return compactJson(QJsonObject{{QStringLiteral("library"), library},
                                 {QStringLiteral("parameters"), parameters},
                                 {QStringLiteral("size"), groove.value(QStringLiteral("size"))},
                                 {QStringLiteral("length"), groove.value(QStringLiteral("length"))}});
}

// The component where a preview has it: its shape in the design, its bodies
// in their own looks, and with Modeled Threads what is known of its threads.
struct ShownPart {
  TopoDS_Shape shape;
  std::vector<PlacedBody> placed;
  QString waits;               // the grooves are still being made
  std::optional<QString> kept; // the threads that stay cosmetic, in words; none: not known yet
  QString log;
};

// The component as `fields` place it, `answer` being `mount_preview`'s of the
// same fields (empty for a drop-in). With Modeled Threads it has the grooves
// that placing cuts (mitcad#7715): made in the background once for a size
// and moved here to each place. Until they are there it is shown as without
// them. `pointer`: only where the pointer is, which holds up no Place.
ShownPart shownPart(const MountPart& part, const CommandState& state, const QJsonObject& fields,
                    const QJsonObject& answer, bool pointer, const CommandContext& context) {
  ShownPart shown;
  const QJsonArray world = answer.value(QStringLiteral("world")).toArray();
  const gp_Trsf at = world.isEmpty() ? activeOf(context).world : trsfOf(world);
  if (!modelsThreads(part, state)) {
    shown.kept = QString();
  } else if (part.modeled) {
    const QByteArray key = sizeKey(fields, answer);
    if (const std::shared_ptr<const ModeledThreadsPreview::Made> made = part.modeled->made(key)) {
      shown.kept = made->error.isEmpty() ? keptThreadsText(made->kept) : mitcad::modelMessage(made->error);
      if (!made->shape.IsNull()) {
        const gp_Trsf move = at.Multiplied(made->at.Inverted());
        shown.shape = made->shape.Moved(TopLoc_Location(move));
        shown.placed = placedBodiesOf(made->looks, made->shape, made->at);
        for (PlacedBody& body : shown.placed) {
          body.places = {move};
        }
        shown.log = QStringLiteral("; modeled threads shown, %1 stay cosmetic")
                        .arg(made->kept.value(QStringLiteral("cosmetic_threads")).toInt());
        return shown;
      }
      shown.log = QStringLiteral("; modeled threads not shown");
    } else {
      part.modeled->ask(key, fields, at);
      if (!pointer) {
        shown.waits = QObject::tr("Modeling the threads…");
      }
      shown.log = QStringLiteral("; modeled threads asked for");
    }
  }
  QJsonObject request = fields;
  request.insert(QStringLiteral("shape"), QStringLiteral("mount_preview"));
  shown.shape = context.analysisShape(request);
  shown.placed = bodiesInOwnLook(part, request, answer.value(QStringLiteral("size")), shown.shape, at, context);
  return shown;
}

// What the panel says of the threads of `shown`: beside the choice, and that
// they are still being made. After the inspection's report and log line.
void tellThreads(Inspection& result, const ShownPart& shown) {
  result.waits = shown.waits;
  if (shown.kept) {
    result.report.insert(QStringLiteral("threads"), QJsonObject{{QStringLiteral("kept"), *shown.kept}});
  }
  result.log += shown.log;
}

QString problemsOf(const QJsonObject& answer) {
  QStringList texts;
  for (const QJsonValue& problem : answer.value(QStringLiteral("problems")).toArray()) {
    texts << mitcad::modelMessage(problem.toString());
  }
  return texts.join(QLatin1Char(' '));
}

// The cells a foot takes, for people, counted from 1 (mitcad#3997; the
// model counts from 0): "cell (3, 1)", "cells 3–4 of row 1", "cells 1–2 of
// column 2", "cells (1, 1) to (2, 2)".
QString gridCellsText(const QJsonValue& first, const QJsonValue& size) {
  const QJsonArray cell = first.toArray();
  const QJsonArray footprint = size.toArray();
  const int x = cell.at(0).toInt() + 1;
  const int y = cell.at(1).toInt() + 1;
  const int w = std::max(1, footprint.at(0).toInt(1));
  const int h = std::max(1, footprint.at(1).toInt(1));
  const QString dash(QChar(0x2013));
  if (w == 1 && h == 1) {
    return QStringLiteral("cell (%1, %2)").arg(x).arg(y);
  }
  if (h == 1) {
    return QStringLiteral("cells %1%2%3 of row %4").arg(x).arg(dash).arg(x + w - 1).arg(y);
  }
  if (w == 1) {
    return QStringLiteral("cells %1%2%3 of column %4").arg(y).arg(dash).arg(y + h - 1).arg(x);
  }
  return QStringLiteral("cells (%1, %2) to (%3, %4)").arg(x).arg(y).arg(x + w - 1).arg(y + h - 1);
}

// Where a placement goes, for the panel and the log: "Baseplate:1, cells
// 1–2 of row 1" (`target.name`, a grid placement's cells from 1), "Board:1,
// edge RightEdge, cell 2 of 3" (an edge placement's target frame and the
// cell along it, counted from 1, of the edge's cells; mitcad#3997).
// The edge's frame in words for people (mitcad#6920), as it is for the log.
QString whereText(const QJsonObject& plan, bool log = false) {
  QString text = str(plan.value(QStringLiteral("target")).toObject(), "name");
  const QJsonObject grid = plan.value(QStringLiteral("grid")).toObject();
  if (!grid.isEmpty()) {
    text += QStringLiteral(", ") +
            gridCellsText(grid.value(QStringLiteral("cell")), grid.value(QStringLiteral("footprint")));
  }
  const QJsonObject edge = plan.value(QStringLiteral("edge")).toObject();
  if (!edge.isEmpty()) {
    const int cell = edge.value(QStringLiteral("cell")).toInt() + 1;
    const int cells = edge.value(QStringLiteral("cells")).toInt();
    const QString frame = str(edge, "frame");
    text += QStringLiteral(", edge %1, cell %2 of %3").arg(log ? frame : mountFrameWords(frame)).arg(cell).arg(cells);
  }
  return text;
}

// What a ring or a key takes from the groove it goes into (mitcad#6397, the
// answer's `groove`): "Size 25, from ShaftGroove1", a key's length too;
// empty for any other placement.
QString grooveText(const QJsonObject& groove, const CommandContext& context) {
  const QJsonValue size = groove.value(QStringLiteral("size"));
  const QJsonValue length = groove.value(QStringLiteral("length"));
  const QString name = str(groove, "name");
  if (size.isDouble() && length.isDouble()) {
    return QObject::tr("Size %1, length %2, from %3")
        .arg(QString::number(size.toDouble(), 'g', 6), cmd::lengthText(length.toDouble(), context), name);
  }
  if (size.isDouble()) {
    return QObject::tr("Size %1, from %2").arg(QString::number(size.toDouble(), 'g', 6), name);
  }
  return QString();
}

// The uids of the design's shaft grooves (mitcad#6397).
QJsonArray shaftGrooves(const CommandContext& context) {
  QJsonArray grooves;
  try {
    const QJsonObject timeline = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
    for (const QJsonValue& value : timeline.value(QStringLiteral("features")).toArray()) {
      const QJsonObject feature = value.toObject();
      if (str(feature, "type") == QStringLiteral("shaft_groove")) {
        grooves.append(feature.value(QStringLiteral("uid")));
      }
    }
  } catch (const std::exception&) {
  }
  return grooves;
}

// A frame's marker in the view, its name in words; the log has the name
// as it is (mitcad#6920).
QJsonObject marker(const QString& frame, const QJsonValue& point) {
  return {{QStringLiteral("label"), mountFrameWords(frame)},
          {QStringLiteral("frame"), frame},
          {QStringLiteral("point"), point}};
}

std::vector<PreviewMarker> markersOf(const QJsonObject& report) {
  std::vector<PreviewMarker> markers;
  for (const QJsonValue& value : report.value(QStringLiteral("markers")).toArray()) {
    const QJsonObject entry = value.toObject();
    if (const std::optional<gp_Pnt> point = pointFrom(entry.value(QStringLiteral("point")))) {
      PreviewMarker shown{str(entry, "label"), *point};
      shown.logged = str(entry, "frame");
      markers.push_back(std::move(shown));
    }
  }
  return markers;
}

QString noPart() { return QObject::tr("Choose a component in Insert from Library first."); }

// A point of an answer ([x, y, z]) as a vector.
gp_Vec vecOf(const QJsonValue& value) {
  const QJsonArray xyz = value.toArray();
  return xyz.size() == 3 ? gp_Vec(xyz[0].toDouble(), xyz[1].toDouble(), xyz[2].toDouble()) : gp_Vec();
}

// The cell of an edge (a plan's `edge`) under a point of the design: its
// offset from the first cell's centre along the edge in whole pitches, kept
// on the edge's cells (as the model counts it, mitcad#3997).
int edgeCellAt(const QJsonObject& edge, const gp_Pnt& point) {
  const gp_Vec start = vecOf(edge.value(QStringLiteral("start")));
  gp_Vec along = vecOf(edge.value(QStringLiteral("along")));
  const double pitch = edge.value(QStringLiteral("pitch")).toDouble();
  const int cells = edge.value(QStringLiteral("cells")).toInt();
  if (along.Magnitude() < 1e-12 || !(pitch > 0.0) || cells < 1) {
    return edge.value(QStringLiteral("cell")).toInt();
  }
  along.Normalize();
  const double offset = (gp_Vec(point.XYZ()) - start).Dot(along) / pitch;
  const long cell = std::lround(offset);
  return static_cast<int>(std::clamp<long>(cell, 0, cells - 1));
}

// The zones of an edge's cells over the view (mitcad#3997): each cell a
// segment one pitch long along the edge at the front, its boundaries
// across the face, in the inspection's target colour; the cell the
// placement takes outlined in the hover colour.
void addEdgeZones(Inspection& result, const QJsonObject& edge) {
  const gp_Vec start = vecOf(edge.value(QStringLiteral("start")));
  gp_Vec along = vecOf(edge.value(QStringLiteral("along")));
  gp_Vec across = vecOf(edge.value(QStringLiteral("across")));
  const double pitch = edge.value(QStringLiteral("pitch")).toDouble();
  const int cells = edge.value(QStringLiteral("cells")).toInt();
  const int chosen = edge.value(QStringLiteral("cell")).toInt();
  if (along.Magnitude() < 1e-12 || across.Magnitude() < 1e-12 || !(pitch > 0.0) || cells < 1 || cells > 10000) {
    return;
  }
  along.Normalize();
  across.Normalize();
  const double depth = pitch / 4.0; // a quarter cell across the face
  const auto at = [&](double cell, double inward) {
    return gp_Pnt((start + along * (cell * pitch) + across * inward).XYZ());
  };
  BRep_Builder builder;
  TopoDS_Compound zones;
  TopoDS_Compound current;
  builder.MakeCompound(zones);
  builder.MakeCompound(current);
  for (int i = 0; i < cells; ++i) {
    const double from = i - 0.5;
    const double to = i + 0.5;
    TopoDS_Compound& into = i == chosen ? current : zones;
    builder.Add(into, BRepBuilderAPI_MakeEdge(at(from, 0.0), at(to, 0.0)).Edge());
    builder.Add(into, BRepBuilderAPI_MakeEdge(at(from, 0.0), at(from, depth)).Edge());
    builder.Add(into, BRepBuilderAPI_MakeEdge(at(to, 0.0), at(to, depth)).Edge());
    if (i == chosen) {
      builder.Add(into, BRepBuilderAPI_MakeEdge(at(from, depth), at(to, depth)).Edge());
    }
  }
  result.coloredEdges.emplace_back(zones, ColorRole::PreviewTarget);
  result.coloredEdges.emplace_back(current, ColorRole::Hover);
}

// A grid's frame of a `zones` answer (mitcad#3997): its origin and its unit
// x, y and z; false when the answer has none.
bool zonesFrame(const QJsonObject& zones, gp_Vec& origin, gp_Vec& x, gp_Vec& y, gp_Vec& z) {
  origin = vecOf(zones.value(QStringLiteral("origin")));
  x = vecOf(zones.value(QStringLiteral("x_axis")));
  y = vecOf(zones.value(QStringLiteral("y_axis")));
  z = vecOf(zones.value(QStringLiteral("z_axis")));
  if (x.Magnitude() < 1e-12 || y.Magnitude() < 1e-12 || z.Magnitude() < 1e-12) {
    return false;
  }
  x.Normalize();
  y.Normalize();
  z.Normalize();
  return true;
}

// The first cell of a foot's footprint under the pointer (mitcad#3997), as
// the model counts it: the pointer's way towards the viewer meets the
// grid's plane, the footprint centred there, kept on the cells.
QJsonArray gridCellAt(const QJsonObject& zones, gp_Pnt point, const std::optional<gp_Dir>& toward) {
  gp_Vec origin, x, y, z;
  const QJsonArray pitch = zones.value(QStringLiteral("pitch")).toArray();
  const QJsonArray cells = zones.value(QStringLiteral("cells")).toArray();
  const QJsonArray footprint = zones.value(QStringLiteral("footprint")).toArray();
  if (!zonesFrame(zones, origin, x, y, z) || pitch.size() != 2 || cells.size() != 2 || footprint.size() != 2) {
    return zones.value(QStringLiteral("cell")).toArray();
  }
  gp_Vec at(point.XYZ());
  if (toward) {
    const gp_Vec way(*toward);
    const double across = way.Dot(z);
    if (std::abs(across) > 1e-6) {
      at += way * ((origin - at).Dot(z) / across);
    }
  }
  const gp_Vec offset = at - origin;
  const auto first = [](double along, double step, int size, int count) {
    if (!(step > 0.0)) {
      return 0;
    }
    const long cell = std::lround(along / step - size / 2.0);
    return static_cast<int>(std::clamp<long>(cell, 0, std::max(0, count - size)));
  };
  return {first(offset.Dot(x), pitch.at(0).toDouble(), footprint.at(0).toInt(1), cells.at(0).toInt(1)),
          first(offset.Dot(y), pitch.at(1).toDouble(), footprint.at(1).toInt(1), cells.at(1).toInt(1))};
}

// A grid's cells over the view while a foot is placed on it (mitcad#3997),
// in the edge zones' style: every cell's outline on the grid's plane (dimmed
// when the grid's system does not fit the foot), the taken cells crossed,
// the cells the footprint would cover outlined in the hover colour, or in
// the error colour when it does not fit there. With `chosen` (mitcad#3997:
// several cells at once), the cells of each chosen placement (by its first
// cell) outlined so instead, in the error colour those `refused` holds.
void addGridZones(Inspection& result, const QJsonObject& zones, const std::vector<Cell>* chosen = nullptr,
                  const std::vector<Cell>* refused = nullptr) {
  gp_Vec origin, x, y, z;
  const QJsonArray pitch = zones.value(QStringLiteral("pitch")).toArray();
  const QJsonArray cells = zones.value(QStringLiteral("cells")).toArray();
  const QJsonArray cell = zones.value(QStringLiteral("cell")).toArray();
  const QJsonArray footprint = zones.value(QStringLiteral("footprint")).toArray();
  if (!zonesFrame(zones, origin, x, y, z) || pitch.size() != 2 || cells.size() != 2 || cell.size() != 2 ||
      footprint.size() != 2) {
    return;
  }
  const double px = pitch.at(0).toDouble();
  const double py = pitch.at(1).toDouble();
  const int nx = cells.at(0).toInt();
  const int ny = cells.at(1).toInt();
  if (!(px > 0.0) || !(py > 0.0) || nx < 1 || ny < 1 || nx > 10000 || ny > 10000) {
    return;
  }
  // A little above the cells, so that the lines are not lost in them.
  const gp_Vec lift = z * (std::min(px, py) / 200.0);
  const auto at = [&](double i, double j) { return gp_Pnt((origin + x * (i * px) + y * (j * py) + lift).XYZ()); };
  BRep_Builder builder;
  TopoDS_Compound grid;
  TopoDS_Compound taken;
  TopoDS_Compound wanted;
  builder.MakeCompound(grid);
  builder.MakeCompound(taken);
  builder.MakeCompound(wanted);
  for (int i = 0; i <= nx; ++i) {
    builder.Add(grid, BRepBuilderAPI_MakeEdge(at(i, 0), at(i, ny)).Edge());
  }
  for (int j = 0; j <= ny; ++j) {
    builder.Add(grid, BRepBuilderAPI_MakeEdge(at(0, j), at(nx, j)).Edge());
  }
  bool anyTaken = false;
  for (const QJsonValue& value : zones.value(QStringLiteral("taken")).toArray()) {
    const QJsonArray c = value.toArray();
    if (c.size() != 2) {
      continue;
    }
    const double i = c.at(0).toInt();
    const double j = c.at(1).toInt();
    builder.Add(taken, BRepBuilderAPI_MakeEdge(at(i, j), at(i + 1, j + 1)).Edge());
    builder.Add(taken, BRepBuilderAPI_MakeEdge(at(i + 1, j), at(i, j + 1)).Edge());
    anyTaken = true;
  }
  const auto outline = [&](TopoDS_Compound& into, double i0, double j0, double i1, double j1) {
    builder.Add(into, BRepBuilderAPI_MakeEdge(at(i0, j0), at(i1, j0)).Edge());
    builder.Add(into, BRepBuilderAPI_MakeEdge(at(i1, j0), at(i1, j1)).Edge());
    builder.Add(into, BRepBuilderAPI_MakeEdge(at(i1, j1), at(i0, j1)).Edge());
    builder.Add(into, BRepBuilderAPI_MakeEdge(at(i0, j1), at(i0, j0)).Edge());
  };
  const int wide = std::max(1, footprint.at(0).toInt(1));
  const int high = std::max(1, footprint.at(1).toInt(1));
  const bool fitsSystem = zones.value(QStringLiteral("fits_system")).toBool(true);
  result.coloredEdges.emplace_back(grid, fitsSystem ? ColorRole::PreviewTarget : ColorRole::TextHidden);
  if (anyTaken) {
    result.coloredEdges.emplace_back(taken, ColorRole::DropRefused);
  }
  if (chosen == nullptr) {
    const double i0 = cell.at(0).toInt();
    const double j0 = cell.at(1).toInt();
    outline(wanted, i0, j0, i0 + wide, j0 + high);
    const bool fits = str(zones, "problem").isEmpty();
    result.coloredEdges.emplace_back(wanted, fits ? ColorRole::Hover : ColorRole::ErrorBorder);
    return;
  }
  TopoDS_Compound wrong;
  builder.MakeCompound(wrong);
  bool anyWanted = false;
  bool anyWrong = false;
  for (const Cell& first : *chosen) {
    const bool bad = refused != nullptr && std::find(refused->begin(), refused->end(), first) != refused->end();
    outline(bad ? wrong : wanted, first.x, first.y, first.x + wide, first.y + high);
    if (bad) {
      anyWrong = true;
    } else {
      anyWanted = true;
    }
  }
  if (anyWanted) {
    result.coloredEdges.emplace_back(wanted, ColorRole::Hover);
  }
  if (anyWrong) {
    result.coloredEdges.emplace_back(wrong, ColorRole::ErrorBorder);
  }
}

// The cells of a grid as JSON ([x, y], from 0) and back.
Cell cellOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toInt(), xy.at(1).toInt()};
}

QJsonArray cellJson(const Cell& cell) { return QJsonArray{cell.x, cell.y}; }

std::vector<Cell> cellsOf(const QJsonValue& value) {
  std::vector<Cell> cells;
  for (const QJsonValue& entry : value.toArray()) {
    if (entry.toArray().size() == 2) {
      cells.push_back(cellOf(entry));
    }
  }
  return cells;
}

QJsonArray cellsJson(const std::vector<Cell>& cells) {
  QJsonArray out;
  for (const Cell& cell : cells) {
    out.append(cellJson(cell));
  }
  return out;
}

// A grid of a `zones` answer, for the chosen cells (mitcad#3997): its frame
// in the design, its pitch and cells, the footprint as turned and the cells
// taken; `ok` false when the answer has no grid.
struct GridOf {
  bool ok = false;
  gp_Vec origin;
  gp_Vec x;
  gp_Vec y;
  gp_Vec z;
  gridcells::Point pitch;
  Cell cells;
  Cell footprint{1, 1};
  std::vector<Cell> taken;
};

GridOf gridOf(const QJsonObject& zones) {
  GridOf grid;
  const QJsonArray pitch = zones.value(QStringLiteral("pitch")).toArray();
  const QJsonArray cells = zones.value(QStringLiteral("cells")).toArray();
  const QJsonArray footprint = zones.value(QStringLiteral("footprint")).toArray();
  if (!zonesFrame(zones, grid.origin, grid.x, grid.y, grid.z) || pitch.size() != 2 || cells.size() != 2 ||
      footprint.size() != 2) {
    return grid;
  }
  grid.pitch = {pitch.at(0).toDouble(), pitch.at(1).toDouble()};
  grid.cells = {cells.at(0).toInt(), cells.at(1).toInt()};
  grid.footprint = {std::max(1, footprint.at(0).toInt(1)), std::max(1, footprint.at(1).toInt(1))};
  grid.taken = cellsOf(zones.value(QStringLiteral("taken")));
  grid.ok = grid.pitch.x > 0.0 && grid.pitch.y > 0.0 && grid.cells.x >= 1 && grid.cells.y >= 1;
  return grid;
}

// Where a point of the design lies on the grid's plane, in mm along its x
// and y from its origin, moved along `toward` onto the plane first.
gridcells::Point onGridPlane(const GridOf& grid, const gp_Pnt& point, const std::optional<gp_Dir>& toward) {
  gp_Vec at(point.XYZ());
  if (toward) {
    const gp_Vec way(*toward);
    const double across = way.Dot(grid.z);
    if (std::abs(across) > 1e-6) {
      at += way * ((grid.origin - at).Dot(grid.z) / across);
    }
  }
  const gp_Vec offset = at - grid.origin;
  return {offset.Dot(grid.x), offset.Dot(grid.y)};
}

// `mount.at` of a placement on the cells from `first` (mitcad#3997): the
// grid's component as `base` names it, aimed at the middle of the
// footprint on the grid's plane, its way towards the viewer the grid's z,
// in the active component's coordinates.
QJsonObject cellAt(const QJsonObject& base, const GridOf& grid, const Cell& first, const Active& active) {
  const gridcells::Point middle = gridcells::blockMiddle(first, grid.footprint, grid.pitch);
  const gp_Trsf back = active.world.Inverted();
  const gp_Pnt local = gp_Pnt((grid.origin + grid.x * middle.x + grid.y * middle.y).XYZ()).Transformed(back);
  const gp_Vec way = grid.z.Transformed(back);
  QJsonObject at = base;
  at.insert(QStringLiteral("point"), xyzJson(local.X(), local.Y(), local.Z()));
  at.insert(QStringLiteral("toward"), xyzJson(way.X(), way.Y(), way.Z()));
  return at;
}

// Whether two `zones` answers are of one grid: its frame, pitch and cells.
bool sameGrid(const QJsonObject& a, const QJsonObject& b) {
  const GridOf one = gridOf(a);
  const GridOf two = gridOf(b);
  return one.ok && two.ok && (one.origin - two.origin).Magnitude() < 1e-6 && (one.x - two.x).Magnitude() < 1e-9 &&
         (one.y - two.y).Magnitude() < 1e-9 && one.cells == two.cells &&
         std::abs(one.pitch.x - two.pitch.x) < 1e-9 && std::abs(one.pitch.y - two.pitch.y) < 1e-9;
}

// A pick's `mount.at` without where it was clicked: the grid's component.
QJsonObject baseOf(QJsonObject at) {
  at.remove(QStringLiteral("point"));
  at.remove(QStringLiteral("toward"));
  return at;
}

std::vector<Cell> chosenCells(const CommandState& state) {
  return cellsOf(state.object(kCells).value(QStringLiteral("cells")));
}

// Why the chosen placements cannot be placed, in words, the cells counted
// from 1 (mitcad#3997); empty when they can.
QString cellProblemsText(const gridcells::Problems& problems) {
  QStringList texts;
  if (!problems.overlapping.empty()) {
    texts << QObject::tr("The chosen cells %1 overlap each other: click one of them to take it out.")
                 .arg(gridcells::listText(problems.overlapping));
  }
  if (!problems.onTaken.empty()) {
    texts << QObject::tr("The chosen cells %1 cover cells that are taken.").arg(gridcells::listText(problems.onTaken));
  }
  if (!problems.outside.empty()) {
    texts << QObject::tr("At the chosen cells %1 the component does not fit on the grid.")
                 .arg(gridcells::listText(problems.outside));
  }
  return texts.join(QLatin1Char(' '));
}

QString noCells() {
  return QObject::tr("No cells chosen: click free cells of the grid, drag over a block of them or press Fill Free "
                     "Cells.");
}

// The pointer's face before a click, when the preview follows it there
// (mitcad#3997): an edge a grid component goes beside, or a grid a foot
// stands on. Nowhere else: a component moves to a place by a click
// (docs/ui/view.md, "Placing a component").
bool hoverShows(const CommandState& state) {
  const Selection& hovered = state.items(kHover);
  const QJsonObject known = state.object(kHoverEdge);
  return state.items(kAt).isEmpty() && !hovered.isEmpty() && str(known, "item") == hovered.first().logDescription() &&
         (!known.value(QStringLiteral("edge")).toObject().isEmpty() ||
          !known.value(QStringLiteral("zones")).toObject().isEmpty());
}

// The answer of a placement at the face under the pointer: its `edge`
// when that is an edge a grid component goes beside (and the placement
// fits), and its `zones` when it is a grid a foot is placed on (fitting or
// not).
QJsonObject hoverAnswerOf(const MountPart& part, const CommandState& state, const CommandContext& context) {
  QString problem;
  const std::optional<QJsonObject> at = atOf(part, state, context, problem, kHover);
  if (!at) {
    return {};
  }
  QJsonObject request = fieldsOf(part, state, at);
  request.insert(QStringLiteral("query"), QStringLiteral("mount_preview"));
  QJsonObject out;
  try {
    const QJsonObject answer = context.queryObject(request);
    if (answer.value(QStringLiteral("problems")).toArray().isEmpty()) {
      out.insert(QStringLiteral("edge"), answer.value(QStringLiteral("edge")).toObject());
    }
    out.insert(QStringLiteral("zones"), answer.value(QStringLiteral("zones")).toObject());
  } catch (const std::exception&) {
  }
  return out;
}

// A point of the grid's plane in the design, from its place along the
// grid's x and y.
gp_Pnt gridPoint(const GridOf& grid, const gridcells::Point& on) {
  return gp_Pnt((grid.origin + grid.x * on.x + grid.y * on.y).XYZ());
}

// The grid's plane (in the design) as a plane for the view's pointer.
gp_Ax3 gridPlane(const GridOf& grid) {
  return gp_Ax3(gp_Pnt(grid.origin.XYZ()), gp_Dir(grid.z), gp_Dir(grid.x));
}

// The grid the pointer and a drag work on (mitcad#3997): that of the chosen
// cells, else the one the pointer was last over ({at, zones}, and the
// chosen "cells" with the first); empty when the frame is no foot.
QJsonObject workGrid(const MountPart& part, const CommandState& state) {
  if (part.library.isEmpty() || chosenFrame(part, state).kind != QStringLiteral("foot")) {
    return {};
  }
  const QJsonObject cells = state.object(kCells);
  if (!cells.value(QStringLiteral("zones")).toObject().isEmpty()) {
    return cells;
  }
  return state.object(kGrid);
}

// Before a click, the preview following the pointer over the grid it
// shows (mitcad#3997): the pointer's place on the grid's plane (`onPlane`,
// in the design) is the hover's point, the face the pointer first came onto
// is kept (the model is not asked again within the grid, whatever face of
// its tiles or of a component on it is under the pointer, or none: a gap, a
// hole); off the grid it stays where it was. True when the cell under it
// changed, so that the preview is computed again.
bool followGrid(CommandState& state, const CommandContext& context, const gp_Pnt& onPlane) {
  QJsonObject known = state.object(kHoverEdge);
  const QJsonObject zones = known.value(QStringLiteral("zones")).toObject();
  const GridOf grid = gridOf(zones);
  const Selection& hovered = state.items(kHover);
  if (!grid.ok || hovered.isEmpty() ||
      !gridcells::cellOn(onGridPlane(grid, onPlane, std::nullopt), grid.pitch, grid.cells)) {
    return false;
  }
  const QString described = hovered.first().logDescription();
  state.setObject(kHover + QStringLiteral("_pick"),
                  {{QStringLiteral("item"), described},
                   {QStringLiteral("point"), xyzJson(onPlane.X(), onPlane.Y(), onPlane.Z())}});
  const std::optional<gp_Dir> toward = context.towardViewer(onPlane);
  if (toward) {
    state.setObject(kHover + QStringLiteral("_toward"),
                    {{QStringLiteral("item"), described},
                     {QStringLiteral("toward"), xyzJson(toward->X(), toward->Y(), toward->Z())}});
  }
  const QJsonArray cell = gridCellAt(zones, onPlane, toward);
  if (cell == known.value(QStringLiteral("cell")).toArray()) {
    return false;
  }
  known.insert(QStringLiteral("cell"), cell);
  state.setObject(kHoverEdge, known);
  return true;
}

// The state with the pointer on `item`, from where it is seen along
// `toward`: what the model is asked about before the preview goes there.
CommandState hoverOn(const SelectionItem& item, const std::optional<gp_Dir>& toward, const CommandState& state,
                     const CommandContext& context) {
  CommandState probe = state;
  probe.setItems(kHover, {item});
  build::recordPick(kHover, item, probe, context);
  probe.setObject(kHover + QStringLiteral("_toward"), {});
  if (toward) {
    probe.setObject(kHover + QStringLiteral("_toward"),
                    {{QStringLiteral("item"), item.logDescription()},
                     {QStringLiteral("toward"), xyzJson(toward->X(), toward->Y(), toward->Z())}});
  }
  return probe;
}

// The pointer moved over `item` (mitcad#3997): before a click, the preview
// follows it cell by cell over an edge a grid component goes
// beside (Mount Frame on Automatic, a component with a grid, no Rotate or
// Flip) and over a grid a foot stands on (its cells drawn, the footprint
// under the pointer's way to the grid's plane, the reason when it does not fit):
// true when the cell (or the face) changed, so that the preview is
// computed again; one model question when the pointer comes onto a face,
// the cells from the edge's or the grid's place after that. Once it shows
// a place, it stays there while the pointer is over no face (an edge, a
// gap, off the bodies) or over a face that places nothing, until another
// face places; over the grid it shows, any face is the grid's.
bool hoverPlacement(const MountPart& part, const SelectionItem& item, CommandState& state,
                    const CommandContext& context) {
  const bool had = hoverShows(state);
  const auto clear = [&state, had] {
    if (!state.items(kHover).isEmpty() || !state.object(kHoverEdge).isEmpty() ||
        !state.object(kHoverMiss).isEmpty()) {
      state.setItems(kHover, {});
      state.setObject(kHover + QStringLiteral("_pick"), {});
      state.setObject(kHover + QStringLiteral("_toward"), {});
      state.setObject(kHoverEdge, {});
      state.setObject(kHoverMiss, {});
    }
    return had;
  };
  const bool edgeMode = hasGrid(part) && !frameByHand(part, state) && !state.checked(QStringLiteral("flip")) &&
                        !cmd::nonZero(state, QStringLiteral("rotate"));
  const bool foot = chosenFrame(part, state).kind == QStringLiteral("foot");
  // Cells chosen on a grid (mitcad#3997): the preview shows them, the
  // pointer's cell is drawn over them (pointerOverCells).
  if (part.library.isEmpty() || !state.items(kAt).isEmpty() || !(edgeMode || foot) ||
      !state.object(kCells).isEmpty()) {
    return clear();
  }
  const bool edges = edgeMode && cmd::isPlanar(item);
  // No face that may place under the pointer: what is shown stays.
  if (!item.isValid() || item.kind != SelectKind::Face || !item.at || !(edges || foot)) {
    return false;
  }
  const QString described = item.logDescription();
  const QJsonArray xyz = build::pickRecord(item, context).value(QStringLiteral("point")).toArray();
  const std::optional<gp_Pnt> point =
      xyz.size() == 3 ? std::optional<gp_Pnt>(gp_Pnt(xyz[0].toDouble(), xyz[1].toDouble(), xyz[2].toDouble()))
                      : std::nullopt;
  const std::optional<gp_Dir> toward = point ? context.towardViewer(*point) : std::nullopt;
  QJsonObject known = state.object(kHoverEdge);
  // Over the grid the preview follows already: the cell where the
  // pointer's way meets the grid's plane, without asking the model again.
  if (had && foot && point) {
    const GridOf grid = gridOf(known.value(QStringLiteral("zones")).toObject());
    if (grid.ok) {
      const gridcells::Point on = onGridPlane(grid, *point, toward);
      if (gridcells::cellOn(on, grid.pitch, grid.cells)) {
        return followGrid(state, context, gridPoint(grid, on));
      }
    }
  }
  // A face asked about already that places nothing: as it was.
  if (had && str(state.object(kHoverMiss), "item") == described) {
    return false;
  }
  if (str(known, "item") != described) {
    // Asked about this face, what is shown kept until it answers a place.
    const CommandState probe = hoverOn(item, toward, state, context);
    const QJsonObject answer = hoverAnswerOf(part, probe, context);
    const QJsonObject edge = answer.value(QStringLiteral("edge")).toObject();
    const QJsonObject zones = answer.value(QStringLiteral("zones")).toObject();
    if (had && edge.isEmpty() && zones.isEmpty()) {
      state.setObject(kHoverMiss, {{QStringLiteral("item"), described}});
      qDebug().noquote() << QStringLiteral("Place Component pointer on a face that places nothing: the preview stays");
      return false;
    }
    state.setItems(kHover, {item});
    state.setObject(kHover + QStringLiteral("_pick"), probe.object(kHover + QStringLiteral("_pick")));
    state.setObject(kHover + QStringLiteral("_toward"), probe.object(kHover + QStringLiteral("_toward")));
    state.setObject(kHoverMiss, {});
    QJsonObject entry{{QStringLiteral("item"), described}, {QStringLiteral("edge"), edge},
                      {QStringLiteral("zones"), zones}};
    if (!edge.isEmpty()) {
      entry.insert(QStringLiteral("cell"), edge.value(QStringLiteral("cell")).toInt());
      qDebug().noquote() << QStringLiteral("Place Component pointer on edge %1 of %2 cells")
                                .arg(str(edge, "frame"))
                                .arg(edge.value(QStringLiteral("cells")).toInt());
    } else if (!zones.isEmpty()) {
      entry.insert(QStringLiteral("cell"), zones.value(QStringLiteral("cell")));
      // The grid a drag before a click chooses cells on (mitcad#3997),
      // kept when the pointer leaves it.
      QString problem;
      if (const std::optional<QJsonObject> at = atOf(part, state, context, problem, kHover)) {
        state.setObject(kGrid, {{QStringLiteral("at"), baseOf(*at)}, {QStringLiteral("zones"), zones}});
      }
      const QJsonArray cells = zones.value(QStringLiteral("cells")).toArray();
      qDebug().noquote() << QStringLiteral("Place Component pointer on a grid of %1 x %2 cells")
                                .arg(cells.at(0).toInt())
                                .arg(cells.at(1).toInt());
    }
    state.setObject(kHoverEdge, entry);
    return !edge.isEmpty() || !zones.isEmpty() || had;
  }
  // The same face: its cell from the edge's or the grid's place.
  state.setItems(kHover, {item});
  build::recordPick(kHover, item, state, context);
  if (toward) {
    state.setObject(kHover + QStringLiteral("_toward"),
                    {{QStringLiteral("item"), described},
                     {QStringLiteral("toward"), xyzJson(toward->X(), toward->Y(), toward->Z())}});
  }
  if (!point) {
    return false;
  }
  const QJsonObject edge = known.value(QStringLiteral("edge")).toObject();
  const QJsonObject zones = known.value(QStringLiteral("zones")).toObject();
  QJsonValue cell;
  if (!edge.isEmpty()) {
    cell = edgeCellAt(edge, *point);
  } else if (!zones.isEmpty()) {
    cell = gridCellAt(zones, *point, toward);
  } else {
    return false;
  }
  // An edge's cell is a number, a grid's its first cell's two.
  const auto key = [](const QJsonValue& value) {
    const QJsonArray pair = value.toArray();
    return value.isArray() ? QStringLiteral("%1,%2").arg(pair.at(0).toInt()).arg(pair.at(1).toInt())
                           : QString::number(value.toInt());
  };
  if (key(cell) == key(known.value(QStringLiteral("cell")))) {
    return false;
  }
  known.insert(QStringLiteral("cell"), cell);
  state.setObject(kHoverEdge, known);
  return true;
}

// The mount frame of the hole (or shaft) a placement goes on
// (mitcad#6398), for the log: ", hole pin"; empty on anything else.
QString targetFrameLog(const QJsonObject& plan) {
  const QString frame = str(plan.value(QStringLiteral("target")).toObject(), "frame");
  if (frame.isEmpty()) {
    return QString();
  }
  return QStringLiteral(", %1 %2").arg(
      str(plan, "kind") == QStringLiteral("shaft") ? QStringLiteral("hole") : QStringLiteral("shaft"), frame);
}

// The size a hole chose (mitcad#6398): its options' values ("8"), else its
// row's name; empty when it chose none.
QString chosenSize(const QJsonObject& plan) {
  const QJsonObject size = plan.value(QStringLiteral("size")).toObject();
  QStringList values;
  const QJsonObject options = size.value(QStringLiteral("options")).toObject();
  for (const QJsonValue& value : options) {
    values << value.toString();
  }
  return values.isEmpty() ? str(size, "config") : values.join(QStringLiteral(", "));
}

// Whether the hole's thread chose the size (mitcad#6920), not its diameter.
bool byThread(const QJsonObject& plan) {
  return str(plan.value(QStringLiteral("size")).toObject(), "by") == QStringLiteral("thread");
}

// ", size 8 by diameter", ", size M8 by thread M8" or ", no size: <why>" for
// the log.
QString sizeLog(const QJsonObject& plan) {
  if (plan.contains(QStringLiteral("size"))) {
    const QString how = byThread(plan) ? QStringLiteral("thread %1").arg(
                                             str(plan.value(QStringLiteral("size")).toObject(), "thread"))
                                       : QStringLiteral("diameter");
    return QStringLiteral(", size %1 by %2").arg(chosenSize(plan), how);
  }
  const QString problem = str(plan, "size_problem");
  return problem.isEmpty() ? QString() : QStringLiteral(", no size: %1").arg(problem);
}

// The card's line about the size (mitcad#6920): what the hole, or the round
// end a `hole` frame goes onto (mitcad#7310), chose and by what, or why it
// chose none; empty where the size does not follow it.
QString sizeText(const QJsonObject& plan) {
  if (plan.contains(QStringLiteral("size"))) {
    if (str(plan, "kind") == QStringLiteral("hole")) {
      return (byThread(plan) ? QObject::tr("Size by the round end's thread: %1")
                             : QObject::tr("Size by the round end's diameter: %1"))
          .arg(chosenSize(plan));
    }
    return (byThread(plan) ? QObject::tr("Size by the hole's thread: %1") : QObject::tr("Size by the hole's diameter: %1"))
        .arg(chosenSize(plan));
  }
  const QString why = str(plan, "size_problem");
  if (why.isEmpty()) {
    return QString();
  }
  // A sentence of its own on the card.
  const QString problem = mitcad::modelMessage(why);
  const QString text = problem.left(1).toUpper() + problem.mid(1);
  return text.endsWith(QLatin1Char('.')) ? text : text + QLatin1Char('.');
}

// The card's line about the frame it goes by: "By its frame End B, into a
// hole", and why MitCad took it (mitcad#7310): ": its thread fits G 1", ":
// its diameter fits". Without a reason when the size it has does not fit.
QString frameText(const QJsonObject& plan) {
  const QString frame = mountFrameWords(str(plan, "frame")).toHtmlEscaped();
  const QString kind = mountKindText(str(plan, "kind"));
  const QJsonObject choice = plan.value(QStringLiteral("frame_choice")).toObject();
  const QString by = str(plan, "size_problem").isEmpty() ? str(choice, "by") : QString();
  if (by == QStringLiteral("thread")) {
    return QObject::tr("By its frame %1, %2: its thread fits %3")
        .arg(frame, kind, str(choice, "thread").toHtmlEscaped());
  }
  if (by == QStringLiteral("diameter")) {
    return QObject::tr("By its frame %1, %2: its diameter fits").arg(frame, kind);
  }
  return QObject::tr("By its frame %1, %2").arg(frame, kind);
}

// Why MitCad took the frame, for the log: "end_b by thread G 1", "end_a by
// diameter 22", "end_a by kind"; empty where it was not asked.
QString frameChoiceLog(const QJsonObject& plan) {
  const QJsonObject choice = plan.value(QStringLiteral("frame_choice")).toObject();
  const QString by = str(choice, "by");
  if (by.isEmpty()) {
    return QString();
  }
  QString why = by;
  if (by == QStringLiteral("thread")) {
    why += QLatin1Char(' ') + str(choice, "thread");
  } else if (by == QStringLiteral("diameter")) {
    why += QLatin1Char(' ') + QString::number(choice.value(QStringLiteral("diameter")).toDouble(), 'g', 6);
  }
  return QStringLiteral("%1 by %2").arg(str(plan, "frame"), why);
}

// The options it goes in with (mitcad#2778: the card's), for the log:
// "Size = 'double' (row Double)", "none (no row)".
QString optionsText(const MountPart& part) {
  QStringList options;
  for (auto it = part.parameters.constBegin(); it != part.parameters.constEnd(); ++it) {
    options << QStringLiteral("%1 = %2").arg(it.key(), it.value().toString());
  }
  const QString row = str(part.library, "config");
  return QStringLiteral("%1 (%2)").arg(options.isEmpty() ? QStringLiteral("none") : options.join(QStringLiteral(", ")),
                                       row.isEmpty() ? QStringLiteral("no row") : QStringLiteral("row %1").arg(row));
}

// A Shift + click that places its pick at once (mitcad#3997): the chosen
// cells are left for later.
bool placesOnce(const CommandState& state) {
  const Selection& items = state.items(kAt);
  return !items.isEmpty() && str(state.object(kOnce), "item") == items.first().logDescription();
}

// Whether the card shows the chosen cells (mitcad#3997): a foot on a grid
// that was clicked, or chosen on with a rectangle.
bool cellsShown(const MountPart& part, const CommandState& state) {
  return !part.library.isEmpty() && chosenFrame(part, state).kind == QStringLiteral("foot") &&
         !state.object(kCells).value(QStringLiteral("zones")).toObject().isEmpty();
}

// Whether the chosen cells place (mitcad#3997): not for a Shift + click,
// nor while the only cell is the one Place On's click chose, which places
// by that click as before.
bool byCells(const MountPart& part, const CommandState& state) {
  if (!cellsShown(part, state) || placesOnce(state)) {
    return false;
  }
  const QJsonObject cells = state.object(kCells);
  const std::vector<Cell> chosen = cellsOf(cells.value(QStringLiteral("cells")));
  const QJsonValue click = cells.value(QStringLiteral("click"));
  return !(chosen.size() == 1 && !state.items(kAt).isEmpty() && click.isArray() && cellOf(click) == chosen.front());
}

// The model's answer for a placement on the cells from `first`
// (`mount_preview`); empty when it cannot answer.
QJsonObject cellAnswer(const MountPart& part, const CommandState& state, const CommandContext& context,
                       const QJsonObject& base, const GridOf& grid, const Cell& first, const Active& active) {
  QJsonObject request = fieldsOf(part, state, cellAt(base, grid, first, active));
  request.insert(QStringLiteral("query"), QStringLiteral("mount_preview"));
  try {
    return context.queryObject(request);
  } catch (const std::exception&) {
    return {};
  }
}

// The grid of the chosen cells as the model gives it now (mitcad#3997: the
// footprint as Rotate and the options turn it, the cells taken), asked for
// a placement on the first chosen cell (none: the grid's first cell): its
// answer, the grid in `grid` (left as it was without one).
QJsonObject freshGrid(const MountPart& part, const CommandState& state, const CommandContext& context,
                      const QJsonObject& base, GridOf& grid, const std::vector<Cell>& chosen, const Active& active) {
  const Cell first = chosen.empty() ? Cell{0, 0} : chosen.front();
  QJsonObject answer = cellAnswer(part, state, context, base, grid, first, active);
  GridOf now = gridOf(answer.value(QStringLiteral("zones")).toObject());
  if (now.ok && now.footprint != grid.footprint) {
    // Turned since: aimed again at the middle of the footprint as it is.
    answer = cellAnswer(part, state, context, base, now, first, active);
    const GridOf again = gridOf(answer.value(QStringLiteral("zones")).toObject());
    if (again.ok) {
      now = again;
    }
  }
  if (now.ok) {
    grid = now;
  }
  return answer;
}

// A click on Place On (mitcad#3997): on a grid a foot stands on, the cells
// under it chosen, or taken out when they are a chosen placement's (the
// cell under the click in it); a Shift + click places its pick at once and
// leaves the chosen cells; any other pick leaves the grid and places as
// before.
void pickCells(const MountPart& part, const SelectionItem& item, CommandState& state, const CommandContext& context) {
  const Qt::KeyboardModifiers keys = context.pointerModifiers();
  if (keys.testFlag(Qt::ShiftModifier) && !keys.testFlag(Qt::ControlModifier)) {
    state.setObject(kOnce, {{QStringLiteral("item"), item.logDescription()}});
    return;
  }
  state.setObject(kOnce, {});
  QJsonObject zones;
  QString problem;
  std::optional<QJsonObject> at;
  if (!part.library.isEmpty()) {
    at = atOf(part, state, context, problem);
  }
  if (at && chosenFrame(part, state).kind == QStringLiteral("foot")) {
    QJsonObject request = fieldsOf(part, state, at);
    request.insert(QStringLiteral("query"), QStringLiteral("mount_preview"));
    try {
      zones = context.queryObject(request).value(QStringLiteral("zones")).toObject();
    } catch (const std::exception&) {
    }
  }
  const GridOf grid = gridOf(zones);
  if (!at || !grid.ok) {
    if (!state.object(kCells).isEmpty()) {
      qInfo().noquote() << QStringLiteral("Place Component cells: none, the pick is no grid's");
    }
    state.setObject(kCells, {});
    return;
  }
  const QJsonObject cells = state.object(kCells);
  std::vector<Cell> chosen;
  if (sameGrid(cells.value(QStringLiteral("zones")).toObject(), zones)) {
    chosen = cellsOf(cells.value(QStringLiteral("cells")));
    // The last click's cells, alone and refused there, give way to this
    // click, as one click's pick to the next always did.
    const QJsonValue click = cells.value(QStringLiteral("click"));
    if (cells.value(QStringLiteral("refused")).toBool() && chosen.size() == 1 && click.isArray() &&
        cellOf(click) == chosen.front()) {
      chosen.clear();
    }
  }
  const Cell first = cellOf(zones.value(QStringLiteral("cell")));
  Cell under = first;
  if (const std::optional<gp_Pnt> point = build::pickPoint(kAt, state, context)) {
    under = gridcells::cellUnder(onGridPlane(grid, *point, context.towardViewer(*point)), grid.pitch, grid.cells);
  }
  // Why the footprint does not fit where the click is (a taken cell, too
  // tall, another system): with other cells chosen, those cells are not
  // added and the card says why; alone, the click shows it as before.
  const QString refusal = str(zones, "problem");
  const bool onChosen = std::any_of(chosen.begin(), chosen.end(), [&](const Cell& placed) {
    return gridcells::inBlock(placed, grid.footprint, under);
  });
  const bool refusedHere = !refusal.isEmpty() && !onChosen && !chosen.empty();
  const bool added = !refusedHere && gridcells::toggle(chosen, grid.footprint, under, first);
  const QJsonObject base = baseOf(*at);
  QJsonObject next{{QStringLiteral("at"), base},
                   {QStringLiteral("zones"), zones},
                   {QStringLiteral("cells"), cellsJson(chosen)},
                   {QStringLiteral("click"), added ? QJsonValue(cellJson(first)) : QJsonValue()},
                   {QStringLiteral("refused"), added && !refusal.isEmpty()}};
  if (refusedHere) {
    next.insert(QStringLiteral("note"), mitcad::modelMessage(refusal));
  }
  state.setObject(kCells, next);
  state.setObject(kGrid, {{QStringLiteral("at"), base}, {QStringLiteral("zones"), zones}});
  state.setObject(kPointer, {}); // the next move tells the pointer's cell again
  if (refusedHere) {
    qInfo().noquote() << QStringLiteral("Place Component cells: not added (%1, %2): %3; %4 chosen: %5")
                             .arg(first.x + 1)
                             .arg(first.y + 1)
                             .arg(logname::text(refusal))
                             .arg(static_cast<int>(chosen.size()))
                             .arg(gridcells::listText(chosen, 1000));
    return;
  }
  const Cell shown = added ? first : under;
  qInfo().noquote() << QStringLiteral("Place Component cells: %1 (%2, %3); %4 chosen: %5")
                           .arg(added ? QStringLiteral("added") : QStringLiteral("took out the cells over"))
                           .arg(shown.x + 1)
                           .arg(shown.y + 1)
                           .arg(static_cast<int>(chosen.size()))
                           .arg(gridcells::listText(chosen, 1000));
}

// The cells of a grid that may be chosen (an empty function: all; a
// rectangle's: those inside it), or none when that cannot be told.
using CellsAllowed = std::function<std::optional<std::function<bool(Cell)>>(const GridOf&)>;

// Adds to the chosen cells the free ones `allowedOn` gives where the
// footprint fits (all of them for Fill Free Cells, those of the block a
// drag held), in rows from the first cell (mitcad#3997), on the grid the
// cells are chosen on or else on `otherwise` ({at, zones}: the one the
// pointer was last over); false when there is no grid.
bool addFreeCells(const MountPart& part, CommandState& state, const CommandContext& context,
                  const QJsonObject& otherwise, const CellsAllowed& allowedOn, const QString& how) {
  if (part.library.isEmpty() || chosenFrame(part, state).kind != QStringLiteral("foot")) {
    return false;
  }
  const QJsonObject cells = state.object(kCells);
  const bool chosenThere = !cells.value(QStringLiteral("zones")).toObject().isEmpty();
  const QJsonObject from = chosenThere ? cells : otherwise;
  const QJsonObject base = from.value(QStringLiteral("at")).toObject();
  GridOf grid = gridOf(from.value(QStringLiteral("zones")).toObject());
  if (base.isEmpty() || !grid.ok) {
    return false;
  }
  std::vector<Cell> chosen = chosenThere ? cellsOf(cells.value(QStringLiteral("cells"))) : std::vector<Cell>();
  const QJsonObject answer = freshGrid(part, state, context, base, grid, chosen, activeOf(context));
  const std::optional<std::function<bool(Cell)>> allowed = allowedOn(grid);
  if (!allowed) {
    return false;
  }
  const std::vector<Cell> added = gridcells::pack(chosen, grid.footprint, grid.cells, grid.taken, *allowed);
  if (added.empty() && !chosenThere) {
    // Nothing free inside it, no cells chosen before: as it was.
    qInfo().noquote() << QStringLiteral("Place Component cells: %1 chose none").arg(how);
    return true;
  }
  state.setObject(kPointer, {});
  const QJsonObject zones = answer.value(QStringLiteral("zones")).toObject();
  const QJsonValue zonesNow = zones.isEmpty() ? from.value(QStringLiteral("zones")) : QJsonValue(zones);
  state.setObject(kCells, {{QStringLiteral("at"), base},
                           {QStringLiteral("zones"), zonesNow},
                           {QStringLiteral("cells"), cellsJson(chosen)},
                           {QStringLiteral("click"), QJsonValue()}});
  qInfo().noquote() << QStringLiteral("Place Component cells: %1 chose %2 more; %3 chosen: %4")
                           .arg(how)
                           .arg(static_cast<int>(added.size()))
                           .arg(static_cast<int>(chosen.size()))
                           .arg(gridcells::listText(chosen, 1000));
  return true;
}

// The block of cells a drag on `grid` holds (mitcad#3997): from the cell
// under the press (`from`, which must be on the grid) to the cell under the
// pointer (`to`, kept on the grid), both points on the grid's plane.
std::optional<gridcells::Block> dragBlock(const GridOf& grid, const gp_Pnt& from, const gp_Pnt& to) {
  if (!grid.ok) {
    return std::nullopt;
  }
  const std::optional<Cell> pressed = gridcells::cellOn(onGridPlane(grid, from, std::nullopt), grid.pitch, grid.cells);
  if (!pressed) {
    return std::nullopt;
  }
  return gridcells::between(*pressed,
                            gridcells::cellUnder(onGridPlane(grid, to, std::nullopt), grid.pitch, grid.cells));
}

// A left drag over the grid placing by a foot (mitcad#3997,
// CommandDef::planeDragged): a press on the grid takes it; while it moves,
// the block of cells between the cell under the press and the cell under
// the pointer is drawn over the grid (viewZones: the placements it would
// add, the cells where the footprint cannot go), with no model question;
// let go, the free cells of the block where the footprint fits are added to
// the chosen ones, in rows from its first cell; cut off, nothing.
bool dragCells(const MountPart& part, const gp_Pnt& from, const gp_Pnt& to, PlaneDragPhase phase,
               CommandState& state, const CommandContext& context) {
  const GridOf grid = gridOf(workGrid(part, state).value(QStringLiteral("zones")).toObject());
  const std::optional<gridcells::Block> block = dragBlock(grid, from, to);
  switch (phase) {
  case PlaneDragPhase::Pressed:
    return block.has_value();
  case PlaneDragPhase::Cancelled:
    if (!state.object(kDrag).isEmpty()) {
      state.setObject(kDrag, {});
      qInfo().noquote() << QStringLiteral("Place Component drag: dropped, no cells chosen");
    }
    return false;
  case PlaneDragPhase::Moved: {
    if (!block) {
      return false;
    }
    const QJsonObject next{{QStringLiteral("first"), cellJson(block->first)},
                           {QStringLiteral("size"), cellJson(block->size)}};
    if (next == state.object(kDrag)) {
      return false;
    }
    state.setObject(kDrag, next);
    state.setObject(kPointer, {});
    qDebug().noquote() << QStringLiteral("Place Component drag over cells (%1, %2) to (%3, %4)")
                              .arg(block->first.x + 1)
                              .arg(block->first.y + 1)
                              .arg(block->first.x + block->size.x)
                              .arg(block->first.y + block->size.y);
    return true;
  }
  case PlaneDragPhase::Finished:
    break;
  }
  state.setObject(kDrag, {});
  if (!block) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Place Component drag: cells (%1, %2) to (%3, %4), a block of %5 x %6 cells")
                           .arg(block->first.x + 1)
                           .arg(block->first.y + 1)
                           .arg(block->first.x + block->size.x)
                           .arg(block->first.y + block->size.y)
                           .arg(block->size.x)
                           .arg(block->size.y);
  // On the grid as the model gives it now (the same cells and pitch).
  return addFreeCells(
      part, state, context, state.object(kGrid),
      [from, to](const GridOf& now) -> std::optional<std::function<bool(Cell)>> {
        const std::optional<gridcells::Block> held = dragBlock(now, from, to);
        if (!held) {
          return std::nullopt;
        }
        const gridcells::Block area = *held;
        return std::function<bool(Cell)>(
            [area](Cell cell) { return gridcells::inBlock(area.first, area.size, cell); });
      },
      QStringLiteral("a rectangle"));
}

// The pointer over the grid of the chosen cells (mitcad#3997): where a
// click would add the footprint (centred at the pointer, as the model
// takes a click), whether it fits there, or the chosen placement a click
// would take out; drawn over the view (viewZones), no preview, no model
// question. Logged when it changes.
void pointerOverCells(const std::optional<gp_Pnt>& point, CommandState& state) {
  const QJsonObject cells = state.object(kCells);
  const QJsonObject zones = cells.value(QStringLiteral("zones")).toObject();
  const GridOf grid = gridOf(zones);
  QJsonObject next;
  if (point && grid.ok) {
    const gridcells::Point on = onGridPlane(grid, *point, std::nullopt);
    if (const std::optional<Cell> under = gridcells::cellOn(on, grid.pitch, grid.cells)) {
      const std::vector<Cell> chosen = cellsOf(cells.value(QStringLiteral("cells")));
      if (const std::optional<Cell> over = gridcells::chosenOver(chosen, grid.footprint, *under)) {
        next = {{QStringLiteral("cell"), cellJson(*over)}, {QStringLiteral("fit"), QStringLiteral("chosen")}};
      } else {
        const Cell first = gridcells::firstCellAt(on, grid.pitch, grid.footprint, grid.cells);
        QString fit = QStringLiteral("other_system");
        if (zones.value(QStringLiteral("fits_system")).toBool(true)) {
          switch (gridcells::fitAt(first, grid.footprint, grid.cells, chosen, grid.taken)) {
          case gridcells::Fit::Fits:
            fit = QStringLiteral("fits");
            break;
          case gridcells::Fit::Outside:
            fit = QStringLiteral("outside");
            break;
          case gridcells::Fit::Taken:
            fit = QStringLiteral("taken");
            break;
          case gridcells::Fit::Overlaps:
            fit = QStringLiteral("overlaps");
            break;
          }
        }
        next = {{QStringLiteral("cell"), cellJson(first)}, {QStringLiteral("fit"), fit}};
      }
    }
  }
  if (next == state.object(kPointer)) {
    return;
  }
  state.setObject(kPointer, next);
  if (next.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Place Component pointer off the grid");
    return;
  }
  const Cell cell = cellOf(next.value(QStringLiteral("cell")));
  const QString fit = str(next, "fit");
  const QString how = fit == QStringLiteral("fits")       ? QStringLiteral("it fits")
                      : fit == QStringLiteral("taken")    ? QStringLiteral("not here, a cell there is taken")
                      : fit == QStringLiteral("overlaps") ? QStringLiteral("not here, it overlaps the chosen cells")
                      : fit == QStringLiteral("outside")  ? QStringLiteral("not here, it does not fit on the grid")
                                                          : QStringLiteral("not here, the grid is of another system");
  if (fit == QStringLiteral("chosen")) {
    qInfo().noquote() << QStringLiteral("Place Component pointer over the chosen cells (%1, %2)")
                             .arg(cell.x + 1)
                             .arg(cell.y + 1);
  } else {
    qInfo().noquote() << QStringLiteral("Place Component pointer over cell (%1, %2): %3")
                             .arg(cell.x + 1)
                             .arg(cell.y + 1)
                             .arg(how);
  }
}

// The pointer on the plane of the grid placing by a foot (mitcad#3997,
// CommandDef::cursorPlaneMoved; `point` none: off the view or the plane):
// with cells chosen, its cell drawn over them; before a click, the
// preview following it over the grid it shows whatever face is under it
// (true: the cell changed, the preview is computed again), staying where
// it was off the grid.
bool pointerOnGrid(const MountPart& part, const std::optional<gp_Pnt>& point, CommandState& state,
                   const CommandContext& context) {
  if (cellsShown(part, state)) {
    pointerOverCells(point, state);
    return false;
  }
  if (!state.object(kPointer).isEmpty()) {
    state.setObject(kPointer, {});
  }
  if (!point || !hoverShows(state)) {
    return false;
  }
  return followGrid(state, context, *point);
}

// The lines drawn over the grid without a preview (mitcad#3997,
// CommandDef::viewZones): while a drag is held, the placements its block
// would add (the hover colour, filled) and its cells where the footprint
// cannot go (the error colour); else, with cells chosen, the footprint
// under the pointer (the hover colour, or the error colour where it does
// not fit). A block of more cells than this is drawn as its outline alone.
constexpr long long kMostDrawnCells = 2500;

std::vector<ViewZone> cellZones(const MountPart& part, const CommandState& state) {
  std::vector<ViewZone> out;
  const QJsonObject work = workGrid(part, state);
  const GridOf grid = gridOf(work.value(QStringLiteral("zones")).toObject());
  if (!grid.ok) {
    return out;
  }
  const auto quad = [&out, &grid](Cell first, Cell size, ColorRole role, bool filled) {
    const auto at = [&grid](double i, double j) {
      return gp_Pnt((grid.origin + grid.x * (i * grid.pitch.x) + grid.y * (j * grid.pitch.y)).XYZ());
    };
    ViewZone zone;
    zone.role = role;
    zone.filled = filled;
    zone.points = {at(first.x, first.y), at(first.x + size.x, first.y), at(first.x + size.x, first.y + size.y),
                   at(first.x, first.y + size.y)};
    out.push_back(std::move(zone));
  };
  const QJsonObject drag = state.object(kDrag);
  if (!drag.isEmpty()) {
    const gridcells::Block block{cellOf(drag.value(QStringLiteral("first"))), cellOf(drag.value(QStringLiteral("size")))};
    if (static_cast<long long>(block.size.x) * block.size.y > kMostDrawnCells) {
      quad(block.first, block.size, ColorRole::Hover, false);
      return out;
    }
    const std::vector<Cell> chosen = cellsOf(work.value(QStringLiteral("cells")));
    const gridcells::BlockFill fill = gridcells::fillBlock(chosen, grid.footprint, grid.cells, grid.taken, block);
    for (const Cell& first : fill.added) {
      quad(first, grid.footprint, ColorRole::Hover, true);
    }
    for (const Cell& cell : fill.refused) {
      quad(cell, Cell{1, 1}, ColorRole::ErrorBorder, false);
    }
    return out;
  }
  const QJsonObject pointer = state.object(kPointer);
  const QString fit = str(pointer, "fit");
  if (!pointer.isEmpty() && fit != QStringLiteral("chosen") && cellsShown(part, state)) {
    quad(cellOf(pointer.value(QStringLiteral("cell"))), grid.footprint,
         fit == QStringLiteral("fits") ? ColorRole::Hover : ColorRole::ErrorBorder, false);
  }
  return out;
}

// The card's Fill Free Cells and Clear Cells (mitcad#3997), set in the
// hidden input kCellsAction.
void cellsAction(const MountPart& part, CommandState& state, const CommandContext& context) {
  const QString what = state.text(kCellsAction);
  state.setText(kCellsAction, QString());
  if (what == QStringLiteral("fill")) {
    addFreeCells(
        part, state, context, QJsonObject(),
        [](const GridOf&) { return std::optional<std::function<bool(Cell)>>(std::function<bool(Cell)>()); },
        QStringLiteral("Fill Free Cells"));
  } else if (what == QStringLiteral("clear") && !state.object(kCells).isEmpty()) {
    QJsonObject cells = state.object(kCells);
    cells.insert(QStringLiteral("cells"), QJsonArray());
    cells.insert(QStringLiteral("click"), QJsonValue());
    cells.remove(QStringLiteral("note"));
    state.setObject(kCells, cells);
    state.setObject(kPointer, {});
    qInfo().noquote() << QStringLiteral("Place Component cells: cleared");
  }
}

// The preview and the card of the chosen cells (mitcad#3997): the model
// asked once, for the first placement (its frame, joint and target, the
// grid as it is now); the others are checked here on the grid's cells
// (overlapping one another, covering a taken cell, off the grid) and shown
// as the first one's shape moved by whole cells.
Inspection inspectCells(const MountPart& part, const CommandState& state, const CommandContext& context) {
  Inspection result;
  const QJsonObject cells = state.object(kCells);
  const std::vector<Cell> chosen = cellsOf(cells.value(QStringLiteral("cells")));
  const QJsonObject base = cells.value(QStringLiteral("at")).toObject();
  QJsonObject zones = cells.value(QStringLiteral("zones")).toObject();
  GridOf grid = gridOf(zones);
  if (chosen.empty()) {
    result.error = noCells();
    result.log = QStringLiteral("place part %1: no cells chosen").arg(part.name);
    addGridZones(result, zones, &chosen);
    return result;
  }
  const Active active = activeOf(context);
  const QJsonObject answer = freshGrid(part, state, context, base, grid, chosen, active);
  if (!answer.value(QStringLiteral("zones")).toObject().isEmpty()) {
    zones = answer.value(QStringLiteral("zones")).toObject();
  }
  const Cell first = chosen.front();
  const gridcells::Problems problems = gridcells::problemsOf(chosen, grid.footprint, grid.cells, grid.taken);
  std::vector<Cell> wrong = problems.overlapping;
  wrong.insert(wrong.end(), problems.onTaken.begin(), problems.onTaken.end());
  wrong.insert(wrong.end(), problems.outside.begin(), problems.outside.end());
  // The model's refusal of the first placement for what is no matter of its
  // cells (another pitch or system, too tall, not a quarter turn) holds for
  // all of them.
  const QString refused = problemsOf(answer);
  const bool firstFits = std::find(wrong.begin(), wrong.end(), first) == wrong.end();
  QString error = !refused.isEmpty() && firstFits ? refused : cellProblemsText(problems);
  if (error.isEmpty() && answer.isEmpty()) {
    error = QObject::tr("The component cannot be placed on these cells.");
  }
  addGridZones(result, zones, &chosen, &wrong);
  const QString list = gridcells::listText(chosen);
  const QString zonesLog = QStringLiteral("; grid zones %1 x %2 cells, %3 taken")
                               .arg(grid.cells.x)
                               .arg(grid.cells.y)
                               .arg(static_cast<int>(grid.taken.size()));
  const QString chosenLog =
      QStringLiteral("%1 cells chosen: %2").arg(static_cast<int>(chosen.size())).arg(gridcells::listText(chosen, 1000));
  if (!error.isEmpty()) {
    result.error = error;
    result.log = QStringLiteral("place part %1: refused: %2; %3%4")
                     .arg(part.name, logname::text(error), chosenLog, zonesLog);
    return result;
  }
  // The first placement's shape, and the others' as it moved by whole cells
  // (one turn on one grid).
  const ShownPart shown =
      shownPart(part, state, fieldsOf(part, state, cellAt(base, grid, first, active)), answer, false, context);
  const TopoDS_Shape& one = shown.shape;
  if (!one.IsNull()) {
    BRep_Builder builder;
    TopoDS_Compound all;
    builder.MakeCompound(all);
    for (const Cell& cell : chosen) {
      gp_Trsf move;
      move.SetTranslation(grid.x * ((cell.x - first.x) * grid.pitch.x) + grid.y * ((cell.y - first.y) * grid.pitch.y));
      builder.Add(all, one.Moved(TopLoc_Location(move)));
    }
    result.shape = all;
    // Each body in its own look on every chosen cell (mitcad#6717).
    result.placed = shown.placed;
    for (PlacedBody& body : result.placed) {
      const gp_Trsf own = body.places.front();
      body.places.clear();
      for (const Cell& cell : chosen) {
        gp_Trsf move;
        move.SetTranslation(grid.x * ((cell.x - first.x) * grid.pitch.x) +
                            grid.y * ((cell.y - first.y) * grid.pitch.y));
        body.places.push_back(move.Multiplied(own));
      }
    }
  }
  const QString target = str(answer.value(QStringLiteral("target")).toObject(), "name");
  const QString joint = str(answer, "joint");
  const int count = static_cast<int>(chosen.size());
  QStringList lines{QStringLiteral("<b>%1</b>").arg(part.name.toHtmlEscaped())};
  lines << QObject::tr("By its frame %1, %2")
               .arg(mountFrameWords(str(answer, "frame")).toHtmlEscaped(), mountKindText(str(answer, "kind")))
        << QObject::tr("On %1").arg(target.toHtmlEscaped());
  if (grid.footprint == Cell{1, 1}) {
    lines << QObject::tr("%n cells chosen: %1", nullptr, count).arg(list.toHtmlEscaped());
  } else {
    lines << QObject::tr("%n places chosen, each %2 × %3 cells: %1", nullptr, count)
                 .arg(list.toHtmlEscaped())
                 .arg(grid.footprint.x)
                 .arg(grid.footprint.y);
  }
  lines << QObject::tr("Once placed: %1").arg(mountJointText(joint));
  // The last click's cells, not added: why (mitcad#3997).
  if (const QString note = str(cells, "note"); !note.isEmpty()) {
    lines << QObject::tr("The cell clicked was not added: %1").arg(note.toHtmlEscaped());
  }
  lines << QObject::tr("Click a free cell to add it, a chosen one to take it out; Place places them all in one step");
  result.text = lines.join(QStringLiteral("<br>"));
  result.log = QStringLiteral("place part %1: frame %2 (%3), %4 joint, on %5, %6%7")
                   .arg(part.name, str(answer, "frame"), str(answer, "kind"), joint, target, chosenLog, zonesLog);
  const QJsonValue origin = answer.value(QStringLiteral("at")).toObject().value(QStringLiteral("origin"));
  result.report = {{QStringLiteral("markers"), QJsonArray{marker(str(answer, "frame"), origin)}}};
  tellThreads(result, shown);
  return result;
}

Inspection inspectPlacement(const MountPart& part, const CommandState& state, const CommandContext& context) {
  Inspection result;
  if (part.library.isEmpty()) {
    result.error = noPart();
    return result;
  }
  askSizes(part, context); // mitcad#6920
  // Cells chosen on a grid (mitcad#3997): all of them.
  if (byCells(part, state)) {
    return inspectCells(part, state, context);
  }
  QString problem;
  std::optional<QJsonObject> at = atOf(part, state, context, problem);
  if (!problem.isEmpty()) {
    result.error = problem;
    return result;
  }
  // Before a click, the edge under the pointer (mitcad#3997): the preview
  // there, on the cell under it; the click locks it.
  const bool pointer = !at && hoverShows(state);
  if (pointer) {
    at = atOf(part, state, context, problem, kHover);
    problem.clear();
  }
  const QString name = part.name.toHtmlEscaped();
  if (!at) {
    result.viewHint = !placesByFrame(part) ? QObject::tr("Place or Enter inserts %1 at the origin").arg(part.name)
                      : goesOnFaces(part, state)
                          ? QObject::tr("Click where %1 mounts: a face, a plane, a hole or a baseplate grid; Enter "
                                        "drops it in at the origin")
                                .arg(part.name)
                          : QObject::tr("Click where %1 mounts: a hole or a shaft; Enter drops it in at the origin")
                                .arg(part.name);
    // No text on the card (mitcad#5567): the view's hint says where to
    // click and what Enter does, and an intro box above the card's options
    // only retold it (docs/ui-conventions.md, "A parameter form": no intro
    // above the form on a tool card).
    // The part where Enter drops it (mitcad#2868), in the card's options:
    // what they do shows before a place is chosen. Not again right after a
    // placement (mitcad#6717): the next copy there covered the component
    // just dropped in, or whatever stands at the origin.
    const bool placedSo = state.object(kPlacedWith) == optionsOf(part);
    ShownPart shown;
    if (!placedSo || modelsThreads(part, state)) {
      shown = shownPart(part, state, fieldsOf(part, state, std::nullopt), QJsonObject(), false, context);
    } else {
      shown.kept = QString();
    }
    if (!placedSo) {
      result.shape = shown.shape;
      result.placed = shown.placed;
    }
    result.log = QStringLiteral("place part %1: %2, %3 with options %4, Enter drops it in")
                     .arg(part.name, placesByFrame(part) ? QStringLiteral("no pick") : QStringLiteral("no mount frame"),
                          result.shape.IsNull() ? QStringLiteral("not shown") : QStringLiteral("shown at the origin"),
                          optionsText(part));
    tellThreads(result, shown);
    return result;
  }
  const QJsonObject fields = fieldsOf(part, state, at);
  QJsonObject request = fields;
  request.insert(QStringLiteral("query"), QStringLiteral("mount_preview"));
  QJsonObject answer;
  try {
    answer = context.queryObject(request);
  } catch (const std::exception& error) {
    result.error = errorText(error);
    return result;
  }
  const QString refused = problemsOf(answer);
  // A grid a foot is placed on (mitcad#3997): its cells, the taken ones and
  // those the footprint would cover, also when it does not fit there.
  const QJsonObject zones = answer.value(QStringLiteral("zones")).toObject();
  const auto zonesLog = [&zones] {
    if (zones.isEmpty()) {
      return QString();
    }
    const QJsonArray cells = zones.value(QStringLiteral("cells")).toArray();
    return QStringLiteral("; grid zones %1 x %2 cells, %3 taken, %4%5")
        .arg(cells.at(0).toInt())
        .arg(cells.at(1).toInt())
        .arg(zones.value(QStringLiteral("taken")).toArray().size())
        .arg(gridCellsText(zones.value(QStringLiteral("cell")), zones.value(QStringLiteral("footprint"))),
             zones.value(QStringLiteral("fits_system")).toBool(true) ? QString() : QStringLiteral(", other system"));
  };
  if (!refused.isEmpty()) {
    result.error = refused;
    result.log = QStringLiteral("place part %1%2: refused: %3%4")
                     .arg(part.name, pointer ? QStringLiteral(" (pointer)") : QString(), logname::text(refused), zonesLog());
    if (!zones.isEmpty()) {
      addGridZones(result, zones);
      result.highlights = state.items(pointer ? kHover : kAt);
    }
    return result;
  }
  const ShownPart shown = shownPart(part, state, fields, answer, pointer, context);
  result.shape = shown.shape;
  result.placed = shown.placed;
  const QString where = whereText(answer);
  const QString joint = str(answer, "joint");
  QStringList lines{QStringLiteral("<b>%1</b>").arg(name)};
  lines << frameText(answer) << QObject::tr("On %1").arg(where.toHtmlEscaped());
  if (const QString hole = mountFrameWords(str(answer.value(QStringLiteral("target")).toObject(), "frame"));
      !hole.isEmpty()) {
    lines << (str(answer, "kind") == QStringLiteral("shaft") ? QObject::tr("In its hole %1").arg(hole.toHtmlEscaped())
                                                             : QObject::tr("On its shaft %1").arg(hole.toHtmlEscaped()));
  }
  if (const QString size = sizeText(answer); !size.isEmpty()) {
    lines << size.toHtmlEscaped();
  }
  lines << QObject::tr("Once placed: %1").arg(mountJointText(joint));
  // A ring or a key takes its size from the groove it goes into
  // (mitcad#6397).
  const QString groove = grooveText(answer.value(QStringLiteral("groove")).toObject(), context);
  if (!groove.isEmpty()) {
    lines << groove.toHtmlEscaped();
  }
  // On a grid a click chooses the cells, and more clicks choose more
  // (mitcad#3997); Place places them.
  if (pointer) {
    lines << (zones.isEmpty() ? QObject::tr("Click to place it on this cell")
                              //: %1 a modifier's name: "Shift+click places it at once".
                              : QObject::tr("Click to choose these cells; %1+click places it at once")
                                    .arg(nativeModifierText(Qt::ShiftModifier)));
  } else if (cellsShown(part, state) && !placesOnce(state)) {
    lines << QObject::tr("Click more free cells to place several at once, or drag over a block of them");
  }
  result.text = lines.join(QStringLiteral("<br>"));
  result.log = QStringLiteral("place part %1%2: frame %3 (%4), %5 joint, on %6")
                   .arg(part.name, pointer ? QStringLiteral(" (pointer)") : QString(), str(answer, "frame"),
                        str(answer, "kind"), joint, whereText(answer, true) + targetFrameLog(answer) + sizeLog(answer));
  if (!groove.isEmpty()) {
    result.log += QStringLiteral("; %1").arg(groove);
  }
  const QJsonValue origin = answer.value(QStringLiteral("at")).toObject().value(QStringLiteral("origin"));
  result.report = {{QStringLiteral("markers"), QJsonArray{marker(str(answer, "frame"), origin)}}};
  // The size the hole chose, for the card's options (mitcad#6920); not that
  // of a hole the pointer only passes over.
  if (!pointer && answer.contains(QStringLiteral("size"))) {
    result.report.insert(QStringLiteral("size"), answer.value(QStringLiteral("size")));
  }
  // The end taken is the other side of what was clicked (mitcad#7310): the
  // hole's rim is highlighted, not the collar's outer edge.
  QString there;
  const QJsonObject choice = answer.value(QStringLiteral("frame_choice")).toObject();
  if (choice.contains(QStringLiteral("place"))) {
    const SelectionItem from = state.items(pointer ? kHover : kAt).first();
    SelectionItem place = cmd::itemOf(choice.value(QStringLiteral("place")), context);
    if (place.isValid()) {
      place.occurrence = from.occurrence;
      result.highlights = {place};
      result.report.insert(QStringLiteral("elsewhere"), from.logDescription());
      there = QStringLiteral(", at %1").arg(place.logDescription());
    }
  }
  if (const QString taken = frameChoiceLog(answer); !taken.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Place Component frame%1: %2%3")
                             .arg(pointer ? QStringLiteral(" (pointer)") : QString(), taken, there);
  }
  if (!zones.isEmpty()) {
    addGridZones(result, zones);
    result.log += zonesLog();
  }
  // An edge placement (mitcad#3997): the target's edge, the face clicked,
  // highlighted, also with the origins hidden.
  const QJsonObject edge = answer.value(QStringLiteral("edge")).toObject();
  if (!edge.isEmpty()) {
    result.highlights = state.items(pointer ? kHover : kAt);
    // The edge's cells as zones, the one taken outlined.
    addEdgeZones(result, edge);
    result.log += QStringLiteral("; target edge %1 highlighted, zones (%2 of %3 cells, %4 from the frame)")
                      .arg(str(edge, "frame"))
                      .arg(edge.value(QStringLiteral("cell")).toInt() + 1)
                      .arg(edge.value(QStringLiteral("cells")).toInt())
                      .arg(edge.value(QStringLiteral("shift")).toInt());
  }
  // What the card says is of the place picked, not of a hole the pointer
  // only passes over.
  if (pointer) {
    result.log += shown.log;
  } else {
    tellThreads(result, shown);
  }
  return result;
}

// The next one starts from a new click: the pick, the pointer's face and
// the chosen cells gone; a Shift + click keeps the chosen cells
// (mitcad#3997).
void clearPick(CommandState& state, bool keepCells) {
  state.setItems(kAt, {});
  state.setObject(QStringLiteral("at_pick"), {});
  state.setObject(kToward, {});
  state.setItems(kHover, {});
  state.setObject(kHover + QStringLiteral("_pick"), {});
  state.setObject(kHover + QStringLiteral("_toward"), {});
  state.setObject(kHoverEdge, {});
  state.setObject(kHoverMiss, {});
  state.setObject(kPointer, {});
  state.setObject(kDrag, {});
  state.setObject(kOnce, {});
  state.setObject(kGrid, {});
  QJsonObject cells = state.object(kCells);
  if (keepCells && !cells.isEmpty()) {
    cells.insert(QStringLiteral("click"), QJsonValue());
    state.setObject(kCells, cells);
  } else {
    state.setObject(kCells, {});
  }
}

// One placement (`insert_component`, with `mount` at `at`; without, a
// drop-in), logged and told; false when the model refused it.
bool placeOne(MountPart& part, DocumentHost& host, const CommandState& state, const std::optional<QJsonObject>& at) {
  QJsonObject command = insertOf(part, state, at);
  // A drop-in, the first in an empty component, grounded as the base
  // (mitcad#5831); a placement by a mount frame is its joint's.
  if (!at) {
    command.insert(QStringLiteral("ground_first"), true);
  }
  QJsonObject result;
  if (!host.runModelCommand(command, &result)) {
    return false;
  }
  const QString how = part.link ? QStringLiteral("linked") : QStringLiteral("copy");
  QStringList bodies;
  for (const QJsonValue& body : result.value(QStringLiteral("bodies")).toArray()) {
    bodies << body.toString();
  }
  QStringList frames;
  for (const MountFrameInfo& frame : mountFramesOf(result.value(QStringLiteral("frames")))) {
    frames << QStringLiteral("%1 (%2)").arg(frame.name, frame.kind);
  }
  const QString component = str(result, "name");
  const QString occurrence = str(result, "occurrence");
  // A thread that stays cosmetic is told with what was placed, a warning
  // (mitcad#7715).
  const QString kept = keptThreadsText(result);
  const auto tell = [&host, &kept](const QString& done) {
    host.showStatus(withKeptThreads(done, kept), kept.isEmpty() ? NoticeLevel::Information : NoticeLevel::Warning);
  };
  // The options it was placed with (mitcad#2778: the card's).
  if (!part.parameters.isEmpty() || !str(part.library, "config").isEmpty()) {
    qInfo().noquote() << QStringLiteral("Placed component %1 with options %2").arg(component, optionsText(part));
  }
  if (command.value(QStringLiteral("modeled_threads")).toBool()) {
    qInfo().noquote() << QStringLiteral("Placed component %1 with modeled threads").arg(component);
    if (!kept.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Placed component %1: %2 threads stay cosmetic")
                               .arg(component)
                               .arg(result.value(QStringLiteral("cosmetic_threads")).toInt());
    }
  }
  if (result.value(QStringLiteral("reused")).toBool()) {
    qInfo().noquote() << QStringLiteral("Inserted component %1: reused").arg(component);
  }
  if (at) {
    const QJsonObject plan = result.value(QStringLiteral("mount")).toObject();
    const QString where = whereText(plan);
    // Where the frame went, in the design (for UI tests: the part's place).
    QStringList origin;
    for (const QJsonValue& c : plan.value(QStringLiteral("at")).toObject().value(QStringLiteral("origin")).toArray()) {
      const double rounded = std::round(c.toDouble() * 1000.0) / 1000.0;
      origin << QString::number(rounded == 0.0 ? 0.0 : rounded, 'g', 12);
    }
    qInfo().noquote() << QStringLiteral("Placed part %1 (%2) from %3 %4 as %5 (%6) by its frame %7 on %8: %9 joint %10 "
                                        "at (%11); bodies %12")
                             .arg(part.name, how, str(part.library, "id"), part.version, component, occurrence,
                                  str(plan, "frame"), whereText(plan, true) + targetFrameLog(plan) + sizeLog(plan),
                                  str(plan, "joint"))
                             .arg(str(result, "joint_name"), origin.join(QStringLiteral(", ")),
                                  bodies.join(QStringLiteral(", ")));
    // A component of the same source and values was there (mitcad#2691):
    // another occurrence of it.
    tell(result.value(QStringLiteral("reused")).toBool()
             ? QObject::tr("Placed another occurrence of %1, which has these options already, on %2.")
                   .arg(component, where)
             : QObject::tr("Placed %1 on %2.").arg(component, where));
  } else if (!placesByFrame(part)) {
    // At the origin, never silently (mitcad#1197): the message band says so
    // and how to place it.
    qInfo().noquote() << QStringLiteral("Inserted component %1 (%2) from %3 %4, licence %5")
                             .arg(component, how, str(part.library, "id"), part.version,
                                  part.license.isEmpty() ? QStringLiteral("none") : part.license);
    qInfo().noquote() << QStringLiteral("Insert from Library: %1/%2 has no mount frame: dropped in at the origin")
                             .arg(str(part.library, "id"), str(part.library, "component"));
    tell(result.value(QStringLiteral("reused")).toBool()
             ? QObject::tr("Inserted another occurrence of %1, which has these options already, at the "
                           "origin; join it with Joint.")
                   .arg(component)
             : QObject::tr("Inserted %1 at the origin: no mount frame; join it with Joint.").arg(component));
    if (part.droppedIn) {
      part.droppedIn();
    }
  } else {
    qInfo().noquote() << QStringLiteral("Inserted component %1 (%2) from %3 %4, licence %5, dropped in; bodies %6; "
                                        "mount frames %7")
                             .arg(component, how, str(part.library, "id"), part.version,
                                  part.license.isEmpty() ? QStringLiteral("none") : part.license,
                                  bodies.join(QStringLiteral(", ")), frames.join(QStringLiteral(", ")));
    tell(result.value(QStringLiteral("reused")).toBool()
             ? QObject::tr("Inserted another occurrence of %1, which has these options already; join it "
                           "with Joint, its mount frames are joint origins.")
                   .arg(component)
             : QObject::tr("Inserted %1; join it with Joint, its mount frames are joint origins.").arg(component));
  }
  return true;
}

// The chosen cells placed (mitcad#3997): checked on the grid as it is now,
// then all of them as one model command array, one undo step (a refusal
// takes the whole array back); one cell as one placement.
bool placeCells(MountPart& part, DocumentHost& host, CommandState& state, const CommandContext& context) {
  const QJsonObject cells = state.object(kCells);
  const std::vector<Cell> chosen = cellsOf(cells.value(QStringLiteral("cells")));
  if (chosen.empty()) {
    host.showStatus(noCells(), NoticeLevel::Error);
    return false;
  }
  const QJsonObject base = cells.value(QStringLiteral("at")).toObject();
  GridOf grid = gridOf(cells.value(QStringLiteral("zones")).toObject());
  const Active active = activeOf(context);
  const QJsonObject answer = freshGrid(part, state, context, base, grid, chosen, active);
  const gridcells::Problems problems = gridcells::problemsOf(chosen, grid.footprint, grid.cells, grid.taken);
  if (!problems.empty()) {
    host.showStatus(cellProblemsText(problems), NoticeLevel::Error);
    return false;
  }
  if (chosen.size() == 1) {
    if (!placeOne(part, host, state, cellAt(base, grid, chosen.front(), active))) {
      return false;
    }
    clearPick(state, false);
    return true;
  }
  QJsonArray commands;
  for (const Cell& cell : chosen) {
    commands.append(insertOf(part, state, cellAt(base, grid, cell, active)));
  }
  const int count = static_cast<int>(chosen.size());
  const QString target = str(answer.value(QStringLiteral("target")).toObject(), "name");
  QJsonObject last;
  if (!host.runModelCommandsAnswered(commands, QObject::tr("Place %1").arg(part.name), last)) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Placed part %1 (%2) from %3 %4 on %5 cells of %6 in one step: %7")
                           .arg(part.name, part.link ? QStringLiteral("linked") : QStringLiteral("copy"),
                                str(part.library, "id"), part.version)
                           .arg(count)
                           .arg(target, gridcells::listText(chosen, count));
  // All of one size: what the last one says of its threads holds for each.
  const QString kept = keptThreadsText(last);
  host.showStatus(
      withKeptThreads(QObject::tr("Placed %n × %1 on the chosen cells of %2.", nullptr, count).arg(part.name, target),
                      kept),
      kept.isEmpty() ? NoticeLevel::Information : NoticeLevel::Warning);
  clearPick(state, false);
  return true;
}

bool placeAsAsked(MountPart& part, DocumentHost& host, CommandState& state, const CommandContext& context) {
  if (part.library.isEmpty()) {
    host.showStatus(noPart(), NoticeLevel::Error);
    return false;
  }
  if (byCells(part, state)) {
    return placeCells(part, host, state, context);
  }
  QString problem;
  const std::optional<QJsonObject> at = atOf(part, state, context, problem);
  if (!problem.isEmpty()) {
    host.showStatus(problem, NoticeLevel::Error);
    return false;
  }
  // A Shift + click (mitcad#3997) leaves the chosen cells for the next Place.
  const bool once = placesOnce(state);
  if (!placeOne(part, host, state, at)) {
    return false;
  }
  clearPick(state, once);
  return true;
}

bool place(MountPart& part, DocumentHost& host, CommandState& state, const CommandContext& context) {
  if (!placeAsAsked(part, host, state, context)) {
    return false;
  }
  state.setObject(kPlacedWith, optionsOf(part)); // mitcad#6717
  return true;
}

CommandDef mountPartCommand(const std::shared_ptr<MountPart>& part, DocumentHost& host) {
  CommandDef def;
  def.id = QString::fromLatin1(kMountPartCommand);
  def.name = QObject::tr("Place Component");
  def.icon = QStringLiteral("insert-library");
  def.tooltip = QObject::tr("Places a library component on a face, plane, hole or grid, or at the origin");
  def.keywords = {QStringLiteral("mount"), QStringLiteral("snap"), QStringLiteral("library"), QStringLiteral("grid")};
  def.okLabel = QObject::tr("Place");
  def.repeats = true;
  // At the origin a second one would lie on the first (mitcad#6923).
  def.repeatsNow = [part] { return placesByFrame(*part); };
  def.enabled = [part] { return !part->library.isEmpty(); };
  // The inputs of a mount frame: not shown for a component without one.
  const auto byFrame = [part](const CommandState&) { return placesByFrame(*part); };
  InputDef placeOn =
      selectionInput(kAt, QObject::tr("Place On"), SelectKind::Face | SelectKind::Edge | SelectKind::Plane | SelectKind::Axis,
                     0, 1)
          .withPickRule([part](const CommandState& state) { return takesFor(*part, state); },
                        [part, &host](const SelectionItem& item, const CommandState& state) {
                          return takes(*part, item, state, host.model());
                        })
          // The place shown is the end the component goes to (mitcad#7310).
          .withDrawnPicks([part](const SelectionItem& item, const CommandState&) {
            return part->shownElsewhere.isEmpty() || part->shownElsewhere != item.logDescription();
          })
          // The message band's request (mitcad#5568): the field as the
          // panel shows it and what to do, not "select place on".
          .withMissingText([part](const CommandState& state, const CommandContext&) {
            return goesOnFaces(*part, state)
                       ? QObject::tr("Click a face, a plane, a hole or a baseplate grid for Place On, or press Enter to "
                                     "drop it in at the origin.")
                       : QObject::tr("Click a hole or a shaft for Place On, or press Enter to drop it in at the origin.");
          })
          .withOnPick(
              [part](const SelectionItem& item, CommandState& state, const CommandContext& context) {
                build::recordPick(kAt, item, state, context);
                // The way towards the viewer at the click: which end of a
                // hole the part goes in from.
                const std::optional<gp_Pnt> point = build::pickPoint(kAt, state, context);
                if (point) {
                  if (const std::optional<gp_Dir> toward = context.towardViewer(*point)) {
                    state.setObject(kToward, {{QStringLiteral("item"), item.logDescription()},
                                              {QStringLiteral("toward"), xyzJson(toward->X(), toward->Y(), toward->Z())}});
                  }
                }
                // On a grid a foot stands on, the cells clicked chosen or
                // taken out (mitcad#3997).
                pickCells(*part, item, state, context);
              },
              // A click on the face picked already picks it again where it
              // is now (mitcad#3997: another cell of an edge or a grid),
              // never clears it.
              true)
          // Shift + click: the pick and Place in one (as BUILD, mitcad#451);
          // on a grid that placement alone, the chosen cells left as they
          // are (mitcad#3997).
          .withShiftClickApplies()
          .withVisible(byFrame)
          .withTooltip(QObject::tr("A face, a plane, a hole or a baseplate grid; none drops it in"));
  def.inputs = {
      placeOn,
      // The chosen cells' actions on a grid (mitcad#3997): every free cell
      // the footprint fits on chosen, or none. The card lists the cells.
      noteInput(
          kCellsActions,
          [](const CommandState& state) {
            InputNote note;
            note.actions << QObject::tr("Fill Free Cells");
            if (!chosenCells(state).empty()) {
              note.actions << QObject::tr("Clear Cells");
            }
            return note;
          },
          [&host](int action, const CommandState&, const CommandContext&) {
            host.chooseInCommand(QString::fromLatin1(kMountPartCommand), kCellsAction,
                                 action == 0 ? QStringLiteral("fill") : QStringLiteral("clear"));
          })
          .withVisible([part](const CommandState& state) { return cellsShown(*part, state); })
          .withTooltip(QObject::tr("Fill Free Cells chooses every free cell the component fits on; "
                                   "Clear Cells clears the choice")),
      textInput(kCellsAction, QObject::tr("Cells"))
          .withVisible([](const CommandState&) { return false; })
          .withOnChange([part](CommandState& state, const CommandContext& context) {
            cellsAction(*part, state, context);
          }),
      choiceInput(kFrame, QObject::tr("Mount Frame"), {}, QString())
          .withChoices([part](const CommandState&) { return frameChoices(*part); })
          // By Diameter chosen by hand: the size follows the hole again,
          // also one set before (mitcad#6920).
          .withOnChange([part](CommandState& state, const CommandContext&) {
            part->frameChoice = state.choice(kFrame);
            if (!byDiameter(state)) {
              return;
            }
            const QJsonArray options = sizedFrames(*part)
                                           .value(frameName(state))
                                           .toObject()
                                           .value(QStringLiteral("options"))
                                           .toArray();
            for (const QJsonValue& option : options) {
              part->byHand.removeAll(option.toString());
            }
            part->byHand.removeAll(QString::fromLatin1(kRowByName));
          })
          .withVisible(byFrame)
          .withTooltip(QObject::tr("Automatic: the end that fits the pick; By Diameter: its size by the hole's "
                                   "thread, else its diameter")),
      valueInput(QStringLiteral("rotate"), QObject::tr("Rotate"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withVisible(byFrame)
          .withTooltip(QObject::tr("About the frame's Z; on a grid in quarter turns")),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible(byFrame)
          .withTooltip(QObject::tr("Along the frame's Z: a gap from what it is on")),
      checkInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withVisible(byFrame)
          .withTooltip(QObject::tr("The plane's other side, or the hole's other end")),
      // mitcad#3997: a library component's origins hidden unless asked.
      checkInput(kShowOrigins, QObject::tr("Show Origins"))
          .withVisible(byFrame)
          .withTooltip(QObject::tr("Shows the component's origin and mount frames; hidden, they still work for "
                                   "placing and joints")),
      // Only for a component whose design has a cosmetic thread
      // (mitcad#6716).
      checkInput(kModeledThreads, QObject::tr("Modeled Threads"))
          .withVisible([part](const CommandState&) { return part->offersThreads; })
          .withTooltip(QObject::tr("Cuts the grooves of the threads into the body; off, a thread is shown as rings")),
      // The threads of the size chosen that stay cosmetic all the same
      // (mitcad#7715).
      noteInput(
          kThreadsKept,
          [part](const CommandState&) {
            InputNote note;
            note.notice = part->threadsKept;
            note.noticeLevel = NoticeLevel::Warning;
            return note;
          },
          {})
          .withVisible([part](const CommandState& state) {
            return modelsThreads(*part, state) && !part->threadsKept.isEmpty();
          })
          .withTooltip(QObject::tr("The component can be placed as it is; another size may have its threads modeled")),
  };
  // A selection made before Insert from Library that Place On takes (a
  // hole's rim or round face, an axis, a flat face or a plane) is the pick
  // (mitcad#1197): the part shows there at once, Place (Enter) places it.
  // Its click's place and the way towards the viewer then, as a click's.
  def.preselected = [](const Selection&, CommandState& state, const CommandContext& context) {
    const Selection& items = state.items(kAt);
    if (items.isEmpty()) {
      return;
    }
    const SelectionItem item = items.first();
    build::recordPick(kAt, item, state, context);
    if (const std::optional<gp_Pnt> point = build::pickPoint(kAt, state, context)) {
      if (const std::optional<gp_Dir> toward = context.towardViewer(*point)) {
        state.setObject(kToward, {{QStringLiteral("item"), item.logDescription()},
                                  {QStringLiteral("toward"), xyzJson(toward->X(), toward->Y(), toward->Z())}});
      }
    }
    qInfo().noquote() << QStringLiteral("Place Component: Place On %1 from the selection").arg(item.logDescription());
  };
  def.init = [part](CommandState& state, const CommandContext& context) {
    state.setObject(kActive, {{QStringLiteral("path"), activeOf(context).path}});
    // The looks of an earlier start (mitcad#6717): the design may have
    // changed since.
    if (part->looks) {
      const std::lock_guard<std::mutex> lock(part->looks->guard);
      part->looks->key.clear();
    }
    if (hasGrooveFrame(*part)) {
      state.setObject(kGrooves, {{QStringLiteral("features"), shaftGrooves(context)}});
    }
    const QVector<MountFrameInfo> frames = framesOf(*part);
    if (!frames.isEmpty() && state.choice(kFrame).isEmpty()) {
      state.setChoice(kFrame, kAutoFrame); // mitcad#3997
    }
    part->frameChoice = state.choice(kFrame);
    // Off, not as the command was last used.
    state.setChecked(kModeledThreads, false);
    part->threadsKept.clear();
    QStringList names;
    for (const MountFrameInfo& frame : frames) {
      names << mountFrameLog(frame);
    }
    qInfo().noquote() << QStringLiteral("Place Part %1 from %2 %3: frames %4")
                             .arg(part->name, str(part->library, "id"), part->version, names.join(QStringLiteral(", ")));
  };
  def.inspect = [part](const CommandState& state, const CommandContext& context) {
    return inspectPlacement(*part, state, context);
  };
  // The size the hole chose, in the card's options; and Mount Frame's By
  // Diameter of the frames a hole sizes, once they are known (mitcad#6920).
  def.inspected = [part](const Inspection& result) {
    part->shownElsewhere = str(result.report, "elsewhere");
    bool redraw = false;
    if (const QJsonObject size = result.report.value(QStringLiteral("size")).toObject();
        !size.isEmpty() && part->showSize) {
      redraw = part->showSize(size);
    }
    const bool fresh = !part->sizesOffered && !sizedFrames(*part).isEmpty();
    part->sizesOffered = part->sizesOffered || fresh;
    // Kept until the next size's threads are known (mitcad#7715).
    if (const QJsonValue threads = result.report.value(QStringLiteral("threads")); threads.isObject()) {
      const QString kept = str(threads.toObject(), "kept");
      if (kept != part->threadsKept) {
        part->threadsKept = kept;
        redraw = true;
        qInfo().noquote() << QStringLiteral("Place Component threads: %1")
                                 .arg(kept.isEmpty() ? QStringLiteral("none stays cosmetic") : logname::text(kept));
      }
    }
    return fresh || redraw;
  };
  def.previewMarkers = markersOf;
  // Before a click, over an edge a grid component goes beside: the preview
  // follows the pointer cell by cell (mitcad#3997). Over any other place it
  // waits for the click (docs/ui/view.md, "Placing a component").
  def.hoverPreview = [part](const SelectionItem& item, CommandState& state, const CommandContext& context) {
    return hoverPlacement(*part, item, state, context);
  };
  // Placing by a foot on a grid (mitcad#3997): the pointer on the grid's
  // plane, whatever face is under it (the preview follows it before a
  // click; with cells chosen, the cell under it is drawn); a left drag
  // over the grid is the command's own, its block of cells drawn while it
  // moves and its free cells chosen when let go; both drawn without a
  // preview (viewZones). The clicks stay Place On's (no
  // cursorPlaneClicked).
  def.cursorPlane = [part](const CommandState& state) -> std::optional<gp_Ax3> {
    const GridOf grid = gridOf(workGrid(*part, state).value(QStringLiteral("zones")).toObject());
    return grid.ok ? std::optional<gp_Ax3>(gridPlane(grid)) : std::nullopt;
  };
  def.cursorPlaneMoved = [part](const std::optional<gp_Pnt>& point, CommandState& state,
                                const CommandContext& context) { return pointerOnGrid(*part, point, state, context); };
  def.dragPlane = def.cursorPlane;
  def.planeDragged = [part](const gp_Pnt& from, const gp_Pnt& to, PlaneDragPhase phase, CommandState& state,
                            const CommandContext& context) {
    return dragCells(*part, from, to, phase, state, context);
  };
  def.viewZones = [part](const CommandState& state, const CommandContext&) { return cellZones(*part, state); };
  // The card's options (mitcad#2778): a field typed in and Place pressed at
  // once is taken first, and the preview follows before it places.
  def.confirming = [part](CommandState&, const CommandContext&) { return part->takeEdits && part->takeEdits(); };
  def.apply = [part, &host](CommandState& state, const CommandContext& context) {
    return place(*part, host, state, context);
  };
  return def;
}

} // namespace

void setByHand(MountPart& part, DocumentHost& host, const QString& option, bool byHand) {
  part.byHand.removeAll(option);
  if (byHand) {
    part.byHand << option;
  }
  if (!byHand || !part.frameChoice.startsWith(kByDiameter)) {
    return;
  }
  const QString frame = part.frameChoice.mid(kByDiameter.size());
  if (mountSizeByHand(sizedFrames(part), frame, part.byHand)) {
    qInfo().noquote() << QStringLiteral("Place Component: the size set by hand, no longer By Diameter");
    host.chooseInCommand(QString::fromLatin1(kMountPartCommand), kFrame, frame);
  }
}

void registerMountCommands(CommandRegistry& registry, DocumentHost& host, std::shared_ptr<MountPart> part) {
  registry.add(mountPartCommand(part, host));
}

} // namespace mitcad
