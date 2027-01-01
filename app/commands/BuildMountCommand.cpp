// SPDX-License-Identifier: MIT
// Mount Component (mitcad#4345; app/COMMANDS.md, "Mount Component";
// reference/linked-designs.md, "Mount Component"): any component of the design (a
// bracket, a motor, a plate, one inserted from the web) put on a flat face of
// any solid body (mitcad#6892, app/command-notes/mount-on-a-face.md) or a
// profile's side by its mount face and its mount holes. A component without its
// mount setup gets it from two picks first (its flat face and one or more
// of its holes: `build_mount_setup`); then a click on a profile's side
// places it (`build_mount`) at its offset from End A, End B or the middle,
// turned and flipped as chosen, the profile's holes drilled, tapped or
// left to slot nuts, rivet nuts set in a tube's wall (mitcad#4373: offered
// when no slot lies under the holes), and screws put in them when asked.
// The preview names
// each hole and its screw (`build_mount_preview`), marks the profile's End A
// and End B (mitcad#6293) and draws the component
// where it goes; Mount places it and closes the panel, Shift+click on the
// side mounts at once (mitcad#4533). In the edit of a mount, Shift+click on
// Mount leaves it as it is and mounts a copy on the next side clicked
// (mitcad#7314). A component brought in From Library…
// or From Web… stands at the view's middle, isolated while its face and
// holes are picked; a face picked picks its holes of the most common size,
// and a slot is one hole at its centre. A round Mount Face (mitcad#4605)
// mounts the component as a shaft into a hole of any body instead
// (`build_mount_shaft`): the profile's rows hide, and a click on a hole's
// round face or rim puts it in.
#include "BuildMountCommand.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <map>
#include <optional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QRegularExpression>
#include <QStringList>
#include <QtLogging>

#include <BRep_Builder.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../browser/DocumentHost.hpp"
#include "../build/BuildCatalog.hpp"
#include "../build/BuildModel.hpp"
#include "../framework/Json.hpp"
#include "../framework/KeyNames.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "../library/KeptThreads.hpp"
#include "../library/PlacedLooks.hpp"
#include "CommandSupport.hpp"
#include "PlaceInputs.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

const QString kComponent = QStringLiteral("component");
const QString kFace = QStringLiteral("mount_face");
const QString kHoles = QStringLiteral("mount_holes");
const QString kSide = QStringLiteral("side");
// On a flat face (mitcad#6892): the two straight edges the middle of the
// mount holes is measured from, its distances and its angle; whose the holes
// are, and which of several places over holes that are there already.
const QString kReference1 = QStringLiteral("reference1");
const QString kDistance1 = QStringLiteral("distance1");
const QString kReference2 = QStringLiteral("reference2");
const QString kDistance2 = QStringLiteral("distance2");
const QString kAngle = QStringLiteral("angle");
const QString kHolesIn = QStringLiteral("holes_in");
// The Position choice's row for no place over the holes that are there.
const QString kOffHoles = QStringLiteral("none");
const QString kOffHolesLabel = QStringLiteral("Off the Holes");
[[maybe_unused]] const char* const kOffHolesNoop = QT_TRANSLATE_NOOP("Choice", "Off the Holes");
const QString kMatch = QStringLiteral("match");
// Where it lies on the face (no input of its own; empty on a profile's
// side): `measured` (`edges`, `middle`, `circle`, `existing`), the edges'
// references `edge1` and `edge2`, the `existing` holes and the `matches`
// (each place over holes that are there: its `existing` and `angle`).
const QString kFacePlace = QStringLiteral("face_place");
// Whether Holes In is offered on what was clicked (no input of its own): a
// component placed more than once that is not linked.
const QString kHolesChoice = QStringLiteral("holes_choice");
// Place On's face, kept while a click on an edge takes its place in the
// row for a moment (no input of its own).
const QString kFaceItem = QStringLiteral("face_item");
const cmd::Choices kHolesIns = {{QStringLiteral("occurrence"), QStringLiteral("This Occurrence Only")},
                                {QStringLiteral("all"), QStringLiteral("All Occurrences")}};
[[maybe_unused]] const char* const kHolesInLabels[] = {QT_TRANSLATE_NOOP("Choice", "This Occurrence Only"),
                                                       QT_TRANSLATE_NOOP("Choice", "All Occurrences")};
const QString kFrom = QStringLiteral("from");
const QString kOffset = QStringLiteral("offset");
const QString kAcross = QStringLiteral("across");
const QString kRotate = QStringLiteral("rotate");
const QString kFlip = QStringLiteral("flip");
const QString kHole = QStringLiteral("hole");
const QString kDepth = QStringLiteral("depth");
const QString kDistance = QStringLiteral("distance");
const QString kScrews = QStringLiteral("screws");
const QString kScrew = QStringLiteral("screw");
// The screws' size (mitcad#4533): Auto, the one the component's hole is an
// ISO 273 clearance of, else a metric size.
const QString kSize = QStringLiteral("size");
const QString kSizeAuto = QStringLiteral("auto");
const QString kWasher = QStringLiteral("washer");
const QString kNut = QStringLiteral("nut");
const QString kLength = QStringLiteral("length");
// Whether the picked component has its mount setup (no input of its own):
// then its setup picks are hidden and the next click goes to the side.
const QString kHasSetup = QStringLiteral("component_has_setup");
// Where the component comes from (mitcad#4374).
const QString kSource = QStringLiteral("source");
const QString kSourceDesign = QStringLiteral("design");
const cmd::Choices kSources = {{QStringLiteral("design"), QStringLiteral("In the design")},
                               {QStringLiteral("library"), QStringLiteral("From Library…")},
                               {QStringLiteral("web"), QStringLiteral("From Web…")}};
// The Source as a row of icon buttons (mitcad#4533), the labels above
// their tooltips.
const QHash<QString, QString> kSourceIcons = {{QStringLiteral("design"), QStringLiteral("select")},
                                              {QStringLiteral("library"), QStringLiteral("insert-library")},
                                              {QStringLiteral("web"), QStringLiteral("globe")}};
// A screw from the component libraries (mitcad#4533): the Screw choice
// lists them after the ISO kinds, by their catalog keys; read when the
// panel starts (CommandDef::init, Catalog::refreshScrews).
build::Catalog& screwCatalog() {
  static build::Catalog catalog;
  return catalog;
}

// Whether a row's name is a size and a length (`M5x20`, `M5 x 20`).
bool sizeAndLength(const QString& row) {
  static const QRegularExpression pattern(QStringLiteral("^M\\d+(\\.\\d+)?\\s*[xX\\x{00D7}]\\s*\\d+(\\.\\d+)?$"));
  return pattern.match(row.trimmed()).hasMatch();
}

// Whether a designation names its rows by a size and a length
// (`{standard} {Size}x{Length}`): a library component listed without its
// rows (library_search) that has them.
bool sizeAndLengthDesignation(const QString& designation) {
  return designation.contains(QStringLiteral("{Size}"), Qt::CaseInsensitive) &&
         designation.contains(QStringLiteral("{Length}"), Qt::CaseInsensitive);
}

// Whether Mount can hold and size a library screw (mitcad#4533, as
// build_mount checks it): a `shaft` frame to hold it by, and rows of sizes
// and lengths, or one size and length the frame gives (a screw of one
// size). Vendors' raw solids without frames or rows are not offered.
bool mountableScrew(const build::Part& part) {
  bool shaft = false;
  bool fixed = false;
  for (const QJsonValue& value : part.mounts.toArray()) {
    const QJsonObject mount = value.toObject();
    if (mount.value(QStringLiteral("kind")).toString() == QStringLiteral("shaft")) {
      shaft = true;
      fixed = fixed || (mount.contains(QStringLiteral("diameter")) && mount.contains(QStringLiteral("height")));
    }
  }
  if (!shaft) {
    return false;
  }
  if (fixed || sizeAndLength(part.config) || sizeAndLengthDesignation(part.designation)) {
    return true;
  }
  for (const QJsonValue& row : part.table.value(QStringLiteral("rows")).toArray()) {
    if (sizeAndLength(row.toObject().value(QStringLiteral("name")).toString())) {
      return true;
    }
  }
  return false;
}

// The ISO kind (build_mount's `screw`) a library part is: the component
// library's own screw of that standard (Screw::component in MitCad's
// parts library, mitcad#4533), which the Screw choice lists by its
// standards; empty for any other part.
QString isoKindOf(const build::Part& part);

// The libraries' screws besides the ISO kinds (mitcad#4533): every
// component held by a `shaft` frame (Catalog::refreshScrews, once each,
// the mount sizing it) that no slot holds (slot nuts are Slot nut's), that
// is not a wood fastener and that Mount can hold and size
// (mountableScrew); the component library's ISO screws are the ISO kinds.
QVector<build::Part> libraryScrews() {
  QVector<build::Part> out;
  for (const build::Part& part : screwCatalog().parts(QStringLiteral("screw"))) {
    if (!isoKindOf(part).isEmpty()) {
      continue;
    }
    bool inSlot = false;
    for (const QJsonValue& frame : part.build.value(QStringLiteral("frames")).toArray()) {
      inSlot = inSlot || frame.toObject().value(QStringLiteral("kind")).toString() == QStringLiteral("slot");
    }
    if (!inSlot && !part.isWoodFastener() && mountableScrew(part)) {
      out.append(part);
    }
  }
  return out;
}
// Rivet nut holes (mitcad#4373): the kind, its head and material, and
// whether a slot lies under a hole of the picked side (then the kind is
// not offered: a rivet nut needs a wall).
const QString kRivetNut = QStringLiteral("rivet_nut");
const QString kRivetHead = QStringLiteral("rivet_head");
const QString kRivetMaterial = QStringLiteral("rivet_material");
const QString kSideHasSlot = QStringLiteral("side_has_slot");
// The mount the panel edits (mitcad#4533; no input of its own): the
// mounted component, the side frame its record keeps and the reference of
// the side it was loaded with (a side picked again finds its frame anew).
const QString kEdit = QStringLiteral("mount_edit");

bool editing(const CommandState& state) {
  return !state.object(kEdit).isEmpty();
}

// The components this panel mounted, one after the other with Shift + click
// on Mount (mitcad#7328; no input of its own): the next one joins their
// operation, so that the timeline shows them as one cell. A panel opened
// again, also one that edits a mount, begins an operation of its own.
const QString kSeries = QStringLiteral("mount_series");
const QString kMounted = QStringLiteral("mounted");

// An edit whose side is the one its record keeps (mitcad#4533): no side
// picked in the panel, the record's place on the profile and its side
// frame stand for it.
bool keptSide(const CommandState& state) {
  if (!editing(state) || !state.items(kSide).isEmpty()) {
    return false;
  }
  const QJsonObject edit = state.object(kEdit);
  return (edit.value(kSide).isString() || !state.object(kFacePlace).isEmpty()) &&
         edit.value(QStringLiteral("at")).isObject();
}

// A shaft into a hole (mitcad#4605; reference/linked-designs.md, "Mount Component: a shaft
// into a hole"): a round Mount Face mounts the component as a shaft into
// a hole of any body (build_mount_shaft). Its inputs: the hole, Depth from
// flush, the joint (Turns freely, or Rigid at an Angle), Flip and the
// Clearance the diameter check allows; the profile's rows are hidden.
const QString kShaftHole = QStringLiteral("shaft_hole");
const QString kShaftDepth = QStringLiteral("shaft_depth");
const QString kShaftJoint = QStringLiteral("shaft_joint");
const QString kShaftAngle = QStringLiteral("shaft_angle");
const QString kShaftFlip = QStringLiteral("shaft_flip");
const QString kClearance = QStringLiteral("clearance");
const cmd::Choices kShaftJoints = {{QStringLiteral("revolute"), QStringLiteral("Turns freely")},
                                   {QStringLiteral("rigid"), QStringLiteral("Rigid")}};
[[maybe_unused]] const char* const kShaftChoiceLabels[] = {QT_TRANSLATE_NOOP("Choice", "Turns freely"),
                                                           QT_TRANSLATE_NOOP("Choice", "Rigid")};

// A round face or a round edge: a hole's wall or its rim.
bool roundItem(const SelectionItem& item) {
  return (item.kind == SelectKind::Face && item.geometry == QStringLiteral("cylinder")) ||
         (item.kind == SelectKind::Edge && cmd::isCircular(item));
}

// Whether the panel mounts a shaft into a hole: a round Mount Face picked,
// or a shaft mount edited.
bool shaftMount(const CommandState& state) {
  if (editing(state)) {
    return str(state.object(kEdit), "kind") == QStringLiteral("shaft");
  }
  const Selection face = state.items(kFace);
  return !face.isEmpty() && face.first().kind == SelectKind::Face &&
         face.first().geometry == QStringLiteral("cylinder");
}

// The rows of a mount on a profile's side: hidden for a shaft.
bool profileMount(const CommandState& state) {
  return !shaftMount(state);
}

// The rows of the screws alone: hidden while Screws is off, so that none is
// chosen that the mount leaves out (mitcad#8193).
bool screwsShown(const CommandState& state) {
  return profileMount(state) && state.checked(kScrews);
}

// On a flat face that is no profile's side (mitcad#6892).
bool faceMount(const CommandState& state) {
  return profileMount(state) && !state.object(kFacePlace).isEmpty();
}

// The rows of a profile's side alone: hidden on a flat face.
bool sideMount(const CommandState& state) {
  return profileMount(state) && !faceMount(state);
}

// What the place on the face is measured from.
QString measuredFrom(const CommandState& state) {
  return str(state.object(kFacePlace), "measured");
}

bool onExistingHoles(const CommandState& state) {
  return faceMount(state) && measuredFrom(state) == QStringLiteral("existing");
}

// Whether the angle is typed: two holes that are there give it.
bool angleTyped(const CommandState& state) {
  return faceMount(state) &&
         (!onExistingHoles(state) || state.object(kFacePlace).value(QStringLiteral("existing")).toArray().size() < 2);
}

// A shaft mount edited whose hole is the one its record keeps: the request
// leaves it out, so that the record's (with its click) stays.
bool keptHole(const CommandState& state) {
  if (!editing(state)) {
    return false;
  }
  const Selection holes = state.items(kShaftHole);
  return holes.isEmpty() || holes.first().reference() == state.object(kEdit).value(QStringLiteral("hole_geometry"));
}

// Count and Spacing (mitcad#4606): the mounts in all along the same side,
// the first the component itself, each the Spacing further along from the
// one before (build_mount's `repeat`). An edit of a mount of a set that a
// pattern made (not repeated along its profile) hides them: no count or
// spacing to change (kEdit's `pattern_set`); the count it was loaded with
// is kEdit's `count`. A shaft mount (mitcad#4605) is not repeated: hidden.
const QString kCount = QStringLiteral("count");
const QString kSpacing = QStringLiteral("spacing");

bool repeatShown(const CommandState& state) {
  return profileMount(state) && !state.object(kEdit).value(QStringLiteral("pattern_set")).toBool();
}

int repeatCount(const CommandState& state) {
  const double count = state.value(kCount);
  if (!repeatShown(state) || !std::isfinite(count) || count < 1.5) {
    return 1;
  }
  return static_cast<int>(std::lround(std::min(count, 1000000.0)));
}

bool repeats(const CommandState& state) {
  return repeatCount(state) > 1;
}

// The bodies an occurrence places, its sub-occurrences' too, where they
// are now (mitcad#4533, item 29): the component's ghost when no pick of
// it carries its shape (a face of it clicked; the panel's inspection job
// has the picks' shapes only). Null when it places none.
// With `shown`, those the view shows alone.
TopoDS_Shape occurrenceBodies(const CommandContext& model, const QString& occurrence, bool shown = false) {
  QJsonArray placed;
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("instances")}};
  if (shown) {
    query.insert(QStringLiteral("shown"), true);
  }
  try {
    placed = model.query(query).toArray();
  } catch (const std::exception&) {
    return TopoDS_Shape();
  }
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  bool any = false;
  for (const QJsonValue& value : placed) {
    const QJsonObject instance = value.toObject();
    QStringList steps;
    for (const QJsonValue& step : instance.value(QStringLiteral("path")).toArray()) {
      steps << step.toString();
    }
    const QString path = steps.join(QLatin1Char('/'));
    if (path != occurrence && !path.startsWith(occurrence + QLatin1Char('/'))) {
      continue;
    }
    const auto shape = model.bodyShape(str(instance, "body"));
    if (!shape) {
      continue;
    }
    builder.Add(compound, shape->occt().Moved(
                              TopLoc_Location(trsfOf(instance.value(QStringLiteral("transform")).toArray()))));
    any = true;
  }
  return any ? TopoDS_Shape(compound) : TopoDS_Shape();
}

// The design's mounts (the build_mounts query), none when the model cannot
// say.
QJsonArray mountsOf(const CommandContext& model) {
  try {
    return model.queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("build_mounts")}})
        .value(QStringLiteral("mounts"))
        .toArray();
  } catch (const std::exception&) {
    return QJsonArray();
  }
}

// The first of the components the panel mounted (kSeries) that Mount
// Component still mounts; empty when the next mount is its operation's
// first (Undo took the others away).
QString seriesOf(const CommandState& state, const CommandContext& model) {
  const QJsonArray mounted = state.object(kSeries).value(kMounted).toArray();
  if (mounted.isEmpty()) {
    return QString();
  }
  const QJsonArray mounts = mountsOf(model);
  for (const QJsonValue& component : mounted) {
    if (std::any_of(mounts.begin(), mounts.end(), [&component](const QJsonValue& mount) {
          return mount.toObject().value(kComponent) == component;
        })) {
      return component.toString();
    }
  }
  return QString();
}

// Keeps a component the panel mounted, joined to the operation of `series`
// (seriesOf's; empty for the first), for the next one. A shaft mounted again
// in the panel is the same mount (mitcad#7457): kept once.
void noteMounted(CommandState& state, const QString& component, const QString& series) {
  QJsonArray mounted = state.object(kSeries).value(kMounted).toArray();
  if (component.isEmpty() || mounted.contains(component)) {
    return;
  }
  if (!series.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Mount Component: %1 joined to the mounts of %2").arg(component, series);
  }
  mounted.append(component);
  state.setObject(kSeries, QJsonObject{{kMounted, mounted}});
}

// The mount that made a feature (its joint, a point or a hole of it): its
// entry of build_mounts; empty for a feature no mount made.
QJsonObject mountMaking(const QString& feature, const CommandContext& model) {
  if (feature.isEmpty()) {
    return QJsonObject();
  }
  for (const QJsonValue& value : mountsOf(model)) {
    const QJsonObject mount = value.toObject();
    if (str(mount, "joint") == feature || mount.value(QStringLiteral("adds")).toArray().contains(feature)) {
      return mount;
    }
  }
  return QJsonObject();
}

// A length of the record as the panel's text: a number in millimetres, an
// expression as written; `fallback` without one.
QString lengthText(const QJsonValue& value, const QString& fallback) {
  if (value.isDouble()) {
    return QStringLiteral("%1 mm").arg(cmd::number(value.toDouble()));
  }
  if (value.isString() && !value.toString().trimmed().isEmpty()) {
    return value.toString();
  }
  return fallback;
}

// The record's turn as Rotate's choice: "90 deg" as written by the panel,
// a number in radians; the nearest quarter turn.
QString turnChoice(const QJsonValue& value) {
  constexpr double kPi = 3.14159265358979323846;
  double degrees = 0.0;
  if (value.isDouble()) {
    degrees = value.toDouble() * 180.0 / kPi;
  } else if (value.isString()) {
    QString text = value.toString().trimmed();
    const bool deg = text.endsWith(QStringLiteral("deg")) || text.endsWith(QChar(0x00B0));
    text.remove(QStringLiteral("deg")).remove(QChar(0x00B0));
    bool ok = false;
    const double number = text.trimmed().toDouble(&ok);
    if (ok) {
      degrees = deg ? number : number * 180.0 / kPi;
    }
  }
  const long long quarters = std::llround(degrees / 90.0);
  return QString::number(((quarters % 4) + 4) % 4 * 90);
}

const cmd::Choices kFroms = {{QStringLiteral("a"), QStringLiteral("End A")},
                             {QStringLiteral("b"), QStringLiteral("End B")},
                             {QStringLiteral("middle"), QStringLiteral("Middle")}};
const cmd::Choices kTurns = {{QStringLiteral("0"), QStringLiteral("0°")},
                             {QStringLiteral("90"), QStringLiteral("90°")},
                             {QStringLiteral("180"), QStringLiteral("180°")},
                             {QStringLiteral("270"), QStringLiteral("270°")}};
// What the profile gets at each hole (an extensible list): Auto is a slot
// nut where the hole lies over a slot, else a drilled hole.
const cmd::Choices kHoleKinds = {{QStringLiteral("auto"), QStringLiteral("Auto")},
                                 {QStringLiteral("none"), QStringLiteral("None")},
                                 {QStringLiteral("drill"), QStringLiteral("Drill")},
                                 {QStringLiteral("tapped"), QStringLiteral("Tapped")},
                                 {QStringLiteral("slot_nut"), QStringLiteral("Slot nut")},
                                 {QStringLiteral("rivet_nut"), QStringLiteral("Rivet nut")}};
const cmd::Choices kDepths = {{QStringLiteral("first_wall"), QStringLiteral("First wall")},
                              {QStringLiteral("through"), QStringLiteral("Through")},
                              {QStringLiteral("distance"), QStringLiteral("Distance")}};
// Hole and Depth as rows of icon buttons (mitcad#4533, as Source;
// docs/ui-conventions.md), their labels above their tooltips.
const QHash<QString, QString> kHoleIcons = {{QStringLiteral("auto"), QStringLiteral("build-mount-hole-auto")},
                                            {QStringLiteral("none"), QStringLiteral("build-mount-hole-none")},
                                            {QStringLiteral("drill"), QStringLiteral("build-mount-hole-drill")},
                                            {QStringLiteral("tapped"), QStringLiteral("build-mount-hole-tapped")},
                                            {QStringLiteral("slot_nut"), QStringLiteral("build-mount-hole-slot-nut")},
                                            {QStringLiteral("rivet_nut"), QStringLiteral("build-mount-hole-rivet-nut")}};
const QHash<QString, QString> kDepthIcons = {
    {QStringLiteral("first_wall"), QStringLiteral("build-mount-depth-first-wall")},
    {QStringLiteral("through"), QStringLiteral("build-mount-depth-through")},
    {QStringLiteral("distance"), QStringLiteral("build-mount-depth-distance")}};
const cmd::Choices kRivetHeads = {{QStringLiteral("flat"), QStringLiteral("Flat head")},
                                  {QStringLiteral("reduced"), QStringLiteral("Reduced head")}};
const cmd::Choices kRivetMaterials = {{QStringLiteral("steel"), QStringLiteral("Steel")},
                                      {QStringLiteral("aluminum"), QStringLiteral("Aluminum")}};
// The component library's screws (tools/libraries/make-fastener-library.py,
// mitcad#4533): each of its three components has the rows of an ISO
// standard and of the DIN standard it replaced, so the six standards are
// three choices, sized by the Size choice (build_mount's `screw`).
const cmd::Choices kScrewKinds = {{QStringLiteral("iso4762"), QStringLiteral("Socket head ISO 4762 / DIN 912")},
                                  {QStringLiteral("iso4017"), QStringLiteral("Hexagon head ISO 4017 / DIN 933")},
                                  {QStringLiteral("iso10642"), QStringLiteral("Countersunk ISO 10642 / DIN 7991")}};
// MitCad's parts library, whose screws the ISO kinds are (build_mount's
// default library, PARTS_LIBRARY in the model).
const QString kPartsLibrary = QStringLiteral("mitcad-parts");
// The Size choice's labels for the catalogues: the panel looks them up in
// the context Choice (mitcad#2737).
[[maybe_unused]] const char* const kBuildMountChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "M3"),
    QT_TRANSLATE_NOOP("Choice", "M4"),
    QT_TRANSLATE_NOOP("Choice", "M5"),
    QT_TRANSLATE_NOOP("Choice", "M6"),
    QT_TRANSLATE_NOOP("Choice", "M8"),
    QT_TRANSLATE_NOOP("Choice", "M10"),
    QT_TRANSLATE_NOOP("Choice", "M12"),
    QT_TRANSLATE_NOOP("Choice", "M14"),
    QT_TRANSLATE_NOOP("Choice", "M16"),
    QT_TRANSLATE_NOOP("Choice", "M20"),
    QT_TRANSLATE_NOOP("Choice", "M24"),
};
const cmd::Choices kSizes = {{QStringLiteral("auto"), QStringLiteral("Auto: from the hole")},
                             {QStringLiteral("M3"), QStringLiteral("M3")},
                             {QStringLiteral("M4"), QStringLiteral("M4")},
                             {QStringLiteral("M5"), QStringLiteral("M5")},
                             {QStringLiteral("M6"), QStringLiteral("M6")},
                             {QStringLiteral("M8"), QStringLiteral("M8")},
                             {QStringLiteral("M10"), QStringLiteral("M10")},
                             {QStringLiteral("M12"), QStringLiteral("M12")},
                             {QStringLiteral("M14"), QStringLiteral("M14")},
                             {QStringLiteral("M16"), QStringLiteral("M16")},
                             {QStringLiteral("M20"), QStringLiteral("M20")},
                             {QStringLiteral("M24"), QStringLiteral("M24")}};

// A size of the record (`M12`, a thread `M12x1.25`) as the Size choice:
// Auto unless it is one of the listed sizes.
QString sizeChoice(const QString& size) {
  const QString metric = size.section(QLatin1Char('x'), 0, 0).trimmed();
  for (const auto& choice : kSizes) {
    if (choice.first == metric) {
      return metric;
    }
  }
  return kSizeAuto;
}

// The labels the lists above add, in the panel's context (lupdate reads
// them here; the panel translates every choice label in "Choice").
[[maybe_unused]] const char* const kChoiceLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "End A"),
    QT_TRANSLATE_NOOP("Choice", "End B"),
    QT_TRANSLATE_NOOP("Choice", "Middle"),
    QT_TRANSLATE_NOOP("Choice", "Auto"),
    QT_TRANSLATE_NOOP("Choice", "None"),
    QT_TRANSLATE_NOOP("Choice", "Drill"),
    QT_TRANSLATE_NOOP("Choice", "Tapped"),
    QT_TRANSLATE_NOOP("Choice", "Slot nut"),
    QT_TRANSLATE_NOOP("Choice", "First wall"),
    QT_TRANSLATE_NOOP("Choice", "Through"),
    QT_TRANSLATE_NOOP("Choice", "Distance"),
    QT_TRANSLATE_NOOP("Choice", "Auto: from the hole"),
    QT_TRANSLATE_NOOP("Choice", "Socket head ISO 4762 / DIN 912"),
    QT_TRANSLATE_NOOP("Choice", "Hexagon head ISO 4017 / DIN 933"),
    QT_TRANSLATE_NOOP("Choice", "Countersunk ISO 10642 / DIN 7991"),
    QT_TRANSLATE_NOOP("Choice", "Rivet nut"),
    QT_TRANSLATE_NOOP("Choice", "Flat head"),
    QT_TRANSLATE_NOOP("Choice", "Reduced head"),
    QT_TRANSLATE_NOOP("Choice", "Steel"),
    QT_TRANSLATE_NOOP("Choice", "Aluminum"),
    QT_TRANSLATE_NOOP("Choice", "In the design"),
    QT_TRANSLATE_NOOP("Choice", "From Library…"),
    QT_TRANSLATE_NOOP("Choice", "From Web…")};

// Whether a Hole kind is offered in a state: Rivet nut only where no slot
// lies under a hole of the picked side, Slot nut on a profile's side only
// (their icon buttons hidden).
bool holeKindOffered(const CommandState& state, const QString& kind) {
  if (kind == QStringLiteral("slot_nut")) {
    return !faceMount(state);
  }
  return kind != QStringLiteral("rivet_nut") || !state.checked(QStringLiteral("side_has_slot"));
}

QString isoKindOf(const build::Part& part) {
  if (part.library != kPartsLibrary) {
    return QString();
  }
  for (const auto& choice : kScrewKinds) {
    if (choice.first == part.component) {
      return choice.first;
    }
  }
  return QString();
}

// The Screw picker's parts (mitcad#4533): the component library's ISO
// screws first, in the ISO kinds' order and keyed by their kinds (a pick
// chooses the kind), then the other libraries' screws.
QVector<build::Part> pickerScrews() {
  QVector<build::Part> out;
  const QVector<build::Part> all = screwCatalog().parts(QStringLiteral("screw"));
  for (const auto& choice : kScrewKinds) {
    for (const build::Part& part : all) {
      if (isoKindOf(part) == choice.first) {
        build::Part kind = part;
        kind.key = choice.first;
        out.append(kind);
        break;
      }
    }
  }
  out += libraryScrews();
  return out;
}

// The Screw choices: the ISO kinds, then the libraries' screws
// (libraryScrews) by their names.
cmd::Choices screwKinds(const CommandState&) {
  cmd::Choices out;
  for (const auto& choice : kScrewKinds) {
    out.append({choice.first, QCoreApplication::translate("Choice", choice.second.toUtf8().constData())});
  }
  for (const build::Part& part : libraryScrews()) {
    out.append({part.key, part.label()});
  }
  return out;
}

// An item kept in the panel's state, and back (kFaceItem).
QJsonObject keptItem(const SelectionItem& item) {
  return QJsonObject{{QStringLiteral("kind"), static_cast<double>(static_cast<unsigned>(item.kind))},
                     {QStringLiteral("owner"), item.owner},
                     {QStringLiteral("name"), item.name},
                     {QStringLiteral("geometry"), item.geometry},
                     {QStringLiteral("occurrence"), item.occurrence}};
}

SelectionItem itemOfKept(const QJsonObject& kept) {
  SelectionItem item;
  item.kind = static_cast<SelectKind>(static_cast<unsigned>(kept.value(QStringLiteral("kind")).toDouble()));
  item.owner = str(kept, "owner");
  item.name = str(kept, "name");
  item.geometry = str(kept, "geometry");
  item.occurrence = str(kept, "occurrence");
  return item;
}

// What Place On takes: a flat face, and, once the component lies on one, a
// straight edge of the same body as the reference it runs with most nearly
// (mitcad#6892). An item without its geometry's kind is left to the model.
bool flatFace(const SelectionItem& item) {
  return item.kind == SelectKind::Face && (item.geometry.isEmpty() || item.geometry == QStringLiteral("plane"));
}

bool edgeOfFace(const SelectionItem& item, const CommandState& state) {
  const Selection face = state.items(kSide);
  return item.kind == SelectKind::Edge && cmd::isLine(item) && !face.isEmpty() && item.owner == face.first().owner &&
         item.occurrence == face.first().occurrence;
}

bool rivetNuts(const CommandState& state) {
  return state.choice(kHole) == kRivetNut;
}

// The component a pick is on: the one placed in the BUILD host the pick's
// path starts with (a STEP assembly's body picks its whole import).
QString componentOfItem(const SelectionItem& item, const CommandContext& model) {
  const std::optional<QString> path = build::pathFromHost(item, model);
  if (!path || path->isEmpty()) {
    return QString();
  }
  const QString first = path->section(QLatin1Char('/'), 0, 0);
  return build::componentAt(build::rootPath(first, model), model);
}

// Whether the picked component has its mount setup: then its setup picks
// hide and the next click goes to the side.
void noteSetup(const SelectionItem& item, CommandState& state, const CommandContext& model) {
  bool setup = false;
  const QString component = componentOfItem(item, model);
  if (!component.isEmpty()) {
    try {
      setup = model
                  .queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("build_mount_holes")},
                                           {kComponent, component}})
                  .value(QStringLiteral("setup"))
                  .toBool();
    } catch (const std::exception&) {
      setup = false;
    }
  }
  state.setChecked(kHasSetup, setup);
  // Another component: its own setup picks, none of the last one's
  // (mitcad#4533), and for another shaft a hole of its own (mitcad#7457):
  // the last one's is taken.
  state.setItems(kFace, Selection());
  state.setItems(kHoles, Selection());
  state.setItems(kShaftHole, Selection());
  qDebug().noquote() << QStringLiteral("Mount Component: %1 %2")
                            .arg(component, setup ? QStringLiteral("has its mount setup")
                                                  : QStringLiteral("needs its mount setup"));
}

// The component to mount: the one edited (mitcad#4533), else the
// Component pick's, else the mount face's.
QString mountedComponent(const CommandState& state, const CommandContext& model) {
  if (editing(state)) {
    return str(state.object(kEdit), "component");
  }
  for (const QString& key : {kComponent, kFace}) {
    const Selection items = state.items(key);
    if (!items.isEmpty()) {
      const QString component = componentOfItem(items.first(), model);
      if (!component.isEmpty()) {
        return component;
      }
    }
  }
  return QString();
}

// Whether the component has its mount setup, as the build_mounts query
// and the preview tell it: the model refuses the preview in words without.
bool needsSetup(const CommandState& state) {
  return !state.checked(kHasSetup) && (!state.items(kFace).isEmpty() || !state.items(kHoles).isEmpty());
}

// The panel's fields as build_mount's (without the component and at).
QJsonObject mountFields(const CommandState& state) {
  QJsonObject fields;
  if (faceMount(state)) {
    // Where it lies on a flat face (mitcad#6892).
    const QJsonObject on = state.object(kFacePlace);
    const QString measured = measuredFrom(state);
    QJsonObject place;
    if (measured == QStringLiteral("existing")) {
      fields.insert(QStringLiteral("existing"), on.value(QStringLiteral("existing")));
    } else {
      const bool edges = measured == QStringLiteral("edges");
      if (edges) {
        place.insert(QStringLiteral("edge1"), on.value(QStringLiteral("edge1")));
        place.insert(QStringLiteral("edge2"), on.value(QStringLiteral("edge2")));
      } else {
        fields.insert(QStringLiteral("center"), measured);
      }
      if (edges || cmd::nonZero(state, kDistance1)) {
        place.insert(QStringLiteral("offset1"), state.expression(kDistance1));
      }
      if (edges || cmd::nonZero(state, kDistance2)) {
        place.insert(QStringLiteral("offset2"), state.expression(kDistance2));
      }
    }
    if (angleTyped(state) && cmd::nonZero(state, kAngle)) {
      place.insert(kAngle, state.expression(kAngle));
    }
    if (!place.isEmpty()) {
      fields.insert(QStringLiteral("place"), place);
    }
  } else {
    if (cmd::nonZero(state, kAcross)) {
      fields.insert(kAcross, state.expression(kAcross));
    }
    const QString turn = state.choice(kRotate);
    if (!turn.isEmpty() && turn != QStringLiteral("0")) {
      fields.insert(kRotate, QStringLiteral("%1 deg").arg(turn));
    }
    if (state.checked(kFlip)) {
      fields.insert(kFlip, true);
    }
  }
  // Whose the holes are, where it can be chosen (mitcad#6892).
  if (state.checked(kHolesChoice)) {
    fields.insert(kHolesIn, state.choice(kHolesIn));
  }
  QJsonObject hole{{kDepth, state.choice(kDepth)}};
  if (state.choice(kHole) != QStringLiteral("auto")) {
    hole.insert(QStringLiteral("kind"), state.choice(kHole));
  }
  if (state.choice(kDepth) == QStringLiteral("distance")) {
    hole.insert(kDistance, state.value(kDistance));
  }
  // A size chosen (mitcad#4533): the profile's holes', the rivet nuts' and
  // the screws'; Auto leaves it to the component's holes.
  const QString size = state.choice(kSize);
  const bool sized = !size.isEmpty() && size != kSizeAuto;
  if (rivetNuts(state)) {
    // Its size from the component's holes; through the first wall.
    QJsonObject nut{{QStringLiteral("head"), state.choice(kRivetHead)},
                    {QStringLiteral("material"), state.choice(kRivetMaterial)}};
    if (sized) {
      nut.insert(kSize, size);
    }
    hole.insert(kRivetNut, nut);
  } else if (sized) {
    hole.insert(QStringLiteral("thread"), size);
  }
  fields.insert(kHole, hole);
  if (state.checked(kScrews)) {
    QJsonObject hardware{{kWasher, state.checked(kWasher)}, {kNut, state.checked(kNut)}};
    // An ISO kind by its standard, a library's screw as the part itself.
    const QString screw = state.choice(kScrew);
    build::Part part;
    const bool iso = std::any_of(kScrewKinds.begin(), kScrewKinds.end(),
                                 [&screw](const auto& choice) { return choice.first == screw; });
    if (iso || !screwCatalog().find(screw, part)) {
      hardware.insert(kScrew, screw);
    } else {
      hardware.insert(QStringLiteral("screw_part"), part.ref());
    }
    if (cmd::nonZero(state, kLength)) {
      hardware.insert(kLength, state.value(kLength));
    }
    if (sized) {
      hardware.insert(kSize, size);
    }
    fields.insert(QStringLiteral("hardware"), hardware);
  }
  // Count and Spacing (mitcad#4606): the copies along the same side.
  if (repeats(state)) {
    fields.insert(QStringLiteral("repeat"), QJsonObject{{kCount, repeatCount(state)},
                                                        {QStringLiteral("distance"), state.expression(kSpacing)}});
  }
  // What names the screws it puts in (mitcad#7938).
  build::nameByRegion(fields);
  return fields;
}

// What Place On asks for (mitcad#6892).
QString placeOnPrompt() {
  return QObject::tr("Click a flat face or a side of a profile to mount it on.");
}

// The setup's picks of a component that has none yet, as the preview reads
// them (mitcad#4533); build_mount refuses them.
void addSetup(QJsonObject& request, const CommandState& state) {
  const Selection face = state.items(kFace);
  const Selection holes = state.items(kHoles);
  if (state.checked(kHasSetup) || face.isEmpty() || holes.isEmpty()) {
    return;
  }
  QJsonArray picked;
  for (const SelectionItem& item : holes) {
    picked.append(item.reference());
  }
  request.insert(QStringLiteral("setup"),
                 QJsonObject{{QStringLiteral("face"), face.first().reference()}, {QStringLiteral("holes"), picked}});
}

// build_mount's (or build_mount_preview's) whole request; none, with the
// reason, while a pick is missing.
std::optional<QJsonObject> mountRequest(const CommandState& state, const CommandContext& model, QString& problem) {
  const QString component = mountedComponent(state, model);
  if (component.isEmpty()) {
    problem = QObject::tr("Click the component to mount.");
    return std::nullopt;
  }
  std::optional<QJsonObject> at;
  if (keptSide(state)) {
    // The record's profile and side, as the mount was made.
    at = state.object(kEdit).value(QStringLiteral("at")).toObject();
    at->remove(QStringLiteral("point"));
    at->remove(QStringLiteral("snap"));
  } else if (state.items(kSide).isEmpty()) {
    problem = placeOnPrompt();
    return std::nullopt;
  } else {
    at = build::atOf(kSide, state, model, problem);
  }
  if (!at) {
    return std::nullopt;
  }
  if (faceMount(state)) {
    // Its place is measured on the face (mountFields), not by the click.
    for (const QString& key : {QStringLiteral("point"), QStringLiteral("snap"), kOffset, kFrom}) {
      at->remove(key);
    }
  } else {
    // From the end From names, 0 by default (mitcad#4533).
    at->insert(QStringLiteral("offset"), state.expression(kOffset));
    at->insert(QStringLiteral("from"), state.choice(kFrom));
  }
  QJsonObject request = mountFields(state);
  request.insert(kComponent, component);
  request.insert(QStringLiteral("at"), *at);
  // An edit (mitcad#4533) on the side it was loaded with keeps the side
  // frame its record names; a side picked again has its frame found anew.
  if (editing(state) && !faceMount(state)) {
    const QJsonObject edit = state.object(kEdit);
    if ((keptSide(state) || state.items(kSide).first().reference() == edit.value(QStringLiteral("side_geometry"))) &&
        edit.value(kSide).isString()) {
      request.insert(kSide, edit.value(kSide));
    }
  }
  addSetup(request, state);
  return request;
}

// --- On a flat face (mitcad#6892)

// The model's preview of the component at `at` (build_mount's) with no holes
// and no screws, measured as `place` says; empty when it cannot be.
QJsonObject placedAt(const QJsonObject& at, const QJsonObject& place, const CommandState& state,
                     const CommandContext& model) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("build_mount_preview")},
                    {kComponent, mountedComponent(state, model)},
                    {QStringLiteral("at"), at},
                    {kHole, QJsonObject{{QStringLiteral("kind"), QStringLiteral("none")}}}};
  if (!place.isEmpty()) {
    query.insert(QStringLiteral("place"), place);
  }
  addSetup(query, state);
  try {
    return model.queryObject(query);
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Mount Component: no place there: %1").arg(logname::text(modelText(error)));
    return QJsonObject();
  }
}

// The answer at a click or under the pointer: with the panel's angle when
// it is on a flat face (a profile's side has none).
QJsonObject answerAt(const QJsonObject& at, const CommandState& state, const CommandContext& model) {
  const QJsonObject answer = placedAt(at, QJsonObject(), state, model);
  if (!answer.value(QStringLiteral("on_face")).isObject() || !cmd::nonZero(state, kAngle)) {
    return answer;
  }
  const QJsonObject turned = placedAt(at, QJsonObject{{kAngle, state.expression(kAngle)}}, state, model);
  return turned.isEmpty() ? answer : turned;
}

// build_mount's `at` of the face picked, without the click.
QJsonObject faceAt(const CommandState& state, const CommandContext& model) {
  QString problem;
  QJsonObject at = keptSide(state) ? state.object(kEdit).value(QStringLiteral("at")).toObject()
                                   : build::atOf(kSide, state, model, problem).value_or(QJsonObject());
  for (const QString& key : {QStringLiteral("point"), QStringLiteral("snap"), kOffset, kFrom}) {
    at.remove(key);
  }
  return at;
}

// An edge of the face as an item of the view; an invalid one for an edge it
// cannot show.
SelectionItem edgeItem(const QJsonValue& reference, const QJsonObject& at, const CommandContext& model) {
  return build::itemOfTarget(QJsonObject{{QStringLiteral("occurrence"), at.value(QStringLiteral("occurrence"))},
                                         {QStringLiteral("geometry"), reference}},
                             model)
      .value_or(SelectionItem());
}

void showReferences(const QJsonObject& on, const QJsonObject& at, CommandState& state, const CommandContext& model) {
  const auto shown = [&](const QString& row, const QString& key) {
    const SelectionItem item =
        on.value(key).isObject() ? edgeItem(on.value(key), at, model) : SelectionItem();
    state.setItems(row, item.isValid() ? Selection{item} : Selection());
  };
  shown(kReference1, QStringLiteral("edge1"));
  shown(kReference2, QStringLiteral("edge2"));
}

// An angle of the model (radians) as the panel's text.
QString degreesText(double radians) {
  return cmd::number(std::round(radians * 180.0 / 3.14159265358979323846 * 1000.0) / 1000.0) + QChar(0x00B0);
}

// Whether Holes In is offered, and its choice, from a preview's
// `holes_in`: a component placed more than once that is not linked.
void noteHolesIn(const QJsonObject& answer, CommandState& state) {
  const QString choice = str(answer, "holes_in");
  state.setChecked(kHolesChoice, !choice.isEmpty());
  if (!choice.isEmpty()) {
    state.setChoice(kHolesIn, choice);
  }
}

// Distance 1 and 2, rounded by `step` mm (0: to a thousandth); they and the
// angle are evaluated anew by the panel.
void setDistances(double first, double second, double step, CommandState& state, const CommandContext& model) {
  const double by = step > 0.0 ? step : 0.001;
  const auto text = [&](double value) { return cmd::lengthText(std::round(value / by) * by, model); };
  state.setText(kDistance1, text(first));
  state.setText(kDistance2, text(second));
  for (const QString& key : {kDistance1, kDistance2, kAngle}) {
    state.setValue(key, std::numeric_limits<double>::quiet_NaN());
  }
}

// Fills the rows of the place on the face from a preview's `on_face`: a
// click's distances rounded by `step` mm (0: as they are).
void takeFacePlace(const QJsonObject& onFace, double step, CommandState& state, const CommandContext& model) {
  QJsonObject on{{QStringLiteral("measured"), onFace.value(QStringLiteral("measured_from"))},
                 {QStringLiteral("matches"), onFace.value(QStringLiteral("matches"))}};
  const QJsonObject fields = onFace.value(QStringLiteral("fields")).toObject();
  if (fields.value(QStringLiteral("existing")).isArray()) {
    on.insert(QStringLiteral("existing"), fields.value(QStringLiteral("existing")));
  }
  const QJsonArray edges = onFace.value(QStringLiteral("edges")).toArray();
  if (edges.size() == 2) {
    on.insert(QStringLiteral("edge1"), edges[0].toObject().value(QStringLiteral("geometry")));
    on.insert(QStringLiteral("edge2"), edges[1].toObject().value(QStringLiteral("geometry")));
  }
  state.setObject(kFacePlace, on);
  showReferences(on, faceAt(state, model), state, model);
  const QJsonArray distances = onFace.value(QStringLiteral("distances")).toArray();
  setDistances(distances.at(0).toDouble(), distances.at(1).toDouble(), step, state, model);
  state.setChoice(kMatch, onExistingHoles(state) ? QStringLiteral("0") : kOffHoles);
  // A slot nut goes into a profile's slot only.
  if (state.choice(kHole) == QStringLiteral("slot_nut")) {
    state.setChoice(kHole, QStringLiteral("auto"));
  }
  qInfo().noquote() << QStringLiteral("Mount Component: on a flat face, measured from %1: %2, %3; %4 place(s) on holes")
                           .arg(measuredFrom(state), state.text(kDistance1), state.text(kDistance2))
                           .arg(onFace.value(QStringLiteral("matches")).toArray().size());
}

// Nothing is left of where it lay on a flat face, nor of whose the holes
// were: the next click in Place On tells.
void clearFacePlace(CommandState& state) {
  state.setObject(kFacePlace, QJsonObject());
  state.setItems(kReference1, Selection());
  state.setItems(kReference2, Selection());
  state.setChecked(kHolesChoice, false);
}

// A click on a flat face or a profile's side: which it is, as the model
// tells it, and on a face where the component goes there. The click snaps
// to holes that are there and to the face's middle (the model's), else to
// its vertices, centres and edges' middles as Place On's clicks.
void placeOnPick(const SelectionItem& item, CommandState& state, const CommandContext& model) {
  clearFacePlace(state);
  QString problem;
  std::optional<QJsonObject> at = build::atOf(kSide, state, model, problem);
  if (!at) {
    return;
  }
  const std::optional<double> snap = build::pickSnap(kSide, state);
  if (snap) {
    at->insert(QStringLiteral("snap"), *snap);
  }
  QJsonObject answer = answerAt(*at, state, model);
  QJsonObject onFace = answer.value(QStringLiteral("on_face")).toObject();
  double step = 0.0;
  const QString measured = str(onFace, "measured_from");
  const QJsonArray distances = onFace.value(QStringLiteral("distances")).toArray();
  const bool snapped = measured == QStringLiteral("existing") ||
                       (measured == QStringLiteral("middle") && std::abs(distances.at(0).toDouble()) < 1e-9 &&
                        std::abs(distances.at(1).toDouble()) < 1e-9);
  if (!onFace.isEmpty() && !snapped && snap) {
    const std::optional<gp_Pnt> onto = cmd::snapOnFace(item, *snap, model);
    if (onto) {
      gp_Pnt world = *onto;
      if (const std::optional<gp_Trsf> placement = build::worldOf(item.occurrence, model)) {
        world.Transform(*placement);
      }
      at->insert(QStringLiteral("point"), build::pointJson(build::inHost(world, model)));
      at->remove(QStringLiteral("snap"));
      const QJsonObject there = answerAt(*at, state, model);
      if (there.value(QStringLiteral("on_face")).isObject()) {
        answer = there;
        onFace = there.value(QStringLiteral("on_face")).toObject();
      }
    } else {
      step = cmd::clickStep(*snap / build::kSnapPixels);
    }
  }
  noteHolesIn(answer, state);
  if (!onFace.isEmpty()) {
    takeFacePlace(onFace, step, state, model);
  }
}

// The model's preview of the place the panel holds, with no holes and no
// screws: its `on_face`, empty off a flat face or when it cannot be. With
// `from` (its `measure_from`) measured from another edge there.
QJsonObject faceNow(const CommandState& state, const CommandContext& model, const QJsonObject& from = QJsonObject()) {
  QString problem;
  std::optional<QJsonObject> request = mountRequest(state, model, problem);
  if (!request) {
    return QJsonObject();
  }
  request->insert(QStringLiteral("query"), QStringLiteral("build_mount_preview"));
  request->insert(kHole, QJsonObject{{QStringLiteral("kind"), QStringLiteral("none")}});
  request->remove(QStringLiteral("hardware"));
  request->remove(QStringLiteral("repeat"));
  if (!from.isEmpty()) {
    request->insert(QStringLiteral("measure_from"), from);
  }
  try {
    return model.queryObject(*request).value(QStringLiteral("on_face")).toObject();
  } catch (const std::exception&) {
    return QJsonObject();
  }
}

// Off the holes that gave its turn, the component keeps that turn as its
// angle.
void keepTurn(const QJsonObject& now, CommandState& state) {
  if (!angleTyped(state)) {
    const double turn = now.value(kAngle).toDouble();
    state.setText(kAngle, degreesText(turn));
    // Read before the panel evaluates the text.
    state.setExpression(kAngle, cmd::number(turn * 180.0 / 3.14159265358979323846) + QStringLiteral(" deg"));
    state.setValue(kAngle, turn);
  }
}

// Position over the holes that are there, chosen in its row: another of
// the places, or off them, measured from the edges where it is.
void chooseMatch(CommandState& state, const CommandContext& model) {
  QJsonObject on = state.object(kFacePlace);
  const QJsonArray matches = on.value(QStringLiteral("matches")).toArray();
  if (state.choice(kMatch) == kOffHoles) {
    const QJsonObject now = onExistingHoles(state) ? faceNow(state, model) : QJsonObject();
    const std::optional<gp_Pnt> where = pointFrom(now.value(QStringLiteral("at")));
    if (!where) {
      return;
    }
    keepTurn(now, state);
    QJsonObject at = faceAt(state, model);
    at.insert(QStringLiteral("point"), build::pointJson(build::inHost(*where, model)));
    const QJsonObject onFace = answerAt(at, state, model).value(QStringLiteral("on_face")).toObject();
    if (!onFace.isEmpty()) {
      takeFacePlace(onFace, 0.0, state, model);
    }
    return;
  }
  const int k = state.choice(kMatch).toInt();
  if (k < 0 || k >= matches.size()) {
    return;
  }
  on.insert(QStringLiteral("measured"), QStringLiteral("existing"));
  on.insert(QStringLiteral("existing"), matches[k].toObject().value(QStringLiteral("existing")));
  on.remove(QStringLiteral("edge1"));
  on.remove(QStringLiteral("edge2"));
  state.setObject(kFacePlace, on);
  showReferences(on, faceAt(state, model), state, model);
  qInfo().noquote() << QStringLiteral("Mount Component: position %1 of %2 on the holes that are there")
                           .arg(k + 1)
                           .arg(matches.size());
}

// An edge as Reference 1 (`which` 0) or 2 (1), or as the one it runs with
// most nearly (-1): the component stays where it is, and the model measures
// its distances anew and says which reference the edge is
// (build_mount_preview's `measure_from`, mitcad#7709). False when the edge
// cannot be measured from.
bool measureFromEdge(const SelectionItem& edge, int which, CommandState& state, const CommandContext& model) {
  QJsonObject from{{QStringLiteral("edge"), edge.reference()}};
  if (which >= 0) {
    from.insert(QStringLiteral("reference"), which + 1);
  }
  const QJsonObject now = faceNow(state, model, from);
  const QJsonArray edges = now.value(QStringLiteral("edges")).toArray();
  if (edges.size() != 2) {
    return false;
  }
  QJsonObject on = state.object(kFacePlace);
  on.insert(QStringLiteral("measured"), QStringLiteral("edges"));
  on.insert(QStringLiteral("edge1"), edges[0].toObject().value(QStringLiteral("geometry")));
  on.insert(QStringLiteral("edge2"), edges[1].toObject().value(QStringLiteral("geometry")));
  on.remove(QStringLiteral("existing"));
  keepTurn(now, state);
  state.setChoice(kMatch, kOffHoles);
  state.setObject(kFacePlace, on);
  showReferences(on, faceAt(state, model), state, model);
  const QJsonArray distances = now.value(QStringLiteral("distances")).toArray();
  setDistances(distances.at(0).toDouble(), distances.at(1).toDouble(), 0.0, state, model);
  qInfo().noquote() << QStringLiteral("Mount Component: measured from another edge: %1, %2")
                           .arg(state.text(kDistance1), state.text(kDistance2));
  return true;
}

QString notMeasured() {
  return QObject::tr("Click a straight edge of the face that is not parallel to the other reference.");
}

// The places over holes that are there, as the Position row lists them: the
// nearest to the click first.
cmd::Choices matchChoices(const CommandState& state) {
  cmd::Choices out;
  const QJsonArray matches = state.object(kFacePlace).value(QStringLiteral("matches")).toArray();
  for (int k = 0; k < matches.size(); ++k) {
    out.append({QString::number(k), QObject::tr("Position %1, at %2")
                                        .arg(k + 1)
                                        .arg(degreesText(matches[k].toObject().value(kAngle).toDouble()))});
  }
  out.append({kOffHoles, kOffHolesLabel});
  return out;
}

// The end of the profile nearest the click (mitcad#4533): the From whose
// offset of the component placed at the click is the smallest (End A, End
// B or the middle). Empty while the model cannot say.
QString nearestEnd(const CommandState& state, const CommandContext& model) {
  QString problem;
  std::optional<QJsonObject> request = mountRequest(state, model, problem);
  if (!request) {
    return QString();
  }
  // Placed where it was clicked: no offset, no holes, no screws, no setup
  // needed for where it goes.
  request->insert(kHole, QJsonObject{{QStringLiteral("kind"), QStringLiteral("none")}});
  request->remove(QStringLiteral("hardware"));
  request->remove(QStringLiteral("repeat")); // the first one's place alone (mitcad#4606)
  request->insert(QStringLiteral("query"), QStringLiteral("build_mount_preview"));
  QJsonObject at = request->value(QStringLiteral("at")).toObject();
  at.remove(QStringLiteral("offset"));
  QString nearest;
  double least = std::numeric_limits<double>::infinity();
  for (const auto& from : kFroms) {
    at.insert(QStringLiteral("from"), from.first);
    request->insert(QStringLiteral("at"), at);
    try {
      const QJsonValue offset = model.queryObject(*request).value(QStringLiteral("offset"));
      if (offset.isDouble() && std::abs(offset.toDouble()) < least) {
        least = std::abs(offset.toDouble());
        nearest = from.first;
      }
    } catch (const std::exception&) {
      return QString();
    }
  }
  return nearest;
}

// A hole of build_mount_holes as a Mount Holes pick on the face's body:
// its rim, else its wall.
SelectionItem holeItem(const QJsonObject& hole, const SelectionItem& face) {
  SelectionItem item;
  item.owner = hole.value(QStringLiteral("body")).toString();
  if (item.owner.isEmpty()) {
    item.owner = face.owner;
  }
  item.occurrence = face.occurrence;
  if (hole.value(QStringLiteral("edge")).isString()) {
    item.kind = SelectKind::Edge;
    item.name = hole.value(QStringLiteral("edge")).toString();
  } else {
    item.kind = SelectKind::Face;
    item.name = hole.value(QStringLiteral("face")).toString();
  }
  return item;
}

// The holes on the mount face (those like `like` when given), as picks.
Selection holesOnFace(const CommandState& state, const CommandContext& model, const QJsonValue& like, bool common) {
  Selection out;
  const QString component = mountedComponent(state, model);
  const Selection face = state.items(kFace);
  if (component.isEmpty() || face.isEmpty()) {
    return out;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("build_mount_holes")},
                    {kComponent, component},
                    {QStringLiteral("face"), face.first().reference()}};
  if (!like.isUndefined() && !like.isNull()) {
    query.insert(QStringLiteral("like"), like);
  }
  QJsonArray holes;
  try {
    holes = model.queryObject(query).value(QStringLiteral("holes")).toArray();
  } catch (const std::exception&) {
    return out;
  }
  // The most common size (to 0.01 mm), the smaller of two as common.
  long long size = -1;
  if (common) {
    std::map<long long, int> counts;
    for (const QJsonValue& value : holes) {
      ++counts[std::llround(value.toObject().value(QStringLiteral("diameter")).toDouble() * 100.0)];
    }
    int best = 0;
    for (const auto& [diameter, count] : counts) {
      if (count > best) {
        best = count;
        size = diameter;
      }
    }
  }
  for (const QJsonValue& value : holes) {
    const QJsonObject hole = value.toObject();
    if (size >= 0 && std::llround(hole.value(QStringLiteral("diameter")).toDouble() * 100.0) != size) {
      continue;
    }
    const SelectionItem item = holeItem(hole, face.first());
    if (!item.name.isEmpty() && !out.contains(item)) {
      out.append(item);
    }
  }
  return out;
}

// The edges of a slot's rim with the one picked (its tangent chain: two
// arcs and two straight edges), so that the whole slot is one pick.
Selection slotRim(const SelectionItem& item, const CommandContext& model) {
  Selection out{item};
  if (item.kind != SelectKind::Edge) {
    return out;
  }
  try {
    const QJsonArray chain = model
                                 .queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("tangent_chains")},
                                                          {QStringLiteral("body"), item.owner},
                                                          {QStringLiteral("edge"), item.name}})
                                 .value(QStringLiteral("chain"))
                                 .toArray();
    for (const QJsonValue& name : chain) {
      SelectionItem edge = item;
      edge.name = name.toString();
      edge.geometry.clear();
      edge.at.reset();
      if (!edge.name.isEmpty() && !out.contains(edge)) {
        out.append(edge);
      }
    }
  } catch (const std::exception&) {
    // The edge alone.
  }
  return out;
}

// What Mount Face asks for, in the panel, the message band and over the
// view: the component's own face (mitcad#6698: "the flat face that lies on
// the profile" read as a face of the profile, which the isolation hides).
QString mountFacePrompt() {
  return QObject::tr("Click the component's own flat face to mount it by, or a round face for a shaft");
}

// The handles of the place on a face (mitcad#6892), from the shown
// preview's report (`on_face`, in the design's coordinates): a distance's
// dimension from its reference to the middle of the mount holes.
std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&, const QJsonObject&)>
distanceHandle(int which) {
  return [which](const CommandState& state, const CommandContext&,
                 const QJsonObject& report) -> std::optional<Manipulator> {
    const QJsonObject on = report.value(QStringLiteral("on_face")).toObject();
    const std::optional<gp_Pnt> at = pointFrom(on.value(QStringLiteral("at")));
    const std::optional<gp_Pnt> way = pointFrom(on.value(QStringLiteral("ways")).toArray().at(which));
    if (!faceMount(state) || !at || !way || way->Distance(gp_Pnt()) < 1e-9) {
      return std::nullopt;
    }
    const gp_Dir along(way->XYZ());
    const double value = on.value(QStringLiteral("distances")).toArray().at(which).toDouble();
    Manipulator m = cmd::arrow(at->Translated(gp_Vec(along) * -value), along);
    m.valueBox = true;
    m.valueScale = false; // dragged by the zoom's step, as a click rounds it
    return m;
  };
}

// The angle's ring there, 0 along the face's longest straight edge.
std::optional<Manipulator> angleHandle(const CommandState& state, const CommandContext&, const QJsonObject& report) {
  const QJsonObject on = report.value(QStringLiteral("on_face")).toObject();
  const QJsonObject frame = on.value(QStringLiteral("frame")).toObject();
  const std::optional<gp_Pnt> at = pointFrom(on.value(QStringLiteral("at")));
  const std::optional<gp_Pnt> x = pointFrom(frame.value(QStringLiteral("x")));
  const std::optional<gp_Pnt> z = pointFrom(frame.value(QStringLiteral("z")));
  if (!angleTyped(state) || !at || !x || !z || x->Distance(gp_Pnt()) < 1e-9 || z->Distance(gp_Pnt()) < 1e-9) {
    return std::nullopt;
  }
  Manipulator m = cmd::ring(*at, gp_Dir(z->XYZ()));
  m.reference = gp_Dir(x->XYZ());
  m.valueBox = true;
  m.boxAtZero = false;
  return m;
}

// A Reference row: the straight edge its distance is measured from, else
// what stands in for it.
InputDef referenceInput(int which, DocumentHost& host) {
  const QString key = which == 0 ? kReference1 : kReference2;
  InputDef input =
      selectionInput(key, which == 0 ? QObject::tr("Reference 1") : QObject::tr("Reference 2"), SelectKind::Edge, 0, 1)
          .withAccepts([](const SelectionItem& item) { return cmd::isLine(item); })
          .withPickRule([](const CommandState&) { return SelectFilter(SelectKind::Edge); }, edgeOfFace)
          .withOnChange([key, which, &host](CommandState& state, const CommandContext& model) {
            const Selection line = state.items(key);
            if (!line.isEmpty() && measureFromEdge(line.first(), which, state, model)) {
              return;
            }
            // Emptied, or no line to measure from: as it was.
            showReferences(state.object(kFacePlace), faceAt(state, model), state, model);
            if (!line.isEmpty()) {
              host.showStatus(notMeasured(), NoticeLevel::Hint);
            }
          })
          .withItemsText([](const Selection& items, const CommandState&, const CommandContext&) {
            return items.isEmpty() ? QString() : QObject::tr("Edge");
          })
          .withVisible(faceMount)
          .withTooltip(which == 0 ? QObject::tr("The edge Distance 1 is measured from; the nearest straight edge "
                                                "until you pick one")
                                  : QObject::tr("The edge Distance 2 is measured from; the nearest straight edge "
                                                "until you pick one"));
  input.emptyShows = [](const CommandState& state) -> std::pair<QString, QColor> {
    const QString measured = measuredFrom(state);
    return {measured == QStringLiteral("existing") ? QObject::tr("Existing hole")
            : measured == QStringLiteral("circle") ? QObject::tr("Center")
            : measured == QStringLiteral("middle") ? QObject::tr("Middle")
                                                   : QObject::tr("Edge"),
            QColor()};
  };
  input.color = cmd::referenceColor(which);
  return input;
}

bool distancesShown(const CommandState& state) {
  return faceMount(state) && !onExistingHoles(state);
}

// Whether the setup's picks are shown: a component picked that has no
// mount setup (so that they take the next clicks once it is picked).
bool picksSetup(const CommandState& state) {
  return !state.checked(kHasSetup) && !state.items(kComponent).isEmpty();
}

// Whether the setup's picks are made: the face and at least one hole.
bool setupPicked(const CommandState& state) {
  return !state.items(kFace).isEmpty() && !state.items(kHoles).isEmpty();
}

// The occurrence of the Component pick, its path from the root: the one
// placed in the BUILD host the pick's path starts with (componentOfItem).
QString pickedOccurrence(const CommandState& state, const CommandContext& model) {
  const Selection items = state.items(kComponent);
  if (items.isEmpty()) {
    return QString();
  }
  const std::optional<QString> path = build::pathFromHost(items.first(), model);
  if (!path || path->isEmpty()) {
    return QString();
  }
  return build::rootPath(path->section(QLatin1Char('/'), 0, 0), model);
}

// Shows the component whose mount face is asked for (mitcad#7326): its
// bodies as the view shows them, all of it when it shows none.
void showForMountFace(DocumentHost& host, const CommandContext& model, const QString& occurrence) {
  host.showForMount(occurrence, [&model, occurrence] {
    const TopoDS_Shape shown = occurrenceBodies(model, occurrence, true);
    return shown.IsNull() ? occurrenceBodies(model, occurrence) : shown;
  });
}

// The view follows Mount Component's picks (mitcad#7326): it goes to a
// component without its mount setup while its Mount Face is asked for, back
// once the face is picked, and the rest of the design is shown again with
// the holes; nothing moves for a component with its setup.
void followMountPicks(DocumentHost& host, const CommandState& state, const CommandContext& model) {
  const bool setsUp = !editing(state) && picksSetup(state);
  if (setsUp && state.items(kFace).isEmpty()) {
    if (const QString occurrence = pickedOccurrence(state, model); !occurrence.isEmpty()) {
      showForMountFace(host, model, occurrence);
      return;
    }
  }
  host.endMountView();
  if (!setsUp || shaftMount(state) || setupPicked(state) || state.items(kFace).isEmpty()) {
    host.endMountIsolation();
  }
}

// Whether a slot lies under a hole of the component on the picked side, as
// the model's preview finds it (each hole's `over_slot`, with no hole cut
// and no hardware); false while a pick is missing or the preview fails
// (the model then says what is wrong when the mount is previewed).
bool slotUnderHoles(const CommandState& state, const CommandContext& model) {
  QString problem;
  std::optional<QJsonObject> request = mountRequest(state, model, problem);
  if (!request) {
    return false;
  }
  request->insert(kHole, QJsonObject{{QStringLiteral("kind"), QStringLiteral("none")}});
  request->remove(QStringLiteral("hardware"));
  request->remove(QStringLiteral("repeat")); // the first one's holes alone (mitcad#4606)
  request->insert(QStringLiteral("query"), QStringLiteral("build_mount_preview"));
  QJsonObject answer;
  try {
    answer = model.queryObject(*request);
  } catch (const std::exception&) {
    return false;
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("holes")).toArray()) {
    if (value.toObject().value(QStringLiteral("over_slot")).toBool()) {
      return true;
    }
  }
  return false;
}

// The profile's ends From names (build_mount_preview's `from_ends`,
// mitcad#6293) of a mount whose own preview failed (a hole that meets no
// wall there): asked with no holes and no screws, so that the marks stay
// while the fields are put right; null when the side cannot say either.
QJsonValue fromEndsAlone(QJsonObject request, const CommandContext& model) {
  request.insert(kHole, QJsonObject{{QStringLiteral("kind"), QStringLiteral("none")}});
  request.remove(QStringLiteral("hardware"));
  request.remove(QStringLiteral("repeat"));
  request.insert(QStringLiteral("query"), QStringLiteral("build_mount_preview"));
  try {
    return model.queryObject(request).value(QStringLiteral("from_ends"));
  } catch (const std::exception&) {
    return QJsonValue();
  }
}

// The setup's request: the face and the holes picked on the component.
QJsonObject setupRequest(const CommandState& state, const QString& component) {
  QJsonArray holes;
  for (const SelectionItem& item : state.items(kHoles)) {
    holes.append(item.reference());
  }
  const Selection face = state.items(kFace);
  return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_mount_setup")},
                     {kComponent, component},
                     {QStringLiteral("face"), face.isEmpty() ? QJsonValue() : face.first().reference()},
                     {QStringLiteral("holes"), holes}};
}

// The holes of the mount face (all of them, or those of the first picked
// hole's diameter) marked, for the setup.
std::vector<PreviewMarker> setupMarkers(const CommandState& state, const CommandContext& model, int& count) {
  std::vector<PreviewMarker> markers;
  count = 0;
  const QString component = mountedComponent(state, model);
  const Selection face = state.items(kFace);
  if (component.isEmpty() || face.isEmpty()) {
    return markers;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("build_mount_holes")},
                    {kComponent, component},
                    {QStringLiteral("face"), face.first().reference()}};
  const Selection holes = state.items(kHoles);
  if (!holes.isEmpty()) {
    query.insert(QStringLiteral("like"), holes.first().reference());
  }
  QJsonObject answer;
  try {
    answer = model.queryObject(query);
  } catch (const std::exception&) {
    return markers;
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("holes")).toArray()) {
    const QJsonObject hole = value.toObject();
    if (const std::optional<gp_Pnt> point = pointFrom(hole.value(QStringLiteral("world")))) {
      markers.push_back({QStringLiteral("Ø%1").arg(cmd::number(std::round(hole.value(QStringLiteral("diameter")).toDouble() * 100.0) / 100.0)),
                         *point});
      ++count;
    }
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

QJsonArray markersJson(const std::vector<PreviewMarker>& markers) {
  QJsonArray out;
  for (const PreviewMarker& marker : markers) {
    out.append(QJsonObject{{QStringLiteral("label"), marker.label}, {QStringLiteral("point"), build::pointJson(marker.point)}});
  }
  return out;
}

// A hole of the preview in words: "Hole 1: tapped M5, screw 16 mm", "Hole 1:
// existing hole, M5 thread"; a size and its unit on one line.
QString holeText(const QJsonObject& hole, int k) {
  const QString kind = str(hole, "kind");
  const QJsonObject existing = hole.value(QStringLiteral("existing")).toObject();
  QString what;
  if (!existing.isEmpty()) {
    const QString thread = str(existing, "thread");
    what = thread.isEmpty()
               ? unitsJoined(QObject::tr("existing hole, Ø%1 mm"), "1")
                     .arg(cmd::number(std::round(existing.value(QStringLiteral("diameter")).toDouble() * 100.0) / 100.0))
               : QObject::tr("existing hole, %1 thread").arg(thread);
  } else if (str(hole, "fit") == QStringLiteral("no_material")) {
    what = QObject::tr("past the edge of the face or over an opening");
  } else if (kind == QStringLiteral("drill")) {
    what = unitsJoined(QObject::tr("drilled Ø%1 mm"), "1")
               .arg(cmd::number(std::round(hole.value(QStringLiteral("drill")).toDouble() * 100.0) / 100.0));
  } else if (kind == QStringLiteral("tapped")) {
    what = QObject::tr("tapped %1").arg(str(hole, "thread"));
  } else if (kind == QStringLiteral("slot_nut")) {
    what = QObject::tr("a slot nut, no hole");
  } else if (kind == kRivetNut) {
    const QJsonObject nut = hole.value(kRivetNut).toObject();
    what = unitsJoined(QObject::tr("a rivet nut %1 for a %2 mm wall (grip %3 mm) in a Ø%4 mm hole"), "234")
               .arg(str(nut, "size"))
               .arg(cmd::number(std::round(nut.value(QStringLiteral("wall")).toDouble() * 100.0) / 100.0))
               .arg(str(nut, "grip"))
               .arg(cmd::number(std::round(hole.value(QStringLiteral("drill")).toDouble() * 100.0) / 100.0));
  } else {
    what = QObject::tr("no hole");
  }
  QString line = QObject::tr("Hole %1: %2").arg(k).arg(what);
  if (hole.value(QStringLiteral("screw_length")).isDouble()) {
    line += unitsJoined(QObject::tr(", screw %1 mm"), "1")
                .arg(cmd::number(hole.value(QStringLiteral("screw_length")).toDouble()));
  }
  return line;
}

// The Screw choice of a record's hardware: an ISO kind by its standard, a
// library's screw by its key (its row the one the record names, else any
// row of that screw); the default without one.
QString screwChoiceOf(const QJsonObject& hardware) {
  const QJsonObject part = hardware.value(QStringLiteral("screw_part")).toObject();
  if (part.isEmpty()) {
    const QString screw = str(hardware, "screw");
    return screw.isEmpty() ? QStringLiteral("iso4762") : screw;
  }
  QString any;
  for (const build::Part& screw : libraryScrews()) {
    const bool same = !str(part, "source").isEmpty()
                          ? screw.source == str(part, "source")
                          : screw.library == str(part, "library") && screw.component == str(part, "component");
    if (!same) {
      continue;
    }
    if (screw.config == str(part, "config")) {
      return screw.key;
    }
    if (any.isEmpty()) {
      any = screw.key;
    }
  }
  return any.isEmpty() ? QStringLiteral("iso4762") : any;
}

// A length in millimetres for the panel's texts, to a hundredth.
QString mmText(double value) {
  return cmd::number(std::round(value * 100.0) / 100.0);
}

// The component drawn where a preview puts it (mitcad#4533): its bodies
// where they are, moved as the answer's `moved` moves them, and left out
// where they are now, unless the mount leaves it there (a component
// mounted already gets a mounted copy: Shift+Mount's next side, whose
// ghost shows where the copy goes).
void drawMoved(const QJsonObject& answer, const QString& component, bool copies, const CommandContext& model,
               Inspection& result) {
  const QJsonArray moved = answer.value(QStringLiteral("moved")).toArray();
  const QString occurrence = str(answer, "occurrence");
  if (moved.size() != 3 || occurrence.isEmpty()) {
    return;
  }
  SelectionItem placed;
  placed.kind = SelectKind::Component;
  placed.owner = component;
  placed.occurrence = occurrence;
  TopoDS_Shape shape = model.itemShape(placed);
  if (shape.IsNull()) {
    shape = occurrenceBodies(model, occurrence);
  }
  if (shape.IsNull()) {
    return;
  }
  result.shape = shape.Moved(TopLoc_Location(trsfOf(moved)));
  std::vector<gp_Trsf> moves{trsfOf(moved)};
  // Count and Spacing (mitcad#4606): each copy drawn where it goes.
  const QJsonArray repeatCopies = answer.value(QStringLiteral("copies")).toArray();
  if (!repeatCopies.isEmpty()) {
    BRep_Builder builder;
    TopoDS_Compound all;
    builder.MakeCompound(all);
    builder.Add(all, result.shape);
    for (const QJsonValue& copy : repeatCopies) {
      const QJsonArray copyMoved = copy.toObject().value(QStringLiteral("moved")).toArray();
      if (copyMoved.size() == 3) {
        builder.Add(all, shape.Moved(TopLoc_Location(trsfOf(copyMoved))));
        moves.push_back(trsfOf(copyMoved));
      }
    }
    result.shape = all;
  }
  // Its bodies in their own looks (mitcad#6717).
  result.placed = placedBodiesOf(model, occurrence, moves);
  if (!copies) {
    result.hides = QStringList{occurrence};
  } else {
    // The mounted one stays in sight without its picks' highlight
    // (mitcad#4533): the ghost is the copy being placed.
    result.unhighlighted = QStringList{occurrence};
  }
}

// The component of a preview's answer drawn where it goes (mitcad#4533), not
// also where it is now (item 29), unless Mount leaves it there: a component
// mounted already gets a mounted copy (Shift+Mount's next side,
// build_mount's `copy`), the ghost showing where the copy goes.
void drawMount(const QJsonObject& answer, const CommandState& state, const CommandContext& model, Inspection& result) {
  const QString component = mountedComponent(state, model);
  const QJsonArray mounts = editing(state) ? QJsonArray() : mountsOf(model);
  const bool copies = std::any_of(mounts.cbegin(), mounts.cend(), [&component](const QJsonValue& mount) {
    return str(mount.toObject(), "component") == component;
  });
  drawMoved(answer, component, copies, model, result);
}

// A preview's holes marked by their numbers, and beside them the holes of
// the face its mount holes fit (mitcad#6892) by their diameters.
std::vector<PreviewMarker> holeMarkers(const QJsonObject& answer) {
  std::vector<PreviewMarker> markers;
  int k = 0;
  for (const QJsonValue& value : answer.value(QStringLiteral("holes")).toArray()) {
    ++k;
    const QJsonObject at = value.toObject().value(QStringLiteral("at")).toObject();
    if (const std::optional<gp_Pnt> point = pointFrom(at.value(QStringLiteral("origin")))) {
      markers.push_back({QString::number(k), *point});
    }
  }
  const QJsonArray matches =
      answer.value(QStringLiteral("on_face")).toObject().value(QStringLiteral("matches")).toArray();
  for (const QJsonValue& match : matches) {
    for (const QJsonValue& value : match.toObject().value(QStringLiteral("holes")).toArray()) {
      const QJsonObject hole = value.toObject();
      const std::optional<gp_Pnt> centre = pointFrom(hole.value(QStringLiteral("centre")));
      // A hole of several places once, and none under a number.
      if (centre && std::none_of(markers.cbegin(), markers.cend(), [&centre](const PreviewMarker& marker) {
            return marker.point.Distance(*centre) < 0.05;
          })) {
        markers.push_back({QStringLiteral("Ø%1").arg(cmd::number(
                               std::round(hole.value(QStringLiteral("diameter")).toDouble() * 100.0) / 100.0)),
                           *centre});
      }
    }
  }
  return markers;
}

// A preview on a flat face in the log: "mount Bracket on a face of Plate,
// edges 30 40, angle 0: drill M5, …" (UI tests).
QString faceLog(const QJsonObject& answer, const QStringList& holes) {
  const QJsonObject on = answer.value(QStringLiteral("on_face")).toObject();
  const QJsonArray distances = on.value(QStringLiteral("distances")).toArray();
  QString where = str(on, "measured_from");
  if (where != QStringLiteral("existing")) {
    where += QStringLiteral(" %1 %2").arg(mmText(distances.at(0).toDouble()), mmText(distances.at(1).toDouble()));
  }
  return QStringLiteral("mount %1 on a face of %2, %3, angle %4: %5")
      .arg(str(answer, "name"), str(answer, "target_name"), where,
           mmText(on.value(QStringLiteral("angle")).toDouble() * 180.0 / 3.14159265358979323846),
           holes.join(QStringLiteral(", ")));
}

// A mount hole past the face's edge or over an opening (mitcad#6892): Mount
// is not available, the panel says why and shows the holes while the
// pointer is over the message; of Count's copies the first that does not
// fit is named.
void blockMount(const QJsonObject& answer, Inspection& result) {
  const QJsonObject blocked = answer.value(QStringLiteral("blocked")).toObject();
  if (!blocked.isEmpty()) {
    QJsonArray places;
    for (const QJsonValue& hole : blocked.value(QStringLiteral("holes")).toArray()) {
      places.append(QJsonObject{
          {QStringLiteral("kind"), QStringLiteral("point")},
          {QStringLiteral("at"),
           hole.toObject().value(QStringLiteral("at")).toObject().value(QStringLiteral("origin"))}});
    }
    result.error = modelMessage(str(blocked, "message"));
    result.notices = QJsonArray{QJsonObject{{QStringLiteral("level"), QStringLiteral("error")},
                                            {QStringLiteral("message"), result.error},
                                            {QStringLiteral("places"), places}}};
    result.log += QStringLiteral("; blocked, %1 hole(s) off the face").arg(places.size());
    return;
  }
  const QJsonArray copies = answer.value(QStringLiteral("copies")).toArray();
  for (int k = 0; k < copies.size(); ++k) {
    const QString reason = str(copies[k].toObject(), "blocked");
    if (!reason.isEmpty()) {
      // The first one is mount 1 of the set.
      result.error = modelMessage(QStringLiteral("copy %1 does not fit: %2").arg(k + 2).arg(reason));
      result.log += QStringLiteral("; blocked, copy %1").arg(k + 2);
      return;
    }
  }
}

// A pick of a hole as build_mount_shaft's `hole`: its occurrence path from
// the Build host, its geometry and the click (in the host), which tells
// the end of a hole open at both ends. None when it is not in the host.
std::optional<QJsonObject> shaftHoleOf(const SelectionItem& item, const CommandState& state,
                                       const CommandContext& model) {
  const std::optional<QString> path = build::pathFromHost(item, model);
  if (!path) {
    return std::nullopt;
  }
  QJsonObject hole{{QStringLiteral("occurrence"), *path}, {QStringLiteral("geometry"), item.reference()}};
  if (const std::optional<gp_Pnt> point = build::pickPoint(kShaftHole, state, model)) {
    hole.insert(QStringLiteral("point"), build::pointJson(build::inHost(*point, model)));
  }
  return hole;
}

// build_mount_shaft's request (or its preview's) without a hole: the
// component, its round face (an edit keeps its record's), Depth, the
// joint, Flip and the clearance.
QJsonObject shaftRequest(const CommandState& state, const CommandContext& model) {
  QJsonObject request{{kComponent, mountedComponent(state, model)}};
  const Selection face = state.items(kFace);
  if (!editing(state) && !face.isEmpty()) {
    request.insert(QStringLiteral("shaft"), face.first().reference());
  }
  request.insert(QStringLiteral("depth"), state.expression(kShaftDepth));
  const QString joint = state.choice(kShaftJoint).isEmpty() ? QStringLiteral("revolute") : state.choice(kShaftJoint);
  request.insert(QStringLiteral("joint"), joint);
  if (joint == QStringLiteral("rigid") && cmd::nonZero(state, kShaftAngle)) {
    request.insert(QStringLiteral("angle"), state.expression(kShaftAngle));
  }
  if (state.checked(kShaftFlip)) {
    request.insert(QStringLiteral("flip"), true);
  }
  request.insert(QStringLiteral("clearance"), state.expression(kClearance));
  return request;
}

// The picked hole as the request's `hole`: none while no hole is picked,
// and none for an edit's hole kept from its record.
QJsonObject pickedShaftHole(const CommandState& state, const CommandContext& model) {
  const Selection holes = state.items(kShaftHole);
  if (holes.isEmpty() || keptHole(state)) {
    return QJsonObject();
  }
  return shaftHoleOf(holes.first(), state, model).value_or(QJsonObject());
}

// The preview of a shaft into a hole (mitcad#4605): with no hole picked the
// shaft stays where it is (docs/ui/view.md, "Placing a component"); the
// panel names the shaft's and the hole's diameters, the depth and the joint,
// and warns of a fit that is off.
Inspection inspectShaft(const CommandState& state, const CommandContext& model) {
  Inspection result;
  const QString component = mountedComponent(state, model);
  QJsonObject query = shaftRequest(state, model);
  query.insert(QStringLiteral("query"), QStringLiteral("build_mount_shaft_preview"));
  const QJsonObject hole = pickedShaftHole(state, model);
  const bool picked = !state.items(kShaftHole).isEmpty() || editing(state);
  if (!hole.isEmpty()) {
    query.insert(kHole, hole);
  }
  QJsonObject answer;
  try {
    answer = model.queryObject(query);
  } catch (const std::exception& error) {
    result.error = errorText(error);
    result.log = QStringLiteral("shaft not previewed: %1").arg(logname::text(modelText(error)));
    return result;
  }
  drawMoved(answer, component, false, model, result);
  QStringList lines;
  const QJsonValue shaft = answer.value(QStringLiteral("shaft_diameter"));
  const QJsonValue bore = answer.value(QStringLiteral("hole_diameter"));
  const double depth = answer.value(QStringLiteral("depth")).toDouble();
  std::vector<PreviewMarker> markers;
  if (answer.value(QStringLiteral("placed")).toBool()) {
    if (shaft.isDouble()) {
      lines << QObject::tr("A shaft of Ø%1 mm into a hole of Ø%2 mm")
                   .arg(mmText(shaft.toDouble()), mmText(bore.toDouble()));
    } else {
      lines << QObject::tr("Into a hole of Ø%1 mm").arg(mmText(bore.toDouble()));
    }
    if (std::abs(depth) < 1e-9) {
      lines << QObject::tr("Its end flush with the hole's mouth");
    } else if (depth > 0.0) {
      lines << QObject::tr("Its end %1 mm into the hole").arg(mmText(depth));
    } else {
      lines << QObject::tr("Its end %1 mm out of the hole").arg(mmText(-depth));
    }
    lines << (str(answer, "joint") == QStringLiteral("rigid") ? QObject::tr("Rigid in the hole")
                                                                : QObject::tr("Turns freely about its axis"));
    if (const std::optional<gp_Pnt> mouth = pointFrom(answer.value(QStringLiteral("mouth")))) {
      markers.push_back({QStringLiteral("Ø%1").arg(mmText(bore.toDouble())), *mouth});
    }
  }
  for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
    lines << warning.toString().toHtmlEscaped();
  }
  result.report = {{QStringLiteral("markers"), markersJson(markers)}};
  result.text = lines.join(QStringLiteral("<br>"));
  if (!picked) {
    result.viewHint = QObject::tr("Click a hole to put the shaft in: its round face or its rim");
    result.error = QObject::tr("Click the hole the shaft goes into.");
    result.asks = true;
  }
  result.log = answer.value(QStringLiteral("placed")).toBool()
                   ? QStringLiteral("shaft %1 into a hole Ø%2, depth %3, %4, %5 warning(s)")
                         .arg(str(answer, "name"), mmText(bore.toDouble()), mmText(depth), str(answer, "joint"))
                         .arg(answer.value(QStringLiteral("warnings")).toArray().size())
                   : QStringLiteral("shaft %1 waiting for its hole").arg(str(answer, "name"));
  // While it asks for the hole the inspection's own line says what it asks
  // ("Inspect Mount Component: asks: …"): what it waits with, for the UI
  // tests, in a line of its own.
  if (!picked) {
    qInfo().noquote() << QStringLiteral("Mount Component: before the hole's click: %1").arg(result.log);
  }
  return result;
}

// The record's angle as the panel's text: as written, a number in radians
// in degrees; 0° without one.
QString angleText(const QJsonValue& value) {
  if (value.isString()) {
    return value.toString();
  }
  const double degrees = value.isDouble() ? value.toDouble() * 180.0 / 3.14159265358979323846 : 0.0;
  return cmd::number(std::round(degrees * 1000.0) / 1000.0) + QChar(0x00B0);
}

// Fills the panel from a shaft mount (mitcad#4605): its component, its
// hole (when the view can show it), Depth, the joint, Angle, Flip and the
// clearance, as its record keeps them.
void loadShaft(const QJsonObject& entry, const QJsonObject& mount, CommandState& state, const CommandContext& model) {
  const QString component = str(entry, "component");
  state.setChecked(kHasSetup, true);
  SelectionItem placed;
  placed.kind = SelectKind::Component;
  placed.owner = component;
  placed.occurrence = build::rootPath(str(entry, "occurrence"), model);
  state.setItems(kComponent, Selection{placed});
  const QJsonObject hole = mount.value(kHole).toObject();
  QJsonValue holeGeometry;
  const QJsonObject target{{QStringLiteral("occurrence"), hole.value(QStringLiteral("occurrence"))},
                           {QStringLiteral("geometry"), hole.value(QStringLiteral("geometry"))}};
  if (const std::optional<SelectionItem> item = build::itemOfTarget(target, model)) {
    state.setItems(kShaftHole, Selection{*item});
    holeGeometry = item->reference();
  }
  state.setObject(kEdit, QJsonObject{{kComponent, component},
                                     {QStringLiteral("kind"), QStringLiteral("shaft")},
                                     {QStringLiteral("hole_geometry"), holeGeometry},
                                     {QStringLiteral("name"), str(entry, "name")}});
  state.setText(kShaftDepth, lengthText(mount.value(QStringLiteral("depth")), QStringLiteral("0 mm")));
  const QString joint = str(mount, "joint");
  state.setChoice(kShaftJoint, joint.isEmpty() ? QStringLiteral("revolute") : joint);
  state.setText(kShaftAngle, angleText(mount.value(QStringLiteral("angle"))));
  state.setChecked(kShaftFlip, mount.value(QStringLiteral("flip")).toBool());
  state.setText(kClearance, lengthText(mount.value(QStringLiteral("clearance")), QStringLiteral("0.5 mm")));
  qInfo().noquote() << QStringLiteral("Mount Component: editing the shaft mount of %1 (depth %2, %3, hole %4)")
                           .arg(component, state.text(kShaftDepth), state.choice(kShaftJoint),
                                holeGeometry.isNull() ? QStringLiteral("kept") : QStringLiteral("shown"));
}

// An edited mount's Holes In and its Position over holes that are there
// (mitcad#6892): `holesIn` is what its record keeps.
void loadFaceChoices(const QString& holesIn, CommandState& state, const CommandContext& model) {
  QString problem;
  std::optional<QJsonObject> request = mountRequest(state, model, problem);
  if (!request) {
    return;
  }
  request->insert(QStringLiteral("query"), QStringLiteral("build_mount_preview"));
  request->insert(kHole, QJsonObject{{QStringLiteral("kind"), QStringLiteral("none")}});
  request->remove(QStringLiteral("hardware"));
  request->remove(QStringLiteral("repeat"));
  QJsonObject answer;
  try {
    answer = model.queryObject(*request);
  } catch (const std::exception&) {
    return; // the preview says what is wrong
  }
  noteHolesIn(answer, state);
  if (state.checked(kHolesChoice) && !holesIn.isEmpty()) {
    state.setChoice(kHolesIn, holesIn);
  }
  if (!faceMount(state)) {
    return;
  }
  QJsonObject on = state.object(kFacePlace);
  const QJsonObject onFace = answer.value(QStringLiteral("on_face")).toObject();
  QJsonArray matches = onFace.value(QStringLiteral("matches")).toArray();
  state.setChoice(kMatch, kOffHoles);
  if (onExistingHoles(state)) {
    int found = -1;
    for (int k = 0; k < matches.size() && found < 0; ++k) {
      if (matches[k].toObject().value(QStringLiteral("existing")) == on.value(QStringLiteral("existing"))) {
        found = k;
      }
    }
    if (found < 0) {
      matches.prepend(QJsonObject{{QStringLiteral("existing"), on.value(QStringLiteral("existing"))},
                                  {kAngle, onFace.value(kAngle)}});
      found = 0;
    }
    state.setChoice(kMatch, QString::number(found));
  }
  on.insert(QStringLiteral("matches"), matches);
  state.setObject(kFacePlace, on);
}

// Fills the panel from the mount that made the feature edited (mitcad#4533;
// reference/build.md, "Editing a mount from its features"): its component and
// side, From, Offset, Across, Rotate, Flip, the profile's holes, the
// screws and their size, as its record keeps them.
void loadMount(const QJsonObject& def, CommandState& state, const CommandContext& model) {
  QJsonObject entry = mountMaking(str(def, "uid"), model);
  if (entry.isEmpty()) {
    return;
  }
  // A mount of a set (mitcad#4606): a copy of a repeated set opens the set,
  // its first mount's settings with its Count and Spacing, so that OK edits
  // the whole set (build_mount_edit with `repeat`); a set a pattern made has
  // no count or spacing along a profile to change, and its mounts are
  // edited one by one.
  const QJsonArray mounts = mountsOf(model);
  const QString copyOf = str(entry, "set");
  if (!copyOf.isEmpty()) {
    for (const QJsonValue& value : mounts) {
      const QJsonObject lead = value.toObject();
      if (str(lead, "component") == copyOf &&
          lead.value(QStringLiteral("mount")).toObject().value(QStringLiteral("repeat")).isObject()) {
        qInfo().noquote() << QStringLiteral("Mount Component: %1 is a copy of the repeated set of %2: editing the set")
                                 .arg(str(entry, "component"), copyOf);
        entry = lead;
        break;
      }
    }
  }
  const QString leadUid = str(entry, "set").isEmpty() ? str(entry, "component") : str(entry, "set");
  int members = 0;
  for (const QJsonValue& value : mounts) {
    if (str(value.toObject(), "set") == leadUid) {
      ++members;
    }
  }
  const QJsonObject repeat = entry.value(QStringLiteral("mount")).toObject().value(QStringLiteral("repeat")).toObject();
  const bool patternSet = (members > 0 || !str(entry, "set").isEmpty()) && repeat.isEmpty();
  const int count = repeat.isEmpty() ? 1 : std::max(1, repeat.value(kCount).toInt(1));
  state.setText(kCount, QString::number(count));
  if (!repeat.isEmpty()) {
    state.setText(kSpacing, lengthText(repeat.value(QStringLiteral("distance")), QStringLiteral("100 mm")));
  }
  const QJsonObject mount = entry.value(QStringLiteral("mount")).toObject();
  // A shaft in a hole (mitcad#4605): its own fields.
  if (str(mount, "kind") == QStringLiteral("shaft")) {
    loadShaft(entry, mount, state, model);
    return;
  }
  const QString component = str(entry, "component");
  state.setChecked(kHasSetup, true);
  SelectionItem placed;
  placed.kind = SelectKind::Component;
  placed.owner = component;
  placed.occurrence = build::rootPath(str(entry, "occurrence"), model);
  state.setItems(kComponent, Selection{placed});
  // The side as its pick was kept: the profile's occurrence and face.
  QJsonObject at = mount.value(QStringLiteral("at")).toObject();
  // A path kept as its steps reads as one written with slashes.
  if (const QJsonValue steps = at.value(QStringLiteral("occurrence")); steps.isArray()) {
    QStringList path;
    for (const QJsonValue& step : steps.toArray()) {
      path << step.toString();
    }
    at.insert(QStringLiteral("occurrence"), path.join(QLatin1Char('/')));
  }
  QJsonValue sideGeometry;
  const std::optional<SelectionItem> side = build::itemOfTarget(at, model);
  if (side) {
    state.setItems(kSide, Selection{*side});
    state.setObject(kFaceItem, keptItem(*side));
    sideGeometry = side->reference();
  }
  // Where it lies on a flat face (mitcad#6892), as its record keeps it.
  const QJsonObject place = mount.value(QStringLiteral("place")).toObject();
  const QJsonArray existing = mount.value(QStringLiteral("existing")).toArray();
  const QString center = str(mount, "center");
  if (!existing.isEmpty() || !center.isEmpty() || place.value(QStringLiteral("edge1")).isObject()) {
    QJsonObject on{{QStringLiteral("measured"), !existing.isEmpty() ? QStringLiteral("existing")
                                                : !center.isEmpty() ? center
                                                                    : QStringLiteral("edges")}};
    if (!existing.isEmpty()) {
      on.insert(QStringLiteral("existing"), existing);
    } else if (center.isEmpty()) {
      on.insert(QStringLiteral("edge1"), place.value(QStringLiteral("edge1")));
      on.insert(QStringLiteral("edge2"), place.value(QStringLiteral("edge2")));
    }
    state.setObject(kFacePlace, on);
    showReferences(on, at, state, model);
  }
  state.setText(kDistance1, lengthText(place.value(QStringLiteral("offset1")), QStringLiteral("0 mm")));
  state.setText(kDistance2, lengthText(place.value(QStringLiteral("offset2")), QStringLiteral("0 mm")));
  state.setText(kAngle, angleText(place.value(kAngle)));
  // Without a face to show, the record's place and side frame stand for
  // the side until another is clicked (keptSide).
  state.setObject(kEdit, QJsonObject{{kComponent, component},
                                     {kSide, mount.value(kSide)},
                                     {QStringLiteral("at"), at},
                                     {QStringLiteral("side_geometry"), sideGeometry},
                                     {QStringLiteral("name"), str(entry, "name")},
                                     {kCount, count},
                                     {QStringLiteral("pattern_set"), patternSet}});
  if (members > 0 || patternSet) {
    qInfo().noquote() << QStringLiteral("Mount Component: the set of %1, %2 mount(s), %3")
                             .arg(leadUid)
                             .arg(members + 1)
                             .arg(patternSet ? QStringLiteral("mounted by a pattern: Count hidden")
                                             : QStringLiteral("repeated along its profile"));
  }
  qInfo().noquote() << QStringLiteral("Mount Component: the edited mount's side %1")
                           .arg(side ? QStringLiteral("picked again from its record")
                                     : QStringLiteral("kept as its record names it"));
  const QString from = str(at, "from");
  state.setChoice(kFrom, from.isEmpty() ? QStringLiteral("a") : from);
  state.setText(kOffset, lengthText(at.value(kOffset), QStringLiteral("0 mm")));
  state.setText(kAcross, lengthText(mount.value(kAcross), QStringLiteral("0 mm")));
  state.setChoice(kRotate, turnChoice(mount.value(kRotate)));
  state.setChecked(kFlip, mount.value(kFlip).toBool());
  // The profile's holes.
  const QJsonObject hole = mount.value(kHole).toObject();
  const QString kind = str(hole, "kind");
  state.setChoice(kHole, kind.isEmpty() ? QStringLiteral("auto") : kind);
  const QString depth = str(hole, "depth");
  state.setChoice(kDepth, depth.isEmpty() ? QStringLiteral("first_wall") : depth);
  state.setText(kDistance, lengthText(hole.value(kDistance), QStringLiteral("10 mm")));
  const QJsonObject nut = hole.value(kRivetNut).toObject();
  if (!str(nut, "head").isEmpty()) {
    state.setChoice(kRivetHead, str(nut, "head"));
  }
  if (!str(nut, "material").isEmpty()) {
    state.setChoice(kRivetMaterial, str(nut, "material"));
  }
  // The screws, and the size they and the holes were given.
  const QJsonValue hardwareValue = mount.value(QStringLiteral("hardware"));
  const QJsonObject hardware = hardwareValue.toObject();
  QString size = str(hardware, "size");
  if (size.isEmpty()) {
    size = !str(nut, "size").isEmpty() ? str(nut, "size") : str(hole, "thread");
  }
  state.setChoice(kSize, size.isEmpty() ? kSizeAuto : sizeChoice(size));
  state.setChecked(kScrews, hardwareValue.isObject());
  if (hardwareValue.isObject()) {
    // The libraries' screws, which the panel reads at its start (not for
    // an edit): the record's screw is one of them (screwChoiceOf).
    screwCatalog().refreshScrews(model);
    state.setChoice(kScrew, screwChoiceOf(hardware));
    state.setChecked(kWasher, hardware.value(kWasher).toBool());
    state.setChecked(kNut, hardware.value(kNut).toBool());
    state.setText(kLength, lengthText(hardware.value(kLength), QStringLiteral("0 mm")));
  }
  // Rivet nut is offered where no slot lies under the holes.
  state.setChecked(kSideHasSlot, slotUnderHoles(state, model));
  // Whose the holes are, and the places over holes that are there
  // (mitcad#6892), as the model tells them of the mount.
  loadFaceChoices(str(mount, "holes_in"), state, model);
  qInfo().noquote() << QStringLiteral("Mount Component: editing the mount of %1 (%2 from %3, %4 hole(s), %5)")
                           .arg(component, state.text(kOffset), state.choice(kFrom), state.choice(kHole),
                                hardwareValue.isObject() ? QStringLiteral("screws") : QStringLiteral("no screws"));
}

// The libraries' screws read for the Screw choice (mitcad#4533), and the
// choices logged: a new mount's, and a copy's of an edited one.
void readScrews(const CommandState& state, const CommandContext& model) {
  screwCatalog().refreshScrews(model);
  QStringList labels;
  for (const auto& choice : screwKinds(state)) {
    labels << choice.second;
  }
  qInfo().noquote() << QStringLiteral("Mount Component: Screw choices: %1").arg(labels.join(QStringLiteral("; ")));
}

// The edit of a mount goes on as a new mount of the same component (Shift +
// click on Mount, mitcad#7314): the side or the face and what the record
// kept of it go, so that the next one clicked is the copy's; From, Hole and
// a face's distances then follow the click as for any new mount. The
// component stays with its setup, and so do Offset, Across, Rotate, Flip,
// Angle, Count, Spacing, the holes and the screws as the panel has them.
void copyMount(CommandState& state, const CommandContext& model) {
  const QJsonObject edit = state.object(kEdit);
  state.setObject(kEdit, QJsonObject());
  state.setItems(kSide, Selection());
  clearFacePlace(state);
  state.setChecked(kSideHasSlot, false);
  readScrews(state, model);
  qInfo().noquote() << QStringLiteral("Mount Component: a copy of %1 next, %2 along the side")
                           .arg(str(edit, "component"))
                           .arg(repeatCount(state));
}

} // namespace

QString mountFeatureOfItem(const SelectionItem& item, const CommandContext& context) {
  const QJsonArray mounts = mountsOf(context);
  if (mounts.isEmpty()) {
    return QString();
  }
  // The components on the item's path, from the root down.
  QStringList components;
  if (item.kind == SelectKind::Component && !item.owner.isEmpty()) {
    components << item.owner;
  }
  components << build::OccurrenceComponents(context).along(item.occurrence);
  for (const QJsonValue& value : mounts) {
    const QJsonObject mount = value.toObject();
    const QString joint = str(mount, "joint");
    if (joint.isEmpty()) {
      continue;
    }
    // The mounted component, or a screw, washer or nut its mount added.
    const QJsonArray adds = mount.value(QStringLiteral("adds")).toArray();
    for (const QString& component : components) {
      if (!component.isEmpty() && (component == str(mount, "component") || adds.contains(component))) {
        return joint;
      }
    }
  }
  return QString();
}

CommandDef buildMountCommand(DocumentHost& host, const CommandContext& context, MountScrewPicker screwPicker) {
  CommandDef def;
  def.id = QStringLiteral("build.mount");
  def.name = QObject::tr("Mount Component");
  def.icon = QStringLiteral("build-mount");
  def.tooltip = QObject::tr("Puts a component on a face or a profile with its holes, or a shaft in a hole");
  def.keywords = {QStringLiteral("mount"),   QStringLiteral("bracket"), QStringLiteral("motor"),
                  QStringLiteral("plate"),   QStringLiteral("holes"),   QStringLiteral("screws"),
                  QStringLiteral("profile"), QStringLiteral("build"),   QStringLiteral("shaft"),
                  QStringLiteral("rod"),     QStringLiteral("pin"),     QStringLiteral("face")};
  def.inputs = {
      // Where the component comes from (mitcad#4374): the design, a library
      // part inserted as a copy, or a download of Component from Web; the
      // inserted one is then the Component, set up in this panel.
      choiceInput(kSource, QObject::tr("Source"), kSources, kSourceDesign)
          .withOnChange([&host](CommandState& state, const CommandContext& model) {
            const QString source = state.choice(kSource);
            if (source == kSourceDesign) {
              return;
            }
            state.setChoice(kSource, kSourceDesign);
            if (source == QStringLiteral("web")) {
              host.openComponentWebForMount();
              return;
            }
            const QString path = host.insertLibraryCopyForMount();
            if (path.isEmpty()) {
              return;
            }
            SelectionItem item;
            item.kind = SelectKind::Component;
            item.occurrence = path;
            item.owner = build::componentAt(path, model);
            state.setItems(kComponent, Selection{item});
            noteSetup(item, state, model);
          })
          // A row of icon buttons (mitcad#4533; docs/ui-conventions.md).
          .withChoiceIcons(kSourceIcons)
          // Not while a mount is edited: its component stays.
          .withVisible([](const CommandState& state) { return !editing(state); })
          .withTooltip(QObject::tr("In the design: click it; From Library… and From Web… bring one in first")),
      // The Component, then its setup picks while it has none, then the
      // side: the keyboard goes to the values only once the side is picked
      // (mitcad#4533).
      selectionInput(kComponent, QObject::tr("Component"), SelectKind::Body | SelectKind::Face | SelectKind::Component,
                     1, 1)
          .withOnPick([](const SelectionItem& item, CommandState& state,
                         const CommandContext& model) { noteSetup(item, state, model); },
                      false) // not kept: once full, the next click goes to Place On
          // One brought in From Web… comes preselected: its setup known.
          .withOnPickPreselected()
          // A mount edited keeps its component (mitcad#4533).
          .withVisible([](const CommandState& state) { return !editing(state); })
          .withTooltip(QObject::tr("Click the component to mount: a bracket, a motor, a plate")),
      selectionInput(kFace, QObject::tr("Mount Face"), SelectKind::Face, 1, 1)
          .withMissingText([](const CommandState&, const CommandContext&) {
            return mountFacePrompt();
          })
          .withVisible(picksSetup)
          .withOnPick([&host](const SelectionItem&, CommandState& state, const CommandContext& model) {
            // A round face: a shaft into a hole (mitcad#4605), no holes of
            // its own; the next click goes to a hole anywhere.
            if (shaftMount(state)) {
              state.setItems(kHoles, Selection());
              host.endMountIsolation();
              qInfo().noquote() << QStringLiteral("Mount Component: a round mount face: a shaft into a hole");
              return;
            }
            // Its holes of the most common size picked with it (mitcad#4533).
            const Selection holes = holesOnFace(state, model, QJsonValue(), true);
            state.setItems(kHoles, holes);
            qInfo().noquote() << QStringLiteral("Mount Component: mount face picked, %1 hole(s) of its most common size")
                                     .arg(holes.size());
            if (setupPicked(state)) {
              host.endMountIsolation();
            }
          })
          .withTooltip(QObject::tr("Its flat face that lies on the other component, or a round face: a shaft into a "
                                   "hole")),
      selectionInput(kHoles, QObject::tr("Mount Holes"), SelectKind::Edge | SelectKind::Face, 1, 64)
          .withMissingText([](const CommandState&, const CommandContext&) {
            return QObject::tr("Click its mount holes");
          })
          .withVisible([](const CommandState& state) { return picksSetup(state) && profileMount(state); })
          .withOnPick([&host](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            Selection holes = state.items(kHoles);
            const bool first = holes.size() == 1;
            // A slot's whole rim, one hole at its centre (mitcad#4533).
            for (const SelectionItem& edge : slotRim(item, model)) {
              if (!holes.contains(edge)) {
                holes.append(edge);
              }
            }
            state.setItems(kHoles, holes);
            // The first hole picks the others of its size on the face.
            if (first) {
              for (const SelectionItem& like : holesOnFace(state, model, item.reference(), false)) {
                if (!holes.contains(like)) {
                  holes.append(like);
                }
              }
              state.setItems(kHoles, holes);
            }
            qInfo().noquote() << QStringLiteral("Mount Component: %1 mount hole pick(s)").arg(holes.size());
            if (setupPicked(state)) {
              host.endMountIsolation();
            }
          })
          .withTooltip(QObject::tr("Its holes on that face: a rim, a hole's wall or a slot's edge; "
                                   "same-size holes are marked")),
      // A shaft into a hole (mitcad#4605): the hole, then how it sits.
      // No minimum: the preview asks for the hole, and an edit's hole may be
      // its record's alone.
      // Mount Face keeps its picks (onPick's keepOnRepick), so the hole
      // takes the next click once the round face shows it.
      selectionInput(kShaftHole, QObject::tr("Hole"), SelectKind::Face | SelectKind::Edge, 0, 1)
          .withVisible(shaftMount)
          .withActiveWhenShown()
          .withMissingText([](const CommandState& state, const CommandContext&) {
            // An edit's hole is its record's: the plain prompt there.
            return editing(state) ? QString()
                                  : QObject::tr("Click a hole to put the shaft in: its round face or its rim");
          })
          // Any face, so that a click on a flat one says what to click; only
          // a round one is taken (onPick).
          .withAccepts([](const SelectionItem& item) { return item.kind == SelectKind::Face || roundItem(item); })
          .withRefusedHint([](const SelectionItem& item, const CommandState&) {
            return roundItem(item) ? QString() : QObject::tr("Click a hole: its round face or its rim.");
          })
          .withOnPick([&host](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            if (!roundItem(item)) {
              state.setItems(kShaftHole, Selection());
              qInfo().noquote() << QStringLiteral("Mount Component: Hole: %1 not taken: no hole")
                                       .arg(item.logDescription());
              host.showStatus(QObject::tr("Click a hole: its round face or its rim."), NoticeLevel::Hint);
              return;
            }
            build::recordPick(kShaftHole, item, state, model);
            qInfo().noquote() << QStringLiteral("Mount Component: the shaft's hole picked (%1)").arg(item.geometry);
          })
          .withTooltip(QObject::tr("The hole the shaft goes into: its round face or its rim")),
      valueInput(kShaftDepth, QObject::tr("Depth"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible(shaftMount)
          .withTooltip(QObject::tr("How far its end goes into the hole past the mouth; 0: flush")),
      choiceInput(kShaftJoint, QObject::tr("Joint"), kShaftJoints, QStringLiteral("revolute"))
          .withVisible(shaftMount)
          .withTooltip(QObject::tr("Turns freely about its axis, or Rigid at the Angle")),
      valueInput(kShaftAngle, QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0") + QChar(0x00B0))
          .withVisible([](const CommandState& state) {
            return shaftMount(state) && state.choice(kShaftJoint) == QStringLiteral("rigid");
          })
          .withTooltip(QObject::tr("Its turn about its axis")),
      checkInput(kShaftFlip, QObject::tr("Flip"))
          .withVisible(shaftMount)
          .withTooltip(QObject::tr("The round face's other end into the hole")),
      valueInput(kClearance, QObject::tr("Clearance"), ValueKind::Length, QStringLiteral("0.5 mm"))
          .withVisible(shaftMount)
          .withTooltip(QObject::tr("How much smaller than the hole the shaft may be without a warning")),
      // Shown once the component's setup is there or picked: then the next
      // click goes to it.
      selectionInput(kSide, QObject::tr("Place On"), SelectKind::Face | SelectKind::Edge, 1, 1)
          .withMissingText([](const CommandState&, const CommandContext&) { return placeOnPrompt(); })
          // Hidden in an edit whose side only its record keeps
          // (keptSide): nothing to show, and nothing missing; hidden for a
          // shaft (mitcad#4605).
          .withVisible([](const CommandState& state) {
            return (state.checked(kHasSetup) || setupPicked(state)) && !keptSide(state) && profileMount(state);
          })
          // Any flat face (mitcad#6892); on one, also a straight edge of
          // its body: the reference it runs with most nearly.
          .withAccepts([](const SelectionItem& item) { return flatFace(item) || cmd::isLine(item); })
          .withPickRule(
              [](const CommandState& state) {
                return faceMount(state) ? SelectFilter(SelectKind::Face | SelectKind::Edge)
                                        : SelectFilter(SelectKind::Face);
              },
              [](const SelectionItem& item, const CommandState& state) {
                return flatFace(item) || (faceMount(state) && edgeOfFace(item, state));
              })
          .withRefusedHint([](const SelectionItem& item, const CommandState&) {
            return item.kind == SelectKind::Face && !flatFace(item) ? QObject::tr("Click a flat face.") : QString();
          })
          // Not a face out of sight through a round one (mitcad#7314).
          .withRefusedFaceHides()
          // Its highlight under the component, never over it (mitcad#4533).
          .withoutThroughCopy()
          .withOnPick([&host](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            if (item.kind == SelectKind::Edge) {
              // A reference: Place On keeps the face it is on.
              const SelectionItem face = itemOfKept(state.object(kFaceItem));
              state.setItems(kSide, face.isValid() ? Selection{face} : Selection());
              if (!measureFromEdge(item, -1, state, model)) {
                host.showStatus(notMeasured(), NoticeLevel::Hint);
              }
              return;
            }
            state.setObject(kFaceItem, keptItem(item));
            build::recordPick(kSide, item, state, model);
            // On a flat face, or a side of a profile (mitcad#6892).
            placeOnPick(item, state, model);
            if (faceMount(state)) {
              state.setChecked(kSideHasSlot, false);
              return;
            }
            // From the end nearest the click; the Offset as it is (0, or
            // what was typed).
            const QString from = nearestEnd(state, model);
            if (!from.isEmpty()) {
              state.setChoice(kFrom, from);
              qInfo().noquote() << QStringLiteral("Mount Component: from %1, the end nearest the click").arg(from);
            }
            // Rivet nut is offered where no slot lies under the holes.
            const bool slot = slotUnderHoles(state, model);
            state.setChecked(kSideHasSlot, slot);
            if (slot && rivetNuts(state)) {
              state.setChoice(kHole, QStringLiteral("auto"));
            }
            qDebug().noquote() << QStringLiteral("Mount Component: %1 under the holes")
                                      .arg(slot ? QStringLiteral("a slot") : QStringLiteral("no slot"));
          })
          .withOnChange([](CommandState& state, const CommandContext&) {
            // Emptied: nothing is left of where it was.
            if (state.items(kSide).isEmpty() && !keptSide(state)) {
              state.setObject(kFacePlace, QJsonObject());
              state.setChecked(kHolesChoice, false);
            }
          })
          .withShiftClickApplies()
          //: %1 a modifier's name: "Shift+click mounts at once".
          .withTooltip(QObject::tr("Click a flat face or a side of a profile; %1+click mounts at once")
                           .arg(nativeModifierText(Qt::ShiftModifier))),
      // On a flat face (mitcad#6892): over holes that are there, or two
      // distances from its edges, its middle or its center, and an angle.
      choiceInput(kMatch, QObject::tr("Position"), cmd::Choices{{kOffHoles, kOffHolesLabel}},
                  kOffHoles)
          .withChoices(matchChoices)
          .withVisible([](const CommandState& state) {
            return faceMount(state) && !state.object(kFacePlace).value(QStringLiteral("matches")).toArray().isEmpty();
          })
          .withOnChange(chooseMatch)
          .withTooltip(QObject::tr("Where its mount holes lie over holes that are there: the screws go into those")),
      referenceInput(0, host),
      valueInput(kDistance1, QObject::tr("Distance 1"), ValueKind::Length, QStringLiteral("0 mm"))
          .withPreviewManipulator(distanceHandle(0))
          .withBesidePrevious()
          .withVisible(distancesShown)
          .withTooltip(QObject::tr("From Reference 1 to the middle of the mount holes")),
      referenceInput(1, host),
      valueInput(kDistance2, QObject::tr("Distance 2"), ValueKind::Length, QStringLiteral("0 mm"))
          .withPreviewManipulator(distanceHandle(1))
          .withBesidePrevious()
          .withVisible(distancesShown)
          .withTooltip(QObject::tr("From Reference 2 to the middle of the mount holes")),
      valueInput(kAngle, QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0") + QChar(0x00B0))
          .withPreviewManipulator(angleHandle)
          .withVisible(angleTyped)
          .withTooltip(QObject::tr("Turns it on the face; 0 is along the face's longest straight edge")),
      // The rows of a mount on a profile's side, hidden for a shaft
      // (mitcad#4605).
      choiceInput(kFrom, QObject::tr("From"), kFroms, QStringLiteral("a"))
          .withVisible(sideMount)
          .withTooltip(QObject::tr("The end the Offset is measured from; a click on the side takes the nearest")),
      valueInput(kOffset, QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible(sideMount)
          .withTooltip(QObject::tr("Along the profile, to the component's near side from End A or End B")),
      valueInput(kAcross, QObject::tr("Across"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible(sideMount)
          .withTooltip(QObject::tr("Across the side from its middle")),
      choiceInput(kRotate, QObject::tr("Rotate"), kTurns, QStringLiteral("0"))
          .withVisible(sideMount)
          .withTooltip(QObject::tr("Turns the component in quarter turns about the side's normal")),
      checkInput(kFlip, QObject::tr("Flip"))
          .withVisible(sideMount)
          .withTooltip(QObject::tr("End for end along the profile")),
      // Copies along the same side (mitcad#4606): build_mount's `repeat`,
      // each copy its own component, mount, holes and screws.
      valueInput(kCount, QObject::tr("Count"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(1)
          .withVisible(repeatShown)
          .withTooltip(QObject::tr("How many to mount in a row, this one first; each copy has its own holes")),
      valueInput(kSpacing, QObject::tr("Spacing"), ValueKind::Length, QStringLiteral("100 mm"))
          .withVisible(repeats)
          .withTooltip(QObject::tr("From one to the next: along the profile, or along Reference 1 on a face")),
      choiceInput(kHole, QObject::tr("Hole"), kHoleKinds, QStringLiteral("auto"))
          .withVisible(profileMount)
          .withChoiceOffered(holeKindOffered)
          .withChoiceIcons(kHoleIcons)
          .withTooltip(QObject::tr("Auto: uses a hole that is there, a slot nut over a slot, else drills; "
                                   "Rivet nut: in a wall")),
      // Whose the holes are (mitcad#6892): asked only of a component placed
      // more than once that is not linked.
      choiceInput(kHolesIn, QObject::tr("Holes In"), kHolesIns, QStringLiteral("occurrence"))
          .withVisible([](const CommandState& state) {
            return profileMount(state) && state.checked(kHolesChoice) && state.choice(kHole) != QStringLiteral("none");
          })
          .withTooltip(QObject::tr("Which occurrences of the component it is mounted on get the holes")),
      choiceInput(kRivetHead, QObject::tr("Head"), kRivetHeads, QStringLiteral("flat"))
          .withVisible([](const CommandState& state) { return rivetNuts(state) && profileMount(state); })
          .withTooltip(QObject::tr("The rivet nut's head: a flat collar or a thin reduced one")),
      choiceInput(kRivetMaterial, QObject::tr("Material"), kRivetMaterials, QStringLiteral("steel"))
          .withVisible([](const CommandState& state) { return rivetNuts(state) && profileMount(state); })
          .withTooltip(QObject::tr("What the rivet nuts set in the tube's wall are made of")),
      choiceInput(kDepth, QObject::tr("Depth"), kDepths, QStringLiteral("first_wall"))
          .withChoiceIcons(kDepthIcons)
          .withVisible([](const CommandState& state) { return !rivetNuts(state) && profileMount(state); })
          .withTooltip(QObject::tr("How deep the holes go: through the first wall, through the whole body, or "
                                   "the Distance")),
      valueInput(kDistance, QObject::tr("Distance"), ValueKind::Length, QStringLiteral("10 mm"))
          .withVisible([](const CommandState& state) { return !rivetNuts(state) && profileMount(state); })
          .withTooltip(QObject::tr("How deep the holes go from the face")),
      checkInput(kScrews, QObject::tr("Screws"))
          .withVisible(profileMount)
          .withTooltip(QObject::tr("Library screws in the holes, their length chosen for the component and hole")),
      // The ISO kinds, then the component libraries' screws (mitcad#4533).
      choiceInput(kScrew, QObject::tr("Screw"), kScrewKinds, QStringLiteral("iso4762"))
          .withVisible(screwsShown)
          .withChoices(screwKinds)
          // The screw chosen as a tile, the component picker behind "…"
          // (mitcad#4533, as Build's parts): a library's screw is taken in
          // its row of the size and the length the model works out.
          .withChoiceTile([screwPicker](const CommandState& state) {
            const QString screw = state.choice(kScrew);
            build::Part part;
            const bool iso = std::any_of(kScrewKinds.begin(), kScrewKinds.end(),
                                         [&screw](const auto& choice) { return choice.first == screw; });
            if (iso || !screwCatalog().find(screw, part)) {
              return ChoiceTile{QImage(), cmd::shownLabel(kScrewKinds, screw), QObject::tr("ISO screw")};
            }
            return ChoiceTile{screwPicker.thumbnail ? screwPicker.thumbnail(part) : QImage(), part.name,
                              QObject::tr("Sized to the holes; its length worked out")};
          })
          .withButton(QStringLiteral("…"), QObject::tr("Opens the component picker: the library screws as pictures"),
                      [screwPicker](const CommandState& state, const CommandContext&) {
                        if (screwPicker.ask) {
                          screwPicker.ask(pickerScrews(), state.choice(kScrew));
                        }
                      })
          .withTooltip(QObject::tr("An ISO screw, or a screw from your component libraries")),
      // The screws' size (mitcad#4533): Auto, the ISO 273 size the
      // component's hole is a clearance of. Shown without Screws too: the
      // holes and the rivet nuts have it (mitcad#8193).
      choiceInput(kSize, QObject::tr("Size"), kSizes, kSizeAuto)
          .withVisible(profileMount)
          .withTooltip(QObject::tr("Auto: the size the component's holes clear; "
                                   "or a size for the holes and screws")),
      checkInput(kWasher, QObject::tr("Washer"), true)
          .withVisible(screwsShown)
          .withTooltip(QObject::tr("A washer under each screw's head; none under a countersunk head")),
      checkInput(kNut, QObject::tr("Nut"))
          .withVisible(screwsShown)
          .withTooltip(QObject::tr("A nut behind a drilled hole")),
      valueInput(kLength, QObject::tr("Screw Length"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible(screwsShown)
          .withTooltip(QObject::tr("0: the next standard length up from what the screw needs")),
  };
  // On any body's flat face (mitcad#6892), not only on a profile.
  def.enabled = [&context] { return cmd::hasBodies(context) || build::hasBuildParts(context); };
  // A mount is edited later (mitcad#4533): a double-click on any feature
  // it made (its joint, points and holes) opens this panel with its
  // settings, and OK changes it with build_mount_edit. Holes, points and
  // joints made otherwise keep their own panels; the timeline keeps the
  // features as they are.
  def.editsMade = [&context](const QJsonObject& feature) {
    const QString type = str(feature, "type");
    if (type != QStringLiteral("hole") && type != QStringLiteral("construction_point") &&
        type != QStringLiteral("construction_plane") && type != QStringLiteral("joint")) {
      return false;
    }
    // A mount's hole stands at a point of its own, on a side frame (`plane`
    // `{"mount": …}`), on a face or on the assembly's plane of the mount
    // (mitcad#6892): other holes are not asked about.
    if (type == QStringLiteral("hole")) {
      const QJsonObject at =
          feature.value(QStringLiteral("placement")).toObject().value(QStringLiteral("at")).toObject();
      if (!at.value(QStringLiteral("plane")).toObject().contains(QStringLiteral("mount")) &&
          !at.contains(QStringLiteral("point"))) {
        return false;
      }
    }
    return !mountMaking(str(feature, "uid"), context).isEmpty();
  };
  def.load = loadMount;
  // The mount is changed where it is: no rollback of the timeline.
  def.editInPlace = true;
  // Its load asks the model; the features' hover text stays their own.
  def.loadForHover = false;
  def.okLabel = QObject::tr("Mount");
  // Mount places the component and closes the panel (mitcad#4533).
  def.repeats = false;
  // Shift + click on Mount keeps the panel for the next one: the same
  // component and settings, the next side click mounts it again
  // (mitcad#4533; CommandDef::okAgainKeepsPanel).
  def.okAgain = true;
  def.okAgainKeepsPanel = true;
  // In the edit of a mount on a profile (not of a shaft in a hole) it
  // leaves the mount as it is and asks for the side of its copy
  // (mitcad#7314); from there on the panel is a new mount's.
  def.editCopy.offered = profileMount;
  def.editCopy.begin = copyMount;
  //: %1 a key's name, such as Enter, %2 a modifier's name, such as Shift.
  def.editCopy.tooltip = QObject::tr("Mount (%1; %2-click: leave it as it is and mount a copy on another side)")
                             .arg(nativeKeyText(Qt::Key_Return), nativeModifierText(Qt::ShiftModifier));
  // The libraries' screws for Screw (mitcad#4533), and the choices logged.
  def.init = [](CommandState& state, const CommandContext& model) { readScrews(state, model); };
  def.previewMarkers = markersOfReport;
  // The view goes to a component whose face is asked for, and back
  // (mitcad#7326); it and the isolation for the setup picks end with the
  // panel.
  // The component picker of a hidden Screw closes, so that no screw is
  // chosen there while Screws is off (mitcad#8193).
  def.inputsFollowed = [&host, screwPicker](const CommandState& state, const CommandContext& model) {
    followMountPicks(host, state, model);
    if (!screwsShown(state) && screwPicker.close) {
      screwPicker.close();
    }
  };
  def.ended = [&host](bool) {
    host.endMountView();
    host.endMountIsolation();
  };
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    // A shaft into a hole (mitcad#4605).
    if (shaftMount(state)) {
      return inspectShaft(state, model);
    }
    Inspection result;
    int found = 0;
    const std::vector<PreviewMarker> setup = setupMarkers(state, model, found);
    // A component without its setup: its face, then its holes (mitcad#4533).
    if (!state.checked(kHasSetup) && !mountedComponent(state, model).isEmpty()) {
      if (state.items(kFace).isEmpty()) {
        result.viewHint = mountFacePrompt();
        result.error = QObject::tr("Pick the component's mount face.");
        result.asks = true;
        result.log = QStringLiteral("setup: waiting for the face");
        return result;
      }
      if (state.items(kHoles).isEmpty()) {
        result.report = {{QStringLiteral("markers"), markersJson(setup)}};
        result.viewHint = QObject::tr("Click its mount holes");
        result.error = QObject::tr("Pick the component's mount holes.");
        result.asks = true;
        result.log = QStringLiteral("setup: face, %1 hole(s) on it").arg(found);
        return result;
      }
    }
    QString problem;
    const std::optional<QJsonObject> request = mountRequest(state, model, problem);
    if (!request) {
      result.viewHint = problem;
      result.error = problem;
      result.asks = true;
      result.log = QStringLiteral("waiting: %1").arg(logname::text(problem));
      return result;
    }
    // With the setup still to be made, the preview reads its picks
    // (mountRequest's `setup`), and Mount makes it first.
    QJsonObject query = *request;
    query.insert(QStringLiteral("query"), QStringLiteral("build_mount_preview"));
    QJsonObject answer;
    try {
      answer = model.queryObject(query);
    } catch (const std::exception& error) {
      result.error = errorText(error);
      result.log = QStringLiteral("not previewed: %1").arg(logname::text(modelText(error)));
      result.report = {{QStringLiteral("markers"), build::fromEndMarkers(fromEndsAlone(*request, model))}};
      return result;
    }
    drawMount(answer, state, model, result);
    QStringList lines;
    if (needsSetup(state)) {
      lines << QObject::tr("%n mount hole(s) picked: Mount sets the component up and mounts it.", "",
                           static_cast<int>(state.items(kHoles).size()));
    }
    QStringList logged;
    const QJsonObject onFace = answer.value(QStringLiteral("on_face")).toObject();
    const std::vector<PreviewMarker> markers = holeMarkers(answer);
    int k = 0;
    for (const QJsonValue& value : answer.value(QStringLiteral("holes")).toArray()) {
      const QJsonObject hole = value.toObject();
      ++k;
      lines << holeText(hole, k);
      const QJsonObject existing = hole.value(QStringLiteral("existing")).toObject();
      logged << QStringLiteral("%1 %2%3").arg(
          existing.isEmpty() ? str(hole, "kind") : QStringLiteral("existing"),
          existing.isEmpty() || str(existing, "thread").isEmpty() ? str(hole, "size") : str(existing, "thread"),
          hole.value(QStringLiteral("screw_length")).isDouble()
              ? QStringLiteral(" x%1").arg(hole.value(QStringLiteral("screw_length")).toDouble())
              : QString());
    }
    // Whose the holes are, when not the component's own (mitcad#6892).
    const QString note = str(answer, "holes_note");
    if (!note.isEmpty()) {
      lines << modelMessage(note).toHtmlEscaped();
      qInfo().noquote() << QStringLiteral("Mount Component: %1").arg(note);
    }
    for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
      lines << modelMessage(warning.toString()).toHtmlEscaped();
    }
    // The copies of Count and Spacing (mitcad#4606), each with its own holes.
    const QJsonArray repeatCopies = answer.value(QStringLiteral("copies")).toArray();
    QStringList copyOffsets;
    for (const QJsonValue& copy : repeatCopies) {
      if (onFace.isEmpty()) {
        copyOffsets << QString::number(copy.toObject().value(QStringLiteral("offset")).toDouble());
      }
    }
    if (!repeatCopies.isEmpty()) {
      lines << QObject::tr("%n copy(ies) after it, %1 apart, each with its own holes.", "",
                           static_cast<int>(repeatCopies.size()))
                   .arg(state.expression(kSpacing).toHtmlEscaped());
    }
    // End A and End B at the profile's ends, as From names them
    // (mitcad#6293), beside the holes' numbers.
    QJsonArray marks = markersJson(markers);
    for (const QJsonValue& end : build::fromEndMarkers(answer.value(QStringLiteral("from_ends")))) {
      marks.append(end);
    }
    result.report = {{QStringLiteral("markers"), marks}};
    result.text = lines.join(QStringLiteral("<br>"));
    if (onFace.isEmpty()) {
      result.log = QStringLiteral("mount %1 on %2 %3 from %4 %5: %6")
                       .arg(str(answer, "name"), str(answer, "side"), state.expression(kOffset), state.choice(kFrom))
                       .arg(answer.value(QStringLiteral("offset")).toDouble())
                       .arg(logged.join(QStringLiteral(", ")));
    } else {
      // On a flat face (mitcad#6892): its handles stand by this.
      result.report.insert(QStringLiteral("on_face"), onFace);
      result.log = faceLog(answer, logged);
      blockMount(answer, result);
    }
    // Also where Holes In chose it, which has no note.
    if (answer.value(QStringLiteral("holes_in_assembly")).toBool()) {
      result.log += QStringLiteral("; machined in the assembly");
    }
    if (!copyOffsets.isEmpty()) {
      result.log += QStringLiteral("; copies at %1").arg(copyOffsets.join(QStringLiteral(", ")));
    }
    return result;
  };
  def.apply = [&host](CommandState& state, const CommandContext& model) {
    // A shaft into a hole (mitcad#4605): build_mount_shaft, which mounts it
    // or, for a shaft mounted already, edits its mount (one undo step).
    if (shaftMount(state)) {
      const QJsonObject hole = pickedShaftHole(state, model);
      if (hole.isEmpty() && !editing(state)) {
        host.showStatus(QObject::tr("Click the hole the shaft goes into."), NoticeLevel::Error);
        return false;
      }
      QJsonObject command = shaftRequest(state, model);
      if (!hole.isEmpty()) {
        command.insert(kHole, hole);
      }
      command.insert(QStringLiteral("cmd"), QStringLiteral("build_mount_shaft"));
      // One of the operation the panel's earlier ones made (mitcad#7457); an
      // edit stays in the one it is in.
      const QString series = editing(state) ? QString() : seriesOf(state, model);
      if (!series.isEmpty() && series != str(command, "component")) {
        command.insert(QStringLiteral("series"), series);
      }
      QJsonObject answer;
      if (!host.runModelCommand(command, &answer)) {
        return false; // the model's refusal is shown; the panel stays
      }
      QStringList notes;
      for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
        notes << warning.toString();
      }
      qInfo().noquote() << QStringLiteral("Mount Component: %1 %2 as a shaft, %3 warning(s)")
                               .arg(str(answer, "component"),
                                    editing(state) ? QStringLiteral("mounted again") : QStringLiteral("mounted"))
                               .arg(notes.size());
      if (!editing(state)) {
        noteMounted(state, str(answer, "component"), series);
      }
      if (!notes.isEmpty()) {
        host.showStatus(notes.join(QLatin1Char(' ')), NoticeLevel::Warning);
      }
      return true;
    }
    QString problem;
    const std::optional<QJsonObject> request = mountRequest(state, model, problem);
    if (!request) {
      host.showStatus(problem, NoticeLevel::Error);
      return false;
    }
    const QString component = str(*request, "component");
    QJsonObject command = *request;
    command.remove(QStringLiteral("setup"));
    if (editing(state)) {
      // The mount edited (mitcad#4533): build_mount_edit with what the
      // panel holds, one undo step; a field turned off is cleared (null),
      // a side picked again has its frame found anew.
      command.insert(QStringLiteral("cmd"), QStringLiteral("build_mount_edit"));
      for (const QString& key : {kAcross, kRotate, QStringLiteral("hardware"), kSide, QStringLiteral("place"),
                                 QStringLiteral("center"), QStringLiteral("existing"), kHolesIn,
                                 QStringLiteral("standards_region")}) {
        if (!command.contains(key)) {
          command.insert(key, QJsonValue(QJsonValue::Null));
        }
      }
      command.insert(kFlip, state.checked(kFlip) && !faceMount(state));
      // A set made by Count and Spacing back to one mount (mitcad#4606):
      // Count 1 removes the copies (mountFields gives the repeat for two or
      // more, which edits the whole set).
      const int loadedCount = state.object(kEdit).value(kCount).toInt(1);
      if (repeatShown(state) && !repeats(state) && loadedCount > 1) {
        command.insert(QStringLiteral("repeat"), QJsonObject{{kCount, 1}});
      }
      const bool setEdit = command.contains(QStringLiteral("repeat"));
      QJsonObject answer;
      if (!host.runModelCommand(command, &answer)) {
        return false; // the model's refusal is shown; the panel stays
      }
      qInfo().noquote() << QStringLiteral("Mount Component: the mount of %1 edited, %2 hole(s), %3 hardware")
                               .arg(component)
                               .arg(answer.value(QStringLiteral("holes")).toArray().size())
                               .arg(answer.value(QStringLiteral("hardware")).toArray().size());
      if (setEdit) {
        // The model lists a repeat's copies, the first among them, and none
        // once Count 1 has taken them away: the set is then its one mount.
        qInfo().noquote() << QStringLiteral("Mount Component: the set of %1 edited, %2 mount(s)")
                                 .arg(component)
                                 .arg(std::max<qsizetype>(1, answer.value(QStringLiteral("copies")).toArray().size()));
      }
      QStringList notes;
      for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
        notes << warning.toString();
      }
      if (!notes.isEmpty()) {
        host.showStatus(notes.join(QLatin1Char(' ')), NoticeLevel::Warning);
      }
      return true;
    }
    if (needsSetup(state)) {
      if (state.items(kFace).isEmpty() || state.items(kHoles).isEmpty()) {
        host.showStatus(QObject::tr("Pick the component's mount face and its mount holes."), NoticeLevel::Error);
        return false;
      }
      QJsonObject setup;
      if (!host.runModelCommand(setupRequest(state, component), &setup)) {
        return false;
      }
      qInfo().noquote() << QStringLiteral("Mount Component: set up %1 with %2 hole(s)")
                               .arg(component)
                               .arg(setup.value(QStringLiteral("holes")).toArray().size());
      state.setItems(kFace, Selection());
      state.setItems(kHoles, Selection());
      state.setChecked(kHasSetup, true);
    }
    // The mount first, the screws as their own step after it (mitcad#4533):
    // screws that fail leave the component mounted, and say why.
    const QJsonValue hardware = command.take(QStringLiteral("hardware"));
    // The copies of Count and Spacing (mitcad#4606) with the screws' step,
    // as the set's edit: each copy then gets the first's screws too.
    const QJsonValue repeat = command.take(QStringLiteral("repeat"));
    command.insert(QStringLiteral("cmd"), QStringLiteral("build_mount"));
    // Shift+Mount keeps the panel (mitcad#4533): the next side mounts a new
    // copy of the component mounted on the last one; a component not
    // mounted yet is mounted itself.
    command.insert(QStringLiteral("copy"), true);
    // One of the operation the panel's earlier ones made (mitcad#7328).
    const QString series = seriesOf(state, model);
    if (!series.isEmpty()) {
      command.insert(QStringLiteral("series"), series);
    }
    QJsonObject answer;
    if (!host.runModelCommand(command, &answer)) {
      return false;
    }
    const QString mounted = str(answer, "component");
    qInfo().noquote() << QStringLiteral("Mount Component: %1 mounted, %2 hole(s), %3 hardware")
                             .arg(mounted)
                             .arg(answer.value(QStringLiteral("holes")).toArray().size())
                             .arg(answer.value(QStringLiteral("hardware")).toArray().size());
    QStringList notes;
    for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
      notes << warning.toString();
    }
    const QString first = mounted.isEmpty() ? component : mounted;
    noteMounted(state, first, series);
    // The copies made (mitcad#4606), logged with the set.
    const auto logRepeat = [&first](const QJsonObject& made) {
      qInfo().noquote() << QStringLiteral("Mount Component: repeated, %1 mount(s) in the set of %2")
                               .arg(made.value(QStringLiteral("copies")).toArray().size())
                               .arg(first);
    };
    bool repeated = !repeat.isObject();
    if (hardware.isObject()) {
      QJsonObject screwed;
      QJsonObject edit{{QStringLiteral("cmd"), QStringLiteral("build_mount_edit")},
                       {kComponent, first},
                       {QStringLiteral("hardware"), hardware}};
      if (repeat.isObject()) {
        edit.insert(QStringLiteral("repeat"), repeat);
      }
      if (host.runModelCommand(edit, &screwed)) {
        qInfo().noquote() << QStringLiteral("Mount Component: screws in, %1 hardware")
                                 .arg(screwed.value(QStringLiteral("hardware")).toArray().size());
        for (const QJsonValue& warning : screwed.value(QStringLiteral("warnings")).toArray()) {
          notes << warning.toString();
        }
        if (repeat.isObject()) {
          logRepeat(screwed);
          repeated = true;
        }
      } else {
        const QString reason = mitcad::modelMessage(host.lastError());
        qInfo().noquote() << QStringLiteral("Mount Component: screws left out: %1")
                                 .arg(logname::text(host.lastError()));
        notes << QObject::tr("The component is mounted; its screws were left out: %1").arg(reason);
      }
    }
    if (!repeated) {
      // Without screws, or the screws refused: the copies on their own.
      QJsonObject made;
      if (host.runModelCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_mount_edit")},
                                           {kComponent, first},
                                           {QStringLiteral("repeat"), repeat}},
                               &made)) {
        logRepeat(made);
        for (const QJsonValue& warning : made.value(QStringLiteral("warnings")).toArray()) {
          notes << warning.toString();
        }
      } else {
        qInfo().noquote() << QStringLiteral("Mount Component: copies left out: %1")
                                 .arg(logname::text(host.lastError()));
        notes << QObject::tr("The component is mounted; its copies were not made: %1")
                     .arg(mitcad::modelMessage(host.lastError()));
      }
    }
    if (!notes.isEmpty()) {
      host.showStatus(notes.join(QLatin1Char(' ')), NoticeLevel::Warning);
    }
    // The next side click mounts the next one (Shift + click on Mount).
    state.setItems(kSide, Selection());
    clearFacePlace(state);
    return true;
  };
  return def;
}

namespace {

// The Replace Component waiting for its replacement's mount setup.
PendingMountReplace& pendingReplace() {
  static PendingMountReplace pending;
  return pending;
}

QJsonObject checkpointCommand(const QString& name, const QString& token) {
  return QJsonObject{{QStringLiteral("cmd"), name}, {QStringLiteral("token"), token}};
}

// Takes the pending replace's preview back: the old component stays.
void takeBackPending(DocumentHost& host) {
  PendingMountReplace& pending = pendingReplace();
  if (pending.token.isEmpty()) {
    return;
  }
  host.runModelCommand(checkpointCommand(QStringLiteral("restore_command"), pending.token));
  host.runModelCommand(checkpointCommand(QStringLiteral("discard_command"), pending.token));
  qInfo().noquote() << QStringLiteral("Mount Setup: the replacement by %1 taken back").arg(pending.name);
  pending = PendingMountReplace();
}

} // namespace

void setPendingMountReplace(const PendingMountReplace& pending) {
  pendingReplace() = pending;
}

CommandDef buildMountSetupCommand(DocumentHost& host, const CommandContext& context) {
  (void)context;
  CommandDef def;
  def.id = QStringLiteral("build.mount_setup");
  def.name = QObject::tr("Mount Setup");
  def.icon = QStringLiteral("build-mount");
  def.tooltip = QObject::tr("Picks the face and holes a replacement is mounted by, then replaces");
  def.keywords = {QStringLiteral("mount"), QStringLiteral("setup"), QStringLiteral("replace"),
                  QStringLiteral("holes")};
  // No minimum picks: the inspection runs from the start, asks for each
  // pick and marks the face's holes before the first is picked (OK stays
  // off while it asks), as Mount Component's.
  def.inputs = {
      selectionInput(kFace, QObject::tr("Mount Face"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("The replacement's flat face that lies on the profile")),
      selectionInput(kHoles, QObject::tr("Mount Holes"), SelectKind::Edge | SelectKind::Face, 0, 64)
          .withTooltip(QObject::tr("Its holes on that face: a rim or a hole's wall; the holes of its size are marked")),
  };
  def.enabled = [] { return !pendingReplace().token.isEmpty(); };
  def.okLabel = QObject::tr("Replace");
  def.previewMarkers = markersOfReport;
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    Inspection result;
    const PendingMountReplace& pending = pendingReplace();
    const Selection face = state.items(kFace);
    if (face.isEmpty()) {
      result.viewHint = QObject::tr("Click the face of %1 that lies on the profile").arg(pending.name);
      result.error = QObject::tr("Pick the replacement's mount face.");
      result.asks = true;
      result.log = QStringLiteral("waiting: the face of %1").arg(pending.component);
      return result;
    }
    // The holes of the face marked, after one pick those of its size.
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("build_mount_holes")},
                      {kComponent, pending.component},
                      {QStringLiteral("face"), face.first().reference()}};
    const Selection holes = state.items(kHoles);
    if (!holes.isEmpty()) {
      query.insert(QStringLiteral("like"), holes.first().reference());
    }
    std::vector<PreviewMarker> markers;
    try {
      const QJsonObject answer = model.queryObject(query);
      for (const QJsonValue& value : answer.value(QStringLiteral("holes")).toArray()) {
        const QJsonObject hole = value.toObject();
        if (const std::optional<gp_Pnt> point = pointFrom(hole.value(QStringLiteral("world")))) {
          markers.push_back({QStringLiteral("Ø%1").arg(cmd::number(
                                 std::round(hole.value(QStringLiteral("diameter")).toDouble() * 100.0) / 100.0)),
                             *point});
        }
      }
    } catch (const std::exception& error) {
      result.error = errorText(error);
      result.log = QStringLiteral("refused: %1").arg(logname::text(modelText(error)));
      return result;
    }
    result.report = {{QStringLiteral("markers"), markersJson(markers)}};
    if (holes.isEmpty()) {
      result.viewHint = QObject::tr("Click one of its holes on that face: all holes of its size are marked");
      result.error = QObject::tr("Pick the replacement's mount holes.");
      result.asks = true;
      result.log = QStringLiteral("setup: face, %1 hole(s) on it").arg(markers.size());
      return result;
    }
    result.text = QObject::tr("%n mount hole(s) picked: Replace sets %1 up and cuts its holes again.", "",
                              static_cast<int>(holes.size()))
                      .arg(pending.name);
    result.log = QStringLiteral("setup of %1 with %2 hole(s)").arg(pending.component).arg(holes.size());
    return result;
  };
  def.apply = [&host](CommandState& state, const CommandContext& model) {
    (void)model;
    PendingMountReplace& pending = pendingReplace();
    if (pending.token.isEmpty()) {
      host.showStatus(QObject::tr("No replacement is waiting for its mount setup."), NoticeLevel::Error);
      return false;
    }
    const Selection face = state.items(kFace);
    const Selection holes = state.items(kHoles);
    if (face.isEmpty() || holes.isEmpty()) {
      host.showStatus(QObject::tr("Pick the replacement's mount face and its mount holes."), NoticeLevel::Error);
      return false;
    }
    QJsonArray picked;
    for (const SelectionItem& item : holes) {
      picked.append(item.reference());
    }
    QJsonObject replace = pending.command;
    replace.insert(QStringLiteral("mount_setup"),
                   QJsonObject{{QStringLiteral("face"), face.first().reference()}, {QStringLiteral("holes"), picked}});
    // Back to before the preview, then replaced again with the setup: one
    // undo step. The replacement's bodies come in with the same uids.
    host.runModelCommand(checkpointCommand(QStringLiteral("restore_command"), pending.token));
    QJsonObject answer;
    if (!host.runModelCommand(replace, &answer)) {
      const QString error = host.lastError();
      // The preview again, for other picks.
      host.runModelCommand(pending.command);
      host.showStatus(mitcad::modelMessage(error), NoticeLevel::Error);
      qInfo().noquote() << QStringLiteral("Mount Setup: refused: %1").arg(logname::text(error));
      return false;
    }
    host.runModelCommand(checkpointCommand(QStringLiteral("discard_command"), pending.token));
    qInfo().noquote() << QStringLiteral("Mount Setup: %1 set up with %2 hole(s) and replaced")
                             .arg(pending.name)
                             .arg(holes.size());
    // The replacement's threads that stay cosmetic (mitcad#7715).
    if (const QString kept = keptThreadsText(answer); !kept.isEmpty()) {
      host.showStatus(withKeptThreads(QObject::tr("Replaced the component with %1.").arg(pending.name), kept),
                      NoticeLevel::Warning);
    }
    pending = PendingMountReplace();
    return true;
  };
  // The view goes to the replacement while its face is asked for, and back,
  // as in Mount Component (mitcad#7326).
  def.inputsFollowed = [&host](const CommandState& state, const CommandContext& model) {
    if (state.items(kFace).isEmpty()) {
      showForMountFace(host, model, pendingReplace().occurrence);
      return;
    }
    host.endMountView();
    if (!state.items(kHoles).isEmpty()) {
      host.endMountIsolation();
    }
  };
  // Cancel (or a panel discarded) keeps the old component.
  def.ended = [&host](bool committed) {
    if (!committed) {
      takeBackPending(host);
    }
    host.endMountView();
    host.endMountIsolation();
  };
  return def;
}

} // namespace mitcad
