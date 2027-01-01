// SPDX-License-Identifier: MIT
// Frame Plate (mitcad#7286; app/command-notes/frame-plate.md;
// reference/build.md, "Frame plates"): the plates of a steel frame, one
// panel with its Type first: a base plate on a free end, end plates bolted
// to another member, a splice plate over the joint of two members in line, a
// gusset in the corner of two. Picks near the ends (or the corners) choose
// the places, several at once; the plates are previewed from
// `build_frame_plates`, a refusal is said in words with the member it is
// about painted, and a hole's warning shows its place while the pointer is
// on it. A place that has its plate, or the plate itself, picked on its own
// loads the plate's values, and OK changes it (`build_frame_plate`).
#include "BuildFramePlateCommand.hpp"

#include <cmath>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QSet>
#include <QStringList>
#include <QtLogging>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../browser/DocumentHost.hpp"
#include "../build/BuildCatalog.hpp"
#include "../build/BuildModel.hpp"
#include "../framework/Json.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "CommandSupport.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

using build::BuildPart;

const QString kType = QStringLiteral("type");
const QString kPlaces = QStringLiteral("places");
const QString kThickness = QStringLiteral("thickness");
const QString kSizing = QStringLiteral("sizing");
const QString kOverhang = QStringLiteral("overhang");
const QString kOverhangEach = QStringLiteral("overhang_each");
const QStringList kOverhangs = {QStringLiteral("overhang_nx"), QStringLiteral("overhang_px"),
                                QStringLiteral("overhang_ny"), QStringLiteral("overhang_py")};
const QString kWidth = QStringLiteral("width");
const QString kDepth = QStringLiteral("depth");
const QString kBothSides = QStringLiteral("both_sides");
const QString kCorner = QStringLiteral("corner");
const QString kCornerSize = QStringLiteral("corner_size");
const QString kDirection = QStringLiteral("direction");
const QString kLevel = QStringLiteral("level");
const QString kPlane = QStringLiteral("plane");
const QString kHoles = QStringLiteral("holes");
const QString kBolt = QStringLiteral("bolt");
const QString kFit = QStringLiteral("fit");
const QString kDiameter = QStringLiteral("hole_diameter");
const QString kEdge = QStringLiteral("edge_distance");
const QString kSlots = QStringLiteral("slots");
const QString kSlotLength = QStringLiteral("slot_length");
const QString kSlotDirection = QStringLiteral("slot_direction");
const QString kThrough = QStringLiteral("through");
const QString kBolts = QStringLiteral("bolts");
const QString kScrew = QStringLiteral("screw");
const QString kWasher = QStringLiteral("washer");
const QString kNut = QStringLiteral("nut");
const QString kLength = QStringLiteral("length");
const QString kLeg1 = QStringLiteral("leg1");
const QString kLeg2 = QStringLiteral("leg2");
const QString kShape = QStringLiteral("shape");
const QString kNose = QStringLiteral("nose");
const QString kCornerCut = QStringLiteral("corner_cut");
const QString kPosition = QStringLiteral("position");
const QString kOffset = QStringLiteral("offset");
const QString kTwo = QStringLiteral("two");
const QString kSpacing = QStringLiteral("spacing");

const QString kBase = QStringLiteral("base");
const QString kEnd = QStringLiteral("end");
const QString kSplice = QStringLiteral("splice");
const QString kGusset = QStringLiteral("gusset");
const QString kSize = QStringLiteral("size");
const QString kSharp = QStringLiteral("sharp");
const QString kCustom = QStringLiteral("custom");
const QString kNoHoles = QStringLiteral("0");
const QString kLevelPlane = QStringLiteral("plane");

const cmd::Choices kTypes = {{kBase, QStringLiteral("Base Plate")},
                             {kEnd, QStringLiteral("End Plate")},
                             {kSplice, QStringLiteral("Splice Plate")},
                             {kGusset, QStringLiteral("Gusset")}};
const cmd::Choices kSizings = {{kOverhang, QStringLiteral("Overhang")},
                               {kSize, QStringLiteral("Width and Depth")}};
const cmd::Choices kCorners = {{kSharp, QStringLiteral("Sharp")},
                               {QStringLiteral("chamfer"), QStringLiteral("Chamfer")},
                               {QStringLiteral("round"), QStringLiteral("Round")}};
const cmd::Choices kDirections = {{QStringLiteral("outward"), QStringLiteral("Outward: past the end")},
                                  {QStringLiteral("inward"), QStringLiteral("Inward: the component cut back")}};
const cmd::Choices kLevels = {{QStringLiteral("none"), QStringLiteral("None")},
                              {QStringLiteral("up"), QStringLiteral("Square to the design's up direction")},
                              {kLevelPlane, QStringLiteral("Parallel to a plane")}};
const cmd::Choices kHoleCounts = {{kNoHoles, QStringLiteral("None")},
                                  {QStringLiteral("2"), QStringLiteral("2")},
                                  {QStringLiteral("4"), QStringLiteral("4")},
                                  {QStringLiteral("6"), QStringLiteral("6")},
                                  {QStringLiteral("8"), QStringLiteral("8")}};
const cmd::Choices kBoltSizes = {
    {QStringLiteral("M5"), QStringLiteral("M5")},   {QStringLiteral("M6"), QStringLiteral("M6")},
    {QStringLiteral("M8"), QStringLiteral("M8")},   {QStringLiteral("M10"), QStringLiteral("M10")},
    {QStringLiteral("M12"), QStringLiteral("M12")}, {QStringLiteral("M14"), QStringLiteral("M14")},
    {QStringLiteral("M16"), QStringLiteral("M16")}, {QStringLiteral("M20"), QStringLiteral("M20")},
    {QStringLiteral("M24"), QStringLiteral("M24")}, {kCustom, QStringLiteral("Custom")}};
const cmd::Choices kFits = {{QStringLiteral("fine"), QStringLiteral("Fine")},
                            {QStringLiteral("normal"), QStringLiteral("Normal")},
                            {QStringLiteral("coarse"), QStringLiteral("Coarse")}};
const cmd::Choices kSlotDirections = {{QStringLiteral("x"), QStringLiteral("Along the Width")},
                                      {QStringLiteral("y"), QStringLiteral("Along the Depth")}};
// The library's bolts a plain hole takes (Mount Component's kinds without the
// countersunk one).
const cmd::Choices kScrews = {{QStringLiteral("iso4017"), QStringLiteral("Hexagon head ISO 4017 / DIN 933")},
                              {QStringLiteral("iso4762"), QStringLiteral("Socket head ISO 4762 / DIN 912")}};
const cmd::Choices kShapes = {{QStringLiteral("triangle"), QStringLiteral("Triangle")},
                              {QStringLiteral("clipped"), QStringLiteral("Tips Cut Off")}};
const cmd::Choices kPositions = {{QStringLiteral("middle"), QStringLiteral("Middle")},
                                 {QStringLiteral("side1"), QStringLiteral("Flush with One Side")},
                                 {QStringLiteral("side2"), QStringLiteral("Flush with the Other Side")}};
// The labels no other list names, for the catalogues (context Choice).
[[maybe_unused]] const char* const kFramePlateChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Base Plate"),
    QT_TRANSLATE_NOOP("Choice", "End Plate"),
    QT_TRANSLATE_NOOP("Choice", "Splice Plate"),
    QT_TRANSLATE_NOOP("Choice", "Gusset"),
    QT_TRANSLATE_NOOP("Choice", "Overhang"),
    QT_TRANSLATE_NOOP("Choice", "Width and Depth"),
    QT_TRANSLATE_NOOP("Choice", "Sharp"),
    QT_TRANSLATE_NOOP("Choice", "Chamfer"),
    QT_TRANSLATE_NOOP("Choice", "Round"),
    QT_TRANSLATE_NOOP("Choice", "Square to the design's up direction"),
    QT_TRANSLATE_NOOP("Choice", "Parallel to a plane"),
    QT_TRANSLATE_NOOP("Choice", "Normal"),
    QT_TRANSLATE_NOOP("Choice", "Custom"),
    QT_TRANSLATE_NOOP("Choice", "Along the Width"),
    QT_TRANSLATE_NOOP("Choice", "Along the Depth"),
    QT_TRANSLATE_NOOP("Choice", "Tips Cut Off"),
    QT_TRANSLATE_NOOP("Choice", "Flush with One Side"),
    QT_TRANSLATE_NOOP("Choice", "Flush with the Other Side"),
    QT_TRANSLATE_NOOP("Choice", "2"),
    QT_TRANSLATE_NOOP("Choice", "4"),
    QT_TRANSLATE_NOOP("Choice", "6"),
    QT_TRANSLATE_NOOP("Choice", "8"),
};

// --- What the panel shows by its values

QString typeOf(const CommandState& state) { return state.choice(kType); }

std::function<bool(const CommandState&)> typeIn(const QStringList& types) {
  return [types](const CommandState& state) { return types.contains(typeOf(state)); };
}

bool rectangular(const CommandState& state) { return typeOf(state) != kGusset; }

bool acrossEnd(const CommandState& state) { return typeOf(state) == kBase || typeOf(state) == kEnd; }

bool byOverhang(const CommandState& state) { return acrossEnd(state) && state.choice(kSizing) == kOverhang; }

bool hasHoles(const CommandState& state) {
  return rectangular(state) && !state.choice(kHoles).isEmpty() && state.choice(kHoles) != kNoHoles;
}

bool typedDiameter(const CommandState& state) { return state.choice(kBolt) == kCustom; }

// The holes of an end or a splice plate have something behind them to bolt.
bool bolting(const CommandState& state) {
  return hasHoles(state) && (typeOf(state) == kEnd || typeOf(state) == kSplice);
}

bool boltsOffered(const CommandState& state) { return bolting(state) && !typedDiameter(state); }

bool boltsOn(const CommandState& state) { return boltsOffered(state) && state.checked(kBolts); }

// --- The places picked

// The end of a member an item stands for: its end face's (`<F>:end_a`), else
// the end nearer where it was clicked along the member.
QString endOfItem(const SelectionItem& item, const BuildPart& part) {
  if (item.name.endsWith(QStringLiteral(":end_b"))) {
    return QStringLiteral("b");
  }
  if (item.name.endsWith(QStringLiteral(":end_a"))) {
    return QStringLiteral("a");
  }
  if (item.at && std::isfinite(part.length)) {
    return (*item.at)[2] > part.length / 2.0 ? QStringLiteral("b") : QStringLiteral("a");
  }
  return QStringLiteral("a");
}

// The plate an item belongs to, as build_parts lists it (`frame_plate`);
// empty for another item.
QJsonObject plateOfItem(const SelectionItem& item, const CommandContext& model) {
  const std::optional<BuildPart> part = build::partOf(item, model);
  return part ? part->raw.value(QStringLiteral("frame_plate")).toObject() : QJsonObject();
}

// A pick on a member kept as the face of the end it was picked near, with
// where it was clicked: a pick near an end chosen already takes it away.
// Not for a gusset, whose corner may be anywhere along a member that runs
// through.
SelectionItem placeItem(const SelectionItem& item, const CommandState& state, const CommandContext& model) {
  if (typeOf(state) == kGusset) {
    return item;
  }
  const std::optional<BuildPart> part = build::partOf(item, model);
  if (!part || part->role != QStringLiteral("profile")) {
    return item;
  }
  const QString feature = part->raw.value(QStringLiteral("part")).toString();
  if (feature.isEmpty() || !item.owner.startsWith(feature + QLatin1Char('.'))) {
    return item; // a body of the part's own features, or no body
  }
  SelectionItem end{SelectKind::Face, item.owner,
                    QStringLiteral("%1:end_%2").arg(feature, endOfItem(item, *part)), QStringLiteral("plane"),
                    item.occurrence};
  end.at = item.at;
  return end;
}

// Where an item was clicked, in the design; none without a click.
std::optional<gp_Pnt> clickedAt(const SelectionItem& item, const CommandContext& model) {
  if (!item.at) {
    return std::nullopt;
  }
  const gp_Pnt local((*item.at)[0], (*item.at)[1], (*item.at)[2]);
  const std::optional<gp_Trsf> world = build::worldOf(item.occurrence, model);
  return world ? local.Transformed(*world) : local;
}

// A place picked: build_frame_plate's `at` entry and the item it is of.
struct Place {
  QJsonObject at;
  QString component;
  SelectionItem item;
};

std::optional<Place> placeOf(const SelectionItem& item, const CommandState& state, const CommandContext& model) {
  const std::optional<BuildPart> part = build::partOf(item, model);
  if (!part) {
    return std::nullopt;
  }
  Place place;
  place.at.insert(QStringLiteral("component"), part->component);
  place.component = part->component;
  place.item = item;
  if (!part->raw.value(QStringLiteral("frame_plate")).isObject()) {
    if (typeOf(state) != kGusset) {
      place.at.insert(QStringLiteral("end"), endOfItem(item, *part));
    }
    if (const std::optional<gp_Pnt> point = clickedAt(item, model)) {
      place.at.insert(QStringLiteral("near"), build::pointJson(*point));
    }
  }
  return place;
}

std::vector<Place> placesOf(const CommandState& state, const CommandContext& model) {
  std::vector<Place> places;
  QSet<QString> seen;
  for (const SelectionItem& item : state.items(kPlaces)) {
    const std::optional<Place> place = placeOf(item, state, model);
    if (!place) {
      continue;
    }
    // An end once; a gusset's picks are told apart by where they were made.
    const QString key = place->component + QLatin1Char('/') + str(place->at, "end") +
                        (typeOf(state) == kGusset ? QStringLiteral("/%1").arg(places.size()) : QString());
    if (seen.contains(key)) {
      continue;
    }
    seen.insert(key);
    places.push_back(*place);
  }
  return places;
}

QJsonArray placesJson(const std::vector<Place>& places) {
  QJsonArray out;
  for (const Place& place : places) {
    out.append(place.at);
  }
  return out;
}

// --- The panel's values as build_frame_plate's fields, and back

QJsonObject plateFields(const CommandState& state) {
  const QString type = typeOf(state);
  QJsonObject fields{{QStringLiteral("kind"), type}, {kThickness, state.expression(kThickness)}};
  const auto value = [&](const QString& key) { fields.insert(key, state.expression(key)); };
  const auto unlessZero = [&](const QString& key) {
    if (cmd::nonZero(state, key)) {
      value(key);
    }
  };
  if (type == kGusset) {
    value(kLeg1);
    unlessZero(kLeg2);
    fields.insert(kShape, state.choice(kShape));
    if (state.choice(kShape) == QStringLiteral("clipped")) {
      unlessZero(kNose);
    }
    unlessZero(kCornerCut);
    fields.insert(kPosition, state.choice(kPosition));
    unlessZero(kOffset);
    if (state.checked(kTwo)) {
      value(kSpacing);
    }
    return fields;
  }
  if (byOverhang(state)) {
    QJsonArray overhang;
    if (state.checked(kOverhangEach)) {
      for (const QString& key : kOverhangs) {
        overhang.append(state.expression(key));
      }
    } else {
      overhang.append(state.expression(kOverhang));
    }
    fields.insert(kOverhang, overhang);
  } else {
    unlessZero(kWidth);
    unlessZero(kDepth);
  }
  if (type == kSplice && state.checked(kBothSides)) {
    fields.insert(kBothSides, true);
  }
  if (state.choice(kCorner) != kSharp) {
    fields.insert(kCorner, state.choice(kCorner));
    value(kCornerSize);
  }
  if (type == kBase) {
    fields.insert(kDirection, state.choice(kDirection));
    fields.insert(kLevel, state.choice(kLevel));
    if (state.choice(kLevel) == kLevelPlane && !state.items(kPlane).isEmpty()) {
      const SelectionItem& plane = state.items(kPlane).first();
      fields.insert(kPlane, plane.reference());
      if (!plane.occurrence.isEmpty()) {
        fields.insert(QStringLiteral("plane_at"), plane.occurrence);
      }
    }
  }
  if (!hasHoles(state)) {
    return fields;
  }
  fields.insert(kHoles, state.choice(kHoles).toInt());
  if (typedDiameter(state)) {
    value(kDiameter);
  } else {
    fields.insert(kBolt, state.choice(kBolt));
    fields.insert(kFit, state.choice(kFit));
  }
  unlessZero(kEdge);
  if (state.checked(kSlots)) {
    value(kSlotLength);
    fields.insert(kSlotDirection, state.choice(kSlotDirection));
  }
  if (bolting(state) && state.checked(kThrough)) {
    fields.insert(kThrough, true);
  }
  if (boltsOn(state)) {
    QJsonObject bolts{{kScrew, state.choice(kScrew)}, {kWasher, state.checked(kWasher)}, {kNut, state.checked(kNut)}};
    if (cmd::nonZero(state, kLength)) {
      bolts.insert(kLength, state.value(kLength));
    }
    fields.insert(kBolts, bolts);
    build::nameByRegion(fields);
  }
  return fields;
}

// A length of a plate's record: its expression, or a number of millimetres.
QString lengthText(const QJsonValue& value) {
  return value.isDouble() ? QStringLiteral("%1 mm").arg(cmd::number(value.toDouble())) : value.toString();
}

// The panel's values from a plate of the design (an entry of
// build_frame_plates).
void loadPlate(const QJsonObject& plate, CommandState& state, const CommandContext& model) {
  const QJsonObject fields = plate.value(QStringLiteral("fields")).toObject();
  const QJsonObject given = plate.value(QStringLiteral("given")).toObject();
  const QString zero = QStringLiteral("0 mm");
  const auto text = [&](const QString& key, const QString& without) {
    const QString own = lengthText(fields.value(key));
    state.setText(key, own.isEmpty() ? without : own);
  };
  state.setChoice(kType, str(plate, "kind"));
  text(kThickness, state.text(kThickness));
  text(kWidth, zero);
  text(kDepth, zero);
  const QJsonArray overhang = fields.value(kOverhang).toArray();
  state.setChoice(kSizing, overhang.isEmpty() ? kSize : kOverhang);
  state.setChecked(kOverhangEach, overhang.size() == 4);
  if (overhang.size() == 4) {
    for (qsizetype i = 0; i < 4; ++i) {
      state.setText(kOverhangs.at(i), overhang.at(i).toString());
    }
  } else if (!overhang.isEmpty()) {
    state.setText(kOverhang, overhang.first().toString());
  }
  state.setChecked(kBothSides, fields.value(kBothSides).toBool());
  state.setChoice(kCorner, str(fields, "corner"));
  text(kCornerSize, state.text(kCornerSize));
  state.setChoice(kDirection, str(fields, "direction"));
  state.setChoice(kLevel, str(fields, "level"));
  Selection planes;
  if (const QJsonValue plane = fields.value(kPlane); !plane.isNull() && !plane.isUndefined()) {
    SelectionItem item = cmd::itemOf(plane, model);
    item.occurrence = fields.value(QStringLiteral("plane_at")).toString();
    planes.append(item);
  }
  state.setItems(kPlane, planes);
  state.setChoice(kHoles, QString::number(fields.value(kHoles).toInt()));
  const QString bolt = str(fields, "bolt");
  if (fields.value(kHoles).toInt() > 0) {
    state.setChoice(kBolt, bolt.isEmpty() ? kCustom : bolt);
    text(kDiameter, state.text(kDiameter));
    text(kEdge, zero);
  }
  if (const QString fit = str(given, "fit"); !fit.isEmpty()) {
    state.setChoice(kFit, fit);
  }
  const bool slotted = !lengthText(fields.value(kSlotLength)).isEmpty();
  state.setChecked(kSlots, slotted);
  if (slotted) {
    text(kSlotLength, zero);
    state.setChoice(kSlotDirection, str(fields, "slot_direction"));
  }
  state.setChecked(kThrough, fields.value(kThrough).toBool());
  const QJsonObject bolts = given.value(kBolts).toObject();
  state.setChecked(kBolts, !bolts.isEmpty());
  if (!bolts.isEmpty()) {
    const QString screw = str(bolts, "screw");
    state.setChoice(kScrew, screw.isEmpty() ? QStringLiteral("iso4762") : screw);
    state.setChecked(kWasher, bolts.value(kWasher).toBool());
    state.setChecked(kNut, bolts.value(kNut).toBool());
    state.setText(kLength, lengthText(QJsonValue(bolts.value(kLength).toDouble())));
  }
  text(kLeg1, state.text(kLeg1));
  text(kLeg2, zero);
  state.setChoice(kShape, str(fields, "shape"));
  text(kNose, zero);
  text(kCornerCut, zero);
  state.setChoice(kPosition, str(fields, "position"));
  // Two gussets: the middle between them, and how far apart they are.
  const QString spacing = lengthText(given.value(kSpacing));
  state.setChecked(kTwo, !spacing.isEmpty());
  if (!spacing.isEmpty()) {
    state.setText(kSpacing, spacing);
    const QString offset = lengthText(given.value(kOffset));
    state.setText(kOffset, offset.isEmpty() ? zero : offset);
  } else {
    text(kOffset, zero);
  }
}

QJsonArray platesOf(const CommandContext& model) {
  try {
    return model.queryObject({{QStringLiteral("query"), QStringLiteral("build_frame_plates")}})
        .value(QStringLiteral("plates"))
        .toArray();
  } catch (const std::exception&) {
    return {};
  }
}

QJsonObject plateNamed(const QString& component, const CommandContext& model) {
  for (const QJsonValue& value : platesOf(model)) {
    if (str(value.toObject(), "component") == component) {
      return value.toObject();
    }
  }
  return {};
}

// The plate a pick stands for: the plate itself, or the one its place has.
QJsonObject plateAt(const SelectionItem& item, const CommandState& state, const CommandContext& model) {
  if (const QJsonObject own = plateOfItem(item, model); !own.isEmpty()) {
    return plateNamed(str(own, "lead"), model);
  }
  const std::optional<Place> place = placeOf(item, state, model);
  if (!place) {
    return {};
  }
  QJsonObject input = plateFields(state);
  input.insert(QStringLiteral("at"), QJsonArray{place->at});
  try {
    const QJsonObject answer = model.queryObject(
        {{QStringLiteral("query"), QStringLiteral("build_frame_plates")}, {QStringLiteral("input"), input}});
    const QJsonArray existing = answer.value(QStringLiteral("preview"))
                                    .toArray()
                                    .first()
                                    .toObject()
                                    .value(QStringLiteral("existing"))
                                    .toArray();
    return existing.isEmpty() ? QJsonObject() : plateNamed(existing.first().toString(), model);
  } catch (const std::exception&) {
    return {};
  }
}

// --- The preview

// Which way a loop of points runs about a direction.
double turnOf(const std::vector<gp_Pnt>& points, const gp_Vec& about) {
  gp_Vec sum(0.0, 0.0, 0.0);
  for (std::size_t i = 1; i + 1 < points.size(); ++i) {
    sum += gp_Vec(points[0], points[i]).Crossed(gp_Vec(points[0], points[i + 1]));
  }
  return sum.Dot(about);
}

std::vector<gp_Pnt> pointsOf(const QJsonValue& loop) {
  std::vector<gp_Pnt> points;
  for (const QJsonValue& value : loop.toArray()) {
    if (const std::optional<gp_Pnt> point = pointFrom(value)) {
      points.push_back(*point);
    }
  }
  return points;
}

std::optional<TopoDS_Wire> wireOf(const std::vector<gp_Pnt>& points) {
  if (points.size() < 3) {
    return std::nullopt;
  }
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Pnt& point : points) {
    polygon.Add(point);
  }
  polygon.Close();
  if (!polygon.IsDone()) {
    return std::nullopt;
  }
  return polygon.Wire();
}

// A plate of the preview as a solid: its outline with its holes swept along
// its thickness; empty when OCCT cannot make it.
TopoDS_Shape plateShape(const QJsonObject& plate) {
  const std::optional<gp_Pnt> along = pointFrom(plate.value(QStringLiteral("along")));
  const std::vector<gp_Pnt> outline = pointsOf(plate.value(QStringLiteral("outline")));
  if (!along || outline.size() < 3) {
    return TopoDS_Shape();
  }
  const gp_Vec across(along->X(), along->Y(), along->Z());
  try {
    const std::optional<TopoDS_Wire> edge = wireOf(outline);
    if (!edge) {
      return TopoDS_Shape();
    }
    BRepBuilderAPI_MakeFace face(*edge, true);
    if (!face.IsDone()) {
      return TopoDS_Shape();
    }
    const double turn = turnOf(outline, across);
    for (const QJsonValue& value : plate.value(QStringLiteral("holes")).toArray()) {
      std::vector<gp_Pnt> hole = pointsOf(value);
      // A hole's wire runs the other way round than the outline.
      if (turnOf(hole, across) * turn > 0.0) {
        hole = std::vector<gp_Pnt>(hole.rbegin(), hole.rend());
      }
      if (const std::optional<TopoDS_Wire> wire = wireOf(hole)) {
        face.Add(*wire);
      }
    }
    return BRepPrimAPI_MakePrism(face.Face(), across).Shape();
  } catch (...) {
    return TopoDS_Shape(); // OCCT's Standard_Failure: no preview of it
  }
}

// The A and B labels of every member's ends, those of the places marked.
QJsonArray endMarkers(const std::vector<Place>& places, const CommandContext& model) {
  QJsonArray ends;
  try {
    ends = model
               .queryObject({{QStringLiteral("query"), QStringLiteral("build_end_meets")},
                             {QStringLiteral("meets"), false}})
               .value(QStringLiteral("ends"))
               .toArray();
  } catch (const std::exception&) {
    return {};
  }
  QJsonArray markers;
  for (const QJsonValue& value : ends) {
    const QJsonObject end = value.toObject();
    const std::optional<gp_Pnt> point = pointFrom(end.value(QStringLiteral("point")));
    if (!point) {
      continue;
    }
    const QString label = str(end, "end").toUpper();
    bool picked = false;
    for (const Place& place : places) {
      picked = picked || (place.component == str(end, "component") && str(place.at, "end") == str(end, "end"));
    }
    markers.append(QJsonObject{{QStringLiteral("label"), picked ? QStringLiteral("> %1").arg(label) : label},
                               {QStringLiteral("point"), build::pointJson(*point)}});
  }
  return markers;
}

std::vector<PreviewMarker> markersOfReport(const QJsonObject& report) {
  std::vector<PreviewMarker> markers;
  for (const QJsonValue& value : report.value(QStringLiteral("markers")).toArray()) {
    const QJsonObject marker = value.toObject();
    if (const std::optional<gp_Pnt> point = pointFrom(marker.value(QStringLiteral("point")))) {
      markers.push_back({str(marker, "label"), *point});
    }
  }
  return markers;
}

// A length for the panel's texts, to a hundredth of a millimetre.
QString mmText(double value) { return cmd::number(std::round(value * 100.0) / 100.0); }

QJsonObject warningNotice(const QString& message, const QJsonArray& places) {
  return {{QStringLiteral("level"), QStringLiteral("warning")},
          {QStringLiteral("message"), message},
          {QStringLiteral("places"), places}};
}

// A place's warnings as the panel's: a hole's with the points where it is,
// painted while the pointer is over them; each text once.
void addWarnings(const QJsonObject& shown, Inspection& result, QStringList& logged) {
  QStringList order;
  QHash<QString, QJsonArray> places;
  const auto say = [&](const QString& text) {
    if (!order.contains(text)) {
      order << text;
    }
  };
  for (const QJsonValue& value : shown.value(QStringLiteral("hole_problems")).toArray()) {
    const QJsonObject problem = value.toObject();
    const QString text = str(problem, "text");
    say(text);
    places[text].append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")},
                                    {QStringLiteral("at"), problem.value(QStringLiteral("at"))}});
  }
  for (const QJsonValue& value : shown.value(QStringLiteral("warnings")).toArray()) {
    say(value.toString());
  }
  for (const QString& text : order) {
    result.notices.append(warningNotice(mitcad::modelMessage(text), places.value(text)));
    logged << text;
  }
}

QString placesHint(const CommandState& state) {
  const QString type = typeOf(state);
  if (type == kEnd) {
    return QObject::tr("Click near the ends that stand against another member; several at once");
  }
  if (type == kSplice) {
    return QObject::tr("Click near the joint of two members in line, on the side the plate goes on");
  }
  if (type == kGusset) {
    return QObject::tr("Click a member near the corner the gusset goes in; several at once");
  }
  return QObject::tr("Click near the ends the base plates go on; several at once");
}

Inspection inspectPlates(const CommandState& state, const CommandContext& model) {
  Inspection result;
  const std::vector<Place> places = placesOf(state, model);
  const QJsonArray markers = endMarkers(places, model);
  result.report = {{QStringLiteral("markers"), markers}};
  if (places.empty()) {
    result.viewHint = placesHint(state);
    result.error = state.items(kPlaces).isEmpty()
                       ? QObject::tr("Pick where the plates go.")
                       : QObject::tr("Pick profiles or tubes of the Build tab.");
    result.asks = state.items(kPlaces).isEmpty();
    result.log = QStringLiteral("%1: waiting for places; %2 end labels").arg(typeOf(state)).arg(markers.size());
    return result;
  }
  if (typeOf(state) == kBase && state.choice(kLevel) == kLevelPlane && state.items(kPlane).isEmpty()) {
    result.viewHint = QObject::tr("Click the plane or the flat face the plates are parallel to");
    result.error = QObject::tr("Pick the plane the plates are parallel to.");
    result.asks = true;
    result.log = QStringLiteral("base: waiting for the plane");
    return result;
  }
  QJsonObject input = plateFields(state);
  input.insert(QStringLiteral("at"), placesJson(places));
  QJsonObject answer;
  try {
    answer = model.queryObject(
        {{QStringLiteral("query"), QStringLiteral("build_frame_plates")}, {QStringLiteral("input"), input}});
  } catch (const std::exception& error) {
    result.error = errorText(error);
    result.log = QStringLiteral("not previewed: %1").arg(logname::text(modelText(error)));
    return result;
  }
  QStringList lines;
  QStringList logged;
  QStringList warned;
  TopoDS_Compound plates;
  BRep_Builder builder;
  builder.MakeCompound(plates);
  bool any = false;
  for (const QJsonValue& value : answer.value(QStringLiteral("preview")).toArray()) {
    const QJsonObject shown = value.toObject();
    const QJsonArray made = shown.value(QStringLiteral("plates")).toArray();
    for (const QJsonValue& one : made) {
      const TopoDS_Shape shape = plateShape(one.toObject());
      if (!shape.IsNull()) {
        builder.Add(plates, shape);
        any = true;
      }
    }
    const QJsonObject first = made.first().toObject();
    const QJsonArray size = first.value(QStringLiteral("size")).toArray();
    const QString measures = keptOnOneLine(QStringLiteral("%1 × %2 × %3 mm")
                                               .arg(mmText(size.at(0).toDouble()), mmText(size.at(1).toDouble()),
                                                    mmText(first.value(QStringLiteral("thickness")).toDouble())));
    const QString member = cmd::componentName(str(shown, "component"), model).toHtmlEscaped();
    const QString otherUid = str(shown, "other");
    QString line = otherUid.isEmpty() ? QObject::tr("%1, end %2: %3").arg(member, str(shown, "end").toUpper(), measures)
                                      : QObject::tr("%1 and %2: %3")
                                            .arg(member, cmd::componentName(otherUid, model).toHtmlEscaped(), measures);
    if (made.size() > 1) {
      line += QObject::tr(", two plates");
    }
    const QJsonObject bolts = shown.value(kBolts).toObject();
    if (!bolts.isEmpty()) {
      line += QObject::tr(", bolts %1")
                  .arg(keptOnOneLine(QStringLiteral("%1 × %2 mm")
                                         .arg(str(bolts, "size"), mmText(bolts.value(kLength).toDouble()))));
    }
    const bool changes = !shown.value(QStringLiteral("existing")).toArray().isEmpty();
    if (changes) {
      line += QObject::tr(" (changes its plate)");
    }
    lines << line;
    logged << QStringLiteral("%1 %2%3 %4x%5x%6 x%7%8%9")
                  .arg(str(shown, "component"), str(shown, "end"),
                       otherUid.isEmpty() ? QString() : QStringLiteral(" with ") + otherUid,
                       mmText(size.at(0).toDouble()), mmText(size.at(1).toDouble()),
                       mmText(first.value(QStringLiteral("thickness")).toDouble()))
                  .arg(made.size())
                  .arg(bolts.isEmpty() ? QString()
                                       : QStringLiteral(" bolts %1x%2").arg(str(bolts, "size"),
                                                                            mmText(bolts.value(kLength).toDouble())),
                       changes ? QStringLiteral(" (changed)") : QString());
    addWarnings(shown, result, warned);
  }
  if (any) {
    result.shape = plates;
  }
  // Refusals in words, the member each is about painted.
  QStringList refused;
  for (const QJsonValue& value : answer.value(QStringLiteral("problems")).toArray()) {
    const QJsonObject problem = value.toObject();
    const QString text = mitcad::modelMessage(str(problem, "text"));
    if (!refused.contains(text)) {
      refused << text;
    }
    const QString component = str(problem, "component");
    for (const Place& place : places) {
      if (!component.isEmpty() && place.component == component) {
        result.highlights.append(place.item);
      }
    }
  }
  if (!refused.isEmpty()) {
    result.error = refused.join(QStringLiteral(" "));
  }
  result.text = lines.join(QStringLiteral("<br>"));
  result.log = QStringLiteral("%1: %2 place(s): %3; %4 problem(s)%5; %6 warning(s)%7")
                   .arg(typeOf(state))
                   .arg(places.size())
                   .arg(logged.join(QStringLiteral(", ")))
                   .arg(refused.size())
                   .arg(refused.isEmpty() ? QString()
                                          : QStringLiteral(": ") + logname::text(refused.join(QStringLiteral(" "))))
                   .arg(warned.size())
                   .arg(warned.isEmpty() ? QString()
                                         : QStringLiteral(": ") + logname::text(warned.join(QStringLiteral("; "))));
  return result;
}

// The first placed body of a component, as a pick.
SelectionItem bodyOf(const QString& component, const CommandContext& model) {
  for (const QJsonValue& value : model.queryArray(QStringLiteral("instances"))) {
    const QJsonObject body = value.toObject();
    if (str(body, "component") == component) {
      SelectionItem item;
      item.kind = SelectKind::Body;
      item.owner = str(body, "body");
      QStringList path;
      for (const QJsonValue& uid : body.value(QStringLiteral("path")).toArray()) {
        path << uid.toString();
      }
      item.occurrence = path.join(QLatin1Char('/'));
      return item;
    }
  }
  return {};
}

// The cut list's plates and members, for the log (UI tests).
QString listsText(const CommandContext& model) {
  QJsonObject list;
  try {
    list = model.queryObject({{QStringLiteral("query"), QStringLiteral("build_cut_list")}});
  } catch (const std::exception&) {
    return QString();
  }
  QStringList plates;
  for (const QJsonValue& value : list.value(QStringLiteral("plates")).toArray()) {
    const QJsonObject plate = value.toObject();
    const QString holes = str(plate, "holes");
    plates << QStringLiteral("%1 x %2%3")
                  .arg(plate.value(QStringLiteral("quantity")).toInt())
                  .arg(str(plate, "designation"), holes.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(holes));
  }
  return plates.isEmpty() ? QStringLiteral("none") : plates.join(QStringLiteral(", "));
}

QVector<InputDef> plateInputs() {
  const auto base = typeIn({kBase});
  const auto splice = typeIn({kSplice});
  const auto gusset = typeIn({kGusset});
  const auto eachSide = [](const CommandState& s) { return byOverhang(s) && s.checked(kOverhangEach); };
  const auto sized = [](const CommandState& s) {
    return typeOf(s) == kSplice || (acrossEnd(s) && s.choice(kSizing) == kSize);
  };
  const auto length = [](const QString& id, const QString& label, const QString& start) {
    return valueInput(id, label, ValueKind::Length, start);
  };
  QVector<InputDef> inputs = {
      choiceInput(kType, QObject::tr("Type"), kTypes, kBase)
          .withTooltip(QObject::tr("On a free end, against another member, over a joint in line, or in a corner")),
      selectionInput(kPlaces, QObject::tr("Ends"), SelectKind::Face | SelectKind::Body, 0, 256)
          .withConvertNow(placeItem)
          .withLabel([](const CommandState& s) {
            return typeOf(s) == kGusset   ? QObject::tr("Corners")
                   : typeOf(s) == kSplice ? QObject::tr("Joints")
                                          : QObject::tr("Ends");
          })
          .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            // Its place's plate, or the plate itself, on its own: its values.
            const bool alone = state.items(kPlaces).size() == 1;
            const QJsonObject plate = alone ? plateAt(item, state, model) : QJsonObject();
            if (!plate.isEmpty()) {
              loadPlate(plate, state, model);
              qInfo().noquote() << QStringLiteral("Frame Plate: the values of %1 (%2) shown")
                                       .arg(str(plate, "component"), str(plate, "kind"));
            }
          })
          .withTooltip(QObject::tr("Click a member near its end or corner; a plate, or its place, to change it")),
      length(kThickness, QObject::tr("Thickness"), QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The plate's thickness")),
      choiceInput(kSizing, QObject::tr("Size By"), kSizings, kOverhang)
          .withVisible(acrossEnd)
          .withTooltip(QObject::tr("How far the plate reaches past the member, or its own size")),
      length(kOverhang, QObject::tr("Overhang"), QStringLiteral("40 mm"))
          .withVisible([eachSide](const CommandState& s) { return byOverhang(s) && !eachSide(s); })
          .withTooltip(QObject::tr("How far the plate reaches past the member on every side")),
      checkInput(kOverhangEach, QObject::tr("Each Side on Its Own"))
          .withVisible(byOverhang)
          .withTooltip(QObject::tr("An overhang for each side: a plate taller to one side or to both")),
      length(kOverhangs.at(0), QObject::tr("Overhang -X"), QStringLiteral("40 mm"))
          .withVisible(eachSide)
          .withTooltip(QObject::tr("Past the member on its -X side; the view shows which side it is")),
      length(kOverhangs.at(1), QObject::tr("Overhang +X"), QStringLiteral("40 mm"))
          .withVisible(eachSide)
          .withTooltip(QObject::tr("Past the member on its +X side; the view shows which side it is")),
      length(kOverhangs.at(2), QObject::tr("Overhang -Y"), QStringLiteral("40 mm"))
          .withVisible(eachSide)
          .withTooltip(QObject::tr("Past the member on its -Y side; the view shows which side it is")),
      length(kOverhangs.at(3), QObject::tr("Overhang +Y"), QStringLiteral("40 mm"))
          .withVisible(eachSide)
          .withTooltip(QObject::tr("Past the member on its +Y side; the view shows which side it is")),
      length(kWidth, QObject::tr("Width"), QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withVisible(sized)
          .withTooltip(QObject::tr("Across the member; 0: as wide as the member")),
      length(kDepth, QObject::tr("Depth"), QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withVisible(sized)
          .withTooltip(QObject::tr("The other way; 0: as deep as the member, a splice plate twice its width")),
      checkInput(kBothSides, QObject::tr("Both Sides"))
          .withVisible(splice)
          .withTooltip(QObject::tr("A plate on the opposite side too, the bolts through everything between")),
      choiceInput(kCorner, QObject::tr("Corner"), kCorners, kSharp)
          .withVisible(rectangular)
          .withTooltip(QObject::tr("The plate's four corners")),
      length(kCornerSize, QObject::tr("Corner Size"), QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withVisible([](const CommandState& s) { return rectangular(s) && s.choice(kCorner) != kSharp; })
          .withTooltip(QObject::tr("The corners' chamfer or radius")),
      choiceInput(kDirection, QObject::tr("Direction"), kDirections, QStringLiteral("outward"))
          .withVisible(base)
          .withTooltip(QObject::tr("Outward: the plate past the end; Inward: the member cut back for it")),
      choiceInput(kLevel, QObject::tr("Level"), kLevels, QStringLiteral("none"))
          .withVisible(base)
          .withTooltip(QObject::tr("The plate level though the member leans; the member's end is cut to it")),
      selectionInput(kPlane, QObject::tr("Plane"), SelectKind::Face | SelectKind::Plane, 0, 1)
          .withVisible([](const CommandState& s) { return typeOf(s) == kBase && s.choice(kLevel) == kLevelPlane; })
          .withPicksWhileEmpty()
          .withTooltip(QObject::tr("A plane or a flat face the plate is parallel to")),
      length(kLeg1, QObject::tr("Leg 1"), QStringLiteral("80 mm"))
          .withStepMinimum(0.0, true)
          .withVisible(gusset)
          .withTooltip(QObject::tr("Along the member picked, from the corner")),
      length(kLeg2, QObject::tr("Leg 2"), QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withVisible(gusset)
          .withTooltip(QObject::tr("Along the member it meets; 0: as Leg 1")),
      choiceInput(kShape, QObject::tr("Shape"), kShapes, QStringLiteral("triangle"))
          .withVisible(gusset)
          .withTooltip(QObject::tr("A triangle, or one with its tips cut off square to the members")),
      length(kNose, QObject::tr("Tip Height"), QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withVisible([](const CommandState& s) {
            return typeOf(s) == kGusset && s.choice(kShape) == QStringLiteral("clipped");
          })
          .withTooltip(QObject::tr("How high the tips are where they are cut off; 0: the thickness")),
      length(kCornerCut, QObject::tr("Inner Corner Cut"), QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withVisible(gusset)
          .withTooltip(QObject::tr("The inner corner cut off, room for the members' own weld; 0: none")),
      choiceInput(kPosition, QObject::tr("Position"), kPositions, QStringLiteral("middle"))
          .withVisible(gusset)
          .withTooltip(QObject::tr("Where the gusset stands across the members")),
      length(kOffset, QObject::tr("Offset"), QStringLiteral("0 mm"))
          .withVisible(gusset)
          .withTooltip(QObject::tr("Across the members from that position")),
      checkInput(kTwo, QObject::tr("Two Gussets"))
          .withVisible(gusset)
          .withTooltip(QObject::tr("Two gussets with room between them")),
      length(kSpacing, QObject::tr("Spacing"), QStringLiteral("20 mm"))
          .withStepMinimum(0.0, true)
          .withVisible([](const CommandState& s) { return typeOf(s) == kGusset && s.checked(kTwo); })
          .withTooltip(QObject::tr("From the middle of one gusset to the middle of the other")),
  };
  inputs += QVector<InputDef>{
      choiceInput(kHoles, QObject::tr("Holes"), kHoleCounts, QStringLiteral("4"))
          .withVisible(rectangular)
          .withTooltip(QObject::tr("In even rows along two sides")),
      choiceInput(kBolt, QObject::tr("Bolt Size"), kBoltSizes, QStringLiteral("M12"))
          .withVisible(hasHoles)
          .withTooltip(QObject::tr("The holes are the bolt's clearance holes; Custom: a diameter of your own")),
      choiceInput(kFit, QObject::tr("Fit"), kFits, QStringLiteral("normal"))
          .withVisible([](const CommandState& s) { return hasHoles(s) && !typedDiameter(s); })
          .withTooltip(QObject::tr("The clearance holes' fit")),
      length(kDiameter, QObject::tr("Diameter"), QStringLiteral("13.5 mm"))
          .withStepMinimum(0.0, true)
          .withVisible([](const CommandState& s) { return hasHoles(s) && typedDiameter(s); })
          .withTooltip(QObject::tr("The holes' diameter")),
      length(kEdge, QObject::tr("Edge Distance"), QStringLiteral("20 mm"))
          .withStepMinimum(0.0)
          .withVisible(hasHoles)
          .withTooltip(QObject::tr("From the plate's edges to the middles of the holes; 0: twice the diameter")),
      checkInput(kSlots, QObject::tr("Slots"))
          .withVisible(hasHoles)
          .withTooltip(QObject::tr("Slots instead of round holes, room to line the plate up")),
      length(kSlotLength, QObject::tr("Slot Length"), QStringLiteral("30 mm"))
          .withStepMinimum(0.0, true)
          .withVisible([](const CommandState& s) { return hasHoles(s) && s.checked(kSlots); })
          .withTooltip(QObject::tr("From end to end")),
      choiceInput(kSlotDirection, QObject::tr("Slot Direction"), kSlotDirections, QStringLiteral("x"))
          .withVisible([](const CommandState& s) { return hasHoles(s) && s.checked(kSlots); })
          .withTooltip(QObject::tr("The way the slots run")),
      checkInput(kThrough, QObject::tr("Through the Member"))
          .withVisible([](const CommandState& s) {
            return bolting(s) && !(typeOf(s) == kSplice && s.checked(kBothSides));
          })
          .withTooltip(QObject::tr("The holes through the whole member, not only through its first wall")),
      checkInput(kBolts, QObject::tr("Bolts"))
          .withVisible(boltsOffered)
          .withTooltip(QObject::tr("Library bolts in the holes, long enough for what they hold together")),
      choiceInput(kScrew, QObject::tr("Bolt"), kScrews, QStringLiteral("iso4017"))
          .withVisible(boltsOn)
          .withTooltip(QObject::tr("The bolt's kind")),
      checkInput(kWasher, QObject::tr("Washer"), true)
          .withVisible(boltsOn)
          .withTooltip(QObject::tr("A washer under each head and each nut")),
      checkInput(kNut, QObject::tr("Nut"), true)
          .withVisible(boltsOn)
          .withTooltip(QObject::tr("A nut on each bolt")),
      length(kLength, QObject::tr("Bolt Length"), QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withVisible(boltsOn)
          .withTooltip(QObject::tr("0: the next standard length up from what the bolt needs")),
  };
  return inputs;
}

} // namespace

CommandDef buildFramePlateCommand(DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.frame_plate");
  def.name = QObject::tr("Frame Plate");
  def.icon = QStringLiteral("build-frame-plate");
  def.tooltip = QObject::tr("Base plates, end plates, splice plates and gussets on the members of a frame");
  def.keywords = {QStringLiteral("plate"),   QStringLiteral("base plate"), QStringLiteral("end plate"),
                  QStringLiteral("splice"),  QStringLiteral("gusset"),     QStringLiteral("foot"),
                  QStringLiteral("bracing"), QStringLiteral("weldment"),   QStringLiteral("steel"),
                  QStringLiteral("frame"),   QStringLiteral("build")};
  def.inputs = plateInputs();
  def.enabled = [&context] { return build::hasBuildParts(context); };
  // The panel stays for the next places, its values as they are; one opened
  // to edit a plate closes with its OK.
  const auto edits = std::make_shared<bool>(false);
  def.repeats = true;
  def.repeatsNow = [edits] { return !*edits; };
  def.ended = [edits](bool) { *edits = false; };
  // A plate's feature opened from the timeline: the panel with its values,
  // the timeline where it is.
  def.editsMade = [](const QJsonObject& feature) { return str(feature, "type") == QStringLiteral("frame_plate"); };
  def.editInPlace = true;
  def.loadForHover = false;
  def.load = [edits](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    *edits = true;
    for (const QJsonValue& value : platesOf(model)) {
      const QJsonObject plate = value.toObject();
      if (str(plate, "feature") != str(feature, "uid")) {
        continue;
      }
      // Of two plates that go together, the first holds the values.
      const QJsonObject lead = plateNamed(str(plate, "lead"), model);
      loadPlate(lead.isEmpty() ? plate : lead, state, model);
      if (const SelectionItem body = bodyOf(str(plate, "component"), model); !body.owner.isEmpty()) {
        state.setItems(kPlaces, Selection{body});
      }
      return;
    }
  };
  def.previewMarkers = markersOfReport;
  def.inspect = inspectPlates;
  def.apply = [&host](CommandState& state, const CommandContext& model) {
    const std::vector<Place> places = placesOf(state, model);
    if (places.empty()) {
      host.showStatus(QObject::tr("Pick where the plates go."), NoticeLevel::Error);
      return false;
    }
    QJsonObject command = plateFields(state);
    command.insert(QStringLiteral("cmd"), QStringLiteral("build_frame_plate"));
    command.insert(QStringLiteral("at"), placesJson(places));
    QJsonObject answer;
    if (!host.runModelCommand(command, &answer)) {
      return false; // the model's refusal is shown; the panel stays
    }
    QStringList made;
    for (const QJsonValue& value : answer.value(QStringLiteral("plates")).toArray()) {
      const QJsonObject plate = value.toObject();
      made << QStringLiteral("%1 %2 on %3%4")
                  .arg(str(plate, "component"), str(plate, "designation"), str(plate, "member"),
                       plate.value(QStringLiteral("new")).toBool() ? QString() : QStringLiteral(" (changed)"));
    }
    qInfo().noquote() << QStringLiteral("Frame Plate: %1 plate(s) %2: %3; %4 bolt part(s)")
                             .arg(made.size())
                             .arg(typeOf(state), made.join(QStringLiteral(", ")))
                             .arg(answer.value(kBolts).toArray().size());
    qInfo().noquote() << QStringLiteral("Frame Plate lists: %1").arg(listsText(model));
    QStringList notes;
    for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
      notes << mitcad::modelMessage(warning.toString());
    }
    if (!notes.isEmpty()) {
      host.showStatus(notes.join(QLatin1Char(' ')), NoticeLevel::Warning);
    }
    // The next places start afresh.
    state.setItems(kPlaces, Selection());
    return true;
  };
  return def;
}

} // namespace mitcad
