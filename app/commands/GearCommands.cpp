// SPDX-License-Identifier: MIT
// Gear (mitcad#472; reference/holes-machine-elements.md, "Gears"): spur, helical, herringbone,
// ring, rack and straight bevel gears with involute teeth, and gears, rings
// and racks with cycloidal teeth (mitcad#2607: the Type list's Cycloid
// entries, a model kind with `tooth_form: cycloid`), worms and worm wheels
// (mitcad#2607: Starts, Length, Lead Angle; a worm's Make the Pair makes
// its wheel, Mesh With places either beside the other at Mesh Angle;
// Throated makes the wheel wrap round its worm, a throated wheel's Starts
// its worm's),
// crown gears (mitcad#2607: Mate Teeth are its pinion's, Rim Thickness
// below its teeth; Make the Pair makes the pinion at Pinion Width; a spur
// gear meshing with a crown gear, or a crown gear with a spur gear, lies
// beside it at Mesh Angle), hypocycloid discs (mitcad#2607: a cycloidal
// drive's disc of Lobes, Eccentricity and Pin Diameter with Output Holes;
// Make the Pair makes its pin ring of its own, Rim Thickness outside the
// pins; a disc meshing with a lantern gear, or a lantern gear with a disc,
// lies the eccentricity from it at Mesh Angle), spiral bevel gears
// (mitcad#2607: Spiral Angle and Left-Handed, the mate of the pair the other
// hand; a new bevel gear's teeth on the spherical involute, an edited one
// saved without a tooth form keeps the involute form on its back cone),
// placed by a
// pick (mitcad#656, PlaceInputs.hpp): on a shaft, whose diameter and the
// bore clearance give the bore, on an axis, at a point, or on a face at
// distances from two of its edges; turned by Angle (its phase). Mesh With
// another gear only turns a placed gear to engage it (its phase); a gear
// of an earlier version beside its mate keeps Toward (a rack's mate lies
// along it by Position). A rack and a bevel pair keep their plane and
// centre, which a placement on a face or a plane gives; a rack runs along
// Reference 1. The
// panel shows the derived values (the model's `gear_values`); OK on a gear
// that meshes with another links their joints (`gear_link`,
// `add_motion_link`) when both gears' components have one. Gear Pair
// (DriveCommands.cpp) makes two gears of a ratio. A gear written with
// `mesh_with.angle` opens placed where it is and is saved as it was until
// its placement changes.
#include <cmath>
#include "framework/ModelMessages.hpp"
#include <memory>

#include <QCoreApplication>
#include <QJsonArray>
#include <QTimer>

#include "../browser/DocumentHost.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../mcp/LogNames.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "Commands.hpp"
#include "PlaceInputs.hpp"

namespace mitcad::cmd {
namespace {

const Choices kKinds = {{QStringLiteral("spur"), QStringLiteral("Spur")},
                        {QStringLiteral("helical"), QStringLiteral("Helical")},
                        {QStringLiteral("herringbone"), QStringLiteral("Herringbone")},
                        {QStringLiteral("ring"), QStringLiteral("Ring")},
                        {QStringLiteral("rack"), QStringLiteral("Rack")},
                        {QStringLiteral("bevel"), QStringLiteral("Bevel")},
                        {QStringLiteral("cycloid"), QStringLiteral("Cycloid")},
                        {QStringLiteral("cycloid_ring"), QStringLiteral("Cycloid Ring")},
                        {QStringLiteral("cycloid_rack"), QStringLiteral("Cycloid Rack")},
                        {QStringLiteral("worm"), QStringLiteral("Worm")},
                        {QStringLiteral("worm_wheel"), QStringLiteral("Worm Wheel")},
                        {QStringLiteral("crown"), QStringLiteral("Crown")},
                        {QStringLiteral("lantern"), QStringLiteral("Lantern")},
                        {QStringLiteral("lantern_driver"), QStringLiteral("Lantern Driver")},
                        {QStringLiteral("hypocycloid_disc"), QStringLiteral("Hypocycloid Disc")},
                        {QStringLiteral("spiral_bevel"), QStringLiteral("Spiral Bevel")}};

// The Cycloid labels for the catalogues (Gear's Type and Gear Pair's,
// mitcad#2607).
[[maybe_unused]] constexpr const char* kCycloidLabels[] = {QT_TRANSLATE_NOOP("Choice", "Cycloid"),
                                                          QT_TRANSLATE_NOOP("Choice", "Cycloid Ring"),
                                                          QT_TRANSLATE_NOOP("Choice", "Cycloid Rack")};
// The worm labels for the catalogues (Gear's Type, mitcad#2607).
[[maybe_unused]] constexpr const char* kWormLabels[] = {QT_TRANSLATE_NOOP("Choice", "Worm"),
                                                       QT_TRANSLATE_NOOP("Choice", "Worm Wheel")};
// The crown gear's label for the catalogue (Gear's Type, mitcad#2607).
[[maybe_unused]] constexpr const char* kCrownLabels[] = {QT_TRANSLATE_NOOP("Choice", "Crown")};
// The lantern gear's and its driver's labels (Gear's Type and Gear Pair's,
// mitcad#2607).
[[maybe_unused]] constexpr const char* kLanternLabels[] = {QT_TRANSLATE_NOOP("Choice", "Lantern"),
                                                          QT_TRANSLATE_NOOP("Choice", "Lantern Driver")};
// The hypocycloid disc's label (Gear's Type, mitcad#2607).
[[maybe_unused]] constexpr const char* kDiscLabels[] = {QT_TRANSLATE_NOOP("Choice", "Hypocycloid Disc")};
// The spiral bevel gear's label (Gear's Type, mitcad#2607).
[[maybe_unused]] constexpr const char* kSpiralLabels[] = {QT_TRANSLATE_NOOP("Choice", "Spiral Bevel")};

const Choices kPressureAngles = {{QStringLiteral("20"), QStringLiteral("20") + QChar(0x00B0)},
                                 {QStringLiteral("14.5"), QStringLiteral("14.5") + QChar(0x00B0)},
                                 {QStringLiteral("25"), QStringLiteral("25") + QChar(0x00B0)}};

const Choices kBores = {{QStringLiteral("none"), QStringLiteral("None")},
                        {QStringLiteral("plain"), QStringLiteral("Plain")},
                        {QStringLiteral("thread"), QStringLiteral("Thread")}};

QString kindOf(const CommandState& state) { return state.choice(QStringLiteral("kind")); }

bool isOneOf(const CommandState& state, std::initializer_list<const char*> kinds) {
  const QString kind = kindOf(state);
  for (const char* k : kinds) {
    if (kind == QLatin1String(k)) {
      return true;
    }
  }
  return false;
}

// Cycloidal teeth (mitcad#2607): the Type list's Cycloid entries.
bool cycloidal(const CommandState& state) { return isOneOf(state, {"cycloid", "cycloid_ring", "cycloid_rack"}); }

// The model's kind of the Type chosen: a Cycloid is a spur gear, or a
// helical one with Helical Teeth.
QString modelKind(const CommandState& state) {
  const QString kind = kindOf(state);
  if (kind == QStringLiteral("cycloid")) {
    return state.checked(QStringLiteral("helical")) ? QStringLiteral("helical") : QStringLiteral("spur");
  }
  if (kind == QStringLiteral("cycloid_ring")) {
    return QStringLiteral("ring");
  }
  if (kind == QStringLiteral("cycloid_rack")) {
    return QStringLiteral("rack");
  }
  // A lantern gear's driver is a spur gear with lantern teeth (mitcad#2607).
  if (kind == QStringLiteral("lantern_driver")) {
    return QStringLiteral("spur");
  }
  // A spiral bevel gear is a bevel gear with a spiral angle (mitcad#2607).
  if (kind == QStringLiteral("spiral_bevel")) {
    return QStringLiteral("bevel");
  }
  return kind;
}

// A lantern gear, its driver, either (mitcad#2607): Pins are the lantern's.
bool lanternKind(const CommandState& state) { return kindOf(state) == QStringLiteral("lantern"); }
bool lanternDriver(const CommandState& state) { return kindOf(state) == QStringLiteral("lantern_driver"); }
bool lanternForm(const CommandState& state) { return lanternKind(state) || lanternDriver(state); }

// A worm or a worm wheel (mitcad#2607); a worm that makes its wheel.
bool wormKind(const CommandState& state) { return isOneOf(state, {"worm", "worm_wheel"}); }
bool wormPair(const CommandState& state) {
  return kindOf(state) == QStringLiteral("worm") && state.checked(QStringLiteral("pair"));
}
// A throated worm wheel (mitcad#2607): Starts are its worm's.
bool throatedWheel(const CommandState& state) {
  return kindOf(state) == QStringLiteral("worm_wheel") && state.checked(QStringLiteral("throated"));
}
// A crown gear (mitcad#2607); one that makes its pinion.
bool crownKind(const CommandState& state) { return kindOf(state) == QStringLiteral("crown"); }
bool crownPair(const CommandState& state) { return crownKind(state) && state.checked(QStringLiteral("pair")); }
// A hypocycloid disc (mitcad#2607); one that makes its pin ring.
bool discKind(const CommandState& state) { return kindOf(state) == QStringLiteral("hypocycloid_disc"); }
bool discPair(const CommandState& state) { return discKind(state) && state.checked(QStringLiteral("pair")); }
// A disc with output holes: their circle and pins.
bool discHoles(const CommandState& state) { return discKind(state) && nonZero(state, QStringLiteral("output_holes")); }
// A bevel gear, straight or spiral (mitcad#2607); a spiral one.
bool bevelKind(const CommandState& state) { return isOneOf(state, {"bevel", "spiral_bevel"}); }
bool spiralKind(const CommandState& state) { return kindOf(state) == QStringLiteral("spiral_bevel"); }

// The gear picked to mesh with: not for a bevel gear (its pair is its mate)
// nor a worm, a crown gear or a hypocycloid disc making its mate.
bool meshes(const CommandState& state) {
  return !state.items(QStringLiteral("mesh_with")).isEmpty() && !bevelKind(state) && !wormPair(state) &&
         !crownPair(state) && !discPair(state);
}

// The kind of the gear picked to mesh with (kept beside the inputs).
QString mateKind(const CommandState& state) { return state.object(QStringLiteral("mate")).value(QStringLiteral("kind")).toString(); }
bool rackMate(const CommandState& state) { return meshes(state) && mateKind(state) == QStringLiteral("rack"); }
// A crown gear and its pinion (mitcad#2607), either the one meshing.
bool crownMesh(const CommandState& state) {
  return meshes(state) && (crownKind(state) || mateKind(state) == QStringLiteral("crown"));
}
// A hypocycloid disc and the lantern gear it rolls in (mitcad#2607), either
// the one meshing.
bool discMesh(const CommandState& state) {
  return meshes(state) && (discKind(state) || mateKind(state) == QStringLiteral("hypocycloid_disc"));
}
// A rack and its pinion, a worm and its wheel, a crown gear and its
// pinion, a hypocycloid disc and its pin ring: the mesh alone places the
// gear (the model takes no `at` with them).
bool byMesh(const CommandState& state) {
  return meshes(state) && (rackMate(state) || modelKind(state) == QStringLiteral("rack") || wormKind(state) ||
                           crownMesh(state) || discMesh(state));
}
// A worm and its wheel, a crown gear and its pinion, a hypocycloid disc and
// its pin ring placed by their mesh: the direction from the mate.
bool wormMesh(const CommandState& state) {
  return meshes(state) && (wormKind(state) || crownMesh(state) || discMesh(state));
}

// An earlier gear beside its mate toward a point or an axis (mitcad#656:
// Toward only for those; a new gear is placed by a pick).
bool towardKept(const CommandState& state) {
  return state.object(QStringLiteral("toward_kept")).value(QStringLiteral("on")).toBool();
}

bool takesBore(const CommandState& state) {
  return isOneOf(state, {"spur", "helical", "herringbone", "bevel", "cycloid", "worm", "worm_wheel", "crown", "lantern",
                         "lantern_driver", "hypocycloid_disc", "spiral_bevel"});
}

// A rack, a bevel pair, a worm making its wheel, a crown gear making its
// pinion and a hypocycloid disc making its pin ring keep their plane and
// centre (the model takes no `at` for them).
bool keepsPlane(const CommandState& state) {
  return modelKind(state) == QStringLiteral("rack") || (bevelKind(state) && state.checked(QStringLiteral("pair"))) ||
         wormPair(state) || crownPair(state) || discPair(state);
}

// Placed by a pick (mitcad#656); not with a rack to mesh with (the rack
// places it). A meshed gear's turn is its mesh's.
PlacePanel placePanel() {
  PlacePanel panel;
  panel.command = QObject::tr("Gear");
  panel.offered = [](const CommandState& state) { return !byMesh(state); };
  panel.required = false; // an earlier gear beside its mate keeps no placement
  panel.turns = [](const CommandState& state) { return !meshes(state); };
  panel.clearance = true;
  panel.printedFit = QStringLiteral("gear");
  return panel;
}
bool placed(const CommandState& state) { return placeForm(state, placePanel()) != PlaceForm::None; }
bool shaftPlaced(const CommandState& state) { return takesBore(state) && !keepsPlane(state) && onShaft(state, placePanel()); }
// A plain bore of its own diameter; on a shaft any bore but a thread is
// the shaft's.
bool ownPlainBore(const CommandState& state) {
  return takesBore(state) && state.choice(QStringLiteral("bore")) == QStringLiteral("plain") && !shaftPlaced(state);
}
bool shaftBore(const CommandState& state) {
  return shaftPlaced(state) && state.choice(QStringLiteral("bore")) != QStringLiteral("thread");
}

bool helixShown(const CommandState& state) {
  return isOneOf(state, {"helical", "herringbone"}) ||
         (isOneOf(state, {"ring", "rack", "cycloid", "cycloid_ring", "cycloid_rack"}) &&
          state.checked(QStringLiteral("helical")));
}

// The kind of the gear feature `uid`, empty for another feature.
QString gearKindOf(const QString& uid, const CommandContext& context) {
  QString kind;
  try {
    const QJsonObject feature =
        context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}});
    kind = feature.value(QStringLiteral("def")).toObject().value(QStringLiteral("kind")).toString();
  } catch (...) {
  }
  return kind;
}

// Remembers the kind of the gear feature `uid` for the inputs that follow it.
void setMate(CommandState& state, const QString& uid, const CommandContext& context) {
  state.setObject(QStringLiteral("mate"), {{QStringLiteral("uid"), uid}, {QStringLiteral("kind"), gearKindOf(uid, context)}});
}

// A point or an axis the meshed gear lies toward from its mate.
bool towardKind(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Point:
  case SelectKind::Vertex:
  case SelectKind::SketchPoint:
  case SelectKind::Axis:
    return true;
  case SelectKind::Edge:
  case SelectKind::SketchCurve:
    return isCircular(item);
  case SelectKind::Face:
    return item.geometry == QStringLiteral("cylinder");
  default:
    return false;
  }
}

// What OK made or edited, for the link after it.
struct GearShared {
  QString editing; // the uid of the feature edited, empty for a new one
};

// A length for the note, in the document's unit.
QString lengthOf(const QJsonObject& values, const char* key, const CommandContext& context) {
  return lengthText(values.value(QLatin1String(key)).toDouble(), context);
}

// The uid of the newest gear feature.
QString newestGear(const CommandContext& context) {
  QString newest;
  long best = -1;
  try {
    const QJsonObject timeline = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
    for (const QJsonValue& value : timeline.value(QStringLiteral("features")).toArray()) {
      const QJsonObject feature = value.toObject();
      if (feature.value(QStringLiteral("type")).toString() != QStringLiteral("gear")) {
        continue;
      }
      const QString uid = feature.value(QStringLiteral("uid")).toString();
      const long number = uid.mid(1).toLong();
      if (number > best) {
        best = number;
        newest = uid;
      }
    }
  } catch (...) {
  }
  return newest;
}

} // namespace

CommandDef gearCommand(const CommandContext& context, DocumentHost& host) {
  CommandDef def;
  def.id = QStringLiteral("solid.gear");
  def.name = QObject::tr("Gear");
  def.icon = QStringLiteral("gear");
  def.tooltip = QObject::tr("Spur, helical, ring, rack, bevel, crown, cycloidal, lantern gears and worms");
  def.keywords = {QStringLiteral("spur"),        QStringLiteral("helical"), QStringLiteral("herringbone"),
                  QStringLiteral("rack"),        QStringLiteral("pinion"),  QStringLiteral("bevel"),
                  QStringLiteral("ring"),        QStringLiteral("internal"), QStringLiteral("involute"),
                  QStringLiteral("cog"),         QStringLiteral("cycloid"), QStringLiteral("cycloidal"),
                  QStringLiteral("worm"),        QStringLiteral("worm wheel"), QStringLiteral("crown"),
                  QStringLiteral("face gear"),   QStringLiteral("lantern"), QStringLiteral("pin gear"),
                  QStringLiteral("hypocycloid"), QStringLiteral("cycloidal drive"), QStringLiteral("cycloidal disc"),
                  QStringLiteral("spiral bevel"), QStringLiteral("spherical involute")};
  def.featureType = QStringLiteral("gear");
  const auto shared = std::make_shared<GearShared>();
  const PlacePanel place = placePanel();
  def.inputs = placeInputs(place);
  def.handlesSeenAt = [](const CommandState& state, const CommandContext& model) { return placeSeenAt(state, model); };
  def.inputs += {
      choiceInput(QStringLiteral("kind"), QObject::tr("Type"), kKinds, QStringLiteral("spur"))
          .withChoiceIcons({{QStringLiteral("spur"), QStringLiteral("gear-spur")},
                            {QStringLiteral("helical"), QStringLiteral("gear-helical")},
                            {QStringLiteral("herringbone"), QStringLiteral("gear-herringbone")},
                            {QStringLiteral("ring"), QStringLiteral("gear-ring")},
                            {QStringLiteral("rack"), QStringLiteral("gear-rack")},
                            {QStringLiteral("bevel"), QStringLiteral("gear-bevel")},
                            {QStringLiteral("cycloid"), QStringLiteral("gear-spur")},
                            {QStringLiteral("cycloid_ring"), QStringLiteral("gear-ring")},
                            {QStringLiteral("cycloid_rack"), QStringLiteral("gear-rack")},
                            {QStringLiteral("worm"), QStringLiteral("gear-helical")},
                            {QStringLiteral("worm_wheel"), QStringLiteral("gear-helical")},
                            {QStringLiteral("crown"), QStringLiteral("gear-bevel")},
                            {QStringLiteral("lantern"), QStringLiteral("gear-spur")},
                            {QStringLiteral("lantern_driver"), QStringLiteral("gear-spur")},
                            {QStringLiteral("hypocycloid_disc"), QStringLiteral("gear-spur")},
                            {QStringLiteral("spiral_bevel"), QStringLiteral("gear-bevel")}})
          .withTooltip(QObject::tr("The gear: involute or cycloidal, ring, rack, bevel, worm, crown, lantern or disc")),
      valueInput(QStringLiteral("module"), QObject::tr("Module"), ValueKind::Length, QStringLiteral("2 mm")).withStepMinimum(0.0, true)
          .withExactDefault()
          .withTooltip(
              QObject::tr("The tooth size: the pitch is pi times it; a helical gear's normal, a worm's axial module")),
      valueInput(QStringLiteral("teeth"), QObject::tr("Teeth"), ValueKind::Unitless, QStringLiteral("20"))
          .withTooltip(QObject::tr("The number of teeth; a rack's give its length when Length is empty"))
          .withVisible([](const CommandState& s) {
            return kindOf(s) != QStringLiteral("worm") && !lanternKind(s) && !discKind(s);
          }),
      // A lantern gear's pins, the pins its driver drives (mitcad#2607);
      // their diameter, Auto half the pitch.
      valueInput(QStringLiteral("pins"), QObject::tr("Pins"), ValueKind::Unitless, QStringLiteral("10"))
          .withTooltip(
              QObject::tr("The lantern gear's pins, at least 5; for a driver, those of the lantern gear it drives"))
          .withVisible(lanternForm),
      // A hypocycloid disc's lobes (mitcad#2607): its pins one more.
      valueInput(QStringLiteral("lobes"), QObject::tr("Lobes"), ValueKind::Unitless, QStringLiteral("11"))
          .withTooltip(QObject::tr("The disc's lobes, at least 5; its ring has one pin more"))
          .withVisible(discKind),
      valueInput(QStringLiteral("pin_diameter"), QObject::tr("Pin Diameter"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The diameter of the pins; empty: half the pitch"))
          .withVisible([](const CommandState& s) { return lanternForm(s) || discKind(s); }),
      // A hypocycloid disc's eccentricity (mitcad#2607): Auto, 0.35 modules.
      valueInput(QStringLiteral("eccentricity"), QObject::tr("Eccentricity"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The disc's center from the pin ring's, below half the module; empty: 0.35 modules"))
          .withVisible(discKind),
      // A worm (mitcad#2607): its starts, its length along its axis, its
      // lead angle (a worm wheel's too).
      // A throated wheel's Starts are its worm's (mitcad#2607).
      valueInput(QStringLiteral("starts"), QObject::tr("Starts"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The worm's threads, 1 to 8; for a throated wheel, those of its worm"))
          .withVisible([](const CommandState& s) { return kindOf(s) == QStringLiteral("worm") || throatedWheel(s); }),
      valueInput(QStringLiteral("lead_angle"), QObject::tr("Lead Angle"), ValueKind::Angle, QStringLiteral("5.71") + QChar(0x00B0))
          .withStepMinimum(0.0, true)
          .withTooltip(
              QObject::tr("How steeply the threads climb at the worm's pitch diameter; larger: a thicker worm"))
          .withVisible(wormKind),
      // A throated worm wheel, or a worm making one (mitcad#2607).
      checkInput(QStringLiteral("throated"), QObject::tr("Throated"), false)
          .withTooltip(QObject::tr("The wheel's face hollow round the worm, so more of each tooth touches it"))
          .withVisible([](const CommandState& s) { return kindOf(s) == QStringLiteral("worm_wheel") || wormPair(s); }),
      choiceInput(QStringLiteral("pressure_angle"), QObject::tr("Pressure Angle"), kPressureAngles, QStringLiteral("20"))
          .withTooltip(QObject::tr("The angle of the tooth flanks; gears that mesh share it"))
          .withVisible([](const CommandState& s) { return !cycloidal(s) && !lanternForm(s) && !discKind(s); }),
      valueInput(QStringLiteral("face_width"), QObject::tr("Face Width"), ValueKind::Length, QStringLiteral("10 mm")).withStepMinimum(0.0, true)
          .withTooltip(
              QObject::tr("The teeth's width: along the axis, a bevel gear's along its cone, a crown's radially"))
          .withVisible([](const CommandState& s) { return kindOf(s) != QStringLiteral("worm"); }),
      valueInput(QStringLiteral("worm_length"), QObject::tr("Length"), ValueKind::Length, QStringLiteral("40 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The worm's length along its axis"))
          .withVisible([](const CommandState& s) { return kindOf(s) == QStringLiteral("worm"); }),
      selectionInput(QStringLiteral("mesh_with"), QObject::tr("Mesh With"), SelectKind::Feature | SelectKind::Face, 0, 1)
          .withAccepts([](const SelectionItem& item) { return !item.creatingFeature().isEmpty(); })
          .withConvert([](const SelectionItem& item) {
            return SelectionItem{SelectKind::Feature, item.creatingFeature(), QString(), QString()};
          })
          .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            // The placement stays; the mesh sets the phase. The pick comes
            // as it was clicked (a face, owned by its body): its gear is
            // the feature that made it, as the selection keeps it.
            const QString feature = item.creatingFeature();
            setMate(state, feature.isEmpty() ? item.owner : feature, model);
          })
          .withTooltip(QObject::tr("A gear, one of its faces or its feature: turns this gear so the teeth engage"))
          .withVisible(
              [](const CommandState& s) { return !bevelKind(s) && !wormPair(s) && !crownPair(s) && !discPair(s); }),
      valueInput(QStringLiteral("mesh_angle"), QObject::tr("Mesh Angle"), ValueKind::Angle, QStringLiteral("0") + QChar(0x00B0))
          .withTooltip(QObject::tr("The direction from the other gear's center in which this gear lies beside it"))
          .withVisible(wormMesh),
      selectionInput(QStringLiteral("toward"), QObject::tr("Toward"), SelectKind::Point | SelectKind::Vertex |
                                                                          SelectKind::SketchPoint | SelectKind::Axis |
                                                                          SelectKind::Edge | SelectKind::SketchCurve |
                                                                          SelectKind::Face,
                     0, 1)
          .withAccepts(towardKind)
          .withTooltip(QObject::tr("The point or axis toward which the gear lies beside its mate, as kept from before"))
          .withVisible([](const CommandState& s) { return meshes(s) && !rackMate(s) && !placed(s) && towardKept(s); }),
      valueInput(QStringLiteral("position"), QObject::tr("Position"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Where along the rack the gear lies, from the middle of the rack's teeth"))
          .withVisible(rackMate),
      checkInput(QStringLiteral("helical"), QObject::tr("Helical Teeth"), false)
          .withTooltip(QObject::tr("Teeth along a helix of the Helix Angle instead of straight teeth"))
          .withVisible([](const CommandState& s) { return isOneOf(s, {"ring", "rack", "cycloid", "cycloid_ring", "cycloid_rack"}); }),
      valueInput(QStringLiteral("helix_angle"), QObject::tr("Helix Angle"), ValueKind::Angle, QStringLiteral("20") + QChar(0x00B0)).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The angle of the teeth to the axis, up to 45 degrees"))
          .withVisible(helixShown),
      // A spiral bevel gear's spiral angle (mitcad#2607); its hand below.
      valueInput(QStringLiteral("spiral_angle"), QObject::tr("Spiral Angle"), ValueKind::Angle,
                 QStringLiteral("35") + QChar(0x00B0))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The angle of the curved teeth to the lines from the apex, below 60 degrees"))
          .withVisible(spiralKind),
      checkInput(QStringLiteral("left_handed"), QObject::tr("Left-Handed"), false)
          .withTooltip(QObject::tr("The hand of the helix, the worm's threads or the spiral; right-handed when off"))
          .withVisible([](const CommandState& s) { return helixShown(s) || wormKind(s) || spiralKind(s); }),
      valueInput(QStringLiteral("gap"), QObject::tr("Gap"), ValueKind::Length, QStringLiteral("0 mm")).withStepMinimum(0.0)
          .withTooltip(QObject::tr("A gap between the two halves, cut a quarter module below the roots; 0: none"))
          .withVisible([](const CommandState& s) { return kindOf(s) == QStringLiteral("herringbone"); }),
      // A ring gear's rim, a crown gear's below its teeth, a hypocycloid
      // disc's pin ring's outside its pins (mitcad#2607).
      valueInput(QStringLiteral("rim"), QObject::tr("Rim Thickness"), ValueKind::Length, QStringLiteral("5 mm")).withStepMinimum(0.0, true)
          .withTooltip(
              QObject::tr("A ring's rim outside its roots, a crown gear's disc below its teeth, a pin ring's wall"))
          .withVisible([](const CommandState& s) {
            return modelKind(s) == QStringLiteral("ring") || crownKind(s) || discPair(s);
          }),
      // A lantern gear's discs (mitcad#2607): Auto, a pin's diameter.
      valueInput(QStringLiteral("disc_thickness"), QObject::tr("Disc Thickness"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The thickness of each of the two discs; empty: a pin's diameter"))
          .withVisible(lanternKind),
      valueInput(QStringLiteral("height"), QObject::tr("Height"), ValueKind::Length, QStringLiteral("20 mm"))
          .withTooltip(QObject::tr("The rack's height from its back to its tooth tips"))
          .withVisible([](const CommandState& s) { return modelKind(s) == QStringLiteral("rack"); }),
      valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length, QString())
          .withTooltip(QObject::tr("The rack's length, at least its teeth's; empty: the teeth times the pitch"))
          .withVisible([](const CommandState& s) { return modelKind(s) == QStringLiteral("rack"); }),
      valueInput(QStringLiteral("shaft_angle"), QObject::tr("Shaft Angle"), ValueKind::Angle, QStringLiteral("90") + QChar(0x00B0))
          .withTooltip(QObject::tr("The angle between the axes of the bevel gear and its mate"))
          .withVisible(bevelKind),
      valueInput(QStringLiteral("mate_teeth"), QObject::tr("Mate Teeth"), ValueKind::Unitless, QStringLiteral("20"))
          .withTooltip(QObject::tr("The teeth of the mate: a bevel gear's mate, a worm's wheel, a crown gear's pinion"))
          .withVisible([](const CommandState& s) { return bevelKind(s) || wormPair(s) || crownKind(s); }),
      checkInput(QStringLiteral("pair"), QObject::tr("Make the Pair"), true)
          .withTooltip(QObject::tr("Also makes the mate, placed to mesh: the bevel gear, wheel, pinion or pin ring"))
          .withVisible([](const CommandState& s) {
            return isOneOf(s, {"bevel", "spiral_bevel", "worm", "crown", "hypocycloid_disc"});
          }),
      // A worm's wheel's face width (mitcad#2607): Auto, the model's.
      valueInput(QStringLiteral("mate_face_width"), QObject::tr("Wheel Width"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The face width of the worm's wheel; empty: half the worm's outside diameter"))
          .withVisible(wormPair),
      // A crown gear's pinion's face width (mitcad#2607): Auto, the model's.
      valueInput(QStringLiteral("pinion_width"), QObject::tr("Pinion Width"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The face width of the pinion; empty: the crown gear's face width plus two modules"))
          .withVisible(crownPair),
      // A lantern gear's play is its driver's backlash (mitcad#2607).
      valueInput(QStringLiteral("backlash"), QObject::tr("Backlash"), ValueKind::Length, QStringLiteral("0 mm"))
          .withPrintedFit(QStringLiteral("gear"))
          .withTooltip(
              QObject::tr("Each tooth is thinner by half of it, so gears with the same value mesh with that play"))
          .withHeading(QObject::tr("Profile"))
          .withVisible([](const CommandState& s) { return !lanternKind(s); }),
      valueInput(QStringLiteral("profile_shift"), QObject::tr("Profile Shift"), ValueKind::Unitless, QStringLiteral("0"))
          .withTooltip(QObject::tr("Moves the teeth away from the axis, in modules: -1 to 0.8"))
          .withVisible([](const CommandState& s) {
            return !cycloidal(s) && !wormKind(s) && !crownKind(s) && !lanternForm(s) && !discKind(s);
          }),
      // A hypocycloid disc's output holes (mitcad#2607): their number, their
      // circle and the output pins (Auto, the model's); each hole the pin
      // and twice the eccentricity across.
      valueInput(QStringLiteral("output_holes"), QObject::tr("Output Holes"), ValueKind::Unitless, QStringLiteral("0"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The number of holes for the output pins, at least 2; 0: no holes"))
          .withVisible(discKind),
      valueInput(QStringLiteral("output_circle"), QObject::tr("Hole Circle"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The diameter of the circle through the holes' centers; empty: worked out"))
          .withVisible(discHoles),
      valueInput(QStringLiteral("output_pin_diameter"), QObject::tr("Output Pin Diameter"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The output pins' diameter; each hole is a pin and twice the eccentricity across"))
          .withVisible(discHoles),
      // Cycloidal teeth's rolling circles (mitcad#2607): Auto, 7.5 modules.
      valueInput(QStringLiteral("addendum_rolling_diameter"), QObject::tr("Addendum Rolling Circle"), ValueKind::Length,
                 QString())
          .withStepMinimum(0.0, true)
          .withTooltip(
              QObject::tr("The diameter of the circle that draws the flanks toward the tips; empty: 7.5 modules"))
          .withVisible(cycloidal),
      valueInput(QStringLiteral("dedendum_rolling_diameter"), QObject::tr("Dedendum Rolling Circle"), ValueKind::Length,
                 QString())
          .withStepMinimum(0.0, true)
          .withTooltip(
              QObject::tr("The diameter of the circle that draws the flanks toward the roots; empty: 7.5 modules"))
          .withVisible(cycloidal),
      choiceInput(QStringLiteral("bore"), QObject::tr("Bore"), kBores, QStringLiteral("none"))
          .withTooltip(QObject::tr("None; Plain: a round hole, on a shaft the shaft's; Thread: a thread's tap drill"))
          .withHeading(QObject::tr("Bore and hub"))
          .withVisible(takesBore),
      valueInput(QStringLiteral("bore_diameter"), QObject::tr("Bore Diameter"), ValueKind::Length, QStringLiteral("8 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The diameter of the plain bore through the gear and its hub"))
          .withVisible(ownPlainBore),
      textInput(QStringLiteral("thread"), QObject::tr("Thread Size"), QStringLiteral("M8x1.25"))
          .withTooltip(QObject::tr("The bore's thread, such as M8x1.25: the bore is its tap drill"))
          .withVisible([](const CommandState& s) { return takesBore(s) && s.choice(QStringLiteral("bore")) == QStringLiteral("thread"); }),
      checkInput(QStringLiteral("keyway"), QObject::tr("Keyway"), false)
          .withTooltip(QObject::tr("A DIN 6885 keyway in the bore, sized for its diameter"))
          .withVisible([](const CommandState& s) {
            return (takesBore(s) && s.choice(QStringLiteral("bore")) == QStringLiteral("plain")) || shaftBore(s);
          }),
      checkInput(QStringLiteral("hub"), QObject::tr("Hub"), false)
          .withTooltip(QObject::tr("A hub on the gear's end face; on a bevel or crown gear, on its back"))
          .withVisible(takesBore),
      valueInput(QStringLiteral("hub_diameter"), QObject::tr("Hub Diameter"), ValueKind::Length, QString()).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The hub's outside diameter; empty: the bore with a 2 mm wall all round"))
          .withVisible([](const CommandState& s) { return takesBore(s) && s.checked(QStringLiteral("hub")); }),
      valueInput(QStringLiteral("hub_length"), QObject::tr("Hub Length"), ValueKind::Length, QStringLiteral("8 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the hub stands out from the gear"))
          .withVisible([](const CommandState& s) { return takesBore(s) && s.checked(QStringLiteral("hub")); }),
  };
  def.inputs += operationInputs();
  // Keep Appearances of a join (mitcad#5765).
  def.inputs.append(keepAppearancesInput());

  def.init = [shared, place](CommandState& state, const CommandContext& model) {
    shared->editing.clear();
    state.setObject(QStringLiteral("toward_kept"), QJsonObject());
    // A new bevel gear's teeth are on the spherical involute (mitcad#2607).
    state.setObject(QStringLiteral("bevel_form"), QJsonObject());
    // A face selected before the command meshes with its gear; another
    // feature's face is no gear to mesh with.
    Selection& mesh = state.items(QStringLiteral("mesh_with"));
    if (!mesh.isEmpty()) {
      setMate(state, mesh.first().owner, model);
      if (mateKind(state).isEmpty()) {
        mesh.clear();
        state.setObject(QStringLiteral("mate"), QJsonObject());
      }
    }
    // Placed by a pick; one selected before the command places it.
    initPlace(state, model, place);
  };

  const auto buildGear = [place](const CommandState& state, const CommandContext& model) {
    Built result;
    const QString kind = modelKind(state);
    QJsonObject gear{{QStringLiteral("type"), QStringLiteral("gear")},
                     {QStringLiteral("kind"), kind},
                     {QStringLiteral("module"), state.expression(QStringLiteral("module"))},
                     {QStringLiteral("teeth"), state.expression(QStringLiteral("teeth"))},
                     {QStringLiteral("face_width"), state.expression(QStringLiteral("face_width"))}};
    if (wormKind(state)) {
      // A worm's starts and length, a worm's and a wheel's lead angle
      // (mitcad#2607).
      if (kind == QStringLiteral("worm")) {
        gear.insert(QStringLiteral("teeth"), state.expression(QStringLiteral("starts")));
        gear.insert(QStringLiteral("face_width"), state.expression(QStringLiteral("worm_length")));
      }
      gear.insert(QStringLiteral("lead_angle"), state.expression(QStringLiteral("lead_angle")));
      if (state.checked(QStringLiteral("left_handed"))) {
        gear.insert(QStringLiteral("left_handed"), true);
      }
      if (wormPair(state)) {
        gear.insert(QStringLiteral("pair"), true);
        gear.insert(QStringLiteral("mate_teeth"), state.expression(QStringLiteral("mate_teeth")));
        if (std::isfinite(state.value(QStringLiteral("mate_face_width")))) {
          gear.insert(QStringLiteral("mate_face_width"), state.expression(QStringLiteral("mate_face_width")));
        }
      }
      // A throated wheel, made for its worm's starts (mitcad#2607).
      if ((wormPair(state) || kind == QStringLiteral("worm_wheel")) && state.checked(QStringLiteral("throated"))) {
        gear.insert(QStringLiteral("throated"), true);
        if (kind == QStringLiteral("worm_wheel")) {
          gear.insert(QStringLiteral("mate_teeth"), state.expression(QStringLiteral("starts")));
        }
      }
    }
    if (crownKind(state)) {
      // A crown gear's pinion's teeth and its rim, its pair's pinion's width
      // (mitcad#2607).
      gear.insert(QStringLiteral("mate_teeth"), state.expression(QStringLiteral("mate_teeth")));
      gear.insert(QStringLiteral("rim"), state.expression(QStringLiteral("rim")));
      if (crownPair(state)) {
        gear.insert(QStringLiteral("pair"), true);
        if (std::isfinite(state.value(QStringLiteral("pinion_width")))) {
          gear.insert(QStringLiteral("mate_face_width"), state.expression(QStringLiteral("pinion_width")));
        }
      }
    }
    if (lanternForm(state)) {
      // A lantern gear's pins and discs, its driver's lantern's pins; the
      // pins' diameter typed or Auto (mitcad#2607).
      if (lanternKind(state)) {
        gear.insert(QStringLiteral("teeth"), state.expression(QStringLiteral("pins")));
        if (std::isfinite(state.value(QStringLiteral("disc_thickness")))) {
          gear.insert(QStringLiteral("rim"), state.expression(QStringLiteral("disc_thickness")));
        }
      } else {
        gear.insert(QStringLiteral("tooth_form"), QStringLiteral("lantern"));
        gear.insert(QStringLiteral("mate_teeth"), state.expression(QStringLiteral("pins")));
      }
      if (std::isfinite(state.value(QStringLiteral("pin_diameter")))) {
        gear.insert(QStringLiteral("pin_diameter"), state.expression(QStringLiteral("pin_diameter")));
      }
    }
    if (discKind(state)) {
      // A hypocycloid disc's lobes, pins and eccentricity, its output holes,
      // its pair's ring's wall; Auto values left out (mitcad#2607).
      gear.insert(QStringLiteral("teeth"), state.expression(QStringLiteral("lobes")));
      for (const char* key : {"pin_diameter", "eccentricity"}) {
        if (std::isfinite(state.value(QLatin1String(key)))) {
          gear.insert(QLatin1String(key), state.expression(QLatin1String(key)));
        }
      }
      if (discHoles(state)) {
        gear.insert(QStringLiteral("output_holes"), state.expression(QStringLiteral("output_holes")));
        for (const char* key : {"output_circle", "output_pin_diameter"}) {
          if (std::isfinite(state.value(QLatin1String(key)))) {
            gear.insert(QLatin1String(key), state.expression(QLatin1String(key)));
          }
        }
      }
      if (discPair(state)) {
        gear.insert(QStringLiteral("pair"), true);
        gear.insert(QStringLiteral("rim"), state.expression(QStringLiteral("rim")));
      }
    }
    if (byMesh(state)) {
      // Along the rack it meshes with, or a rack beside its pinion; a worm
      // or a wheel, a crown gear or its pinion beside its mate in the
      // direction of Mesh Angle.
      QJsonObject mesh{{QStringLiteral("gear"), state.items(QStringLiteral("mesh_with")).first().owner}};
      if (wormMesh(state)) {
        if (nonZero(state, QStringLiteral("mesh_angle"))) {
          mesh.insert(QStringLiteral("angle"), state.expression(QStringLiteral("mesh_angle")));
        }
      } else if (rackMate(state)) {
        if (nonZero(state, QStringLiteral("position"))) {
          mesh.insert(QStringLiteral("position"), state.expression(QStringLiteral("position")));
        }
      } else if (!state.items(QStringLiteral("toward")).isEmpty()) {
        mesh.insert(QStringLiteral("toward"), state.items(QStringLiteral("toward")).first().reference());
      } else if (state.object(QStringLiteral("mesh_kept")).contains(QStringLiteral("angle"))) {
        mesh.insert(QStringLiteral("angle"), state.object(QStringLiteral("mesh_kept")).value(QStringLiteral("angle")));
      }
      gear.insert(QStringLiteral("mesh_with"), mesh);
    } else if (keepsPlane(state)) {
      // A rack, a bevel pair: the plane and the centre in it; as written
      // while the placement is unchanged.
      const auto plane = planeCenterOf(state, model);
      if (!plane) {
        return Built::failure(QObject::tr("Pick a face or a plane for it"), QStringLiteral("at"));
      }
      const QJsonObject earlier = keptEarlierForm(state, model, place);
      if (!earlier.isEmpty()) {
        for (auto it = earlier.begin(); it != earlier.end(); ++it) {
          gear.insert(it.key(), it.value());
        }
      } else {
        gear.insert(QStringLiteral("plane"), plane->first);
        gear.insert(QStringLiteral("center"), plane->second);
        // A rack runs along Reference 1 (mitcad#656), Angle from there.
        const double along = kind == QStringLiteral("rack") ? referenceAngle(state, model) : 0.0;
        const bool turned = nonZero(state, QStringLiteral("at_angle"));
        if (std::abs(along) > 1e-9) {
          const QString base = degrees(along) + QStringLiteral(" deg");
          gear.insert(QStringLiteral("angle"),
                      turned ? QStringLiteral("%1 + (%2)").arg(base, state.expression(QStringLiteral("at_angle")))
                             : base);
        } else if (turned) {
          gear.insert(QStringLiteral("angle"), state.expression(QStringLiteral("at_angle")));
        }
      }
    } else {
      if (!addPlace(gear, state, model, place, result)) {
        return result;
      }
      if (meshes(state)) {
        const QString mate = state.items(QStringLiteral("mesh_with")).first().owner;
        QJsonObject mesh{{QStringLiteral("gear"), mate}};
        if (gear.contains(QStringLiteral("seat"))) {
          return Built::failure(QObject::tr("A gear that meshes goes on a shaft of its own component"),
                                QStringLiteral("at"));
        }
        if (gear.contains(QStringLiteral("mesh_with")) &&
            gear.value(QStringLiteral("mesh_with")).toObject().value(QStringLiteral("gear")).toString() != mate) {
          // Written beside another mate: where it is now, by `at`.
          gear.remove(QStringLiteral("mesh_with"));
          gear.insert(QStringLiteral("at"), atOf(state, model, place));
        }
        if (gear.contains(QStringLiteral("mesh_with"))) {
          // Written beside its mate at an angle, its placement unchanged:
          // kept as it was.
          mesh = gear.value(QStringLiteral("mesh_with")).toObject();
        } else if (gear.contains(QStringLiteral("at"))) {
          // Where its placement puts it, turned by the mesh to engage.
          QJsonObject at = gear.value(QStringLiteral("at")).toObject();
          at.remove(QStringLiteral("angle"));
          at.remove(QStringLiteral("align"));
          gear.insert(QStringLiteral("at"), at);
        } else if (towardKept(state) && !state.items(QStringLiteral("toward")).isEmpty()) {
          mesh.insert(QStringLiteral("toward"), state.items(QStringLiteral("toward")).first().reference());
        } else if (!towardKept(state)) {
          return Built::failure(QObject::tr("Pick where the gear goes"), QStringLiteral("at"));
        }
        gear.insert(QStringLiteral("mesh_with"), mesh);
      } else if (!gear.contains(QStringLiteral("at")) && !gear.contains(QStringLiteral("seat")) &&
                 !gear.contains(QStringLiteral("plane"))) {
        return Built::failure(QObject::tr("Pick where the gear goes"), QStringLiteral("at"));
      }
    }
    const QString pressure = state.choice(QStringLiteral("pressure_angle"));
    if (pressure != QStringLiteral("20") && !pressure.isEmpty() && !cycloidal(state) && !lanternForm(state) &&
        !discKind(state)) {
      gear.insert(QStringLiteral("pressure_angle"), pressure + QStringLiteral(" deg"));
    }
    if (cycloidal(state)) {
      // Its rolling circles: typed, or Auto (mitcad#2607).
      gear.insert(QStringLiteral("tooth_form"), QStringLiteral("cycloid"));
      for (const char* key : {"addendum_rolling_diameter", "dedendum_rolling_diameter"}) {
        if (std::isfinite(state.value(QLatin1String(key)))) {
          gear.insert(QLatin1String(key), state.expression(QLatin1String(key)));
        }
      }
    }
    if (helixShown(state)) {
      gear.insert(QStringLiteral("helix_angle"), state.expression(QStringLiteral("helix_angle")));
      if (state.checked(QStringLiteral("left_handed"))) {
        gear.insert(QStringLiteral("left_handed"), true);
      }
    }
    if (kind == QStringLiteral("herringbone") && nonZero(state, QStringLiteral("gap"))) {
      gear.insert(QStringLiteral("gap"), state.expression(QStringLiteral("gap")));
    }
    if (kind == QStringLiteral("ring")) {
      gear.insert(QStringLiteral("rim"), state.expression(QStringLiteral("rim")));
    }
    if (kind == QStringLiteral("rack")) {
      gear.insert(QStringLiteral("height"), state.expression(QStringLiteral("height")));
      if (nonZero(state, QStringLiteral("length"))) {
        gear.insert(QStringLiteral("length"), state.expression(QStringLiteral("length")));
      }
    }
    if (kind == QStringLiteral("bevel")) {
      gear.insert(QStringLiteral("shaft_angle"), state.expression(QStringLiteral("shaft_angle")));
      gear.insert(QStringLiteral("mate_teeth"), state.expression(QStringLiteral("mate_teeth")));
      if (state.checked(QStringLiteral("pair"))) {
        gear.insert(QStringLiteral("pair"), true);
      }
      // A spiral bevel gear's spiral and hand, its teeth on the spherical
      // involute; a straight one's teeth on it too unless it was saved with
      // the involute form on its back cone (mitcad#2607).
      if (spiralKind(state)) {
        gear.insert(QStringLiteral("spiral_angle"), state.expression(QStringLiteral("spiral_angle")));
        if (state.checked(QStringLiteral("left_handed"))) {
          gear.insert(QStringLiteral("left_handed"), true);
        }
      } else if (!state.object(QStringLiteral("bevel_form")).value(QStringLiteral("back_cone")).toBool()) {
        gear.insert(QStringLiteral("tooth_form"), QStringLiteral("spherical_involute"));
      }
    }
    if (std::isfinite(state.value(QStringLiteral("backlash"))) && !lanternKind(state)) {
      gear.insert(QStringLiteral("backlash"), state.expression(QStringLiteral("backlash")));
    }
    if (!cycloidal(state) && !wormKind(state) && !crownKind(state) && !lanternForm(state) && !discKind(state) &&
        nonZero(state, QStringLiteral("profile_shift"))) {
      gear.insert(QStringLiteral("profile_shift"), state.expression(QStringLiteral("profile_shift")));
    }
    const bool pair = (kind == QStringLiteral("bevel") && state.checked(QStringLiteral("pair"))) || wormPair(state) ||
                      crownPair(state);
    if (!shaftBore(state)) {
      gear.remove(QStringLiteral("bore_clearance"));
    }
    if (takesBore(state) && !pair) {
      const QString bore = state.choice(QStringLiteral("bore"));
      if (shaftBore(state)) {
        // The shaft's diameter and the bore clearance.
        if (state.checked(QStringLiteral("keyway"))) {
          gear.insert(QStringLiteral("keyway"), true);
        }
      } else if (bore == QStringLiteral("plain")) {
        gear.insert(QStringLiteral("bore"), QJsonObject{{QStringLiteral("type"), QStringLiteral("plain")},
                                                        {QStringLiteral("diameter"),
                                                         state.expression(QStringLiteral("bore_diameter"))}});
        if (state.checked(QStringLiteral("keyway"))) {
          gear.insert(QStringLiteral("keyway"), true);
        }
      } else if (bore == QStringLiteral("thread")) {
        gear.insert(QStringLiteral("bore"),
                    QJsonObject{{QStringLiteral("type"), QStringLiteral("thread")},
                                {QStringLiteral("thread"),
                                 QJsonObject{{QStringLiteral("designation"), state.text(QStringLiteral("thread")).trimmed()}}}});
      }
      if (state.checked(QStringLiteral("hub"))) {
        gear.insert(QStringLiteral("hub"),
                    std::isfinite(state.value(QStringLiteral("hub_diameter")))
                        ? QJsonObject{{QStringLiteral("diameter"), state.expression(QStringLiteral("hub_diameter"))},
                                      {QStringLiteral("length"), state.expression(QStringLiteral("hub_length"))}}
                        : QJsonObject{{QStringLiteral("length"), state.expression(QStringLiteral("hub_length"))}});
      }
    }
    addOperation(gear, state);
    addKeepAppearances(gear, state);
    result.def = gear;
    return result;
  };
  def.build = buildGear;
  // A rack's Length and a Hub Diameter left empty: the model's pitch line
  // and hub (mitcad#656, Auto with the value worked out).
  for (InputDef& input : def.inputs) {
    const QString value = input.id == QStringLiteral("length")         ? QStringLiteral("pitch_line_length")
                          : input.id == QStringLiteral("hub_diameter") ? QStringLiteral("hub_diameter")
                          : input.id == QStringLiteral("pinion_width") ? QStringLiteral("mate_face_width")
                          // A lantern gear's discs and pins (mitcad#2607).
                          : input.id == QStringLiteral("disc_thickness") ? QStringLiteral("rim")
                          : input.id == QStringLiteral("pin_diameter")   ? QStringLiteral("pin_diameter")
                          // A hypocycloid disc's (mitcad#2607).
                          : input.id == QStringLiteral("output_circle") ? QStringLiteral("output_circle_diameter")
                          : input.id == QStringLiteral("eccentricity") ||
                                  input.id == QStringLiteral("output_pin_diameter")
                              ? input.id
                          : input.id == QStringLiteral("addendum_rolling_diameter") ||
                                  input.id == QStringLiteral("dedendum_rolling_diameter") ||
                                  input.id == QStringLiteral("mate_face_width")
                              ? input.id
                              : QString();
    if (value.isEmpty()) {
      continue;
    }
    input.autoText = [buildGear, value](const CommandState& state, const CommandContext& model) -> QString {
      Built built = buildGear(state, model);
      if (!built.error.isEmpty()) {
        return QString();
      }
      built.def.remove(QStringLiteral("type"));
      try {
        const QJsonValue worked = model.queryObject({{QStringLiteral("query"), QStringLiteral("gear_values")},
                                                     {QStringLiteral("def"), built.def}})
                                      .value(value);
        return worked.isDouble() ? shortLength(worked.toDouble(), model) : QString();
      } catch (...) {
        return QString();
      }
    };
  }

  // The derived values of the definition the preview showed.
  def.note = [buildGear](const CommandState& state, const CommandContext& model) -> QString {
    Built built = buildGear(state, model);
    if (!built.error.isEmpty()) {
      return QString();
    }
    built.def.remove(QStringLiteral("type"));
    QJsonObject values;
    try {
      values = model.queryObject({{QStringLiteral("query"), QStringLiteral("gear_values")},
                                  {QStringLiteral("def"), built.def}});
    } catch (...) {
      return QString();
    }
    QStringList parts;
    const auto add = [&](const char* key, const QString& text) {
      if (values.contains(QLatin1String(key))) {
        parts << text.arg(lengthOf(values, key, model));
      }
    };
    add("pitch_diameter", QObject::tr("pitch diameter %1"));
    // A hypocycloid disc's pins' circle (mitcad#2607).
    add("pin_circle_diameter", QObject::tr("pin circle %1"));
    add("outside_diameter", QObject::tr("outside %1"));
    // A throated worm wheel's throat in its middle plane (mitcad#2607).
    add("throat_diameter", QObject::tr("throat %1"));
    add("inside_diameter", QObject::tr("inside %1"));
    add("root_diameter", QObject::tr("root %1"));
    add("pitch_line_length", QObject::tr("pitch line %1"));
    add("cone_distance", QObject::tr("cone distance %1"));
    // A crown gear's longest face width (mitcad#2607).
    add("max_face_width", QObject::tr("longest face width %1"));
    if (values.contains(QStringLiteral("pitch_angle"))) {
      // In degrees to 0.01, with a degree sign, as the other angles (mitcad#656).
      const double pitch = values.value(QStringLiteral("pitch_angle")).toDouble() * 180.0 / 3.14159265358979323846;
      parts << QObject::tr("pitch angle %1").arg(number(std::round(pitch * 100.0) / 100.0) + QChar(0x00B0));
    }
    add("centre_distance", QObject::tr("center distance %1"));
    // The ratio of a mesh, a worm's pair's (mitcad#2607).
    if (values.contains(QStringLiteral("ratio"))) {
      parts << QObject::tr("ratio %1").arg(number(std::round(values.value(QStringLiteral("ratio")).toDouble() * 1e4) / 1e4));
    }
    // A hypocycloid disc's output holes (mitcad#2607).
    add("output_hole_diameter", QObject::tr("output holes %1"));
    // How long a lantern gear's driver keeps a pin, in pitches (mitcad#2607).
    if (values.contains(QStringLiteral("contact_ratio"))) {
      parts << QObject::tr("contact ratio %1")
                   .arg(number(std::round(values.value(QStringLiteral("contact_ratio")).toDouble() * 100.0) / 100.0));
    }
    // The bore a shaft gives (mitcad#578).
    const QString shaft = shaftNote(values, model);
    if (!shaft.isEmpty()) {
      parts << shaft;
    }
    if (values.value(QStringLiteral("undercut")).toBool()) {
      parts << QObject::tr("undercut");
    }
    if (parts.isEmpty()) {
      return QString();
    }
    parts.first()[0] = parts.first()[0].toUpper();
    return parts.join(QStringLiteral(", "));
  };

  def.load = [shared, place](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString uid = feature.value(QStringLiteral("uid")).toString();
    shared->editing = uid;
    const QString kind = feature.value(QStringLiteral("kind")).toString(QStringLiteral("spur"));
    // A cycloid gear, ring or rack: the Type list's Cycloid entries
    // (mitcad#2607; Helical Teeth from its helix angle below).
    const bool cycloid = feature.value(QStringLiteral("tooth_form")).toString() == QStringLiteral("cycloid");
    // A lantern gear's driver: the Type list's Lantern Driver (mitcad#2607).
    const bool driver = feature.value(QStringLiteral("tooth_form")).toString() == QStringLiteral("lantern");
    // A spiral bevel gear: the Type list's Spiral Bevel; a bevel gear saved
    // without a tooth form keeps the involute form on its back cone
    // (mitcad#2607).
    const QJsonValue spiral = feature.value(QStringLiteral("spiral_angle"));
    const bool spiralBevel = kind == QStringLiteral("bevel") && !spiral.isUndefined() && !spiral.isNull();
    state.setObject(QStringLiteral("bevel_form"),
                    kind == QStringLiteral("bevel") && !spiralBevel && !feature.contains(QStringLiteral("tooth_form"))
                        ? QJsonObject{{QStringLiteral("back_cone"), true}}
                        : QJsonObject());
    if (spiralBevel) {
      loadValue(state, QStringLiteral("spiral_angle"), spiral, feature, context);
    }
    state.setChoice(QStringLiteral("kind"), driver                           ? QStringLiteral("lantern_driver")
                                            : spiralBevel                    ? QStringLiteral("spiral_bevel")
                                            : !cycloid                       ? kind
                                            : kind == QStringLiteral("ring") ? QStringLiteral("cycloid_ring")
                                            : kind == QStringLiteral("rack") ? QStringLiteral("cycloid_rack")
                                                                             : QStringLiteral("cycloid"));
    // A lantern gear's pins (its teeth) and discs, its driver's lantern's
    // pins (its mate's teeth); their diameter.
    if (kind == QStringLiteral("lantern")) {
      loadCount(state, QStringLiteral("pins"), feature.value(QStringLiteral("teeth")), feature, context);
      loadValue(state, QStringLiteral("disc_thickness"), feature.value(QStringLiteral("rim")), feature, context);
    } else if (driver) {
      loadCount(state, QStringLiteral("pins"), feature.value(QStringLiteral("mate_teeth")), feature, context);
    }
    loadValue(state, QStringLiteral("pin_diameter"), feature.value(QStringLiteral("pin_diameter")), feature, context);
    // A hypocycloid disc's lobes (its teeth), eccentricity and output holes
    // (mitcad#2607).
    if (kind == QStringLiteral("hypocycloid_disc")) {
      loadCount(state, QStringLiteral("lobes"), feature.value(QStringLiteral("teeth")), feature, context);
      loadValue(state, QStringLiteral("eccentricity"), feature.value(QStringLiteral("eccentricity")), feature, context);
      loadCount(state, QStringLiteral("output_holes"), feature.value(QStringLiteral("output_holes")), feature, context);
      loadValue(state, QStringLiteral("output_circle"), feature.value(QStringLiteral("output_circle")), feature, context);
      loadValue(state, QStringLiteral("output_pin_diameter"), feature.value(QStringLiteral("output_pin_diameter")),
                feature, context);
    }
    loadValue(state, QStringLiteral("addendum_rolling_diameter"), feature.value(QStringLiteral("addendum_rolling_diameter")),
              feature, context);
    loadValue(state, QStringLiteral("dedendum_rolling_diameter"), feature.value(QStringLiteral("dedendum_rolling_diameter")),
              feature, context);
    state.setChecked(QStringLiteral("pair"), feature.value(QStringLiteral("pair")).toBool());
    const QJsonObject mesh = feature.value(QStringLiteral("mesh_with")).toObject();
    if (!mesh.isEmpty()) {
      const QString mate = mesh.value(QStringLiteral("gear")).toString();
      state.setItems(QStringLiteral("mesh_with"), {SelectionItem{SelectKind::Feature, mate, QString(), QString()}});
      setMate(state, mate, context);
      loadValue(state, QStringLiteral("position"), mesh.value(QStringLiteral("position")), feature, context);
    }
    const bool byMate = !mesh.isEmpty() && !feature.contains(QStringLiteral("at"));
    state.setObject(QStringLiteral("toward_kept"), QJsonObject());
    state.setObject(QStringLiteral("mesh_kept"), QJsonObject());
    const bool worm = kind == QStringLiteral("worm") || kind == QStringLiteral("worm_wheel");
    if (worm) {
      // A worm's starts and length, its and a wheel's lead angle, a pair's
      // wheel's width (mitcad#2607).
      if (kind == QStringLiteral("worm")) {
        loadCount(state, QStringLiteral("starts"), feature.value(QStringLiteral("teeth")), feature, context);
        loadValue(state, QStringLiteral("worm_length"), feature.value(QStringLiteral("face_width")), feature, context);
      }
      loadValue(state, QStringLiteral("lead_angle"), feature.value(QStringLiteral("lead_angle")), feature, context);
      loadValue(state, QStringLiteral("mate_face_width"), feature.value(QStringLiteral("mate_face_width")), feature,
                context);
      // A throated wheel and its worm's starts (mitcad#2607).
      state.setChecked(QStringLiteral("throated"), feature.value(QStringLiteral("throated")).toBool());
      if (kind == QStringLiteral("worm_wheel") && feature.value(QStringLiteral("throated")).toBool()) {
        loadCount(state, QStringLiteral("starts"), feature.value(QStringLiteral("mate_teeth")), feature, context);
      }
    }
    // A crown gear's pair's pinion's width (mitcad#2607); a crown gear or
    // its pinion beside its mate.
    const bool crown =
        kind == QStringLiteral("crown") || (!mesh.isEmpty() && mateKind(state) == QStringLiteral("crown"));
    if (kind == QStringLiteral("crown")) {
      loadValue(state, QStringLiteral("pinion_width"), feature.value(QStringLiteral("mate_face_width")), feature,
                context);
    }
    // A hypocycloid disc or a lantern gear beside the other (mitcad#2607).
    const bool disc = kind == QStringLiteral("hypocycloid_disc") ||
                      (!mesh.isEmpty() && mateKind(state) == QStringLiteral("hypocycloid_disc"));
    if (byMate && (worm || crown || disc)) {
      // A worm or a wheel, a crown gear or its pinion, a hypocycloid disc
      // or its pin ring beside its mate: Mesh Angle.
      loadPlace(QJsonObject{{QStringLiteral("uid"), uid}}, state, context, place);
      clearPlace(state);
      loadValue(state, QStringLiteral("mesh_angle"), mesh.value(QStringLiteral("angle")), feature, context);
    } else if (byMate && kind == QStringLiteral("rack")) {
      // A rack beside its pinion keeps the direction it was written with
      // until Toward is picked.
      loadPlace(QJsonObject{{QStringLiteral("uid"), uid}}, state, context, place);
      clearPlace(state);
      const QJsonValue angle = mesh.value(QStringLiteral("angle"));
      if (!angle.isUndefined() && !angle.isNull()) {
        state.setObject(QStringLiteral("mesh_kept"), {{QStringLiteral("angle"), context.valueText(angle, uid)}});
      }
      const QJsonValue toward = mesh.value(QStringLiteral("toward"));
      if (!toward.isUndefined()) {
        state.setItems(QStringLiteral("toward"), {itemOf(toward, context)});
        state.setObject(QStringLiteral("toward_kept"), {{QStringLiteral("on"), true}});
      }
    } else if (byMate && !mesh.contains(QStringLiteral("position")) && !mesh.contains(QStringLiteral("toward"))) {
      // Written beside its mate at an angle (mitcad#656): placed where it
      // is, measured from the origin axes; the mesh turns it.
      loadPlace(QJsonObject{{QStringLiteral("uid"), uid}}, state, context, place);
      if (const auto frame = builtFrame(feature, uid, context)) {
        placeAtFrame(state, context, *frame);
        logPlacement(state, context, place);
        // Saved as it was while the placement is unchanged.
        keepEarlierForm(state, context, place, {{QStringLiteral("mesh_with"), mesh}});
      }
    } else if (byMate) {
      loadPlace(QJsonObject{{QStringLiteral("uid"), uid}}, state, context, place);
      clearPlace(state);
      // Beside its mate toward a point or an axis: Toward, only for these.
      state.setObject(QStringLiteral("toward_kept"), {{QStringLiteral("on"), true}});
      const QJsonValue toward = mesh.value(QStringLiteral("toward"));
      if (!toward.isUndefined()) {
        state.setItems(QStringLiteral("toward"), {itemOf(toward, context)});
      }
    } else {
      loadPlace(feature, state, context, place);
    }
    loadValue(state, QStringLiteral("module"), feature.value(QStringLiteral("module")), feature, context);
    loadCount(state, QStringLiteral("teeth"), feature.value(QStringLiteral("teeth")), feature, context);
    loadValue(state, QStringLiteral("face_width"), feature.value(QStringLiteral("face_width")), feature, context);
    const QJsonValue pressure = feature.value(QStringLiteral("pressure_angle"));
    if (!pressure.isUndefined() && !pressure.isNull()) {
      // The panel's choices: 14.5, 20 or 25 degrees (canEdit refuses others).
      const double degrees = evaluatedSlot(pressure, uid, QStringLiteral("angle"), context) * 180.0 / 3.14159265358979323846;
      state.setChoice(QStringLiteral("pressure_angle"),
                      std::abs(degrees - 14.5) < 1e-6 ? QStringLiteral("14.5")
                      : std::abs(degrees - 25.0) < 1e-6 ? QStringLiteral("25")
                                                         : QStringLiteral("20"));
    }
    const QJsonValue helix = feature.value(QStringLiteral("helix_angle"));
    state.setChecked(QStringLiteral("helical"), !helix.isUndefined() && !helix.isNull());
    loadValue(state, QStringLiteral("helix_angle"), helix, feature, context);
    state.setChecked(QStringLiteral("left_handed"), feature.value(QStringLiteral("left_handed")).toBool());
    loadValue(state, QStringLiteral("gap"), feature.value(QStringLiteral("gap")), feature, context);
    loadValue(state, QStringLiteral("rim"), feature.value(QStringLiteral("rim")), feature, context);
    loadValue(state, QStringLiteral("height"), feature.value(QStringLiteral("height")), feature, context);
    loadValue(state, QStringLiteral("length"), feature.value(QStringLiteral("length")), feature, context);
    if (zeroOrNone(feature.value(QStringLiteral("length")))) {
      state.setText(QStringLiteral("length"), QString()); // Auto: the pitch line
    }
    loadValue(state, QStringLiteral("shaft_angle"), feature.value(QStringLiteral("shaft_angle")), feature, context);
    loadCount(state, QStringLiteral("mate_teeth"), feature.value(QStringLiteral("mate_teeth")), feature, context);
    loadValue(state, QStringLiteral("backlash"), feature.value(QStringLiteral("backlash")), feature, context);
    loadCount(state, QStringLiteral("profile_shift"), feature.value(QStringLiteral("profile_shift")), feature, context);
    const QJsonObject bore = feature.value(QStringLiteral("bore")).toObject();
    const QString boreType = bore.value(QStringLiteral("type")).toString(QStringLiteral("none"));
    // On a shaft without a bore of its own: the shaft's, a plain one.
    state.setChoice(QStringLiteral("bore"),
                    onShaft(state, place) && boreType == QStringLiteral("none") ? QStringLiteral("plain") : boreType);
    loadValue(state, QStringLiteral("bore_diameter"), bore.value(QStringLiteral("diameter")), feature, context);
    if (boreType == QStringLiteral("thread")) {
      state.setText(QStringLiteral("thread"),
                    bore.value(QStringLiteral("thread")).toObject().value(QStringLiteral("designation")).toString());
    }
    state.setChecked(QStringLiteral("keyway"), feature.value(QStringLiteral("keyway")).toBool());
    const QJsonObject hub = feature.value(QStringLiteral("hub")).toObject();
    state.setChecked(QStringLiteral("hub"), !hub.isEmpty());
    loadValue(state, QStringLiteral("hub_diameter"), hub.value(QStringLiteral("diameter")), feature, context);
    loadValue(state, QStringLiteral("hub_length"), hub.value(QStringLiteral("length")), feature, context);
    loadOperation(feature, state);
    loadKeepAppearances(feature, state);
  };

  // Only what the panel can show: a placement it shows (a gear beside its
  // mate where the plane or the origin plane square to its axis holds it)
  // and a thread of the ISO metric standard.
  def.canEdit = [&context](const QJsonObject& feature) {
    if (!placeShowable(feature, context)) {
      return false;
    }
    // Cycloidal teeth: the Type list has spur, helical, ring and rack ones
    // (mitcad#2607).
    const QString kind = feature.value(QStringLiteral("kind")).toString();
    if (feature.value(QStringLiteral("tooth_form")).toString() == QStringLiteral("cycloid") &&
        (kind == QStringLiteral("herringbone") || kind == QStringLiteral("bevel"))) {
      return false;
    }
    // Lantern teeth: the Type list has a spur gear's (mitcad#2607).
    if (feature.value(QStringLiteral("tooth_form")).toString() == QStringLiteral("lantern") &&
        kind != QStringLiteral("spur")) {
      return false;
    }
    // Spherical involute teeth: a bevel gear's (mitcad#2607).
    if (feature.value(QStringLiteral("tooth_form")).toString() == QStringLiteral("spherical_involute") &&
        kind != QStringLiteral("bevel")) {
      return false;
    }
    const QJsonObject mesh = feature.value(QStringLiteral("mesh_with")).toObject();
    const QJsonValue toward = mesh.value(QStringLiteral("toward"));
    if (!toward.isUndefined() && !isShowable(toward, context)) {
      return false;
    }
    const QString uid = feature.value(QStringLiteral("uid")).toString();
    // A crown gear and its pinion (mitcad#2607) beside each other: Mesh
    // Angle, as a worm and its wheel.
    const bool crown = kind == QStringLiteral("crown") ||
                       (!mesh.isEmpty() &&
                        gearKindOf(mesh.value(QStringLiteral("gear")).toString(), context) == QStringLiteral("crown"));
    // A hypocycloid disc and its pin ring (mitcad#2607) beside each other:
    // Mesh Angle too.
    const bool disc = kind == QStringLiteral("hypocycloid_disc") ||
                      (!mesh.isEmpty() && gearKindOf(mesh.value(QStringLiteral("gear")).toString(), context) ==
                                              QStringLiteral("hypocycloid_disc"));
    if (!mesh.isEmpty() && !feature.contains(QStringLiteral("at")) && !mesh.contains(QStringLiteral("position")) &&
        toward.isUndefined() && !uid.isEmpty() && kind != QStringLiteral("rack") && kind != QStringLiteral("worm") &&
        kind != QStringLiteral("worm_wheel") && !crown && !disc) {
      CommandState probe;
      const auto frame = builtFrame(feature, uid, context);
      if (!frame || !placeAtFrame(probe, context, *frame)) {
        return false;
      }
    }
    const QJsonObject thread = feature.value(QStringLiteral("bore")).toObject().value(QStringLiteral("thread")).toObject();
    return thread.value(QStringLiteral("standard")).isUndefined();
  };

  // After OK (describe reads the model after it): a gear that meshes with
  // another has their joints linked when both have one and they are not
  // linked yet, once the model is idle again.
  def.describe = [shared, &host](const CommandState& state, const CommandContext&) {
    const QString editing = shared->editing;
    if (meshes(state)) {
      linkLater(host, editing);
    }
    // A worm's starts, a lantern gear's pins, a hypocycloid disc's lobes
    // (mitcad#2607).
    const bool worm = kindOf(state) == QStringLiteral("worm");
    const bool pins = lanternKind(state);
    const QString count = worm             ? QStringLiteral("starts")
                          : pins           ? QStringLiteral("pins")
                          : discKind(state) ? QStringLiteral("lobes")
                                           : QStringLiteral("teeth");
    return QStringLiteral("Added gear (%1), %2 %3, module %4")
        .arg(label(kKinds, kindOf(state)))
        .arg(number(state.value(count)))
        .arg(count)
        .arg(number(state.value(QStringLiteral("module"))));
  };
  return def;
}

void linkLater(DocumentHost& host, const QString& editing) {
  {
    QTimer::singleShot(0, qApp, [&host, editing] {
      host.whenIdle(qApp, [&host, editing] {
        const QString uid = editing.isEmpty() ? newestGear(host.model()) : editing;
        if (uid.isEmpty()) {
          return;
        }
        QJsonObject link;
        try {
          link = host.model().queryObject({{QStringLiteral("query"), QStringLiteral("gear_link")},
                                           {QStringLiteral("gear"), uid}});
        } catch (...) {
          return;
        }
        const QJsonObject command = link.value(QStringLiteral("command")).toObject();
        if (command.isEmpty()) {
          qDebug().noquote() << QStringLiteral("Gear %1 not linked: %2")
                                    .arg(uid, logname::text(mitcad::modelMessage(link.value(QStringLiteral("reason")).toString())));
          return;
        }
        if (host.runModelCommand(command)) {
          qDebug().noquote() << QStringLiteral("Gear %1 linked to its mate's joint").arg(uid);
        }
      });
    });
  }
}

} // namespace mitcad::cmd

namespace mitcad {

void registerGearCommands(CommandRegistry& registry, const CommandContext& context, DocumentHost& host) {
  registry.add(cmd::gearCommand(context, host));
  // Gear Pair (mitcad#656, DriveCommands.cpp) beside it in the menu: both
  // gears of a ratio between two axes.
  registry.add(cmd::gearPairCommand(context, host));
  // Shaft Spline (mitcad#2646, ShaftSplineCommands.cpp) after them.
  registry.add(cmd::shaftSplineCommand(context));
  // Shaft Groove (mitcad#6397, ShaftGrooveCommands.cpp).
  registry.add(cmd::shaftGrooveCommand(context));
}

} // namespace mitcad
