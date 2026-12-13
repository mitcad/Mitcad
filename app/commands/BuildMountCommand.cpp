// SPDX-License-Identifier: MIT
// Mount Component (mitcad#4345; app/COMMANDS.md, "Mount Component";
// commands.md, "Mount Component"): any component of the design (a
// bracket, a motor, a plate, one inserted from the web) put on a profile's
// side by its mount face and its mount holes. A component without its
// mount setup gets it from two picks first (its flat face and one or more
// of its holes: `build_mount_setup`); then a click on a profile's side
// places it (`build_mount`) at its offset from End A, End B or the middle,
// turned and flipped as chosen, the profile's holes drilled, tapped or
// left to slot nuts, rivet nuts set in a tube's wall (mitcad#4373: offered
// when no slot lies under the holes), and screws put in them when asked.
// The preview names
// each hole and its screw (`build_mount_preview`) and draws the component
// where it goes; Mount places it and closes the panel, Shift+click on the
// side mounts at once (mitcad#4533). A component brought in From Library…
// or From Web… stands at the view's middle, isolated while its face and
// holes are picked; a face picked picks its holes of the most common size,
// and a slot is one hole at its centre.
#include "BuildMountCommand.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <map>
#include <optional>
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
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "../browser/DocumentHost.hpp"
#include "../build/BuildCatalog.hpp"
#include "../build/BuildModel.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "CommandSupport.hpp"

namespace mitcad {
namespace {

const QString kComponent = QStringLiteral("component");
const QString kFace = QStringLiteral("mount_face");
const QString kHoles = QStringLiteral("mount_holes");
const QString kSide = QStringLiteral("side");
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

// An edit whose side is the one its record keeps (mitcad#4533): no side
// picked in the panel, the record's place on the profile and its side
// frame stand for it.
bool keptSide(const CommandState& state) {
  if (!editing(state) || !state.items(kSide).isEmpty()) {
    return false;
  }
  const QJsonObject edit = state.object(kEdit);
  return edit.value(kSide).isString() && edit.value(QStringLiteral("at")).isObject();
}

// The bodies an occurrence places, its sub-occurrences' too, where they
// are now (mitcad#4533, item 29): the component's ghost when no pick of
// it carries its shape (a face of it clicked; the panel's inspection job
// has the picks' shapes only). Null when it places none.
TopoDS_Shape occurrenceBodies(const CommandContext& model, const QString& occurrence) {
  QJsonArray placed;
  try {
    placed = model.query(QJsonObject{{QStringLiteral("query"), QStringLiteral("instances")}}).toArray();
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
                              {QStringLiteral("through"), QStringLiteral("Through profile")},
                              {QStringLiteral("distance"), QStringLiteral("Distance")}};
// Profile Hole and Depth as rows of icon buttons (mitcad#4533, as Source;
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
    QT_TRANSLATE_NOOP("Choice", "Through profile"),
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

// Whether a Profile Hole kind is offered in a state: Rivet nut only where
// no slot lies under a hole of the picked side (its icon button hidden).
bool holeKindOffered(const CommandState& state, const QString& kind) {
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

// A profile's end face (its `end_a` or `end_b`, as Build names them):
// Profile Side takes the long sides only (mitcad#4533).
bool isEndFace(const SelectionItem& item) {
  return item.name.endsWith(QStringLiteral(":end_a")) || item.name.endsWith(QStringLiteral(":end_b"));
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
  // (mitcad#4533).
  state.setItems(kFace, Selection());
  state.setItems(kHoles, Selection());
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
  return fields;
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
    problem = QObject::tr("Click a side of a profile to mount it on.");
    return std::nullopt;
  } else {
    at = build::atOf(kSide, state, model, problem);
  }
  if (!at) {
    return std::nullopt;
  }
  // From the end From names, 0 by default (mitcad#4533).
  at->insert(QStringLiteral("offset"), state.expression(kOffset));
  at->insert(QStringLiteral("from"), state.choice(kFrom));
  QJsonObject request = mountFields(state);
  request.insert(kComponent, component);
  request.insert(QStringLiteral("at"), *at);
  // An edit (mitcad#4533) on the side it was loaded with keeps the side
  // frame its record names; a side picked again has its frame found anew.
  if (editing(state)) {
    const QJsonObject edit = state.object(kEdit);
    if ((keptSide(state) || state.items(kSide).first().reference() == edit.value(QStringLiteral("side_geometry"))) &&
        edit.value(kSide).isString()) {
      request.insert(kSide, edit.value(kSide));
    }
  }
  // A component without its setup yet: the preview reads the picks as
  // the setup Mount makes (mitcad#4533); build_mount refuses them.
  const Selection face = state.items(kFace);
  const Selection holes = state.items(kHoles);
  if (!state.checked(kHasSetup) && !face.isEmpty() && !holes.isEmpty()) {
    QJsonArray picked;
    for (const SelectionItem& item : holes) {
      picked.append(item.reference());
    }
    request.insert(QStringLiteral("setup"),
                   QJsonObject{{QStringLiteral("face"), face.first().reference()}, {QStringLiteral("holes"), picked}});
  }
  return request;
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

// Whether the setup's picks are shown: a component picked that has no
// mount setup (so that they take the next clicks once it is picked).
bool picksSetup(const CommandState& state) {
  return !state.checked(kHasSetup) && !state.items(kComponent).isEmpty();
}

// Whether the setup's picks are made: the face and at least one hole.
bool setupPicked(const CommandState& state) {
  return !state.items(kFace).isEmpty() && !state.items(kHoles).isEmpty();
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

// A hole of the preview in words: "Hole 1: tapped M5, screw 16 mm".
QString holeText(const QJsonObject& hole, int k) {
  const QString kind = str(hole, "kind");
  QString what;
  if (kind == QStringLiteral("drill")) {
    what = QObject::tr("drilled Ø%1 mm").arg(cmd::number(std::round(hole.value(QStringLiteral("drill")).toDouble() * 100.0) / 100.0));
  } else if (kind == QStringLiteral("tapped")) {
    what = QObject::tr("tapped %1").arg(str(hole, "thread"));
  } else if (kind == QStringLiteral("slot_nut")) {
    what = QObject::tr("a slot nut, no hole");
  } else if (kind == kRivetNut) {
    const QJsonObject nut = hole.value(kRivetNut).toObject();
    what = QObject::tr("a rivet nut %1 for a %2 mm wall (grip %3 mm) in a Ø%4 mm hole")
               .arg(str(nut, "size"))
               .arg(cmd::number(std::round(nut.value(QStringLiteral("wall")).toDouble() * 100.0) / 100.0))
               .arg(str(nut, "grip"))
               .arg(cmd::number(std::round(hole.value(QStringLiteral("drill")).toDouble() * 100.0) / 100.0));
  } else {
    what = QObject::tr("no hole");
  }
  QString line = QObject::tr("Hole %1: %2").arg(k).arg(what);
  if (hole.value(QStringLiteral("screw_length")).isDouble()) {
    line += QObject::tr(", screw %1 mm").arg(cmd::number(hole.value(QStringLiteral("screw_length")).toDouble()));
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

// Fills the panel from the mount that made the feature edited (mitcad#4533;
// commands.md, "Editing a mount from its features"): its component and
// side, From, Offset, Across, Rotate, Flip, the profile's holes, the
// screws and their size, as its record keeps them.
void loadMount(const QJsonObject& def, CommandState& state, const CommandContext& model) {
  const QJsonObject entry = mountMaking(str(def, "uid"), model);
  if (entry.isEmpty()) {
    return;
  }
  const QJsonObject mount = entry.value(QStringLiteral("mount")).toObject();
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
    sideGeometry = side->reference();
  }
  // Without a face to show, the record's place and side frame stand for
  // the side until another is clicked (keptSide).
  state.setObject(kEdit, QJsonObject{{kComponent, component},
                                     {kSide, mount.value(kSide)},
                                     {QStringLiteral("at"), at},
                                     {QStringLiteral("side_geometry"), sideGeometry},
                                     {QStringLiteral("name"), str(entry, "name")}});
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
    // an edit).
    screwCatalog().refresh(QStringLiteral("fastener"), model);
    state.setChoice(kScrew, screwChoiceOf(hardware));
    state.setChecked(kWasher, hardware.value(kWasher).toBool());
    state.setChecked(kNut, hardware.value(kNut).toBool());
    state.setText(kLength, lengthText(hardware.value(kLength), QStringLiteral("0 mm")));
  }
  // Rivet nut is offered where no slot lies under the holes.
  state.setChecked(kSideHasSlot, slotUnderHoles(state, model));
  qInfo().noquote() << QStringLiteral("Mount Component: editing the mount of %1 (%2 from %3, %4 hole(s), %5)")
                           .arg(component, state.text(kOffset), state.choice(kFrom), state.choice(kHole),
                                hardwareValue.isObject() ? QStringLiteral("screws") : QStringLiteral("no screws"));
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
  const QStringList steps = item.occurrence.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  for (int k = 1; k <= steps.size(); ++k) {
    components << build::componentAt(steps.mid(0, k).join(QLatin1Char('/')), context);
  }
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
  def.tooltip = QObject::tr("Puts any component on a profile and cuts its holes into the profile");
  def.keywords = {QStringLiteral("mount"),   QStringLiteral("bracket"), QStringLiteral("motor"),
                  QStringLiteral("plate"),   QStringLiteral("holes"),   QStringLiteral("screws"),
                  QStringLiteral("profile"), QStringLiteral("build")};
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
                      false) // not kept: once full, the next click goes to the profile's side
          // One brought in From Web… comes preselected: its setup known.
          .withOnPickPreselected()
          // A mount edited keeps its component (mitcad#4533).
          .withVisible([](const CommandState& state) { return !editing(state); })
          .withTooltip(QObject::tr("Click the component to mount: a bracket, a motor, a plate")),
      selectionInput(kFace, QObject::tr("Mount Face"), SelectKind::Face, 1, 1)
          .withMissingText([](const CommandState&, const CommandContext&) {
            return QObject::tr("Click the flat face of the component that lies on the profile");
          })
          .withVisible(picksSetup)
          .withOnPick([&host](const SelectionItem&, CommandState& state, const CommandContext& model) {
            // Its holes of the most common size picked with it (mitcad#4533).
            const Selection holes = holesOnFace(state, model, QJsonValue(), true);
            state.setItems(kHoles, holes);
            qInfo().noquote() << QStringLiteral("Mount Component: mount face picked, %1 hole(s) of its most common size")
                                     .arg(holes.size());
            if (setupPicked(state)) {
              host.endMountIsolation();
            }
          })
          .withTooltip(QObject::tr("Its flat face that lies on the profile; only when it has no mount setup yet")),
      selectionInput(kHoles, QObject::tr("Mount Holes"), SelectKind::Edge | SelectKind::Face, 1, 64)
          .withMissingText([](const CommandState&, const CommandContext&) {
            return QObject::tr("Click its mount holes");
          })
          .withVisible(picksSetup)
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
      // Shown once the component's setup is there or picked: then the next
      // click goes to it.
      selectionInput(kSide, QObject::tr("Profile Side"), SelectKind::Face, 1, 1)
          .withMissingText([](const CommandState&, const CommandContext&) {
            return QObject::tr("Click a side of a profile to mount it on.");
          })
          // Hidden in an edit whose side only its record keeps
          // (keptSide): nothing to show, and nothing missing.
          .withVisible([](const CommandState& state) {
            return (state.checked(kHasSetup) || setupPicked(state)) && !keptSide(state);
          })
          // A long side, not an end face (mitcad#4533).
          .withAccepts([](const SelectionItem& item) { return !isEndFace(item); })
          .withRefusedHint([](const SelectionItem& item, const CommandState&) {
            return isEndFace(item) ? QObject::tr("Click a side of the profile, not its end.") : QString();
          })
          // Its highlight under the component, never over it (mitcad#4533).
          .withoutThroughCopy()
          .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            build::recordPick(kSide, item, state, model);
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
          .withShiftClickApplies()
          .withTooltip(QObject::tr("Click a side of a profile; Shift+click mounts at once")),
      choiceInput(kFrom, QObject::tr("From"), kFroms, QStringLiteral("a"))
          .withTooltip(QObject::tr("The end the Offset is measured from; a click on the side takes the nearest")),
      valueInput(kOffset, QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along the profile, to the component's near side from End A or End B")),
      valueInput(kAcross, QObject::tr("Across"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Across the side from its middle")),
      choiceInput(kRotate, QObject::tr("Rotate"), kTurns, QStringLiteral("0")),
      checkInput(kFlip, QObject::tr("Flip"))
          .withTooltip(QObject::tr("End for end along the profile")),
      choiceInput(kHole, QObject::tr("Profile Hole"), kHoleKinds, QStringLiteral("auto"))
          .withChoiceOffered(holeKindOffered)
          .withChoiceIcons(kHoleIcons)
          .withTooltip(QObject::tr("Auto: a slot nut where the hole is over a slot, else a drilled hole; "
                                   "Rivet nut: in a tube's wall")),
      choiceInput(kRivetHead, QObject::tr("Head"), kRivetHeads, QStringLiteral("flat"))
          .withVisible(rivetNuts)
          .withTooltip(QObject::tr("The rivet nut's head: a flat collar or a thin reduced one")),
      choiceInput(kRivetMaterial, QObject::tr("Material"), kRivetMaterials, QStringLiteral("steel"))
          .withVisible(rivetNuts),
      choiceInput(kDepth, QObject::tr("Depth"), kDepths, QStringLiteral("first_wall"))
          .withChoiceIcons(kDepthIcons)
          .withVisible([](const CommandState& state) { return !rivetNuts(state); })
          .withTooltip(QObject::tr("How deep the profile's holes go: through its first wall, through the whole "
                                   "profile, or the Distance")),
      valueInput(kDistance, QObject::tr("Distance"), ValueKind::Length, QStringLiteral("10 mm"))
          .withVisible([](const CommandState& state) { return !rivetNuts(state); }),
      checkInput(kScrews, QObject::tr("Screws"))
          .withTooltip(QObject::tr("Library screws in the holes, their length chosen for the component and hole")),
      // The ISO kinds, then the component libraries' screws (mitcad#4533).
      choiceInput(kScrew, QObject::tr("Screw"), kScrewKinds, QStringLiteral("iso4762"))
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
      // component's hole is a clearance of.
      choiceInput(kSize, QObject::tr("Size"), kSizes, kSizeAuto)
          .withTooltip(QObject::tr("Auto: the size the component's holes clear; "
                                   "or a size for the profile's holes and screws")),
      checkInput(kWasher, QObject::tr("Washer"), true),
      checkInput(kNut, QObject::tr("Nut"))
          .withTooltip(QObject::tr("A nut behind a drilled hole")),
      valueInput(kLength, QObject::tr("Screw Length"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("0: the next standard length up from what the screw needs")),
  };
  def.enabled = [&context] { return build::hasBuildParts(context); };
  // A mount is edited later (mitcad#4533): a double-click on any feature
  // it made (its joint, points and holes) opens this panel with its
  // settings, and OK changes it with build_mount_edit. Holes, points and
  // joints made otherwise keep their own panels; the timeline keeps the
  // features as they are.
  def.editsMade = [&context](const QJsonObject& feature) {
    const QString type = str(feature, "type");
    if (type != QStringLiteral("hole") && type != QStringLiteral("construction_point") &&
        type != QStringLiteral("joint")) {
      return false;
    }
    // A mount's hole stands on a side frame (`plane` `{"mount": …}`): other
    // holes are not asked about.
    if (type == QStringLiteral("hole") && !feature.value(QStringLiteral("placement"))
                                               .toObject()
                                               .value(QStringLiteral("at"))
                                               .toObject()
                                               .value(QStringLiteral("plane"))
                                               .toObject()
                                               .contains(QStringLiteral("mount"))) {
      return false;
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
  // The libraries' screws for Screw (mitcad#4533), and the choices logged.
  def.init = [](CommandState& state, const CommandContext& model) {
    screwCatalog().refreshScrews(model);
    QStringList labels;
    for (const auto& choice : screwKinds(state)) {
      labels << choice.second;
    }
    qInfo().noquote() << QStringLiteral("Mount Component: Screw choices: %1").arg(labels.join(QStringLiteral("; ")));
  };
  def.previewMarkers = markersOfReport;
  // The isolation for the setup picks ends with the panel.
  def.ended = [&host](bool) { host.endMountIsolation(); };
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    Inspection result;
    int found = 0;
    const std::vector<PreviewMarker> setup = setupMarkers(state, model, found);
    // A component without its setup: its face, then its holes (mitcad#4533).
    if (!state.checked(kHasSetup) && !mountedComponent(state, model).isEmpty()) {
      if (state.items(kFace).isEmpty()) {
        result.viewHint = QObject::tr("Click the flat face of the component that lies on the profile");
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
      result.log = QStringLiteral("waiting: %1").arg(problem);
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
      result.log = QStringLiteral("not previewed: %1").arg(modelText(error));
      return result;
    }
    // The component drawn where it goes (mitcad#4533): its bodies where
    // they are, moved as the mount moves them.
    const QJsonArray moved = answer.value(QStringLiteral("moved")).toArray();
    const QString occurrence = str(answer, "occurrence");
    if (moved.size() == 3 && !occurrence.isEmpty()) {
      SelectionItem placed;
      placed.kind = SelectKind::Component;
      placed.owner = str(*request, "component");
      placed.occurrence = occurrence;
      TopoDS_Shape shape = model.itemShape(placed);
      if (shape.IsNull()) {
        shape = occurrenceBodies(model, occurrence);
      }
      if (!shape.IsNull()) {
        result.shape = shape.Moved(TopLoc_Location(trsfOf(moved)));
        // Not also where it is now (mitcad#4533, item 29), unless Mount
        // leaves it there: a component mounted already gets a mounted copy
        // (Shift+Mount's next side, build_mount's `copy`), the ghost
        // showing where the copy goes.
        const QString component = str(*request, "component");
        const QJsonArray mounts = editing(state) ? QJsonArray() : mountsOf(model);
        const bool copies = std::any_of(mounts.cbegin(), mounts.cend(), [&component](const QJsonValue& mount) {
          return str(mount.toObject(), "component") == component;
        });
        if (!copies) {
          result.hides = QStringList{occurrence};
        } else {
          // The mounted one stays in sight without its picks' highlight
          // (mitcad#4533): the ghost is the copy being placed.
          result.unhighlighted = QStringList{occurrence};
        }
      }
    }
    QStringList lines;
    if (needsSetup(state)) {
      lines << QObject::tr("%n mount hole(s) picked: Mount sets the component up and mounts it.", "",
                           static_cast<int>(state.items(kHoles).size()));
    }
    QStringList logged;
    std::vector<PreviewMarker> markers;
    int k = 0;
    for (const QJsonValue& value : answer.value(QStringLiteral("holes")).toArray()) {
      const QJsonObject hole = value.toObject();
      ++k;
      lines << holeText(hole, k);
      logged << QStringLiteral("%1 %2%3").arg(str(hole, "kind"), str(hole, "size"),
                                              hole.value(QStringLiteral("screw_length")).isDouble()
                                                  ? QStringLiteral(" x%1").arg(hole.value(QStringLiteral("screw_length")).toDouble())
                                                  : QString());
      const QJsonObject at = hole.value(QStringLiteral("at")).toObject();
      if (const std::optional<gp_Pnt> point = pointFrom(at.value(QStringLiteral("origin")))) {
        markers.push_back({QString::number(k), *point});
      }
    }
    for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
      lines << warning.toString().toHtmlEscaped();
    }
    result.report = {{QStringLiteral("markers"), markersJson(markers)}};
    result.text = lines.join(QStringLiteral("<br>"));
    result.log = QStringLiteral("mount %1 on %2 %3 from %4 %5: %6")
                     .arg(str(answer, "name"), str(answer, "side"), state.expression(kOffset), state.choice(kFrom))
                     .arg(answer.value(QStringLiteral("offset")).toDouble())
                     .arg(logged.join(QStringLiteral(", ")));
    return result;
  };
  def.apply = [&host](CommandState& state, const CommandContext& model) {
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
      for (const QString& key : {kAcross, kRotate, QStringLiteral("hardware"), kSide}) {
        if (!command.contains(key)) {
          command.insert(key, QJsonValue(QJsonValue::Null));
        }
      }
      command.insert(kFlip, state.checked(kFlip));
      QJsonObject answer;
      if (!host.runModelCommand(command, &answer)) {
        return false; // the model's refusal is shown; the panel stays
      }
      qInfo().noquote() << QStringLiteral("Mount Component: the mount of %1 edited, %2 hole(s), %3 hardware")
                               .arg(component)
                               .arg(answer.value(QStringLiteral("holes")).toArray().size())
                               .arg(answer.value(QStringLiteral("hardware")).toArray().size());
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
    command.insert(QStringLiteral("cmd"), QStringLiteral("build_mount"));
    // Shift+Mount keeps the panel (mitcad#4533): the next side mounts a new
    // copy of the component mounted on the last one; a component not
    // mounted yet is mounted itself.
    command.insert(QStringLiteral("copy"), true);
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
    if (hardware.isObject()) {
      QJsonObject screwed;
      if (host.runModelCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_mount_edit")},
                                           {kComponent, mounted.isEmpty() ? component : mounted},
                                           {QStringLiteral("hardware"), hardware}},
                               &screwed)) {
        qInfo().noquote() << QStringLiteral("Mount Component: screws in, %1 hardware")
                                 .arg(screwed.value(QStringLiteral("hardware")).toArray().size());
        for (const QJsonValue& warning : screwed.value(QStringLiteral("warnings")).toArray()) {
          notes << warning.toString();
        }
      } else {
        const QString reason = mitcad::modelMessage(host.lastError());
        qInfo().noquote() << QStringLiteral("Mount Component: screws left out: %1").arg(host.lastError());
        notes << QObject::tr("The component is mounted; its screws were left out: %1").arg(reason);
      }
    }
    if (!notes.isEmpty()) {
      host.showStatus(notes.join(QLatin1Char(' ')), NoticeLevel::Warning);
    }
    // The next side click mounts the next one (Shift + click on Mount).
    state.setItems(kSide, Selection());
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
      result.log = QStringLiteral("refused: %1").arg(modelText(error));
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
      qInfo().noquote() << QStringLiteral("Mount Setup: refused: %1").arg(error);
      return false;
    }
    host.runModelCommand(checkpointCommand(QStringLiteral("discard_command"), pending.token));
    qInfo().noquote() << QStringLiteral("Mount Setup: %1 set up with %2 hole(s) and replaced")
                             .arg(pending.name)
                             .arg(holes.size());
    pending = PendingMountReplace();
    return true;
  };
  // Cancel (or a panel discarded) keeps the old component.
  def.ended = [&host](bool committed) {
    if (!committed) {
      takeBackPending(host);
    }
  };
  return def;
}

} // namespace mitcad
