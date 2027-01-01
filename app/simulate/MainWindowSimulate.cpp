// SPDX-License-Identifier: MIT
// The Simulate workspace (mitcad#1335, mitcad#5712; app/COMMANDS.md "The Simulate workspace";
// core/model-api/src/reference/simulation.md "Simulation studies"): simulation studies
// set up from panels whose OK runs add_simulation_study or
// edit_simulation_study (the study, its material overrides, supports, loads
// and mesh settings), Check (simulation_check's problems in words), Solve
// (solve_simulation_study with the results cache: a project's
// .mitcad/cache/simulation, else the user's cache folder), Results (the
// simulation_field query's colour contours in the view, the legend in the
// panel), Hide Results and Export VTK…; the Browser's Simulation Studies
// rows act through runSimulationAction.
//
// The study the tab's commands work on is the current one: the last one
// added, edited or picked in the Browser, else the design's last study.
#include "../MainWindow.hpp"
#include "../commands/CommandSupport.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Ribbon.hpp"
#include "../browser/BrowserPanel.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Unfinished.hpp"
#include "AxisReference.hpp"
#include "ExperimentalNotice.hpp"
#include "FlowStudyPanels.hpp"
#include "GpuFaultLog.hpp"
#include "GravityDirection.hpp"
#include "LightestResults.hpp"
#include "LoadCases.hpp"
#include "MeshNotes.hpp"
#include "MeshingText.hpp"
#include "ModeShapes.hpp"
#include "NonlinearSteps.hpp"
#include "PickedProbes.hpp"
#include "ResultsRangeNote.hpp"
#include "ColorBands.hpp"
#include "KeptInUnit.hpp"
#include "SimulationConditions.hpp"
#include "SimulationPreferences.hpp"
#include "ResultsReading.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"
#include "SolvingText.hpp"
#include "StudyNames.hpp"
#include "ThermalTimes.hpp"
#include "VibrationResults.hpp"
#include "mcp/LogNames.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <limits>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QHash>
#include <QJsonDocument>
#include <QThread>
#include <QTimer>
#include <QJsonArray>
#include <QJsonObject>
#include <QLocale>
#include <QStandardPaths>
#include <QtLogging>

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

QJsonObject cmdOf(const char* name, QJsonObject fields) {
  fields.insert(QStringLiteral("cmd"), QString::fromLatin1(name));
  return fields;
}

// The supports' and loads' types with a panel, and their commands.
struct ItemType {
  const char* type;
  const char* kind; // support or load
  const char* command;
};
constexpr ItemType kItemTypes[] = {
    {"fixed", "support", "simulate.fixed"},       {"frictionless", "support", "simulate.frictionless"},
    {"displacement", "support", "simulate.displacement"}, {"force", "load", "simulate.force"},
    {"pressure", "load", "simulate.pressure"},     {"gravity", "load", "simulate.gravity"},
    {"pin", "support", "simulate.pin"},           {"moment", "load", "simulate.moment"},
    {"remote", "load", "simulate.remote"},         {"bearing", "load", "simulate.bearing"},
};

// The types whose panel takes an axis.
bool takesAxis(const QString& type) {
  return type == QStringLiteral("pin") || type == QStringLiteral("moment") || type == QStringLiteral("bearing");
}

QString commandOfItem(const QString& type) {
  for (const ItemType& item : kItemTypes) {
    if (type == QLatin1String(item.type)) {
      return QString::fromLatin1(item.command);
    }
  }
  // A strength study's loads from a turning propeller (mitcad#6074,
  // MainWindowSimulatePropeller.cpp).
  if (type == QStringLiteral("rotation")) {
    return QStringLiteral("simulate.rotation");
  }
  if (type == QStringLiteral("propeller")) {
    return QStringLiteral("simulate.propeller_load");
  }
  // mitcad#8144, MainWindowSimulateAircraftLoad.cpp.
  if (type == QStringLiteral("aircraft")) {
    return QStringLiteral("simulate.aircraft_load");
  }
  // mitcad#6151, MainWindowSimulateConditions.cpp.
  if (type == QStringLiteral("elastic")) {
    return QStringLiteral("simulate.elastic");
  }
  if (type == QStringLiteral("point_mass")) {
    return QStringLiteral("simulate.point_mass");
  }
  return QString();
}

// The entities a pick names, as the study's supports and loads keep them.
QJsonObject entitiesOf(const Selection& items) {
  QJsonArray faces;
  QJsonArray edges;
  QJsonArray vertices;
  // Whole bodies: Mesh Settings' local sizes only (mitcad#3881).
  QJsonArray bodies;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Face) {
      faces.append(item.name);
    } else if (item.kind == SelectKind::Edge) {
      edges.append(item.name);
    } else if (item.kind == SelectKind::Vertex) {
      vertices.append(item.name);
    } else if (item.kind == SelectKind::Body && !bodies.contains(item.owner)) {
      bodies.append(item.owner);
    }
  }
  QJsonObject entities;
  if (!bodies.isEmpty()) {
    entities.insert(QStringLiteral("bodies"), bodies);
  }
  if (!faces.isEmpty()) {
    entities.insert(QStringLiteral("faces"), faces);
  }
  if (!edges.isEmpty()) {
    entities.insert(QStringLiteral("edges"), edges);
  }
  if (!vertices.isEmpty()) {
    entities.insert(QStringLiteral("vertices"), vertices);
  }
  return entities;
}

// The picks of a kept support or load, on the study's first body (the
// names are the model's; the body only places the pick's highlight).
Selection itemsOf(const QJsonObject& item, const QString& body) {
  Selection items;
  const std::pair<const char*, SelectKind> kinds[] = {
      {"faces", SelectKind::Face}, {"edges", SelectKind::Edge}, {"vertices", SelectKind::Vertex}};
  for (const auto& [key, kind] : kinds) {
    for (const QJsonValue& name : item.value(QLatin1String(key)).toArray()) {
      items.append(SelectionItem{kind, body, name.toString(), QString()});
    }
  }
  return items;
}

QString number(double value) { return QString::number(value, 'g', 12); }

// The local mesh sizes a study keeps, for Mesh Settings' note
// (mitcad#3352): "Local sizes: 0.5 mm on 2 faces; 1 mm on 1 edge".
QString localSizesNote(const QJsonObject& mesh, const simulate::Units& units) {
  QStringList parts;
  for (const QJsonValue& value : mesh.value(QStringLiteral("local")).toArray()) {
    const QJsonObject local = value.toObject();
    QStringList on;
    const int faces = static_cast<int>(local.value(QStringLiteral("faces")).toArray().size());
    const int edges = static_cast<int>(local.value(QStringLiteral("edges")).toArray().size());
    const int vertices = static_cast<int>(local.value(QStringLiteral("vertices")).toArray().size());
    const int bodies = static_cast<int>(local.value(QStringLiteral("bodies")).toArray().size());
    if (bodies > 0) {
      on << MainWindow::tr("%n whole body(ies)", nullptr, bodies);
    }
    if (faces > 0) {
      on << MainWindow::tr("%n face(s)", nullptr, faces);
    }
    if (edges > 0) {
      on << MainWindow::tr("%n edge(s)", nullptr, edges);
    }
    if (vertices > 0) {
      on << MainWindow::tr("%n vertex(es)", nullptr, vertices);
    }
    const double size = simulate::toShown(local.value(QStringLiteral("size")).toDouble(), units.length);
    parts << MainWindow::tr("%1 on %2")
                 .arg(simulate::legendValue(size, units.length.name), on.join(QStringLiteral(", ")));
  }
  return MainWindow::tr("Local sizes: %1").arg(parts.join(QStringLiteral("; ")));
}

// A value input's number, or `fallback` while it is not evaluated.
double valueOr(const CommandState& state, const QString& id, double fallback) {
  const double value = state.value(id);
  return std::isfinite(value) ? value : fallback;
}

// Whether a study (its file form) is a static one.
bool staticStudy(const QJsonObject& study) {
  return study.value(QStringLiteral("kind")).toString(QStringLiteral("static")) == QStringLiteral("static");
}

// Whether a study (its file form) is a vibration study whose stress a fatigue
// study can count: the loads or the supports swing, not at random
// (mitcad#6852).
bool swingingStudy(const QJsonObject& study) {
  return study.value(QStringLiteral("kind")).toString() == QStringLiteral("vibration") &&
         !simulate::shakesAtRandom(study.value(QStringLiteral("vibration")).toObject());
}

// Whether a study can be refined until it settles: a static or a thermal
// stress one (mitcad#3330).
bool convergingStudy(const QJsonObject& study) {
  return staticStudy(study) || study.value(QStringLiteral("kind")).toString() == QStringLiteral("thermal_stress");
}

// The probe point of a study's mesh convergence, if it has one.
QJsonValue convergenceProbe(const QJsonObject& study) {
  return study.value(QStringLiteral("convergence")).toObject().value(QStringLiteral("probe"));
}

// The Mesh Settings panel's convergence as the edit command takes it:
// false when off, else its settings (a probe point the study has kept).
QJsonValue convergenceOf(const CommandState& state, const QJsonObject& study) {
  if (!state.checked(QStringLiteral("converge"))) {
    return false;
  }
  QJsonObject convergence{
      {QStringLiteral("refinement"), state.choice(QStringLiteral("refinement"))},
      {QStringLiteral("watch"), state.choice(QStringLiteral("watch"))},
      {QStringLiteral("tolerance"), valueOr(state, QStringLiteral("convergence_tolerance"), 2.0) / 100.0},
      {QStringLiteral("max_solves"), static_cast<int>(std::lround(valueOr(state, QStringLiteral("max_solves"), 5.0)))}};
  if (state.choice(QStringLiteral("watch")) == QStringLiteral("probe")) {
    convergence.insert(QStringLiteral("probe"), convergenceProbe(study));
  }
  return convergence;
}

const QStringList kQuantities = {QStringLiteral("von_mises"),     QStringLiteral("displacement"),
                                 QStringLiteral("displacement_x"), QStringLiteral("displacement_y"),
                                 QStringLiteral("displacement_z"), QStringLiteral("max_principal"),
                                 QStringLiteral("min_principal"),  QStringLiteral("tresca"),
                                 // A heat conduction's (mitcad#3277).
                                 QStringLiteral("temperature"),    QStringLiteral("heat_flux"),
                                 QStringLiteral("heat_flux_x"),    QStringLiteral("heat_flux_y"),
                                 QStringLiteral("heat_flux_z"),
                                 // A nonlinear study's (mitcad#3279).
                                 QStringLiteral("plastic_strain"),
                                 // Contacts that open and slide (mitcad#3278).
                                 QStringLiteral("contact_pressure"), QStringLiteral("contact_gap"),
                                 QStringLiteral("contact_sliding"),  QStringLiteral("contact_status"),
                                 // Members' diagrams (mitcad#4809).
                                 QStringLiteral("axial_force"),      QStringLiteral("shear_force_1"),
                                 QStringLiteral("shear_force_2"),    QStringLiteral("torque"),
                                 QStringLiteral("bending_moment_1"), QStringLiteral("bending_moment_2"),
                                 // Stress components, strains and the safety
                                 // factor on solid bodies (mitcad#5178).
                                 QStringLiteral("stress_xx"),        QStringLiteral("stress_yy"),
                                 QStringLiteral("stress_zz"),        QStringLiteral("stress_xy"),
                                 QStringLiteral("stress_yz"),        QStringLiteral("stress_zx"),
                                 QStringLiteral("mid_principal"),    QStringLiteral("equivalent_strain"),
                                 QStringLiteral("strain_xx"),        QStringLiteral("strain_yy"),
                                 QStringLiteral("strain_zz"),        QStringLiteral("strain_xy"),
                                 QStringLiteral("strain_yz"),        QStringLiteral("strain_zx"),
                                 QStringLiteral("safety_factor"),
                                 // A printed part's (mitcad#5986): the part's
                                 // safety factor, the material's and the
                                 // layer adhesion's.
                                 QStringLiteral("print_safety"),     QStringLiteral("material_safety"),
                                 QStringLiteral("layer_safety"),
                                 // Its infill by place (mitcad#6068): the
                                 // zones and the density before the levels.
                                 QStringLiteral("infill_zones"),     QStringLiteral("infill_density")};
// The first of kQuantities that is a printed part's (mitcad#5986).
constexpr int kFirstPrintedQuantity = 39;
// The first of kQuantities that is a printed part's infill by place
// (mitcad#6068).
constexpr int kFirstInfillQuantity = 42;
// The first of kQuantities that is a heat conduction's, and how many are.
constexpr int kFirstThermalQuantity = 8;
constexpr int kThermalQuantities = 5;
// The first of kQuantities that is a contact's (mitcad#3278).
constexpr int kFirstContactQuantity = 14;
// The first of kQuantities that is a member's diagram (mitcad#4809), and
// how many are.
constexpr int kFirstMemberQuantity = 18;
constexpr int kMemberQuantities = 6;
// The first of kQuantities that only solid bodies have (mitcad#5178).
constexpr int kFirstSolidQuantity = 24;

// The quantity the Results panel's fixed range is of, in the panel's state.
const QString kRangeOf = QStringLiteral("range_of");

// The label of a study over time's own quantity (mitcad#6152,
// simulate::kTimeToReach), offered after the others.
const char* const kTimeToReachName = QT_TRANSLATE_NOOP("Choice", "Time to reach a temperature");

// Results' Palette (mitcad#6728, mitcad#7830).
constexpr std::pair<simulate::ColorScale, const char*> kColorScales[] = {
    {simulate::ColorScale::BlueToViolet, QT_TRANSLATE_NOOP("Choice", "Blue to Violet")},
    {simulate::ColorScale::GreenToRed, QT_TRANSLATE_NOOP("Choice", "Traffic Palette")},
    {simulate::ColorScale::Thermal, QT_TRANSLATE_NOOP("Choice", "Thermal")},
    {simulate::ColorScale::Rainbow, QT_TRANSLATE_NOOP("Choice", "Rainbow Palette")},
    {simulate::ColorScale::Viridis, QT_TRANSLATE_NOOP("Choice", "Purple to Yellow Palette")}};

// The label of a nonlinear study's stretch (mitcad#6862), offered when its
// results have rubber.
const char* const kStretch = "stretch";
const char* const kStretchName = QT_TRANSLATE_NOOP("Choice", "Stretch");

bool isThermalQuantity(const QString& id) {
  if (id == simulate::kTimeToReach) {
    return true;
  }
  const qsizetype index = kQuantities.indexOf(id);
  return index >= kFirstThermalQuantity && index < kFirstThermalQuantity + kThermalQuantities;
}

// A member's internal force drawn along it (mitcad#4809): shown on the
// members undeformed, with no section.
bool isMemberQuantity(const QString& id) {
  const qsizetype index = kQuantities.indexOf(id);
  return index >= kFirstMemberQuantity && index < kFirstMemberQuantity + kMemberQuantities;
}

// Whether the bodies have a value of it inside, as probes and a path read it
// (mitcad#8145).
bool hasPathValues(const QString& id) { return !isMemberQuantity(id) && !simulate::isContactQuantity(id); }

// The quantities' names, as the Results panel's choices show them (the
// "Choice" context translates them) and the legend's title.
const char* const kQuantityNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Von Mises stress"), QT_TRANSLATE_NOOP("Choice", "Displacement"),
    QT_TRANSLATE_NOOP("Choice", "Displacement X"),   QT_TRANSLATE_NOOP("Choice", "Displacement Y"),
    QT_TRANSLATE_NOOP("Choice", "Displacement Z"),   QT_TRANSLATE_NOOP("Choice", "Largest principal stress"),
    QT_TRANSLATE_NOOP("Choice", "Smallest principal stress"), QT_TRANSLATE_NOOP("Choice", "Tresca stress"),
    QT_TRANSLATE_NOOP("Choice", "Temperature"),      QT_TRANSLATE_NOOP("Choice", "Heat flux"),
    QT_TRANSLATE_NOOP("Choice", "Heat flux X"),      QT_TRANSLATE_NOOP("Choice", "Heat flux Y"),
    QT_TRANSLATE_NOOP("Choice", "Heat flux Z"),      QT_TRANSLATE_NOOP("Choice", "Equivalent plastic strain"),
    QT_TRANSLATE_NOOP("Choice", "Contact pressure"), QT_TRANSLATE_NOOP("Choice", "Contact gap"),
    QT_TRANSLATE_NOOP("Choice", "Sliding distance"), QT_TRANSLATE_NOOP("Choice", "Contact status"),
    QT_TRANSLATE_NOOP("Choice", "Axial force"),      QT_TRANSLATE_NOOP("Choice", "Shear force 1"),
    QT_TRANSLATE_NOOP("Choice", "Shear force 2"),    QT_TRANSLATE_NOOP("Choice", "Torque"),
    QT_TRANSLATE_NOOP("Choice", "Bending moment 1"), QT_TRANSLATE_NOOP("Choice", "Bending moment 2"),
    QT_TRANSLATE_NOOP("Choice", "Stress XX"),        QT_TRANSLATE_NOOP("Choice", "Stress YY"),
    QT_TRANSLATE_NOOP("Choice", "Stress ZZ"),        QT_TRANSLATE_NOOP("Choice", "Shear stress XY"),
    QT_TRANSLATE_NOOP("Choice", "Shear stress YZ"),  QT_TRANSLATE_NOOP("Choice", "Shear stress ZX"),
    QT_TRANSLATE_NOOP("Choice", "Middle principal stress"), QT_TRANSLATE_NOOP("Choice", "Equivalent strain"),
    QT_TRANSLATE_NOOP("Choice", "Strain XX"),        QT_TRANSLATE_NOOP("Choice", "Strain YY"),
    QT_TRANSLATE_NOOP("Choice", "Strain ZZ"),        QT_TRANSLATE_NOOP("Choice", "Shear strain XY"),
    QT_TRANSLATE_NOOP("Choice", "Shear strain YZ"),  QT_TRANSLATE_NOOP("Choice", "Shear strain ZX"),
    QT_TRANSLATE_NOOP("Choice", "Safety factor"),
    QT_TRANSLATE_NOOP("Choice", "Print safety factor"), QT_TRANSLATE_NOOP("Choice", "Material safety factor"),
    QT_TRANSLATE_NOOP("Choice", "Layer adhesion safety factor"),
    QT_TRANSLATE_NOOP("Choice", "Infill zones"),     QT_TRANSLATE_NOOP("Choice", "Infill density")};

// A study's kinds as New Study's Type offers them (mitcad#3277), and the
// label of a thermal stress study's one temperature.
[[maybe_unused]] const char* const kKindNames[] = {QT_TRANSLATE_NOOP("Choice", "Static"), QT_TRANSLATE_NOOP("Choice", "Modal"),
                                  QT_TRANSLATE_NOOP("Choice", "Buckling"), QT_TRANSLATE_NOOP("Choice", "Thermal"),
                                  QT_TRANSLATE_NOOP("Choice", "Thermal Stress"),
                                  QT_TRANSLATE_NOOP("Choice", "One temperature"),
                                  QT_TRANSLATE_NOOP("Choice", "Nonlinear"),
                                  QT_TRANSLATE_NOOP("Choice", "Topology Optimization"),
                                  QT_TRANSLATE_NOOP("Choice", "Print Strength"),
                                  QT_TRANSLATE_NOOP("Choice", "Aircraft"),
                                  QT_TRANSLATE_NOOP("Choice", "Propeller"),
                                  QT_TRANSLATE_NOOP("Choice", "Wind Turbine"),
                                  QT_TRANSLATE_NOOP("Choice", "Fan"),
                                  QT_TRANSLATE_NOOP("Choice", "Pump"),
                                  QT_TRANSLATE_NOOP("Choice", "External Flow"),
                                  QT_TRANSLATE_NOOP("Choice", "Fatigue"),
                                  QT_TRANSLATE_NOOP("Choice", "Vibration"),
                                  QT_TRANSLATE_NOOP("Choice", "Drop Test"),
                                  QT_TRANSLATE_NOOP("Choice", "Loudspeaker")};

// Modal and buckling (mitcad#3276), thermal and thermal stress (mitcad#3277),
// nonlinear (mitcad#3279), topology (mitcad#3281).
Choices simulationKinds() {
  Choices kinds = {{QStringLiteral("static"), QStringLiteral("Static")},
          {QStringLiteral("modal"), QStringLiteral("Modal")},
          {QStringLiteral("buckling"), QStringLiteral("Buckling")},
          {QStringLiteral("thermal"), QStringLiteral("Thermal")},
          {QStringLiteral("thermal_stress"), QStringLiteral("Thermal Stress")},
          {QStringLiteral("nonlinear"), QStringLiteral("Nonlinear")},
          {QStringLiteral("topology"), QStringLiteral("Topology Optimization")},
          // A part as printed (mitcad#5986).
          {QStringLiteral("print_strength"), QStringLiteral("Print Strength")},
          // The flow studies (mitcad#6074, FlowStudy.hpp).
          {QStringLiteral("aerodynamics"), QStringLiteral("Aircraft")},
          {QStringLiteral("propeller"), QStringLiteral("Propeller")},
          {QStringLiteral("wind_turbine"), QStringLiteral("Wind Turbine")},
          {QStringLiteral("fan"), QStringLiteral("Fan")},
          {QStringLiteral("pump"), QStringLiteral("Pump")},
          {QStringLiteral("airflow"), QStringLiteral("External Flow")},
          // A static study's loads repeated (mitcad#6150).
          {QStringLiteral("fatigue"), QStringLiteral("Fatigue")},
          // How strongly the bodies shake (mitcad#6433, mitcad#6852).
          {QStringLiteral("vibration"), QStringLiteral("Vibration")},
          // A fall or a knock in time (mitcad#7011).
          {QStringLiteral("drop"), QStringLiteral("Drop Test")},
          // Drivers in a box of the design (mitcad#7998).
          {QStringLiteral("loudspeaker"), QStringLiteral("Loudspeaker")}};
  // Not the unfinished ones (Unfinished.hpp).
  kinds.erase(std::remove_if(kinds.begin(), kinds.end(),
                             [](const auto& kind) { return unfinished::studyKindHidden(kind.first); }),
              kinds.end());
  return kinds;
}

// The Results panel's quantities for results with load cases and with a
// heat conduction's (mitcad#3277: a thermal study has only the latter, a
// thermal stress study may have both), with plastic strains (a nonlinear
// study with a plastic body, mitcad#3279), with contacts' results
// (mitcad#3278: the cases have them) and with members (mitcad#4809: their
// diagrams).
// The stress components, strains and safety factor (mitcad#5178) on solid
// bodies' cases only (not beside members), the safety factor not of mode
// shapes and not of a printed part, whose infill is weaker than its solid
// plastic. A printed part's three safety factors (mitcad#5986) first, of a
// print strength study's results only, its infill by place (mitcad#6068)
// after them when it changes by place (`zoned`). The stretch (mitcad#6862) of
// a nonlinear study with rubber (`rubber`), before its contacts' results.
Choices resultQuantities(bool cases, bool thermal, bool plastic, bool contacts, bool members, bool modes,
                         bool printed, bool zoned, bool rubber) {
  Choices choices;
  if (printed) {
    const qsizetype end = zoned ? kQuantities.size() : kFirstInfillQuantity;
    for (int i = kFirstPrintedQuantity; i < end; ++i) {
      choices.append(qMakePair(kQuantities.at(i), QString::fromLatin1(kQuantityNames[i])));
    }
  }
  for (int i = 0; i < kFirstPrintedQuantity; ++i) {
    if (i == kFirstContactQuantity && rubber) {
      choices.append(qMakePair(QString::fromLatin1(kStretch), QString::fromLatin1(kStretchName)));
    }
    const bool shown = kQuantities.at(i) == QStringLiteral("plastic_strain")
                           ? plastic
                       : kQuantities.at(i) == QStringLiteral("safety_factor")
                           ? cases && !members && !modes && !printed
                       : i >= kFirstSolidQuantity   ? cases && !members
                       : i >= kFirstMemberQuantity  ? members
                       : i >= kFirstContactQuantity ? contacts
                                                    : (isThermalQuantity(kQuantities.at(i)) ? thermal : cases);
    if (shown) {
      choices.append(qMakePair(kQuantities.at(i), QString::fromLatin1(kQuantityNames[i])));
    }
  }
  return choices;
}

// The other choices' labels, given in English to the panels, which
// translate them in the "Choice" context: Gravity's direction and the
// Results panel's deformation.
[[maybe_unused]] const char* const kChoiceLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Down Z"),      QT_TRANSLATE_NOOP("Choice", "Down Y"),
    QT_TRANSLATE_NOOP("Choice", "Down X"),      QT_TRANSLATE_NOOP("Choice", "Up Z"),
    QT_TRANSLATE_NOOP("Choice", "Up Y"),        QT_TRANSLATE_NOOP("Choice", "Up X"),
    QT_TRANSLATE_NOOP("Choice", "Exaggerated"), QT_TRANSLATE_NOOP("Choice", "Actual"),
    QT_TRANSLATE_NOOP("Choice", "Undeformed")};

QString simulationQuantityName(const QString& id) {
  if (id == simulate::kTimeToReach) {
    return QCoreApplication::translate("Choice", kTimeToReachName);
  }
  if (id == QLatin1String(kStretch)) {
    return QCoreApplication::translate("Choice", kStretchName);
  }
  const qsizetype index = kQuantities.indexOf(id);
  return index < 0 ? id : QCoreApplication::translate("Choice", kQuantityNames[index]);
}

// The coordinate systems a support's or load's directions may be given in
// (mitcad#5178): the design's axes, each Coordinate System feature
// ("cs:F12") and each occurrence's component axes ("occ:O1/O4").
Choices frameChoices(const DocumentSnapshot& snapshot) {
  Choices choices = {{QStringLiteral("design"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Design"))}};
  for (const DocumentSnapshot::Feature& feature : snapshot.features) {
    if (feature.type == QStringLiteral("coordinate_system")) {
      choices.append(qMakePair(QStringLiteral("cs:") + feature.uid, feature.name));
    }
  }
  std::function<void(const QVector<DocumentSnapshot::Occurrence>&)> walk =
      [&choices, &walk](const QVector<DocumentSnapshot::Occurrence>& occurrences) {
        for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
          choices.append(qMakePair(QStringLiteral("occ:") + occurrence.path, occurrence.name));
          walk(occurrence.children);
        }
      };
  walk(snapshot.occurrences);
  return choices;
}

// A frame choice as the study's file form (none for the design's axes),
// and back.
QJsonValue frameValue(const QString& choice) {
  if (choice.startsWith(QStringLiteral("cs:"))) {
    return QJsonObject{{QStringLiteral("coordinate_system"), choice.mid(3)}};
  }
  if (choice.startsWith(QStringLiteral("occ:"))) {
    return QJsonObject{{QStringLiteral("occurrence"), choice.mid(4)}};
  }
  return QJsonValue();
}

QString frameChoice(const QJsonObject& frame) {
  if (frame.contains(QStringLiteral("coordinate_system"))) {
    return QStringLiteral("cs:") + frame.value(QStringLiteral("coordinate_system")).toString();
  }
  if (frame.contains(QStringLiteral("occurrence"))) {
    return QStringLiteral("occ:") + frame.value(QStringLiteral("occurrence")).toString();
  }
  return QStringLiteral("design");
}

// Whether a support or load type has typed directions to give in a
// coordinate system (axes picked on the geometry are the design's).
bool takesFrame(const QString& type) {
  return type == QStringLiteral("displacement") || type == QStringLiteral("force") ||
         type == QStringLiteral("remote") || type == QStringLiteral("bearing") || type == QStringLiteral("gravity");
}

} // namespace

// A solve running: its study, the job prepared on the document's thread,
// and what the worker brought back.
struct MainWindow::SimulationSolveRun {
  QString study;
  std::optional<rust::Box<SimulationSolve>> prepared;
  QByteArray answer;
  QString error;
  QString shownStage;
  // A topology study's last iteration shown (mitcad#3281).
  int topologyIteration = 0;
  // An infill optimization's last wall loop count logged (mitcad#6068).
  int infillLoops = -1;
  // A nonlinear study's increments logged (mitcad#6789).
  std::size_t increments = 0;
  // Its kept load steps shown (mitcad#6969): whether the commands know that
  // there are any, how many were shown last, when, and how long that took.
  bool stepsTold = false;
  int stepsShown = 0;
  QElapsedTimer stepsLooked;
  qint64 stepsCost = 0;

  // One line in the session log per increment that has ended since the last
  // call, so that a report shows how a solve went; those increments, for
  // Convergence (mitcad#7002).
  QJsonArray logIncrements() {
    if (!prepared) {
      return QJsonArray();
    }
    const QJsonArray ended = parseJson((*prepared)->nonlinear_increments(increments)).array();
    for (const QJsonValue& value : ended) {
      ++increments;
      qInfo().noquote() << simulate::incrementLog(study, static_cast<qsizetype>(increments), value.toObject());
    }
    return ended;
  }

  // The round and step of a search for the lightest logged last
  // (mitcad#6645): "2 check".
  QString lightestStep;

  // One line in the session log for each thing known of the systems solved
  // since the last call (mitcad#7364): the mesh assembled, the method with
  // its memory, the device. A solve that ends with the program leaves these.
  qsizetype systems = 0;
  void logSystems(const QJsonObject& progress) {
    const QJsonArray known = progress.value(QStringLiteral("systems")).toArray();
    for (; systems < known.size(); ++systems) {
      qInfo().noquote() << QStringLiteral("Simulation system of %1: %2").arg(study, known.at(systems).toString());
    }
  }
};

// ---------------------------------------------------------------------------
// The current study

namespace {

// The Simulate workspace's tabs, one per study type (mitcad#5712):
// "SIMULATE_THERMAL_STRESS" is the tab of the kind "thermal_stress".
const QString kSimulateTabPrefix = QStringLiteral("SIMULATE_");

QString kindOfStudy(const QJsonObject& study) {
  return study.value(QStringLiteral("kind")).toString(QStringLiteral("static"));
}

} // namespace

bool MainWindow::simulateWorkspaceShown() const {
  // The workspace chosen, or (a layout without the selector, where every
  // tab is in sight) one of its tabs shown.
  return m_ribbon != nullptr && (m_ribbon->workspace() == QLatin1String("SIMULATE") ||
                                 Ribbon::workspaceOfTab(m_ribbon->currentTab()) == QLatin1String("SIMULATE"));
}

QString MainWindow::simulationTabKind() const {
  const QString tab = m_ribbon != nullptr ? m_ribbon->currentTab() : QString();
  if (Ribbon::workspaceOfTab(tab) != QLatin1String("SIMULATE")) {
    return QString();
  }
  return tab.mid(kSimulateTabPrefix.size()).toLower();
}

void MainWindow::setSimulationStudy(const QString& study, const QString& kind) {
  m_simulationStudy = study;
  // A study's own tab is the one of its type (mitcad#5712): shown in the
  // Simulate workspace, also while another type's tab is (never while
  // sketching or over the Start page, which are no type's).
  const QString shown = simulationTabKind();
  if (!study.isEmpty() && !shown.isEmpty()) {
    const QString of = kind.isEmpty() ? kindOfStudy(m_snapshot.simulationStudy(study)) : kind;
    if (of != shown) {
      m_ribbon->showTab(kSimulateTabPrefix + of.toUpper());
    }
  }
  // The results follow the current study while they are on (mitcad#5924).
  followSimulationResults();
}

bool MainWindow::showStudyForKey(const QString& study) {
  const QJsonObject wanted = m_snapshot.simulationStudy(study);
  if (wanted.isEmpty()) {
    return false;
  }
  const QString tab = kSimulateTabPrefix + kindOfStudy(wanted).toUpper();
  if (m_ribbon->hasTab(tab)) {
    setRenderWorkspace(false); // its tab is alone in the bar
    setSimulationStudy(study);
    m_ribbon->showTab(tab);
    qInfo().noquote() << QStringLiteral("Simulation study shown for a key: %1 (%2)").arg(study, tab);
  } else {
    qInfo().noquote() << QStringLiteral("Simulation study for a key: %1 (%2 is hidden)").arg(study, tab);
  }
  if (simulationStudy() == study) {
    return true;
  }
  showHint(tr("%1's tab cannot be shown now. Open the study in the Simulate workspace first.").arg(study));
  return false;
}

QString MainWindow::simulationStudy() const {
  // On a study type's tab (mitcad#5712) the current study when it is of
  // that type, else the last one of it; elsewhere the current one, else
  // the design's last.
  const QString kind = simulationTabKind();
  const QJsonObject current = m_simulationStudy.isEmpty() ? QJsonObject() : m_snapshot.simulationStudy(m_simulationStudy);
  if (!current.isEmpty() && (kind.isEmpty() || kindOfStudy(current) == kind)) {
    return m_simulationStudy;
  }
  // QJsonArray has no reverse iterators: walk it backwards by index.
  for (qsizetype i = m_snapshot.simulationStudies.size() - 1; i >= 0; --i) {
    const QJsonObject study = m_snapshot.simulationStudies.at(i).toObject();
    if (kind.isEmpty() || kindOfStudy(study) == kind) {
      return str(study, "name");
    }
  }
  return QString();
}

QString MainWindow::simulationCacheFolder() const {
  const QString project = projectFolder();
  if (!project.isEmpty()) {
    return QDir(project).filePath(QStringLiteral(".mitcad/cache/simulation"));
  }
  // A folder of the run's own (the UI tests on Windows and macOS, whose
  // user cache folder cannot be moved as XDG_CACHE_HOME moves it on Linux):
  // a test never reads results an earlier run left.
  const QString given = qEnvironmentVariable("MITCAD_SIMULATION_CACHE");
  if (!given.isEmpty()) {
    return QDir::cleanPath(QDir(given).absolutePath());
  }
  return QDir(QStandardPaths::writableLocation(QStandardPaths::CacheLocation)).filePath(QStringLiteral("simulation"));
}

// A study changed: its supports or loads (`list`) with `item` in place of
// the one named `replaced` (appended when none is), or without `replaced`
// when `item` is empty.
bool MainWindow::putSimulationItem(const QString& study, const QString& list, const QString& replaced,
                                   const QJsonObject& item, const QString& loadCase) {
  const QJsonObject current = m_snapshot.simulationStudy(study);
  if (current.isEmpty()) {
    showHint(tr("Add a study first: New Study in the Simulate workspace."));
    return false;
  }
  QJsonArray items;
  bool placed = false;
  for (const QJsonValue& value : current.value(list).toArray()) {
    if (!replaced.isEmpty() && str(value.toObject(), "name") == replaced) {
      if (!item.isEmpty()) {
        items.append(item);
      }
      placed = true;
    } else {
      items.append(value);
    }
  }
  if (!placed && !item.isEmpty()) {
    items.append(item);
  }
  QJsonObject edit{{QStringLiteral("name"), study}, {list, items}};
  // A new load beside load cases joins those chosen (mitcad#6149).
  const QJsonArray cases = current.value(QStringLiteral("load_cases")).toArray();
  if (!loadCase.isEmpty() && !cases.isEmpty()) {
    edit.insert(QStringLiteral("load_cases"), simulate::casesWithLoad(cases, str(item, "name"), loadCase));
  }
  return runModelCommand(cmdOf("edit_simulation_study", edit));
}

// The next free name of the stem among the study's supports and loads.
QString MainWindow::simulationItemName(const QString& study, const QString& stem) const {
  const QJsonObject current = m_snapshot.simulationStudy(study);
  QStringList taken;
  for (const char* list : {"supports", "loads", "thermal"}) {
    for (const QJsonValue& value : current.value(QLatin1String(list)).toArray()) {
      taken << str(value.toObject(), "name");
    }
  }
  for (int n = 1;; ++n) {
    const QString name = stem + QString::number(n);
    if (!taken.contains(name)) {
      return name;
    }
  }
}

// ---------------------------------------------------------------------------
// Registration

void MainWindow::registerSimulateCommands() {
  const auto hasStudy = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  m_registry->add(simulationStudyCommand());
  m_registry->add(simulationMaterialCommand());
  for (const ItemType& item : kItemTypes) {
    m_registry->add(simulationItemCommand(QString::fromLatin1(item.type)));
  }
  m_registry->add(simulationMeshCommand());
  m_registry->add(simulationResultsCommand());
  // Modal and buckling studies' settings (mitcad#3276, MainWindowSimulateModes.cpp).
  m_registry->add(simulationSettingsCommand());
  // Thermal conditions (mitcad#3277, MainWindowSimulateThermal.cpp).
  registerSimulateThermalCommands();
  // Nonlinear studies (mitcad#3279, MainWindowSimulateNonlinear.cpp).
  registerSimulateNonlinearCommands();
  // Contacts that open and slide, bolt preload (mitcad#3278,
  // MainWindowSimulateContacts.cpp).
  registerSimulateContactCommands();
  // Thermal studies over time (mitcad#6152, MainWindowSimulateTransient.cpp).
  registerSimulateTransientCommands();
  // Show Mesh, Save Report… and Print Report… (mitcad#3352,
  // MainWindowSimulateReport.cpp).
  registerSimulateReportCommands();
  // Beams and shells (mitcad#3280, MainWindowSimulateBeams.cpp).
  registerSimulateBeamCommands();
  // Topology studies (mitcad#3281, MainWindowSimulateTopology.cpp).
  registerSimulateTopologyCommands();
  // Print Strength studies (mitcad#5986).
  registerSimulatePrintCommands();
  // Flow studies (mitcad#6074): what their tabs share, then each kind's own.
  registerFlowStudyCommands();
  registerSimulatePropellerCommands();
  registerSimulateWindTurbineCommands();
  registerSimulateFanCommands();
  registerSimulatePumpCommands();
  // Airflow studies (mitcad#6076, MainWindowSimulateAirflow.cpp).
  registerSimulateAirflowCommands();
  // Aerodynamics studies (mitcad#6073, mitcad#6077).
  registerSimulateAerodynamicsCommands();
  // Load Cases and Generate Mesh (mitcad#6149).
  registerSimulateLoadCaseCommands();
  registerSimulateMeshCommands();
  // Elastic Support and Point Mass (mitcad#6151).
  registerSimulateConditionCommands();
  // Fatigue studies (mitcad#6150, MainWindowSimulateFatigue.cpp).
  registerSimulateFatigueCommands();
  // Drop studies (mitcad#7011, MainWindowSimulateDrop.cpp).
  registerSimulateDropCommands();
  // Vibration studies (mitcad#6852, MainWindowSimulateVibration.cpp).
  registerSimulateVibrationCommands();
  // Loudspeaker studies (mitcad#7998, MainWindowSimulateLoudspeaker.cpp).
  registerSimulateLoudspeakerCommands();
  // The reading under the pointer (mitcad#8205, MainWindowSimulateReading.cpp).
  setUpSimulationReading();
  const auto action = [](const char* id, const QString& name, const char* icon, const QString& tooltip,
                         std::function<void()> run) {
    CommandDef def;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = QString::fromLatin1(icon);
    def.tooltip = tooltip;
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Model;
    def.run = std::move(run);
    return def;
  };
  const QStringList keywords = {QStringLiteral("simulation"), QStringLiteral("analysis"), QStringLiteral("fea"),
                                QStringLiteral("fem"), QStringLiteral("stress"), QStringLiteral("study")};
  CommandDef edit = action("simulate.edit_study", tr("Edit Study"), "edit",
                           tr("Changes the current study's name and bodies"),
                           [this] { runSimulationAction(QStringLiteral("edit"), simulationStudy()); });
  edit.enabled = hasStudy;
  edit.keywords = keywords;
  m_registry->add(edit);
  // Copy Study (mitcad#5178): the current study's set-up under a new name,
  // without its mesh and results; the copy becomes the current study.
  CommandDef copy = action("simulate.copy_study", tr("Copy Study"), "copy",
                           tr("Adds a copy of the current study without its results"),
                           [this] {
                             const QString study = simulationStudy();
                             QJsonObject result;
                             if (study.isEmpty() ||
                                 !runModelCommand(cmdOf("copy_simulation_study", {{QStringLiteral("name"), study}}),
                                                  &result)) {
                               qInfo().noquote() << QStringLiteral("Simulation study copy refused: %1")
                                                        .arg(logname::text(m_lastError));
                               return;
                             }
                             setSimulationStudy(str(result, "name"));
                             qInfo().noquote()
                                 << QStringLiteral("Simulation study copied: %1 to %2").arg(study, m_simulationStudy);
                           });
  copy.enabled = hasStudy;
  copy.keywords = keywords + QStringList{QStringLiteral("copy"), QStringLiteral("duplicate")};
  m_registry->add(copy);
  CommandDef check = action("simulate.check", tr("Check"), "simulate-check",
                            tr("Says what keeps the current study from being solved"),
                            [this] { runSimulationAction(QStringLiteral("check"), simulationStudy()); });
  check.enabled = hasStudy;
  check.keywords = keywords;
  m_registry->add(check);
  CommandDef solve = action("simulate.solve", tr("Solve"), "simulate-solve",
                            tr("Meshes the current study's bodies and solves it"),
                            [this] { runSimulationAction(QStringLiteral("solve"), simulationStudy()); });
  solve.enabled = hasStudy;
  solve.keywords = keywords;
  // Its button is Cancel Solve while the tab's study is solved or meshed,
  // and Cancel Range while its parameter range is solved (mitcad#6426),
  // in the same place and as wide; its menu rows stay Solve.
  solve.standIn = [this] {
    const QString study = simulationStudy();
    if (study.isEmpty()) {
      return QString();
    }
    if (study == m_flowRangeStudy) {
      return QStringLiteral("simulate.cancel_range");
    }
    if (study == m_simulationSolveStudy || study == m_simulationMeshStudy) {
      return QStringLiteral("simulate.cancel");
    }
    return QString();
  };
  solve.standIns = {QStringLiteral("simulate.cancel"), QStringLiteral("simulate.cancel_range")};
  // Short enough for Solve's width: no tab grows at 1024 px. The tooltip
  // says Cancel Solve or Cancel Range.
  solve.standInLabel = QCoreApplication::translate("RibbonLabel", "Cancel");
  m_registry->add(solve);
  CommandDef cancel = action("simulate.cancel", tr("Cancel Solve"), "cancel",
                             tr("Stops the solve or the meshing that is running"),
                             [this] { cancelSimulationWork(SimulationWork::Solve); });
  // Disabled once clicked, until the worker has stopped (mitcad#6426).
  cancel.enabled = [this] {
    return (m_simulationSolve != nullptr && !m_simulationSolveCanceling) ||
           (m_simulationMeshing != nullptr && !m_simulationMeshCanceling);
  };
  cancel.disabledReason = [this] {
    if (m_simulationSolve == nullptr && m_simulationMeshing == nullptr) {
      return tr("no study is being solved");
    }
    return m_simulationSolveCanceling || m_simulationMeshCanceling ? tr("the solve is being stopped") : QString();
  };
  // Also while a panel is open or the model computes: Solve's button is this
  // then too, and stops the solve as Cancel beside its progress does.
  // (Convergence shows the solve meanwhile, mitcad#7002, and keeps what it
  // shows of one cancelled.)
  cancel.duringCommands = true;
  cancel.whileModelBusy = true;
  cancel.keywords = keywords;
  m_registry->add(cancel);
  // Hide Results while any are shown (syncSimulationResultActions); its id
  // is from when it only hid them, so that a key given to it stays.
  CommandDef hide = action("simulate.hide_results", tr("Show Results"), "eye",
                           tr("Shows the current study's results as they were shown last"),
                           [this] { toggleSimulationResults(); });
  hide.keywords = keywords + QStringList{QStringLiteral("show results"), QStringLiteral("hide results"),
                                         QStringLiteral("eye"), QStringLiteral("visibility")};
  m_registry->add(hide);
  CommandDef edges = action("simulate.mesh_edges", tr("Mesh Edges"), "grid",
                            tr("Draws the edges of the mesh's elements over the results"),
                            [this] { toggleSimulationOverlay(QStringLiteral("mesh_edges")); });
  edges.keywords = keywords + QStringList{QStringLiteral("mesh"), QStringLiteral("elements")};
  m_registry->add(edges);
  CommandDef symbols = action("simulate.supports_loads", tr("Supports and Loads"), "simulate-force",
                              tr("Shows the study's supports and loads, also over its results or its mesh"),
                              [this] { toggleSimulationSymbols(); });
  symbols.keywords = keywords + QStringList{QStringLiteral("fixed"), QStringLiteral("force"), QStringLiteral("symbols"),
                                            QStringLiteral("arrows"), QStringLiteral("boundary conditions")};
  m_registry->add(symbols);
  CommandDef vtk = action("simulate.export_vtk", tr("Export VTK…"), "export",
                          tr("Writes the current study's results as a VTK file"),
                          [this] { exportSimulationVtk(simulationStudy()); });
  vtk.enabled = hasStudy;
  vtk.keywords = {QStringLiteral("vtk"), QStringLiteral("vtu"), QStringLiteral("paraview"),
                  QStringLiteral("simulation"), QStringLiteral("results")};
  m_registry->add(vtk);
  // Each button enabled only when its command can work (mitcad#5947).
  applySimulationNeeds();
}

// ---------------------------------------------------------------------------
// The commands' needs (mitcad#5947)

bool MainWindow::simulationTabStudySolved() {
  const QString study = simulationStudy();
  if (study.isEmpty()) {
    return false;
  }
  const auto known = m_simulationSolvedKnown.constFind(study);
  if (known != m_simulationSolvedKnown.cend()) {
    return known.value();
  }
  const bool solved = simulationStudySolved(study);
  m_simulationSolvedKnown.insert(study, solved);
  return solved;
}

// Why a command cannot run in the shown tab's study, in words: the first of
// its `needs` that is not met; empty when all are.
QString MainWindow::simulationMissing(const std::vector<SimulationNeed>& needs) {
  const QString study = simulationStudy();
  const QJsonObject current = study.isEmpty() ? QJsonObject() : m_snapshot.simulationStudy(study);
  const QString kind = current.isEmpty() ? QString() : kindOfStudy(current);
  for (const SimulationNeed need : needs) {
    switch (need) {
    case SimulationNeed::Bodies:
      if (m_snapshot.bodies.isEmpty()) {
        return tr("the design has no bodies");
      }
      break;
    case SimulationNeed::Study:
      if (current.isEmpty()) {
        return tr("make a study first with New Study");
      }
      break;
    case SimulationNeed::Solved:
      if (!simulationTabStudySolved()) {
        // Its Box Response needs no solve, only a box (mitcad#7998).
        if (kind == QLatin1String("loudspeaker")) {
          return tr("the box is not ready: Box says why");
        }
        return tr("solve the study first");
      }
      break;
    case SimulationNeed::ToShow:
      // The load steps kept so far of a study that is being solved
      // (mitcad#6969).
      if (simulationStepsKept(study) == 0 && !simulationTabStudySolved()) {
        return tr("solve the study first");
      }
      break;
    case SimulationNeed::SolvedOrSolving:
      if (m_simulationSolveStudy != study && !simulationTabStudySolved()) {
        return tr("solve the study first");
      }
      break;
    case SimulationNeed::Thermal:
      // A thermal stress study takes its temperatures from a thermal study
      // and no conditions of its own (thermal::check_thermal_parts).
      if (kind != QLatin1String("thermal")) {
        return tr("make a thermal study first with New Study");
      }
      break;
    case SimulationNeed::Mechanical:
      if (kind == QLatin1String("thermal")) {
        return tr("a thermal study takes no supports or loads");
      }
      if (simulate::isFlowKind(kind)) {
        return tr("a flow study takes no supports or loads");
      }
      if (kind == QLatin1String("loudspeaker")) {
        return tr("a loudspeaker study is driven by its drivers and takes no supports or loads");
      }
      if (kind == QLatin1String("fatigue")) {
        return tr("a fatigue study takes its supports and loads from the study it repeats");
      }
      break;
    case SimulationNeed::Weight:
      if (kind == QLatin1String("topology")) {
        return tr("a topology optimization takes no gravity");
      }
      break;
    case SimulationNeed::Static:
      if (kind != QLatin1String("static")) {
        return tr("make a static study first with New Study");
      }
      break;
    case SimulationNeed::Bolts:
      if (kind != QLatin1String("static") && kind != QLatin1String("thermal_stress")) {
        return tr("make a static or thermal stress study first with New Study");
      }
      break;
    case SimulationNeed::Eigen:
      if (kind != QLatin1String("modal") && kind != QLatin1String("buckling")) {
        return tr("make a modal or buckling study first with New Study");
      }
      break;
    case SimulationNeed::Nonlinear:
      if (kind != QLatin1String("nonlinear")) {
        return tr("make a nonlinear study first with New Study");
      }
      break;
    case SimulationNeed::Topology:
      if (kind != QLatin1String("topology")) {
        return tr("make a topology optimization first with New Study");
      }
      break;
    case SimulationNeed::PrintStrength:
      if (kind != QLatin1String("print_strength")) {
        return tr("make a print strength study first with New Study");
      }
      break;
    case SimulationNeed::TwoBodies:
      // The one body of a nonlinear study can touch itself (mitcad#8099).
      if (kind != QLatin1String("nonlinear") && current.value(QStringLiteral("bodies")).toArray().size() < 2) {
        return tr("the study needs two bodies");
      }
      break;
    case SimulationNeed::NotSolving: {
      // One at a time: the study whose work runs is named (mitcad#6426),
      // on its own tab Solve is its Cancel Solve.
      const QString working = simulationWorkText();
      if (!working.isEmpty()) {
        return working;
      }
      break;
    }
    case SimulationNeed::MeshMade:
      // Hide Mesh needs only the mesh it takes off (mitcad#6725).
      if (!showMeshHides() && !simulationTabStudyMeshed()) {
        return tr("generate the mesh or solve the study first");
      }
      break;
    case SimulationNeed::Loads: {
      // A point mass alone has nothing to choose (mitcad#6151).
      const QJsonArray loads = current.value(QStringLiteral("loads")).toArray();
      if (std::none_of(loads.begin(), loads.end(),
                       [](const QJsonValue& load) { return simulate::inLoadCases(load.toObject()); })) {
        return tr("add a load to the study first");
      }
      break;
    }
    case SimulationNeed::ResultsToShow:
      // Those in the view to take off, else what the study's eye shows: its
      // results, its load steps so far or its mesh (simulationStudyEye).
      if (!m_simulationShown.empty()) {
        break;
      }
      if (current.isEmpty()) {
        return tr("make a study first with New Study");
      }
      if (simulationStepsKept(study) == 0 && !simulationTabStudySolved() &&
          !simulationMissing({SimulationNeed::Meshed, SimulationNeed::MeshMade}).isEmpty()) {
        return tr("solve the study first");
      }
      break;
    case SimulationNeed::EdgesToShow:
      if (!simulationMeshEdgesOffered()) {
        return tr("show results on a solid mesh first");
      }
      break;
    case SimulationNeed::Symbols:
      if (!simulationSymbolsOffered()) {
        return tr("the study in the view has no supports or loads");
      }
      break;
    case SimulationNeed::Meshed:
      if (simulate::isFlowKind(kind)) {
        return tr("a flow study has no element mesh");
      }
      if (kind == QLatin1String("loudspeaker")) {
        return tr("a loudspeaker study meshes its air and walls by itself");
      }
      if (kind == QLatin1String("fatigue")) {
        return tr("a fatigue study has the bodies, materials and mesh of the study it repeats");
      }
      break;
    case SimulationNeed::Turning:
      if (kind == QLatin1String("topology")) {
        return tr("a topology optimization takes no loads of a turning body");
      }
      break;
    case SimulationNeed::Winged:
      if (kind == QLatin1String("topology")) {
        return tr("a topology optimization takes no loads of an aircraft");
      }
      break;
    case SimulationNeed::Springs:
      if (kind == QLatin1String("topology")) {
        return tr("a topology optimization takes no elastic support");
      }
      if (kind == QLatin1String("drop")) {
        return tr("a drop test takes no elastic support");
      }
      break;
    case SimulationNeed::Masses:
      if (kind == QLatin1String("topology")) {
        return tr("a topology optimization takes no point mass");
      }
      break;
    case SimulationNeed::Flow:
      if (!simulate::listsParameters(kind)) {
        return unfinished::studyKindHidden(QStringLiteral("loudspeaker"))
                   ? tr("make a static, aircraft, propeller, wind turbine, fan, pump or external flow study first with "
                        "New Study")
                   : tr("make a static, aircraft, propeller, wind turbine, fan, pump, external flow or loudspeaker "
                        "study first with New Study");
      }
      break;
    case SimulationNeed::Kept:
      if (current.value(QStringLiteral("kept_results")).toArray().isEmpty()) {
        return tr("keep a result first with Keep Result");
      }
      break;
    case SimulationNeed::Aerodynamics:
      if (kind != QLatin1String("aerodynamics")) {
        return tr("make an aircraft study first with New Study");
      }
      break;
    case SimulationNeed::Propeller:
      if (kind != QLatin1String("propeller")) {
        return tr("make a propeller study first with New Study");
      }
      break;
    case SimulationNeed::WindTurbine:
      if (kind != QLatin1String("wind_turbine")) {
        return tr("make a wind turbine study first with New Study");
      }
      break;
    case SimulationNeed::Fan:
      if (kind != QLatin1String("fan")) {
        return tr("make a fan study first with New Study");
      }
      break;
    case SimulationNeed::Pump:
      if (kind != QLatin1String("pump")) {
        return tr("make a pump study first with New Study");
      }
      break;
    case SimulationNeed::Airflow:
      if (kind != QLatin1String("airflow")) {
        return tr("make an external flow study first with New Study");
      }
      break;
    case SimulationNeed::Fatigue:
      if (kind != QLatin1String("fatigue")) {
        return tr("make a fatigue study first with New Study");
      }
      break;
    case SimulationNeed::Drop:
      if (kind != QLatin1String("drop")) {
        return tr("make a drop test first with New Study");
      }
      break;
    case SimulationNeed::Loaded:
      if (kind == QLatin1String("drop")) {
        return tr("a drop test takes no loads: Drop Test sets the fall or the knock");
      }
      break;
    case SimulationNeed::Held:
      // The model refuses a fall with supports (simulation::drop).
      if (kind == QLatin1String("drop") &&
          !current.value(QStringLiteral("drop")).toObject().value(QStringLiteral("ball")).isObject()) {
        return tr("bodies that fall are not held: choose Knock in Drop Test first");
      }
      break;
    case SimulationNeed::Vibration:
      if (kind != QLatin1String("vibration")) {
        return tr("make a vibration study first with New Study");
      }
      break;
    case SimulationNeed::Loudspeaker:
      if (kind != QLatin1String("loudspeaker")) {
        return tr("make a loudspeaker study first with New Study");
      }
      break;
    }
  }
  return QString();
}

void MainWindow::applySimulationNeeds() {
  using Need = SimulationNeed;
  const std::vector<Need> study = {Need::Study};
  const std::vector<Need> meshed = {Need::Study, Need::Meshed};
  const std::vector<Need> solved = {Need::Study, Need::Meshed, Need::Solved};
  const std::vector<Need> thermal = {Need::Study, Need::Thermal};
  // A support, and a load (mitcad#7011: a drop study has no loads, and
  // supports only under a knock).
  const std::vector<Need> held = {Need::Study, Need::Mechanical, Need::Held};
  const std::vector<Need> loaded = {Need::Study, Need::Mechanical, Need::Loaded};
  const std::vector<std::pair<const char*, std::vector<Need>>> needs = {
      {"simulate.new_study", {Need::Bodies}},
      {"simulate.edit_study", study},
      {"simulate.copy_study", study},
      {"simulate.check", study},
      {"simulate.solve", {Need::Study, Need::NotSolving}},
      {"simulate.material", meshed},
      {"simulate.idealise", {Need::Study, Need::Static}},
      {"simulate.fixed", held},
      {"simulate.frictionless", held},
      {"simulate.displacement", held},
      {"simulate.pin", held},
      {"simulate.force", loaded},
      {"simulate.pressure", loaded},
      {"simulate.gravity", {Need::Study, Need::Mechanical, Need::Loaded, Need::Weight}},
      {"simulate.moment", loaded},
      {"simulate.remote", loaded},
      {"simulate.bearing", loaded},
      {"simulate.mesh_settings", meshed},
      {"simulate.contact", {Need::Study, Need::Meshed, Need::TwoBodies}},
      {"simulate.bolt", {Need::Study, Need::Bolts}},
      {"simulate.find_bolts", {Need::Study, Need::Bolts}},
      {"simulate.report", study},
      {"simulate.print_report", study},
      {"simulate.export_vtk", solved},
      {"simulate.results", {Need::Study, Need::Meshed, Need::ToShow}},
      {"simulate.show_mesh", {Need::Study, Need::Meshed, Need::MeshMade}},
      {"simulate.generate_mesh", {Need::Study, Need::Meshed, Need::NotSolving}},
      {"simulate.load_cases", {Need::Study, Need::Mechanical, Need::Loaded, Need::Loads}},
      {"simulate.hide_results", {Need::ResultsToShow}},
      {"simulate.mesh_edges", {Need::EdgesToShow}},
      {"simulate.supports_loads", {Need::Symbols}},
      {"simulate.temperature", thermal},
      {"simulate.convection", thermal},
      {"simulate.heat_flux", thermal},
      {"simulate.heat_generation", thermal},
      {"simulate.radiation", thermal},
      {"simulate.study_settings", {Need::Study, Need::Eigen}},
      {"simulate.nonlinear_settings", {Need::Study, Need::Nonlinear}},
      {"simulate.plasticity", {Need::Study, Need::Nonlinear}},
      {"simulate.convergence", {Need::Study, Need::Nonlinear, Need::SolvedOrSolving}},
      {"simulate.load_displacement", {Need::Study, Need::Nonlinear, Need::Solved}},
      {"simulate.topology_settings", {Need::Study, Need::Topology}},
      {"simulate.topology_shape", {Need::Study, Need::Topology, Need::Solved}},
      {"simulate.topology_body", {Need::Study, Need::Topology, Need::Solved}},
      {"simulate.topology_history", {Need::Study, Need::Topology, Need::Solved}},
      {"simulate.print_settings", {Need::Study, Need::PrintStrength}},
      {"simulate.use_print_settings", {Need::Study, Need::PrintStrength}},
      {"simulate.optimize_infill", {Need::Study, Need::PrintStrength}},
      // The flow studies' (mitcad#6074).
      {"simulate.flow_parameters", {Need::Study, Need::Flow}},
      {"simulate.flow_range", {Need::Study, Need::Flow}},
      {"simulate.keep_result", {Need::Study, Need::Flow, Need::Solved}},
      {"simulate.compare_results", {Need::Study, Need::Flow, Need::Kept}},
      {"simulate.rotation", {Need::Study, Need::Mechanical, Need::Loaded, Need::Turning}},
      {"simulate.propeller_load", {Need::Study, Need::Mechanical, Need::Loaded, Need::Turning}},
      {"simulate.aircraft_load", {Need::Study, Need::Mechanical, Need::Loaded, Need::Winged}},
      {"simulate.propeller_point", {Need::Study, Need::Propeller}},
      {"simulate.propeller_results", {Need::Study, Need::Propeller, Need::Solved}},
      {"simulate.wind_turbine_point", {Need::Study, Need::WindTurbine}},
      {"simulate.wind_turbine_results", {Need::Study, Need::WindTurbine, Need::Solved}},
      {"simulate.fan_point", {Need::Study, Need::Fan}},
      {"simulate.fan_results", {Need::Study, Need::Fan, Need::Solved}},
      {"simulate.pump_point", {Need::Study, Need::Pump}},
      {"simulate.pump_results", {Need::Study, Need::Pump, Need::Solved}},
      {"simulate.wind", {Need::Study, Need::Airflow}},
      {"simulate.airflow_results", {Need::Study, Need::Airflow, Need::Solved}},
      {"simulate.aircraft_surfaces", {Need::Study, Need::Aerodynamics}},
      {"simulate.aircraft_controls", {Need::Study, Need::Aerodynamics}},
      {"simulate.aircraft_balance", {Need::Study, Need::Aerodynamics}},
      {"simulate.aircraft_conditions", {Need::Study, Need::Aerodynamics}},
      {"simulate.aerodynamics_results", {Need::Study, Need::Aerodynamics, Need::Solved}},
      {"simulate.flight_modes", {Need::Study, Need::Aerodynamics}},
      {"simulate.test_flight", {Need::Study, Need::Aerodynamics}},
      // mitcad#6151.
      {"simulate.elastic", {Need::Study, Need::Mechanical, Need::Springs}},
      {"simulate.point_mass", {Need::Study, Need::Mechanical, Need::Loaded, Need::Masses}},
      // Thermal studies over time (mitcad#6152).
      {"simulate.thermal_settings", thermal},
      {"simulate.temperature_history", {Need::Study, Need::Thermal, Need::Solved}},
      // A fatigue study's (mitcad#6150).
      {"simulate.fatigue_cycles", {Need::Study, Need::Fatigue}},
      {"simulate.fatigue_settings", {Need::Study, Need::Fatigue}},
      {"simulate.fatigue_results", {Need::Study, Need::Fatigue, Need::Solved}},
      // A drop study's (mitcad#7011).
      {"simulate.drop", {Need::Study, Need::Drop}},
      {"simulate.drop_results", {Need::Study, Need::Drop, Need::Solved}},
      // A vibration study's (mitcad#6852).
      {"simulate.vibration_shaking", {Need::Study, Need::Vibration}},
      {"simulate.vibration_damping", {Need::Study, Need::Vibration}},
      {"simulate.vibration_results", {Need::Study, Need::Vibration, Need::Solved}},
      // A loudspeaker study's (mitcad#7998): Results, Crossover and the
      // others also say what the box lacks.
      {"simulate.loudspeaker_drivers", {Need::Study, Need::Loudspeaker}},
      {"simulate.loudspeaker_box", {Need::Study, Need::Loudspeaker}},
      {"simulate.loudspeaker_settings", {Need::Study, Need::Loudspeaker}},
      {"simulate.loudspeaker_crossover", {Need::Study, Need::Loudspeaker}},
      {"simulate.loudspeaker_fit", {Need::Study, Need::Loudspeaker, Need::Solved}},
      {"simulate.loudspeaker_results", {Need::Study, Need::Loudspeaker}},
      {"simulate.loudspeaker_save", {Need::Study, Need::Loudspeaker, Need::Solved}},
  };
  // The registry's commands are its own copies; their checks are set in
  // place, before createActions makes the actions.
  for (const auto& def : m_registry->commands()) {
    for (const auto& [id, list] : needs) {
      if (def->id == QLatin1String(id)) {
        def->enabled = [this, list = list] { return simulationMissing(list).isEmpty(); };
        def->disabledReason = [this, list = list] { return simulationMissing(list); };
      }
    }
  }
}

// ---------------------------------------------------------------------------
// New Study and Edit Study

namespace {

// The most bodies the panel lists with the settings that go with them.
constexpr qsizetype kBodiesOffListed = 6;

// A setting that goes with a body taken off its study, in words: the
// `simulation_bodies_off` query's row (mitcad#7014).
QString bodySettingText(const QJsonObject& row) {
  const QString setting = str(row, "setting");
  const QString name = str(row, "name");
  if (setting == QStringLiteral("material")) {
    return MainWindow::tr("study material");
  }
  if (setting == QStringLiteral("mesh_size")) {
    return MainWindow::tr("mesh size");
  }
  if (setting == QStringLiteral("plastic")) {
    return MainWindow::tr("plasticity");
  }
  if (setting == QStringLiteral("drop_law")) {
    //: What a body does past its elastic limit in a drop test.
    return MainWindow::tr("how it yields and breaks");
  }
  if (setting == QStringLiteral("beam")) {
    return MainWindow::tr("made a beam");
  }
  if (setting == QStringLiteral("shell")) {
    return MainWindow::tr("made a shell");
  }
  if (setting == QStringLiteral("kept_body")) {
    //: A topology optimization keeps the body as it is.
    return MainWindow::tr("kept whole");
  }
  if (setting == QStringLiteral("heat")) {
    //: What heats a body in a cooling study, or the temperature it is held at.
    return MainWindow::tr("heat");
  }
  if (setting == QStringLiteral("emissivity")) {
    //: How well a body radiates heat, in a cooling study.
    return MainWindow::tr("emissivity");
  }
  if (setting == QStringLiteral("damping")) {
    //: A body that damps the sound in a loudspeaker's box.
    return MainWindow::tr("damping material");
  }
  // A thermal condition, a contact of the body with itself, a bolt or an
  // aircraft's surface by its name.
  return name.isEmpty() ? MainWindow::tr("fuselage") : name;
}

// The settings that go with the bodies taken off, a line for each body;
// empty when none goes.
QString settingsOffText(const QJsonArray& settings) {
  QStringList bodies;
  QHash<QString, QStringList> of;
  for (const QJsonValue& value : settings) {
    const QJsonObject row = value.toObject();
    const QString body = str(row, "body_name");
    if (!of.contains(body)) {
      bodies << body;
    }
    of[body] << bodySettingText(row);
  }
  if (bodies.isEmpty()) {
    return QString();
  }
  QStringList lines{MainWindow::tr("OK also takes these settings off the study:")};
  for (const QString& body : bodies.mid(0, kBodiesOffListed)) {
    //: %1 a body's name, %2 its settings, separated by commas.
    lines << MainWindow::tr("%1: %2").arg(body, of.value(body).join(QStringLiteral(", ")));
  }
  if (bodies.size() > kBodiesOffListed) {
    lines << MainWindow::tr("and those of %n more body(s)", nullptr, static_cast<int>(bodies.size() - kBodiesOffListed));
  }
  return lines.join(QLatin1Char('\n'));
}

} // namespace

CommandDef MainWindow::simulationStudyCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.new_study");
  def.name = tr("New Study");
  def.icon = QStringLiteral("simulate-study");
  // A study of the shown tab's type (mitcad#5947), Print Strength's
  // among them (mitcad#5986).
  def.tooltip = tr("Adds a study of the shown tab's type, offering its next free name");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("analysis"), QStringLiteral("fea"),
                  QStringLiteral("fem"), QStringLiteral("stress"), QStringLiteral("static"),
                  QStringLiteral("modal"), QStringLiteral("frequency"), QStringLiteral("vibration"),
                  QStringLiteral("buckling"), QStringLiteral("thermal"), QStringLiteral("heat"),
                  QStringLiteral("nonlinear"), QStringLiteral("plastic"), QStringLiteral("topology"),
                  QStringLiteral("optimization"), QStringLiteral("print"), QStringLiteral("printed"),
                  QStringLiteral("flow"), QStringLiteral("cfd"), QStringLiteral("airflow"),
                  QStringLiteral("external flow"), QStringLiteral("wind tunnel"),
                  QStringLiteral("aerodynamics"), QStringLiteral("propeller"), QStringLiteral("pump"),
                  QStringLiteral("wind turbine"), QStringLiteral("fan"), QStringLiteral("blower"),
                  QStringLiteral("fatigue"), QStringLiteral("life"), QStringLiteral("cycles"),
                  QStringLiteral("drop"), QStringLiteral("impact"), QStringLiteral("fall")};
  if (!unfinished::studyKindHidden(QStringLiteral("loudspeaker"))) {
    def.keywords << QStringLiteral("loudspeaker") << QStringLiteral("speaker") << QStringLiteral("sound")
                 << QStringLiteral("acoustics");
  }
  // An edit logs "Editing simulation study Study1 with New Study".
  def.editedKind = QStringLiteral("simulation study");
  // A thermal stress study's temperatures (mitcad#3277): a thermal study's
  // or one for every body, in °C or in an inch design °F (mitcad#3332).
  const auto temperatureLabel = [this](const QString& text) {
    return [this, text](const CommandState&) {
      return tr("%1 (%2)").arg(text, simulate::unitsFor(lengthUnit()).temperature.name);
    };
  };
  const KeptText keptTemperature =
      simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); }, &simulate::Units::temperature);
  const auto stress = [](const CommandState& state) {
    return state.choice(QStringLiteral("kind")) == QStringLiteral("thermal_stress");
  };
  // A fatigue study names a static study instead of bodies (mitcad#6150), or
  // a vibration study whose stress swings, with its frequency (mitcad#6852).
  const auto fatigue = [](const CommandState& state) {
    return state.choice(QStringLiteral("kind")) == QStringLiteral("fatigue");
  };
  const auto swings = [this, fatigue](const CommandState& state) {
    return fatigue(state) && swingingStudy(m_snapshot.simulationStudy(state.choice(QStringLiteral("static_study"))));
  };
  const auto repeatedStudies = [this](bool vibrating) {
    QStringList names;
    for (const QJsonValue& value : std::as_const(m_snapshot.simulationStudies)) {
      if (staticStudy(value.toObject()) || (vibrating && swingingStudy(value.toObject()))) {
        names << str(value.toObject(), "name");
      }
    }
    return names;
  };
  // The bodies the study gets: those picked, else every shown one.
  const auto studyBodies = [this](const CommandState& state) {
    // A body picked in an occurrence keeps its placement, so a component
    // placed twice is studied in each placement picked (mitcad#3896).
    QJsonArray bodies;
    for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
      const QJsonValue body = item.occurrence.isEmpty()
                                  ? QJsonValue(item.owner)
                                  : QJsonValue(QJsonObject{{QStringLiteral("body"), item.owner},
                                                           {QStringLiteral("occurrence"), item.occurrence}});
      if (!bodies.contains(body)) {
        bodies.append(body);
      }
    }
    if (bodies.isEmpty()) {
      const QString kind = state.choice(QStringLiteral("kind"));
      // In the design's order: the snapshot's own table of bodies has none,
      // and the study keeps the one it is given (mitcad#7998).
      QStringList ordered;
      for (const auto& component : std::as_const(m_snapshot.components)) {
        ordered += component.bodies;
      }
      QStringList others;
      for (const auto& body : std::as_const(m_snapshot.bodies)) {
        if (!ordered.contains(body.uid)) {
          others << body.uid;
        }
      }
      others.sort();
      for (const QString& uid : ordered + others) {
        const auto body = m_snapshot.bodies.constFind(uid);
        if (body != m_snapshot.bodies.constEnd() && body->visible &&
            simulate::takesUnpicked(kind, body->mesh, body->reference)) {
          bodies.append(uid);
        }
      }
    }
    return bodies;
  };
  // Edit Study: the settings that go with the bodies taken off so far
  // (mitcad#7014), asked at each pick for the note under Bodies.
  const auto bodiesPicked = [studyBodies](CommandState& state, const CommandContext& context) {
    const QString study = str(state.object(QStringLiteral("edited")), "name");
    if (study.isEmpty()) {
      return;
    }
    QJsonObject answer;
    try {
      answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("simulation_bodies_off")},
                                    {QStringLiteral("study"), study},
                                    {QStringLiteral("bodies"), studyBodies(state)}});
    } catch (const std::exception& e) {
      // OK says what is wrong with the bodies.
      qInfo().noquote() << QStringLiteral("Simulation study settings not read: %1").arg(logname::text(errorText(e)));
    }
    state.setObject(QStringLiteral("bodies_off"), answer);
    const QString text = settingsOffText(answer.value(QStringLiteral("settings")).toArray());
    qInfo().noquote() << QStringLiteral("Simulation study settings to go: %1")
                             .arg(text.isEmpty() ? QStringLiteral("none")
                                                 : QString(text).replace(QLatin1Char('\n'), QStringLiteral(" | ")));
  };
  def.inputs = {
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: its type's next free name")),
      // No Type choice (mitcad#5947): a new study is of the shown tab's
      // type, and an edited one keeps its own (another type is a new
      // study). Kept hidden for the state the other inputs read.
      choiceInput(QStringLiteral("kind"), tr("Type"), simulationKinds(), QStringLiteral("static"))
          .withVisible([](const CommandState&) { return false; })
          .withTooltip(tr("Stresses, frequencies, buckling, heat, yielding and large motion, or the stiffest shape")),
      selectionInput(QStringLiteral("bodies"), tr("Bodies"), SelectKind::Body, 0, 0)
          .withVisible([fatigue](const CommandState& state) { return !fatigue(state); })
          .withOnChange(bodiesPicked)
          .withTooltip(tr("The bodies it analyzes, at first those of the current study; none: every body")),
      noteInput(QStringLiteral("settings_off"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = settingsOffText(
                      state.object(QStringLiteral("bodies_off")).value(QStringLiteral("settings")).toArray());
                  return note;
                },
                nullptr),
      choiceInput(QStringLiteral("static_study"), tr("Static Study"), {}, QString())
          .withChoices([repeatedStudies](const CommandState& state) {
            QStringList names = repeatedStudies(true);
            const QString own = state.choice(QStringLiteral("static_study"));
            if (!own.isEmpty() && !names.contains(own)) {
              names << own; // gone or of another type now: Check says so
            }
            Choices choices;
            for (const QString& name : std::as_const(names)) {
              choices.append(qMakePair(name, name));
            }
            return choices;
          })
          .withVisible(fatigue)
          .withLabel([swings](const CommandState& state) {
            return swings(state) ? tr("Vibration Study") : tr("Static Study");
          })
          .withTooltip(tr("The study whose loads repeat, a static or a vibration study; its stresses are counted")),
      // The frequency its stress is taken at (mitcad#6852).
      valueInput(QStringLiteral("frequency"), tr("Frequency (Hz)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("largest stress"); })
          .withVisible(swings)
          .withTooltip(tr("The frequency the part shakes at; empty: that of the vibration study's largest stress")),
      choiceInput(QStringLiteral("temperatures"), tr("Temperatures"), {}, QStringLiteral("uniform"))
          .withChoices([this](const CommandState& state) {
            Choices choices = {{QStringLiteral("uniform"), QStringLiteral("One temperature")}};
            const QString self = str(state.object(QStringLiteral("edited")), "name");
            for (const QJsonValue& value : std::as_const(m_snapshot.simulationStudies)) {
              const QJsonObject study = value.toObject();
              if (str(study, "kind") == QStringLiteral("thermal") && str(study, "name") != self) {
                choices.append(qMakePair(str(study, "name"), str(study, "name")));
              }
            }
            return choices;
          })
          .withVisible(stress)
          .withTooltip(tr("A thermal study's temperatures, or one for every body")),
      valueInput(QStringLiteral("temperature"), tr("Temperature (°C)"), ValueKind::Unitless, QStringLiteral("120"))
          .withVisible([stress](const CommandState& state) {
            return stress(state) && state.choice(QStringLiteral("temperatures")) == QStringLiteral("uniform");
          })
          .withLabel(temperatureLabel(tr("Temperature")))
          .withDefaultInUnit(simulate::startsIn(&simulate::Units::temperature))
          .withKept(keptTemperature)
          .withTooltip(tr("The temperature of every body")),
      // A thermal study over time gives them at a time (mitcad#6152).
      valueInput(QStringLiteral("temperatures_time"), tr("At Time (min)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("End"); })
          .withLabel([this](const CommandState& state) {
            return tr("At Time (%1)").arg(simulationTimeUnit(state.choice(QStringLiteral("temperatures"))).name);
          })
          .withVisible([this, stress](const CommandState& state) {
            return stress(state) && m_snapshot.simulationStudy(state.choice(QStringLiteral("temperatures")))
                                        .value(QStringLiteral("over_time"))
                                        .isObject();
          })
          .withTooltip(tr("The time whose temperatures it takes; empty: the end of the thermal study")),
      valueInput(QStringLiteral("reference"), tr("Reference (°C)"), ValueKind::Unitless, QStringLiteral("20"))
          .withVisible(stress)
          .withLabel(temperatureLabel(tr("Reference")))
          .withDefaultInUnit(simulate::startsIn(&simulate::Units::temperature))
          .withKept(keptTemperature)
          .withTooltip(tr("The temperature at which the bodies have no thermal strain")),
      // As Post Process… says it of CAM: shown each time, nothing to answer.
      simulate::experimentalBox(),
  };
  def.enabled = [this] { return !m_snapshot.bodies.isEmpty(); };
  // A new study is of the type of the Simulate workspace's tab shown
  // (mitcad#5712), named with its type's next free name (mitcad#5947), as
  // the model names a study added without a name.
  def.init = [this, repeatedStudies](CommandState& state, const CommandContext&) {
    const QString kind = simulationTabKind();
    if (!kind.isEmpty()) {
      state.setChoice(QStringLiteral("kind"), kind);
    }
    // The static or vibration study made or used last, else the last static
    // one (mitcad#6150).
    const QStringList names = repeatedStudies(true);
    if (!names.isEmpty()) {
      const QStringList still = repeatedStudies(false);
      state.setChoice(QStringLiteral("static_study"), names.contains(m_simulationStudy) ? m_simulationStudy
                                                      : still.isEmpty()                 ? names.last()
                                                                                        : still.last());
    }
    // Those this run cannot open have names too (mitcad#7998).
    QJsonArray named = m_snapshot.simulationStudies;
    for (const QJsonValue& other : std::as_const(m_snapshot.unavailableStudies)) {
      named.append(other);
    }
    state.setText(QStringLiteral("name"),
                  simulate::nextStudyName(kind.isEmpty() ? QStringLiteral("static") : kind, named));
    // The bodies of the tab's current study (mitcad#6728), unless some were
    // picked before the command; none without one.
    if (state.items(QStringLiteral("bodies")).isEmpty()) {
      Selection bodies;
      for (const QJsonValue& value :
           m_snapshot.simulationStudy(simulationStudy()).value(QStringLiteral("bodies")).toArray()) {
        const QString uid = str(value.toObject(), "body");
        const QString occurrence = str(value.toObject(), "occurrence");
        const bool here = std::any_of(m_snapshot.bodies.cbegin(), m_snapshot.bodies.cend(),
                                      [&uid](const auto& body) { return body.uid == uid; });
        if (here && (occurrence.isEmpty() || m_placements.contains(occurrence))) {
          bodies.append(SelectionItem{SelectKind::Body, uid, QString(), QString(), occurrence});
        }
      }
      state.setItems(QStringLiteral("bodies"), bodies);
    }
    qInfo().noquote() << QStringLiteral("Simulation new study panel: %1 bodies")
                             .arg(state.items(QStringLiteral("bodies")).size());
  };
  def.load = [this](const QJsonObject& study, CommandState& state, const CommandContext&) {
    const simulate::QuantityUnit temperature = simulate::unitsFor(lengthUnit()).temperature;
    state.setObject(QStringLiteral("edited"), study);
    state.setText(QStringLiteral("name"), str(study, "name"));
    const QString kind = str(study, "kind");
    state.setChoice(QStringLiteral("kind"), kind.isEmpty() ? QStringLiteral("static") : kind);
    // Each body in the placement it was picked in (mitcad#3896).
    Selection bodies;
    for (const QJsonValue& body : study.value(QStringLiteral("bodies")).toArray()) {
      bodies.append(SelectionItem{SelectKind::Body, str(body.toObject(), "body"), QString(), QString(),
                                  str(body.toObject(), "occurrence")});
    }
    state.setItems(QStringLiteral("bodies"), bodies);
    if (kind == QStringLiteral("fatigue")) {
      const QJsonObject values = study.value(QStringLiteral("fatigue")).toObject();
      state.setChoice(QStringLiteral("static_study"), str(values, "study"));
      if (values.value(QStringLiteral("frequency")).isDouble()) {
        state.setText(QStringLiteral("frequency"), number(values.value(QStringLiteral("frequency")).toDouble()));
      }
    }
    const QJsonObject temperatures = study.value(QStringLiteral("temperatures")).toObject();
    if (temperatures.contains(QStringLiteral("study"))) {
      state.setChoice(QStringLiteral("temperatures"), str(temperatures, "study"));
    }
    if (temperatures.value(QStringLiteral("time")).isDouble()) {
      state.setText(QStringLiteral("temperatures_time"),
                    simulate::timeNumber(temperatures.value(QStringLiteral("time")).toDouble(),
                                         simulationTimeUnit(str(temperatures, "study"))));
    }
    if (temperatures.contains(QStringLiteral("uniform"))) {
      state.setText(QStringLiteral("temperature"),
                    number(simulate::toShown(temperatures.value(QStringLiteral("uniform")).toDouble(), temperature)));
    }
    if (temperatures.contains(QStringLiteral("reference"))) {
      state.setText(QStringLiteral("reference"),
                    number(simulate::toShown(temperatures.value(QStringLiteral("reference")).toDouble(), temperature)));
    }
  };
  def.build = [this, fatigue, swings](const CommandState& state, const CommandContext&) -> Built {
    if (fatigue(state) && state.choice(QStringLiteral("static_study")).isEmpty()) {
      return Built::failure(tr("Make a static or a vibration study first: a fatigue study repeats its loads."),
                            QStringLiteral("static_study"));
    }
    if (swings(state) && !state.text(QStringLiteral("frequency")).trimmed().isEmpty()) {
      const QJsonObject vibration = m_snapshot.simulationStudy(state.choice(QStringLiteral("static_study")))
                                        .value(QStringLiteral("vibration"))
                                        .toObject();
      const double from = vibration.value(QStringLiteral("from")).toDouble();
      const double to = vibration.value(QStringLiteral("to")).toDouble();
      const double frequency = state.value(QStringLiteral("frequency"));
      if (!(frequency >= from && frequency <= to)) {
        return Built::failure(tr("Choose a frequency from %1 to %2, the range of the vibration study.")
                                  .arg(simulate::frequencyText(from), simulate::frequencyText(to)),
                              QStringLiteral("frequency"));
      }
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this, fatigue, swings, studyBodies](const CommandState& state, const CommandContext&) {
    const QJsonArray bodies = studyBodies(state);
    const QString kind = state.choice(QStringLiteral("kind"));
    const QString name = state.text(QStringLiteral("name")).trimmed();
    const QJsonObject edited = state.object(QStringLiteral("edited"));
    QJsonObject command;
    if (edited.isEmpty()) {
      command = cmdOf("add_simulation_study", {{QStringLiteral("bodies"), bodies}});
      if (!name.isEmpty()) {
        command.insert(QStringLiteral("name"), name);
      }
    } else {
      command = cmdOf("edit_simulation_study", {{QStringLiteral("name"), str(edited, "name")},
                                                 {QStringLiteral("bodies"), bodies}});
      if (!name.isEmpty()) {
        command.insert(QStringLiteral("new_name"), name);
      }
    }
    // The study's kind (mitcad#3276, mitcad#3277) and a thermal stress
    // study's temperatures (mitcad#3277).
    if (!kind.isEmpty() && (edited.isEmpty() ? kind != QStringLiteral("static") : kind != str(edited, "kind"))) {
      command.insert(QStringLiteral("kind"), kind);
    }
    if (fatigue(state)) {
      // The bodies of the study it repeats, none of its own; the load cycles
      // and the part's factors stay (mitcad#6150).
      command.remove(QStringLiteral("bodies"));
      QJsonObject values = edited.value(QStringLiteral("fatigue")).toObject();
      values.insert(QStringLiteral("study"), state.choice(QStringLiteral("static_study")));
      // A vibration study's frequency (mitcad#6852).
      values.remove(QStringLiteral("frequency"));
      if (swings(state) && !state.text(QStringLiteral("frequency")).trimmed().isEmpty()) {
        values.insert(QStringLiteral("frequency"), state.value(QStringLiteral("frequency")));
      }
      command.insert(QStringLiteral("fatigue"), values);
    }
    if (kind == QStringLiteral("thermal_stress")) {
      const QString from = state.choice(QStringLiteral("temperatures"));
      // Typed in the design's temperature unit, kept in °C (mitcad#3332).
      const simulate::QuantityUnit unit = simulate::unitsFor(lengthUnit()).temperature;
      const auto celsius = [&state, &unit](const QString& id, double fallback) {
        return simulate::toModel(valueOr(state, id, simulate::toShown(fallback, unit)), unit);
      };
      QJsonObject temperatures{{QStringLiteral("reference"), celsius(QStringLiteral("reference"), 20.0)}};
      if (from.isEmpty() || from == QStringLiteral("uniform")) {
        temperatures.insert(QStringLiteral("uniform"), celsius(QStringLiteral("temperature"), 120.0));
      } else {
        temperatures.insert(QStringLiteral("study"), from);
        const double time = state.value(QStringLiteral("temperatures_time"));
        if (!state.text(QStringLiteral("temperatures_time")).trimmed().isEmpty() && std::isfinite(time) &&
            m_snapshot.simulationStudy(from).value(QStringLiteral("over_time")).isObject()) {
          temperatures.insert(QStringLiteral("time"), simulate::toModel(time, simulationTimeUnit(from)));
        }
      }
      command.insert(QStringLiteral("temperatures"), temperatures);
    }
    QJsonObject result;
    if (!runModelCommand(command, &result)) {
      qInfo().noquote() << QStringLiteral("Simulation study refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    setSimulationStudy(str(result, "name"), kind.isEmpty() ? QStringLiteral("static") : kind);
    qInfo().noquote() << (edited.isEmpty() ? QStringLiteral("Simulation study added: %1")
                                           : QStringLiteral("Simulation study edited: %1"))
                             .arg(m_simulationStudy);
    qInfo().noquote() << QStringLiteral("Simulation study type of %1: %2").arg(m_simulationStudy, kind);
    // The vibration study it counts, and at which frequency (mitcad#6852).
    if (swings(state)) {
      const QJsonValue at = command.value(QStringLiteral("fatigue")).toObject().value(QStringLiteral("frequency"));
      qInfo().noquote() << QStringLiteral("Fatigue study %1 counts the stress of %2 at %3")
                               .arg(m_simulationStudy, state.choice(QStringLiteral("static_study")),
                                    at.isDouble() ? QStringLiteral("%1 Hz").arg(number(at.toDouble()))
                                                  : QStringLiteral("its largest"));
    }
    // The time of a thermal study over time it takes them at (mitcad#6152).
    const QJsonObject taken = command.value(QStringLiteral("temperatures")).toObject();
    if (taken.value(QStringLiteral("time")).isDouble()) {
      qInfo().noquote() << QStringLiteral("Simulation study temperatures of %1: %2 at %3 s")
                               .arg(m_simulationStudy, str(taken, "study"),
                                    QString::number(taken.value(QStringLiteral("time")).toDouble(), 'g', 6));
    }
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Material

namespace {

// Study Material's choice of the bodies' own materials (mitcad#5925): the
// override removed. Not a material id (ids have no leading colon).
const QString kOwnMaterial = QStringLiteral(":own");

// The study's body_materials rows (the simulation_studies query) of the
// bodies picked; every body's while none is picked.
QVector<QJsonObject> pickedMaterialRows(const QJsonObject& data, const Selection& picked) {
  QVector<QJsonObject> rows;
  QVector<QJsonObject> all;
  for (const QJsonValue& value : data.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject row = value.toObject();
    all.append(row);
    const QString body = str(row, "body");
    if (std::any_of(picked.cbegin(), picked.cend(), [&body](const SelectionItem& item) { return item.owner == body; })) {
      rows.append(row);
    }
  }
  return picked.isEmpty() ? all : rows;
}

// The rows' own materials' names, each once.
QStringList ownMaterialNames(const QVector<QJsonObject>& rows) {
  QStringList names;
  for (const QJsonObject& row : rows) {
    if (!names.contains(str(row, "own_name"))) {
      names << str(row, "own_name");
    }
  }
  return names;
}

// "Body's own (Steel)", "Bodies' own (Steel)", "Bodies' own" for several
// different ones; empty without rows.
QString ownMaterialLabel(const QVector<QJsonObject>& rows) {
  if (rows.isEmpty()) {
    return QString();
  }
  const QStringList names = ownMaterialNames(rows);
  if (rows.size() == 1) {
    return MainWindow::tr("Body's own (%1)").arg(names.value(0));
  }
  return names.size() == 1 ? MainWindow::tr("Bodies' own (%1)").arg(names.first()) : MainWindow::tr("Bodies' own");
}

// The values a study of `kind` needs of its materials: the elastic ones,
// the conductivity for a thermal study, also the expansion for a thermal
// stress one (mitcad#3277), a printed part's strengths and its modulus
// across the layers for a print strength one (mitcad#5986).
QStringList neededMaterialValues(const QString& kind) {
  QStringList needed;
  if (kind != QStringLiteral("thermal")) {
    needed << QStringLiteral("youngs_modulus") << QStringLiteral("poissons_ratio");
  }
  if (kind == QStringLiteral("thermal")) {
    needed << QStringLiteral("thermal_conductivity");
  } else if (kind == QStringLiteral("thermal_stress")) {
    needed << QStringLiteral("thermal_expansion");
  } else if (kind == QStringLiteral("print_strength")) {
    needed << QStringLiteral("youngs_modulus_z") << QStringLiteral("tensile_strength")
           << QStringLiteral("tensile_strength_z");
  }
  return needed;
}

QString materialValueName(const QString& key) {
  return key == QStringLiteral("youngs_modulus")         ? MainWindow::tr("Young's modulus")
         : key == QStringLiteral("poissons_ratio")       ? MainWindow::tr("Poisson's ratio")
         : key == QStringLiteral("thermal_conductivity") ? MainWindow::tr("thermal conductivity")
         : key == QStringLiteral("thermal_expansion")    ? MainWindow::tr("thermal expansion")
         : key == QStringLiteral("youngs_modulus_z")     ? MainWindow::tr("Young's modulus across the layers")
         : key == QStringLiteral("tensile_strength")     ? MainWindow::tr("tensile strength")
         : key == QStringLiteral("tensile_strength_z")   ? MainWindow::tr("tensile strength across the layers")
                                                         : key;
}

QJsonObject materialOf(const QJsonObject& data, const QString& id) {
  for (const QJsonValue& value : data.value(QStringLiteral("materials")).toArray()) {
    if (str(value.toObject(), "id") == id) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

// Whether a material's properties give a value a study needs: its tensile
// strength also as the printed plastic's own, along the layers.
bool givesMaterialValue(const QJsonObject& properties, const QString& key) {
  return properties.contains(key) ||
         (key == QStringLiteral("tensile_strength") && properties.contains(QStringLiteral("tensile_strength_xy")));
}

// What a material lacks for a study of `kind`, in words; none when it has
// every value.
QStringList lackingMaterialValues(const QJsonObject& data, const QString& id, const QString& kind) {
  const QJsonObject properties = materialOf(data, id).value(QStringLiteral("properties")).toObject();
  QStringList missing;
  for (const QString& key : neededMaterialValues(kind)) {
    if (!givesMaterialValue(properties, key)) {
      missing << materialValueName(key);
    }
  }
  return missing;
}

// The note under Study Material's choice: what an override does and what it
// lacks for the study, or what the bodies' own materials lack; empty when
// nothing needs saying.
QString materialNote(const QJsonObject& data, const Selection& picked, const QString& choice) {
  const QVector<QJsonObject> rows = pickedMaterialRows(data, picked);
  if (choice.isEmpty() || rows.isEmpty()) {
    return QString();
  }
  if (choice != kOwnMaterial) {
    const QString known = str(materialOf(data, choice), "name");
    const QString name = known.isEmpty() ? choice : known;
    QString text = rows.size() == 1
                       ? MainWindow::tr("%1 is used by this study only; the body's own material, %2, stays.")
                             .arg(name, str(rows.first(), "own_name"))
                       : MainWindow::tr("%1 is used by this study only; the bodies' own materials stay.").arg(name);
    const QStringList missing = lackingMaterialValues(data, choice, str(data, "kind"));
    if (!missing.isEmpty()) {
      text += QLatin1Char('\n') + MainWindow::tr("%1 has no %2 for this study: Check reports it.")
                                      .arg(name, missing.join(MainWindow::tr(" or ")));
    }
    return text;
  }
  // The bodies' own: what each lacks for the study, in words (Check
  // reports it too); nothing is swapped silently.
  const QStringList needed = neededMaterialValues(str(data, "kind"));
  QStringList lines;
  QStringList seen;
  for (const QJsonObject& row : rows) {
    const QString own = str(row, "own");
    if (seen.contains(own)) {
      continue;
    }
    seen << own;
    const QStringList missing = lackingMaterialValues(data, own, str(data, "kind"));
    if (!missing.isEmpty()) {
      lines << MainWindow::tr("%1 has no %2 for this study: Check reports it; choose a material that has it to use it "
                              "in this study only.")
                   .arg(str(row, "own_name"), missing.join(MainWindow::tr(" or ")));
    }
  }
  return lines.join(QLatin1Char('\n'));
}

} // namespace

CommandDef MainWindow::simulationMaterialCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.material");
  def.name = tr("Study Material");
  def.icon = QStringLiteral("material");
  def.tooltip = tr("Sets the material the current study uses for bodies");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("material"), QStringLiteral("young"),
                  QStringLiteral("modulus"), QStringLiteral("poisson")};
  def.editedKind = QStringLiteral("simulation material");
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), tr("Bodies"), SelectKind::Body, 1, 0)
          .withTooltip(tr("Bodies of the study")),
      // The bodies' own first (mitcad#5925): "Body's own (Steel)"; any other
      // material is this study's override.
      choiceInput(QStringLiteral("material"), tr("Material"), {}, QString())
          .withChoices([](const CommandState& state) {
            Choices choices;
            const QJsonObject data = state.object(QStringLiteral("simulation"));
            const QString own = ownMaterialLabel(pickedMaterialRows(data, state.items(QStringLiteral("bodies"))));
            if (!own.isEmpty()) {
              choices.append(qMakePair(kOwnMaterial, own));
            }
            for (const QJsonValue& value : data.value(QStringLiteral("materials")).toArray()) {
              const QJsonObject material = value.toObject();
              choices.append(qMakePair(str(material, "id"), str(material, "name")));
            }
            return choices;
          })
          .withTooltip(tr("The bodies' own material, or one this study uses instead of it")),
      // What the choice does, in words (mitcad#5925): an override is this
      // study's only, the body's own material stays; the bodies' own
      // lacking a value the study needs says which.
      noteInput(QStringLiteral("material_note"),
                [logged = std::make_shared<QString>()](const CommandState& state) {
                  InputNote note;
                  note.text = materialNote(state.object(QStringLiteral("simulation")),
                                           state.items(QStringLiteral("bodies")), state.choice(QStringLiteral("material")));
                  if (note.text != *logged) {
                    *logged = note.text;
                    qInfo().noquote() << QStringLiteral("Simulation material note: %1")
                                             .arg(note.text.isEmpty() ? QStringLiteral("none")
                                                                      : QString(note.text).replace(QLatin1Char('\n'),
                                                                                                   QStringLiteral(" | ")));
                  }
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return !materialNote(state.object(QStringLiteral("simulation")), state.items(QStringLiteral("bodies")),
                                 state.choice(QStringLiteral("material")))
                        .isEmpty();
          }),
  };
  def.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  // The materials, the study's bodies' rows and its kind for the choices
  // and the note; the default choice when none is set.
  const auto prepare = [this](CommandState& state) {
    QJsonArray materials;
    try {
      materials = query({{QStringLiteral("query"), QStringLiteral("materials")}}).toArray();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation materials not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    const QString kind = str(study, "kind");
    const QJsonObject data{{QStringLiteral("materials"), materials},
                           {QStringLiteral("bodies"), study.value(QStringLiteral("body_materials"))},
                           {QStringLiteral("kind"), kind}};
    state.setObject(QStringLiteral("simulation"), data);
    if (materials.isEmpty() || !state.choice(QStringLiteral("material")).isEmpty()) {
      return;
    }
    // The bodies' own while they have no override and each has a material
    // of its own (mitcad#5925), also one without a value the study needs
    // (the note and Check say which); their override when they share one.
    const QVector<QJsonObject> rows = pickedMaterialRows(data, state.items(QStringLiteral("bodies")));
    QStringList overrides;
    bool allOwnSet = !rows.isEmpty();
    for (const QJsonObject& row : rows) {
      if (row.value(QStringLiteral("override")).toBool()) {
        overrides << str(row, "material");
      }
      allOwnSet = allOwnSet && row.value(QStringLiteral("own_set")).toBool();
    }
    overrides.removeDuplicates();
    QString chosen;
    QString logged;
    if (!rows.isEmpty() && overrides.size() == 1 &&
        std::all_of(rows.cbegin(), rows.cend(),
                    [](const QJsonObject& row) { return row.value(QStringLiteral("override")).toBool(); })) {
      chosen = overrides.first();
      logged = chosen;
    } else if (overrides.isEmpty() && allOwnSet) {
      chosen = kOwnMaterial;
      logged = QStringLiteral("own (%1)").arg(ownMaterialNames(rows).join(QStringLiteral(", ")));
    } else {
      // A body with no material of its own: the first with the values the
      // analysis needs, else the first. The design's own materials before
      // the built-in ones: since the built-in materials carry their dataset
      // entry's values (mitcad#5713), the built-in steel, listed first, has
      // the elastic values, and a material the design made for its study
      // would never be the default.
      const QStringList needed = neededMaterialValues(kind);
      chosen = str(materials.first().toObject(), "id");
      bool found = false;
      for (const bool builtIn : {false, true}) {
        for (const QJsonValue& value : std::as_const(materials)) {
          const QJsonObject material = value.toObject();
          if (material.value(QStringLiteral("built_in")).toBool() != builtIn) {
            continue;
          }
          const QJsonObject properties = material.value(QStringLiteral("properties")).toObject();
          if (std::all_of(needed.cbegin(), needed.cend(),
                          [&properties](const QString& key) { return givesMaterialValue(properties, key); })) {
            chosen = str(material, "id");
            found = true;
            break;
          }
        }
        if (found) {
          break;
        }
      }
      logged = chosen;
    }
    state.setChoice(QStringLiteral("material"), chosen);
    qInfo().noquote() << QStringLiteral("Simulation material panel: %1").arg(logged);
  };
  def.init = [prepare](CommandState& state, const CommandContext&) { prepare(state); };
  // A body's material row in the Browser (mitcad#5925): Study Material on
  // that body, its current choice the default.
  def.load = [prepare](const QJsonObject& entry, CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("edited"), entry);
    state.setItems(QStringLiteral("bodies"),
                   Selection{SelectionItem{SelectKind::Body, str(entry, "body"), QString(), QString(),
                                           str(entry, "occurrence")}});
    prepare(state);
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (state.choice(QStringLiteral("material")).isEmpty()) {
      return Built::failure(MainWindow::tr("Choose a material."), QStringLiteral("material"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const QJsonObject current = m_snapshot.simulationStudy(study);
    const QString material = state.choice(QStringLiteral("material"));
    QStringList bodies;
    for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
      bodies << item.owner;
    }
    QJsonArray materials;
    for (const QJsonValue& value : current.value(QStringLiteral("materials")).toArray()) {
      if (!bodies.contains(str(value.toObject(), "body"))) {
        materials.append(value);
      }
    }
    // The bodies' own (mitcad#5925): their overrides removed; any other
    // material is this study's override, the bodies' own left as they are.
    const bool own = material == kOwnMaterial;
    if (!own) {
      for (const QString& body : std::as_const(bodies)) {
        materials.append(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("material"), material}});
      }
    }
    if (materials == current.value(QStringLiteral("materials")).toArray()) {
      // Nothing to change (the bodies' own chosen for bodies without an
      // override): no undo step.
      qInfo().noquote() << QStringLiteral("Simulation material of %1: unchanged for %2")
                               .arg(study, bodies.join(QStringLiteral(", ")));
      return true;
    }
    if (!runModelCommand(cmdOf("edit_simulation_study",
                               {{QStringLiteral("name"), study}, {QStringLiteral("materials"), materials}}))) {
      qInfo().noquote() << QStringLiteral("Simulation material refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Simulation material of %1: %2 for %3")
                             .arg(study, own ? QStringLiteral("the body's own") : material,
                                  bodies.join(QStringLiteral(", ")));
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Supports and loads

CommandDef MainWindow::simulationItemCommand(const QString& type) {
  CommandDef def;
  const bool support = type == QStringLiteral("fixed") || type == QStringLiteral("frictionless") ||
                       type == QStringLiteral("displacement") || type == QStringLiteral("pin");
  def.id = commandOfItem(type);
  def.keywords = {QStringLiteral("simulation"), support ? QStringLiteral("support") : QStringLiteral("load"),
                  QStringLiteral("boundary condition")};
  def.editedKind = support ? QStringLiteral("simulation support") : QStringLiteral("simulation load");
  SelectFilter entities = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex;
  QString stem;
  if (type == QStringLiteral("fixed")) {
    def.name = tr("Fixed");
    def.icon = QStringLiteral("simulate-fixed");
    def.tooltip = tr("Holds faces, edges or vertices of the study's bodies in place");
    stem = QStringLiteral("Fixed");
  } else if (type == QStringLiteral("frictionless")) {
    def.name = tr("Frictionless");
    def.icon = QStringLiteral("simulate-frictionless");
    def.tooltip = tr("Lets faces slide but not lift off or sink in: symmetry planes");
    entities = SelectKind::Face;
    stem = QStringLiteral("Frictionless");
  } else if (type == QStringLiteral("displacement")) {
    def.name = tr("Displacement");
    def.icon = QStringLiteral("simulate-displacement");
    def.tooltip = tr("Moves faces, edges or vertices by the given distances along X, Y or Z");
    stem = QStringLiteral("Displacement");
  } else if (type == QStringLiteral("force")) {
    def.name = tr("Force");
    def.icon = QStringLiteral("simulate-force");
    def.tooltip = tr("A total force spread over faces, edges or vertices");
    stem = QStringLiteral("Force");
  } else if (type == QStringLiteral("pressure")) {
    def.name = tr("Pressure");
    def.icon = QStringLiteral("simulate-pressure");
    def.tooltip = tr("A pressure on faces, normal to them, positive pushing in");
    entities = SelectKind::Face;
    stem = QStringLiteral("Pressure");
  } else if (type == QStringLiteral("pin")) {
    def.name = tr("Pin");
    def.icon = QStringLiteral("simulate-pin");
    def.tooltip = tr("Holds a whole hole or shaft about its axis: it pulls as well as it pushes");
    entities = SelectKind::Face;
    stem = QStringLiteral("Pin");
  } else if (type == QStringLiteral("moment")) {
    def.name = tr("Moment");
    def.icon = QStringLiteral("simulate-moment");
    def.tooltip = tr("A moment about an axis spread over faces");
    entities = SelectKind::Face;
    stem = QStringLiteral("Moment");
  } else if (type == QStringLiteral("remote")) {
    def.name = tr("Remote Load");
    def.icon = QStringLiteral("simulate-remote");
    def.tooltip = tr("A force and a moment at a point, carried onto faces");
    entities = SelectKind::Face;
    stem = QStringLiteral("Remote");
  } else if (type == QStringLiteral("bearing")) {
    def.name = tr("Bearing Load");
    def.icon = QStringLiteral("simulate-bearing");
    def.tooltip = tr("A shaft's force on a cylindrical face, over the half it presses");
    entities = SelectKind::Face;
    stem = QStringLiteral("Bearing");
  } else {
    def.name = tr("Gravity");
    def.icon = QStringLiteral("gravity");
    def.tooltip = tr("The bodies' weight from their densities");
    stem = QStringLiteral("Gravity");
  }
  const bool gravity = type == QStringLiteral("gravity");
  // A value's label with the design's unit of its quantity (mitcad#3283:
  // N, MPa, N·mm, mm/s², or lbf, psi, lbf·in, in/s² in an inch design).
  const auto unitLabel = [this](const QString& text, simulate::QuantityUnit simulate::Units::* quantity) {
    return [this, text, quantity](const CommandState&) {
      return tr("%1 (%2)").arg(text, (simulate::unitsFor(lengthUnit()).*quantity).name);
    };
  };
  // Its start in an inch design, the metric one converted, and its text as
  // Make Default and Repeat keep it (mitcad#7325).
  const auto kept = [this](simulate::QuantityUnit simulate::Units::* quantity) {
    return simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); }, quantity);
  };
  def.inputs.push_back(simulationNameInput(stem));
  if (!gravity) {
    // With an area (mitcad#6151) the faces are those it lies on.
    const bool area = simulate::takesArea(type);
    InputDef where = selectionInput(QStringLiteral("where"), support ? tr("Held") : tr("Loaded"), entities,
                                    area ? 0 : 1, 0)
                         .withTooltip(tr("Faces, edges or vertices of the study's bodies"));
    if (area) {
      where.withPicksWhileEmpty();
    }
    def.inputs.push_back(where);
    if (area) {
      for (const InputDef& input : simulate::areaInputs()) {
        def.inputs.push_back(input);
      }
    }
  }
  if (type == QStringLiteral("displacement")) {
    for (const char* axis : {"x", "y", "z"}) {
      const QString id = QString::fromLatin1(axis);
      const QString held = QStringLiteral("hold_") + id;
      def.inputs.push_back(checkInput(held, tr("Prescribe %1").arg(id.toUpper()), id == QStringLiteral("x"))
                               .withTooltip(tr("Moves the picked places by a set distance along %1; off: free "
                                               "along %1")
                                                .arg(id.toUpper())));
      def.inputs.push_back(valueInput(id, tr("Distance %1").arg(id.toUpper()), ValueKind::Length,
                                      QStringLiteral("0 mm"))
                               .withVisible([held](const CommandState& state) { return state.checked(held); })
                               .withTooltip(tr("How far the picked places move along %1; 0: held there")
                                                .arg(id.toUpper())));
    }
  } else if (type == QStringLiteral("force")) {
    for (const char* axis : {"x", "y", "z"}) {
      const QString id = QString::fromLatin1(axis);
      def.inputs.push_back(valueInput(QStringLiteral("f") + id, tr("Force %1 (N)").arg(id.toUpper()),
                                      ValueKind::Unitless,
                                      id == QStringLiteral("z") ? QStringLiteral("-100") : QStringLiteral("0"))
                               .withLabel(unitLabel(tr("Force %1").arg(id.toUpper()), &simulate::Units::force))
                               .withDefaultInUnit(simulate::startsIn(&simulate::Units::force))
                               .withKept(kept(&simulate::Units::force))
                               .withTooltip(tr("The total force along %1").arg(id.toUpper())));
    }
  } else if (type == QStringLiteral("pressure")) {
    def.inputs += simulate::pressureInputs([this] { return simulate::unitsFor(lengthUnit()); });
  } else if (type == QStringLiteral("pin")) {
    def.inputs.push_back(checkInput(QStringLiteral("radial"), tr("Hold radially"), true)
                             .withTooltip(tr("Keeps the faces from moving toward or away from the axis, all around: the pin also pulls")));
    def.inputs.push_back(checkInput(QStringLiteral("tangential"), tr("Hold around the axis"), true)
                             .withTooltip(tr("Keeps the faces from turning about the axis")));
    def.inputs.push_back(checkInput(QStringLiteral("axial"), tr("Hold along the axis"), false)
                             .withTooltip(tr("Keeps the faces from sliding along the axis")));
  } else if (type == QStringLiteral("moment")) {
    def.inputs.push_back(valueInput(QStringLiteral("moment"), tr("Moment (N·mm)"), ValueKind::Unitless,
                                    QStringLiteral("1000"))
                             .withLabel(unitLabel(tr("Moment"), &simulate::Units::moment))
                             .withDefaultInUnit(simulate::startsIn(&simulate::Units::moment))
                             .withKept(kept(&simulate::Units::moment))
                             .withTooltip(tr("About the axis, by the right-hand rule")));
  } else if (type == QStringLiteral("remote") || type == QStringLiteral("bearing")) {
    const bool remote = type == QStringLiteral("remote");
    if (remote) {
      for (const char* axis : {"x", "y", "z"}) {
        const QString id = QString::fromLatin1(axis);
        def.inputs.push_back(valueInput(QStringLiteral("p") + id, tr("Point %1").arg(id.toUpper()), ValueKind::Length,
                                        QStringLiteral("0 mm"))
                                 .withTooltip(tr("Where the force acts")));
      }
    }
    for (const char* axis : {"x", "y", "z"}) {
      const QString id = QString::fromLatin1(axis);
      def.inputs.push_back(valueInput(QStringLiteral("f") + id, tr("Force %1 (N)").arg(id.toUpper()),
                                      ValueKind::Unitless,
                                      id == QStringLiteral("z") && remote ? QStringLiteral("-100") : QStringLiteral("0"))
                               .withLabel(unitLabel(tr("Force %1").arg(id.toUpper()), &simulate::Units::force))
                               .withDefaultInUnit(simulate::startsIn(&simulate::Units::force))
                               .withKept(kept(&simulate::Units::force))
                               .withTooltip(tr("The total force along %1").arg(id.toUpper())));
    }
    if (remote) {
      for (const char* axis : {"x", "y", "z"}) {
        const QString id = QString::fromLatin1(axis);
        def.inputs.push_back(valueInput(QStringLiteral("m") + id, tr("Moment %1 (N·mm)").arg(id.toUpper()),
                                        ValueKind::Unitless, QStringLiteral("0"))
                                 .withLabel(unitLabel(tr("Moment %1").arg(id.toUpper()), &simulate::Units::moment))
                                 .withKept(kept(&simulate::Units::moment))
                                 .withTooltip(tr("The moment about %1 at the point").arg(id.toUpper())));
      }
    }
  } else if (gravity) {
    def.inputs.push_back(choiceInput(QStringLiteral("direction"), tr("Direction"),
                                     {{QStringLiteral("-z"), QStringLiteral("Down Z")},
                                      {QStringLiteral("-y"), QStringLiteral("Down Y")},
                                      {QStringLiteral("-x"), QStringLiteral("Down X")},
                                      {QStringLiteral("z"), QStringLiteral("Up Z")},
                                      {QStringLiteral("y"), QStringLiteral("Up Y")},
                                      {QStringLiteral("x"), QStringLiteral("Up X")},
                                      {simulate::kOwnDirection, QStringLiteral("Custom")}},
                                     QStringLiteral("-z"))
                             // Only for a load that is along no axis already.
                             .withChoiceOffered([](const CommandState& state, const QString& choice) {
                               const QJsonArray own =
                                   state.object(QStringLiteral("edited")).value(QStringLiteral("acceleration")).toArray();
                               return choice != simulate::kOwnDirection ||
                                      simulate::gravityDirection(own) == simulate::kOwnDirection;
                             })
                             .withTooltip(tr("The way gravity pulls the study's bodies")));
    def.inputs.push_back(valueInput(QStringLiteral("g"), tr("Acceleration (mm/s²)"), ValueKind::Unitless, QString())
                             .withLabel(unitLabel(tr("Acceleration"), &simulate::Units::acceleration))
                             .withKept(kept(&simulate::Units::acceleration))
                             .withAuto([](const CommandState&, const CommandContext&) { return tr("Standard gravity"); })
                             .withTooltip(tr("Empty: the standard gravity, 9.80665\u00a0m/s²")));
  }
  if (takesAxis(type)) {
    def.inputs.push_back(
        selectionInput(QStringLiteral("axis"), tr("Axis"), SelectKind::Face | SelectKind::Axis | SelectKind::Edge, 0, 1)
            .withTooltip(tr("A cylindrical face, an axis or a circular edge, which it then follows; none: the first face's "
                        "axis")));
  }
  // The coordinate system its X, Y and Z are given in (mitcad#5178).
  if (takesFrame(type)) {
    def.inputs.push_back(choiceInput(QStringLiteral("frame"), tr("Coordinate System"), {}, QStringLiteral("design"))
                             .withChoices([this](const CommandState&) { return frameChoices(m_snapshot); })
                             .withTooltip(tr("Whose X, Y and Z axes it is along: the design's, a coordinate "
                                             "system's or a component's")));
  }
  // The load cases a new load joins (mitcad#6149).
  if (!support) {
    def.inputs.push_back(simulationLoadCaseInput());
  }
  def.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  if (type == QStringLiteral("fixed")) {
    // The study that made it available, before a drawing is left for it: the
    // tab that comes back may be another type's.
    def.placeForKey = [this]() -> std::function<bool()> {
      if (m_ribbon == nullptr || !simulationTabKind().isEmpty()) {
        return {};
      }
      return [this, study = simulationStudy()] { return showStudyForKey(study); };
    };
  }
  def.load = [this](const QJsonObject& item, CommandState& state, const CommandContext& context) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const auto shown = [](const QJsonValue& value, const simulate::QuantityUnit& unit) {
      return number(simulate::toShown(value.toDouble(), unit));
    };
    state.setObject(QStringLiteral("edited"), item);
    state.setText(QStringLiteral("name"), str(item, "name"));
    state.setItems(QStringLiteral("where"), itemsOf(item, str(item, "body")));
    const QJsonObject follows = item.value(QStringLiteral("axis_reference")).toObject();
    simulate::loadAxis(item, cmd::itemOf(follows.value(QStringLiteral("reference")), context), state);
    // Its coordinate system (mitcad#5178).
    state.setChoice(QStringLiteral("frame"), frameChoice(item.value(QStringLiteral("frame")).toObject()));
    const QString kind = str(item, "type");
    if (simulate::takesArea(kind)) {
      simulate::loadArea(item, state);
    }
    if (kind == QStringLiteral("displacement")) {
      for (const char* axis : {"x", "y", "z"}) {
        const QString id = QString::fromLatin1(axis);
        const bool held = item.contains(id);
        state.setChecked(QStringLiteral("hold_") + id, held);
        if (held) {
          state.setText(id, number(item.value(id).toDouble()) + QStringLiteral(" mm"));
        }
      }
    } else if (kind == QStringLiteral("force")) {
      const QJsonArray force = item.value(QStringLiteral("force")).toArray();
      const char* axes[] = {"x", "y", "z"};
      for (int k = 0; k < 3; ++k) {
        state.setText(QStringLiteral("f") + QString::fromLatin1(axes[k]), shown(force.at(k), units.force));
      }
    } else if (kind == QStringLiteral("pressure")) {
      simulate::loadPressure(item, state, context, units);
    } else if (kind == QStringLiteral("pin")) {
      for (const char* key : {"radial", "tangential", "axial"}) {
        const QString id = QString::fromLatin1(key);
        state.setChecked(id, item.value(id).toBool(id != QStringLiteral("axial")));
      }
    } else if (kind == QStringLiteral("moment")) {
      state.setText(QStringLiteral("moment"), shown(item.value(QStringLiteral("moment")), units.moment));
    } else if (kind == QStringLiteral("remote") || kind == QStringLiteral("bearing")) {
      const char* axes[] = {"x", "y", "z"};
      const QJsonArray force = item.value(QStringLiteral("force")).toArray();
      const QJsonArray point = item.value(QStringLiteral("point")).toArray();
      const QJsonArray moment = item.value(QStringLiteral("moment")).toArray();
      for (int k = 0; k < 3; ++k) {
        const QString id = QString::fromLatin1(axes[k]);
        state.setText(QStringLiteral("f") + id, shown(force.at(k), units.force));
        if (kind == QStringLiteral("remote")) {
          state.setText(QStringLiteral("p") + id, number(point.at(k).toDouble()) + QStringLiteral(" mm"));
          state.setText(QStringLiteral("m") + id, shown(moment.at(k), units.moment));
        }
      }
    } else if (kind == QStringLiteral("gravity")) {
      const QJsonArray a = item.value(QStringLiteral("acceleration")).toArray();
      state.setChoice(QStringLiteral("direction"), simulate::gravityDirection(a));
      const double size = simulate::gravitySize(a);
      // The standard gravity shows as the empty field.
      state.setText(QStringLiteral("g"), std::abs(size - 9806.65) < 1e-6
                                             ? QString()
                                             : number(simulate::toShown(size, units.acceleration)));
    }
  };
  // The support or load of the panel's inputs, without its name; empty while
  // it has no axis and needs one.
  const auto itemOf = [this, type](const CommandState& state) {
    // The panel's values in the design's units, the model's in N, MPa, N·mm
    // and mm/s².
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const auto model = [&state](const QString& id, const simulate::QuantityUnit& unit) {
      return simulate::toModel(valueOr(state, id, 0.0), unit);
    };
    QJsonObject item = entitiesOf(state.items(QStringLiteral("where")));
    item.insert(QStringLiteral("type"), type);
    if (type == QStringLiteral("displacement")) {
      for (const char* axis : {"x", "y", "z"}) {
        const QString id = QString::fromLatin1(axis);
        if (state.checked(QStringLiteral("hold_") + id)) {
          item.insert(id, valueOr(state, id, 0.0));
        }
      }
      // Axes of its own, given by a command, stay while no coordinate system
      // is chosen instead.
      const QJsonValue axes = state.object(QStringLiteral("edited")).value(QStringLiteral("axes"));
      if (axes.isArray() && !frameValue(state.choice(QStringLiteral("frame"))).isObject()) {
        item.insert(QStringLiteral("axes"), axes);
      }
    } else if (type == QStringLiteral("force")) {
      item.insert(QStringLiteral("force"), QJsonArray{model(QStringLiteral("fx"), units.force),
                                                      model(QStringLiteral("fy"), units.force),
                                                      model(QStringLiteral("fz"), units.force)});
    } else if (type == QStringLiteral("pressure")) {
      simulate::putPressure(state, item, units);
    } else if (type == QStringLiteral("pin")) {
      for (const char* key : {"radial", "tangential", "axial"}) {
        item.insert(QString::fromLatin1(key), state.checked(QString::fromLatin1(key)));
      }
    } else if (type == QStringLiteral("moment")) {
      item.insert(QStringLiteral("moment"), model(QStringLiteral("moment"), units.moment));
    } else if (type == QStringLiteral("remote") || type == QStringLiteral("bearing")) {
      const auto vector = [&state, &model](const char* prefix, const simulate::QuantityUnit* unit) {
        QJsonArray values;
        for (const char* axis : {"x", "y", "z"}) {
          const QString id = QString::fromLatin1(prefix) + QString::fromLatin1(axis);
          // Lengths are evaluated in mm already.
          values.append(unit == nullptr ? valueOr(state, id, 0.0) : model(id, *unit));
        }
        return values;
      };
      item.insert(QStringLiteral("force"), vector("f", &units.force));
      if (type == QStringLiteral("remote")) {
        item.insert(QStringLiteral("point"), vector("p", nullptr));
        item.insert(QStringLiteral("moment"), vector("m", &units.moment));
      }
    } else if (type == QStringLiteral("gravity")) {
      const QString direction = state.choice(QStringLiteral("direction"));
      const double shownG = state.value(QStringLiteral("g"));
      const double size = std::isfinite(shownG) ? simulate::toModel(shownG, units.acceleration) : 9806.65;
      const QJsonArray own =
          state.object(QStringLiteral("edited")).value(QStringLiteral("acceleration")).toArray();
      item.insert(QStringLiteral("acceleration"), simulate::gravityAlong(direction, size, own));
    }
    if (simulate::takesArea(type)) {
      simulate::putArea(state, item);
    }
    if (takesAxis(type)) {
      if (!putSimulationAxis(state, item)) {
        return QJsonObject();
      }
    }
    // Its coordinate system (mitcad#5178): none for the design's axes.
    if (const QJsonValue frame = frameValue(state.choice(QStringLiteral("frame"))); takesFrame(type) && frame.isObject()) {
      item.insert(QStringLiteral("frame"), frame);
    }
    // Pointed by geometry instead of by X, Y and Z (mitcad#6149).
    putLoadDirection(state, type, item);
    return item;
  };
  def.build = [this, type, support, stem, itemOf](const CommandState& state, const CommandContext&) -> Built {
    if (type == QStringLiteral("displacement") && !state.checked(QStringLiteral("hold_x")) &&
        !state.checked(QStringLiteral("hold_y")) && !state.checked(QStringLiteral("hold_z"))) {
      return Built::failure(MainWindow::tr("Prescribe at least one of X, Y and Z."), QStringLiteral("hold_x"));
    }
    if (simulate::takesArea(type)) {
      const Built area = simulate::areaBuilt(type, state);
      if (!area.error.isEmpty()) {
        return area;
      }
    }
    // Drawn before OK (mitcad#6728); without its axis nothing is.
    const QJsonObject item = itemOf(state);
    return Built::of(item.isEmpty() ? QJsonObject() : simulationItemDraft(state, support, stem, item));
  };
  def.acceptPreview = [this](const QJsonObject& draft) { return previewSimulationItem(draft); };
  def.accept = [this, type, support, stem, itemOf](const CommandState& state, const CommandContext&) {
    const QJsonObject item = itemOf(state);
    if (item.isEmpty()) {
      showHint(tr("Pick a cylindrical face, an axis or a circular edge for the axis."));
      qInfo().noquote() << QStringLiteral("Simulation %1 refused: no axis").arg(type);
      return false;
    }
    return acceptSimulationItem(state, simulationItemDraft(state, support, stem, item));
  };
  addLoadDirection(def, type);
  return def;
}

// An item's axis as the measure query gives it ({origin, direction}).
QJsonObject MainWindow::itemAxis(const SelectionItem& item) const {
  const QString text = item.name.isEmpty() ? item.owner : item.owner + QLatin1Char('/') + item.name;
  QJsonObject measured;
  try {
    measured = query({{QStringLiteral("query"), QStringLiteral("measure")}, {QStringLiteral("a"), text}})
                   .toObject()
                   .value(QStringLiteral("a"))
                   .toObject();
  } catch (const std::exception&) {
    return QJsonObject();
  }
  const QJsonObject axis = measured.value(QStringLiteral("axis")).toObject();
  if (axis.contains(QStringLiteral("origin")) && axis.contains(QStringLiteral("direction"))) {
    return {{QStringLiteral("origin"), axis.value(QStringLiteral("origin"))},
            {QStringLiteral("direction"), axis.value(QStringLiteral("direction"))}};
  }
  const QJsonObject circle = measured.value(QStringLiteral("circle")).toObject();
  if (circle.contains(QStringLiteral("center")) && circle.contains(QStringLiteral("axis"))) {
    return {{QStringLiteral("origin"), circle.value(QStringLiteral("center"))},
            {QStringLiteral("direction"), circle.value(QStringLiteral("axis"))}};
  }
  return QJsonObject();
}

// A panel's axis put into its item: the one picked, else the one the edited
// item kept, else its first face's (a cylinder's). With a pick or a face
// goes the geometry too, which the axis then follows (simulate::loadAxis
// reads it back).
bool MainWindow::putSimulationAxis(const CommandState& state, QJsonObject& item) const {
  const auto put = [this, &item](const SelectionItem& from) {
    const QJsonObject axis = itemAxis(from);
    if (axis.isEmpty()) {
      return false;
    }
    item.insert(QStringLiteral("axis"), axis);
    item.insert(QStringLiteral("axis_reference"), simulate::axisReference(from));
    return true;
  };
  const Selection& picked = state.items(QStringLiteral("axis"));
  if (std::any_of(picked.begin(), picked.end(), put)) {
    return true;
  }
  const Selection& where = state.items(QStringLiteral("where"));
  const QJsonObject kept = state.object(QStringLiteral("kept_axis"));
  if (!kept.isEmpty()) {
    if (simulate::keptAxisGivesWay(kept, state.object(QStringLiteral("edited")), item) &&
        std::any_of(where.begin(), where.end(), put)) {
      return true;
    }
    for (const QString& key : kept.keys()) {
      item.insert(key, kept.value(key));
    }
    return true;
  }
  return std::any_of(where.begin(), where.end(), put);
}

// ---------------------------------------------------------------------------
// Mesh settings

CommandDef MainWindow::simulationMeshCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.mesh_settings");
  def.name = tr("Mesh Settings");
  def.icon = QStringLiteral("simulate-mesh");
  def.tooltip = tr("Sets the sizes of the current study's mesh");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("mesh"), QStringLiteral("element"),
                  QStringLiteral("size"), QStringLiteral("refine")};
  def.editedKind = QStringLiteral("simulation mesh");
  def.inputs = {
      valueInput(QStringLiteral("max_size"), tr("Element Size"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("A twentieth of each body"); })
          .withTooltip(tr("The largest element; empty: a twentieth of each body's box diagonal")),
      valueInput(QStringLiteral("curvature"), tr("Elements per 90°"), ValueKind::Unitless, QStringLiteral("4"))
          .withTooltip(tr("Elements along a quarter of a curved face's arc")),
      valueInput(QStringLiteral("growth"), tr("Growth Rate"), ValueKind::Unitless, QStringLiteral("1.3"))
          .withTooltip(tr("The largest size ratio of neighboring elements")),
      // Mesh convergence of a static or thermal stress study (mitcad#3330).
      checkInput(QStringLiteral("converge"), tr("Refine Until Settled"))
          .withTooltip(tr("Solves, refines the mesh and solves again until the watched result settles"))
          .withVisible([this](const CommandState&) {
            return convergingStudy(m_snapshot.simulationStudy(simulationStudy()));
          }),
      choiceInput(QStringLiteral("refinement"), tr("Refine"),
                  {{QStringLiteral("global"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Everywhere"))},
                   {QStringLiteral("local"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Where the error is large"))}},
                  QStringLiteral("global"))
          .withTooltip(tr("Where each new mesh is finer"))
          .withVisible([this](const CommandState& state) {
            return convergingStudy(m_snapshot.simulationStudy(simulationStudy())) &&
                   state.checked(QStringLiteral("converge"));
          }),
      choiceInput(QStringLiteral("watch"), tr("Watch"), {}, QStringLiteral("max_von_mises"))
          .withChoices([this](const CommandState&) {
            Choices watched{{QStringLiteral("max_von_mises"),
                             QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Largest von Mises stress"))},
                            {QStringLiteral("max_displacement"),
                             QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Largest displacement"))}};
            // A probe point is set through the commands; kept when it is.
            if (convergenceProbe(m_snapshot.simulationStudy(simulationStudy())).isArray()) {
              watched.append(qMakePair(QStringLiteral("probe"),
                                       QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Probe point"))));
            }
            return watched;
          })
          .withTooltip(tr("The result whose change decides when the mesh is fine enough"))
          .withVisible([this](const CommandState& state) {
            return convergingStudy(m_snapshot.simulationStudy(simulationStudy())) &&
                   state.checked(QStringLiteral("converge"));
          }),
      valueInput(QStringLiteral("convergence_tolerance"), tr("Settled Within (%)"), ValueKind::Unitless,
                 QStringLiteral("2"))
          .withTooltip(tr("The largest change of the watched result between two solves"))
          .withVisible([this](const CommandState& state) {
            return convergingStudy(m_snapshot.simulationStudy(simulationStudy())) &&
                   state.checked(QStringLiteral("converge"));
          }),
      valueInput(QStringLiteral("max_solves"), tr("Most Solves"), ValueKind::Unitless, QStringLiteral("5"))
          .withTooltip(tr("Solves at most this many meshes, the first one included"))
          .withVisible([this](const CommandState& state) {
            return convergingStudy(m_snapshot.simulationStudy(simulationStudy())) &&
                   state.checked(QStringLiteral("converge"));
          }),
      // Local sizes on faces, edges and vertices (mitcad#3352): the kept
      // ones listed, one more added from the picks.
      noteInput(QStringLiteral("local_kept"),
                [this](const CommandState&) {
                  InputNote note;
                  note.text = localSizesNote(
                      m_snapshot.simulationStudy(simulationStudy()).value(QStringLiteral("mesh")).toObject(),
                      simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr)
          .withVisible([this](const CommandState&) {
            return !m_snapshot.simulationStudy(simulationStudy())
                        .value(QStringLiteral("mesh"))
                        .toObject()
                        .value(QStringLiteral("local"))
                        .toArray()
                        .isEmpty();
          }),
      checkInput(QStringLiteral("clear_local"), tr("Clear Local Sizes"))
          .withTooltip(tr("Takes the local sizes kept off the mesh"))
          .withVisible([this](const CommandState&) {
            return !m_snapshot.simulationStudy(simulationStudy())
                        .value(QStringLiteral("mesh"))
                        .toObject()
                        .value(QStringLiteral("local"))
                        .toArray()
                        .isEmpty();
          }),
      selectionInput(QStringLiteral("local_where"), tr("Local Size On"),
                     SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::Body, 0, 0)
          .withTooltip(tr("Faces, edges or vertices with a smaller element size, or bodies meshed with a size of their own")),
      valueInput(QStringLiteral("local_size"), tr("Local Size"), ValueKind::Length, QString())
          .withTooltip(tr("The largest element on the picked faces, edges or vertices, or the picked bodies' element size"))
          .withVisible([](const CommandState& state) { return !state.items(QStringLiteral("local_where")).isEmpty(); }),
      // The elements these sizes give, and whether a solve fits in memory
      // (mitcad#6149).
      simulationMeshEstimateInput(),
  };
  def.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  def.init = [this](CommandState& state, const CommandContext&) {
    dropSimulationMeshEstimate(); // of the design as it was
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    const QJsonObject convergence = study.value(QStringLiteral("convergence")).toObject();
    state.setChecked(QStringLiteral("converge"), study.contains(QStringLiteral("convergence")));
    if (!convergence.isEmpty()) {
      state.setChoice(QStringLiteral("refinement"),
                      convergence.value(QStringLiteral("refinement")).toString(QStringLiteral("global")));
      state.setChoice(QStringLiteral("watch"),
                      convergence.value(QStringLiteral("watch")).toString(QStringLiteral("max_von_mises")));
      state.setText(QStringLiteral("convergence_tolerance"),
                    number(100.0 * convergence.value(QStringLiteral("tolerance")).toDouble(0.02)));
      state.setText(QStringLiteral("max_solves"), number(convergence.value(QStringLiteral("max_solves")).toDouble(5)));
    }
    const QJsonObject mesh = study.value(QStringLiteral("mesh")).toObject();
    if (mesh.contains(QStringLiteral("max_size"))) {
      state.setText(QStringLiteral("max_size"), number(mesh.value(QStringLiteral("max_size")).toDouble()) + QStringLiteral(" mm"));
    }
    if (mesh.contains(QStringLiteral("curvature"))) {
      state.setText(QStringLiteral("curvature"), number(mesh.value(QStringLiteral("curvature")).toDouble()));
    }
    if (mesh.contains(QStringLiteral("growth"))) {
      state.setText(QStringLiteral("growth"), number(mesh.value(QStringLiteral("growth")).toDouble()));
    }
  };
  // The study's mesh settings as the inputs give them.
  const auto typedMesh = [this](const CommandState& state) {
    const QJsonObject kept = m_snapshot.simulationStudy(simulationStudy()).value(QStringLiteral("mesh")).toObject();
    QJsonObject mesh{{QStringLiteral("curvature"), valueOr(state, QStringLiteral("curvature"), 4.0)},
                     {QStringLiteral("growth"), valueOr(state, QStringLiteral("growth"), 1.3)}};
    if (!state.text(QStringLiteral("max_size")).trimmed().isEmpty() && std::isfinite(state.value(QStringLiteral("max_size")))) {
      mesh.insert(QStringLiteral("max_size"), state.value(QStringLiteral("max_size")));
    }
    // The smallest size set through the commands is kept; the local sizes
    // too unless cleared, and one more from the picks (mitcad#3352).
    if (kept.contains(QStringLiteral("min_size"))) {
      mesh.insert(QStringLiteral("min_size"), kept.value(QStringLiteral("min_size")));
    }
    QJsonArray local =
        state.checked(QStringLiteral("clear_local")) ? QJsonArray() : kept.value(QStringLiteral("local")).toArray();
    const Selection picked = state.items(QStringLiteral("local_where"));
    if (!picked.isEmpty()) {
      QJsonObject size = entitiesOf(picked);
      size.insert(QStringLiteral("size"), state.value(QStringLiteral("local_size")));
      local.append(size);
    }
    if (!local.isEmpty()) {
      mesh.insert(QStringLiteral("local"), local);
    }
    return mesh;
  };
  def.build = [this, typedMesh](const CommandState& state, const CommandContext&) -> Built {
    // A local size needs its size (mitcad#3352).
    if (!state.items(QStringLiteral("local_where")).isEmpty() &&
        !(std::isfinite(state.value(QStringLiteral("local_size"))) && state.value(QStringLiteral("local_size")) > 0.0)) {
      return Built::failure(MainWindow::tr("Type the local element size for the picked faces, edges, vertices or bodies."),
                            QStringLiteral("local_size"));
    }
    askSimulationMeshEstimate(simulationStudy(), typedMesh(state));
    return Built::of(QJsonObject());
  };
  def.accept = [this, typedMesh](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const QJsonObject mesh = typedMesh(state);
    QJsonObject edit{{QStringLiteral("name"), study}, {QStringLiteral("mesh"), mesh}};
    if (convergingStudy(m_snapshot.simulationStudy(simulationStudy()))) {
      edit.insert(QStringLiteral("convergence"), convergenceOf(state, m_snapshot.simulationStudy(study)));
    }
    if (!runModelCommand(cmdOf("edit_simulation_study", edit))) {
      qInfo().noquote() << QStringLiteral("Simulation mesh settings refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Simulation mesh settings of %1: %2")
                             .arg(study, QString::fromUtf8(compactJson(mesh)));
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Results

namespace {

// The case the Results panel shows (its build's choice): a nonlinear
// study's kept step nearest the Load (%) slider's share (the last one
// while the share is not a number, mitcad#3279), else the Load Case
// choice; empty: the results' only case.
QString shownSimulationCase(const CommandState& state) {
  const QJsonArray steps = state.object(QStringLiteral("results"))
                               .value(QStringLiteral("nonlinear"))
                               .toObject()
                               .value(QStringLiteral("steps"))
                               .toArray();
  if (steps.isEmpty()) {
    return state.choice(QStringLiteral("load_case"));
  }
  const double share = state.value(QStringLiteral("load")) / 100.0;
  QString nearest = str(steps.last().toObject(), "name");
  if (std::isfinite(share)) {
    double best = std::numeric_limits<double>::infinity();
    for (const QJsonValue& value : steps) {
      const double distance = std::abs(value.toObject().value(QStringLiteral("factor")).toDouble() - share);
      if (distance < best) {
        best = distance;
        nearest = str(value.toObject(), "name");
      }
    }
  }
  return nearest;
}

// The share of the full load the Load (%) slider reaches: all of it, or as
// far as a study that is being solved has kept its steps (mitcad#6969).
double loadToShow(const CommandState& state) {
  return state.object(QStringLiteral("results"))
      .value(QStringLiteral("so_far"))
      .toObject()
      .value(QStringLiteral("load"))
      .toDouble(1.0);
}

// A printed part's lines of the Results panel (mitcad#5986): the lowest
// material and layer adhesion safety factors of the results' `printed`
// part, its mass as printed, and the filament and the time of the print's
// estimate (`simulation_print`'s `estimate`, empty while a print value is
// missing). None for a study of another type.
QStringList printedResultsLines(const QJsonObject& printed, const QJsonObject& estimate) {
  QStringList lines;
  if (printed.isEmpty()) {
    return lines;
  }
  const auto lowest = [&printed](const char* key) {
    const QJsonValue value = printed.value(QLatin1String(key)).toObject().value(QStringLiteral("value"));
    return value.isDouble() ? QLocale().toString(value.toDouble(), 'f', 2) : QStringLiteral("–");
  };
  lines << MainWindow::tr("Lowest safety factors: material %1, layer adhesion %2")
               .arg(lowest("min_material_safety"), lowest("min_layer_safety"));
  const QJsonValue mass = printed.value(QStringLiteral("mass"));
  if (mass.isDouble()) {
    //: %1 the mass with its unit ("12.3 g").
    lines << MainWindow::tr("Mass as printed: %1")
                 .arg(simulate::withUnit(QLocale().toString(mass.toDouble(), 'f', 1), QStringLiteral("g")));
  }
  const QJsonValue length = estimate.value(QStringLiteral("filament_length"));
  const QJsonValue filamentMass = estimate.value(QStringLiteral("mass"));
  if (length.isDouble() && filamentMass.isDouble()) {
    //: %1 the filament's length with its unit ("4.12 m"), %2 its mass with its unit ("12.3 g").
    lines << MainWindow::tr("Filament: %1, %2 (the print's estimate)")
                 .arg(simulate::withUnit(QLocale().toString(length.toDouble(), 'f', 2), QStringLiteral("m")),
                      simulate::withUnit(QLocale().toString(filamentMass.toDouble(), 'f', 1), QStringLiteral("g")));
    // The extrusion's time (s), whole minutes upward; null while the print
    // settings give no speed it needs.
    const QJsonValue time = estimate.value(QStringLiteral("print_time"));
    if (time.isDouble()) {
      const int minutes = static_cast<int>(std::ceil(time.toDouble() / 60.0));
      lines << MainWindow::tr("Print time: at least %1, the extrusion only")
                   .arg(simulate::keptTogether(
                       minutes < 60 ? MainWindow::tr("%1 min").arg(minutes)
                                    : MainWindow::tr("%1 h %2 min").arg(minutes / 60).arg(minutes % 60)));
    } else {
      lines << MainWindow::tr("Print time: the print settings give no speeds");
    }
  }
  // What the numbers assume (a short load, a mesh as fine as the walls).
  for (const QJsonValue& note : printed.value(QStringLiteral("notes")).toArray()) {
    lines << modelMessage(note.toString());
  }
  return lines;
}

// The search for the lightest shape or print in results (mitcad#6645), with
// its share of the design space or its mean infill, 0 to 1; an empty object
// for results without one.
std::pair<QJsonObject, double> lightestResult(const QJsonObject& results) {
  const QJsonObject topology = results.value(QStringLiteral("topology")).toObject();
  const QJsonObject shape = topology.value(QStringLiteral("lightest")).toObject();
  if (!shape.isEmpty()) {
    return {shape, topology.value(QStringLiteral("volume_fraction")).toDouble()};
  }
  const QJsonObject optimised =
      results.value(QStringLiteral("printed")).toObject().value(QStringLiteral("optimised")).toObject();
  return {optimised.value(QStringLiteral("lightest")).toObject(),
          optimised.value(QStringLiteral("mean_density")).toDouble() / 100.0};
}

QString sayModelMessage(const QString& text) { return modelMessage(text); }

// The section plane's normal along a global axis (x, y or z), flipped.
QJsonArray sectionNormal(const QString& axis, bool flipped) {
  const double sign = flipped ? -1.0 : 1.0;
  if (axis == QStringLiteral("y")) {
    return QJsonArray{0.0, sign, 0.0};
  }
  if (axis == QStringLiteral("z")) {
    return QJsonArray{0.0, 0.0, sign};
  }
  return QJsonArray{sign, 0.0, 0.0};
}

} // namespace

CommandDef MainWindow::simulationResultsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.results");
  def.name = tr("Results");
  def.icon = QStringLiteral("simulate-results");
  def.tooltip = tr("Shows the current study's results in color on its bodies");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("results"), QStringLiteral("stress"),
                  QStringLiteral("von mises"), QStringLiteral("displacement"), QStringLiteral("contour")};
  // Load cases and a heat conduction's results (mitcad#3277): what the
  // study's results have.
  const auto hasCases = [](const CommandState& state) {
    return !state.object(QStringLiteral("results")).value(QStringLiteral("cases")).toArray().isEmpty();
  };
  const auto hasThermal = [](const CommandState& state) {
    return state.object(QStringLiteral("results")).value(QStringLiteral("thermal")).isObject();
  };
  // A printed part's infill that changes by place (mitcad#6068).
  const auto zonedInfill = [](const CommandState& state) {
    return state.object(QStringLiteral("results"))
        .value(QStringLiteral("printed"))
        .toObject()
        .value(QStringLiteral("zoned"))
        .toBool();
  };
  // A nonlinear study's load steps (mitcad#3279).
  const auto hasSteps = [](const CommandState& state) {
    return state.object(QStringLiteral("results")).value(QStringLiteral("nonlinear")).isObject();
  };
  // A thermal study over time (mitcad#6152): its times and what is of one.
  const auto overTime = [](const CommandState& state) {
    return state.object(QStringLiteral("results"))
        .value(QStringLiteral("thermal"))
        .toObject()
        .value(QStringLiteral("over_time"))
        .toObject();
  };
  const auto timeUnit = [overTime](const CommandState& state) {
    return simulate::timeUnitFor(overTime(state).value(QStringLiteral("end")).toDouble());
  };
  // A stress or a strain of solid elements, which the solve keeps for each of
  // them (mitcad#8205).
  const auto byElement = [hasCases](const CommandState& state) {
    const QJsonObject mesh = state.object(QStringLiteral("results")).value(QStringLiteral("mesh")).toObject();
    return hasCases(state) && mesh.value(QStringLiteral("elements")).toInt(1) > 0 &&
           simulate::hasElementValues(state.choice(QStringLiteral("quantity")));
  };
  const auto reaching = [](const CommandState& state) {
    return state.choice(QStringLiteral("quantity")) == simulate::kTimeToReach;
  };
  // The legend's fixed range is in the shown quantity's unit: a made default
  // one is the same in every design, also once another quantity is shown
  // (mitcad#7325). `before`: the quantity it is of.
  const KeptText keptRange = simulate::keptIn([this](const CommandState& state) {
    return simulate::legendUnit(state.choice(QStringLiteral("quantity")), simulate::unitsFor(lengthUnit()));
  });
  const auto rangeFollows = [this](CommandState& state, const QString& before) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const QString now = state.choice(QStringLiteral("quantity"));
    simulate::followRange(state, QStringLiteral("simulate.results"), simulate::legendUnit(before, units),
                          simulate::legendUnit(now, units));
    state.setText(kRangeOf, now);
  };
  def.inputs = {
      choiceInput(QStringLiteral("load_case"), tr("Load Case"), {}, QString())
          .withChoices([](const CommandState& state) {
            // A modal or buckling study's cases are its modes, labeled with
            // their frequencies or load multipliers (mitcad#3276); a
            // nonlinear study's are its load steps, labeled with their
            // share of the load (mitcad#3279).
            const QJsonObject results = state.object(QStringLiteral("results"));
            const QJsonArray modes = results.value(QStringLiteral("modes")).toArray();
            const QJsonArray steps =
                results.value(QStringLiteral("nonlinear")).toObject().value(QStringLiteral("steps")).toArray();
            Choices cases;
            for (const QJsonValue& value : results.value(QStringLiteral("cases")).toArray()) {
              const QString name = str(value.toObject(), "name");
              QString label = name;
              for (const QJsonValue& mode : modes) {
                if (str(mode.toObject(), "name") == name) {
                  label = simulate::modeLabel(mode.toObject());
                }
              }
              for (const QJsonValue& step : steps) {
                if (str(step.toObject(), "name") == name) {
                  label = simulate::stepLabel(step.toObject());
                }
              }
              cases.append(qMakePair(name, label));
            }
            return cases;
          })
          .withLabel([hasSteps](const CommandState& state) {
            if (hasSteps(state)) {
              return MainWindow::tr("Load Step");
            }
            return state.object(QStringLiteral("results")).contains(QStringLiteral("modes")) ? MainWindow::tr("Mode")
                                                                                            : MainWindow::tr("Load Case");
          })
          .withVisible([hasCases, hasThermal, hasSteps](const CommandState& state) {
            return (hasCases(state) || !hasThermal(state)) && !hasSteps(state);
          })
          .withTooltip(tr("Which of the study's load cases or modes is shown; Load case 1 has all its loads if none is set up")),
      // A nonlinear study's steps by a slider over the share of the load:
      // the kept step nearest it is shown (mitcad#3279).
      // While the study is being solved it reaches the last step kept
      // (mitcad#6969).
      valueInput(QStringLiteral("load"), tr("Load (%)"), ValueKind::Unitless, QStringLiteral("100"))
          .withSliderTo([](const CommandState& state) { return 100.0 * loadToShow(state); }, 100)
          .withVisible(hasSteps)
          .withTooltip(tr("The share of the full load: the load step nearest it is shown")),
      noteInput(QStringLiteral("so_far"),
                [](const CommandState& state) {
                  InputNote note;
                  //: %1 a share with its percent sign ("30 %").
                  note.text = MainWindow::tr("Still solving: the load steps kept so far, up to %1 of the full load.")
                                  .arg(simulate::percentText(loadToShow(state)));
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return state.object(QStringLiteral("results")).value(QStringLiteral("so_far")).isObject();
          }),
      // A time of a study over time by a slider up to the last one solved,
      // or typed (mitcad#6152).
      valueInput(QStringLiteral("time"), tr("Time (min)"), ValueKind::Unitless, QStringLiteral("0"))
          .withSliderTo([overTime, timeUnit](const CommandState& state) {
            return simulate::toShown(simulate::lastTime(overTime(state)), timeUnit(state));
          })
          .withLabel([timeUnit](const CommandState& state) {
            return MainWindow::tr("Time (%1)").arg(timeUnit(state).name);
          })
          .withVisible([overTime, reaching](const CommandState& state) {
            return !overTime(state).isEmpty() && !reaching(state);
          })
          .withTooltip(tr("The time whose results are shown")),
      choiceInput(QStringLiteral("quantity"), tr("Result"), {}, QStringLiteral("von_mises"))
          .withChoices([hasCases, hasThermal, zonedInfill, overTime](const CommandState& state) {
            const bool thermal = hasThermal(state);
            const bool plastic = state.object(QStringLiteral("results"))
                                     .value(QStringLiteral("nonlinear"))
                                     .toObject()
                                     .value(QStringLiteral("plastic"))
                                     .toBool();
            // A case's contacts' results (mitcad#3278).
            const QJsonArray cases = state.object(QStringLiteral("results")).value(QStringLiteral("cases")).toArray();
            const bool contacts = !cases.isEmpty() && cases.first().toObject().contains(QStringLiteral("contacts"));
            // Members' diagrams (mitcad#4809).
            const bool members =
                !state.object(QStringLiteral("results")).value(QStringLiteral("members")).toArray().isEmpty();
            const bool modes = state.object(QStringLiteral("results")).contains(QStringLiteral("modes"));
            // A printed part's safety factors (mitcad#5986).
            const bool printed = state.object(QStringLiteral("results")).value(QStringLiteral("printed")).isObject();
            Choices quantities = resultQuantities(hasCases(state) || !thermal, thermal, plastic, contacts, members,
                                                  modes, printed, zonedInfill(state),
                                                  !simulate::firstRubberQuantity(
                                                       state.object(QStringLiteral("results")))
                                                       .isEmpty());
            if (!overTime(state).isEmpty()) {
              quantities.append(qMakePair(simulate::kTimeToReach, QString::fromLatin1(kTimeToReachName)));
            }
            return quantities;
          })
          .withOnChange([rangeFollows](CommandState& state, const CommandContext&) {
            rangeFollows(state, state.text(kRangeOf));
          })
          .withTooltip(tr("The quantity the bodies are colored by")),
      // From the same solve (mitcad#8205).
      choiceInput(QStringLiteral("averaging"), tr("Averaging"),
                  {{QStringLiteral("averaged"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Averaged"))},
                   {QStringLiteral("unaveraged"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Unaveraged"))}},
                  QStringLiteral("averaged"))
          .withTooltip(tr("One value where elements meet, or each element's own, which may jump"))
          .withVisible(byElement),
      // The temperature of Time to reach a temperature (mitcad#6152).
      valueInput(QStringLiteral("reach"), tr("Reaches (°C)"), ValueKind::Unitless, QStringLiteral("60"))
          .withLabel([this](const CommandState&) {
            return tr("Reaches (%1)").arg(simulate::unitsFor(lengthUnit()).temperature.name);
          })
          .withDefaultInUnit(simulate::startsIn(&simulate::Units::temperature))
          .withKept(simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); },
                                     &simulate::Units::temperature))
          .withVisible(reaching)
          .withTooltip(tr("The temperature each place is to reach, warming up or cooling down")),
      choiceInput(QStringLiteral("deformation"), tr("Deformation"),
                  {{QStringLiteral("auto"), QStringLiteral("Exaggerated")},
                   {QStringLiteral("actual"), QStringLiteral("Actual")},
                   {QStringLiteral("times"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Times N"))},
                   {QStringLiteral("none"), QStringLiteral("Undeformed")}},
                  QStringLiteral("auto"))
          .withVisible([](const CommandState& state) {
            const QString quantity = state.choice(QStringLiteral("quantity"));
            return !isThermalQuantity(quantity) && !isMemberQuantity(quantity);
          })
          .withTooltip(tr("How the deformed shape is drawn: scaled up to be seen, as computed, N times, or not")),
      // The deformation N times the actual one (mitcad#5178).
      valueInput(QStringLiteral("times"), tr("Times"), ValueKind::Unitless, QStringLiteral("10"))
          .withTooltip(tr("How many times the actual displacements the shape is moved"))
          .withVisible([](const CommandState& state) {
            const QString quantity = state.choice(QStringLiteral("quantity"));
            return state.choice(QStringLiteral("deformation")) == QStringLiteral("times") &&
                   !isThermalQuantity(quantity) && !isMemberQuantity(quantity);
          }),
      checkInput(QStringLiteral("outline"), tr("Undeformed Outline"))
          .withTooltip(tr("Draws the bodies' edges where they are before the deformation"))
          .withVisible([](const CommandState& state) {
            return !isMemberQuantity(state.choice(QStringLiteral("quantity"))) &&
                   state.choice(QStringLiteral("deformation")) != QStringLiteral("none");
          }),
      // The legend's range and bands (mitcad#5178).
      choiceInput(QStringLiteral("range"), tr("Range"),
                  {{QStringLiteral("auto"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Automatic"))},
                   {QStringLiteral("fixed"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Fixed"))}},
                  QStringLiteral("auto"))
          .withTooltip(tr("The values the colors span: the results' lowest to highest, or fixed"))
          .withVisible([](const CommandState& state) { return !isMemberQuantity(state.choice(QStringLiteral("quantity"))); }),
      valueInput(QStringLiteral("range_min"), tr("Lowest"), ValueKind::Unitless, QStringLiteral("0"))
          .withKept(keptRange)
          .withTooltip(tr("The value of the scale's first color, in the legend's unit"))
          .withVisible([](const CommandState& state) { return state.choice(QStringLiteral("range")) == QStringLiteral("fixed"); }),
      valueInput(QStringLiteral("range_max"), tr("Highest"), ValueKind::Unitless, QStringLiteral("100"))
          .withKept(keptRange)
          .withTooltip(tr("The value of the scale's last color, in the legend's unit"))
          .withVisible([](const CommandState& state) { return state.choice(QStringLiteral("range")) == QStringLiteral("fixed"); }),
      valueInput(QStringLiteral("bands"), tr("Bands"), ValueKind::Unitless, QStringLiteral("0"))
          .withStepMinimum(0.0)
          .withTooltip(tr("Flat color bands; 0 for smooth colors"))
          .withVisible([](const CommandState& state) { return !isMemberQuantity(state.choice(QStringLiteral("quantity"))); }),
      simulationColorScaleInput(),
      simulationBarOrientationInput() // mitcad#7830
          .withTooltip(tr("How the color bar stands; Vertical has more values and can be dragged in the view")),
      // Iso-surfaces of the shown quantity (mitcad#5178).
      textInput(QStringLiteral("iso"), tr("Iso-Surfaces"))
          .withTooltip(tr("Values, separated by semicolons, where surfaces inside the bodies are drawn"))
          .withVisible([](const CommandState& state) {
            const QString quantity = state.choice(QStringLiteral("quantity"));
            return !isMemberQuantity(quantity) && !quantity.startsWith(QStringLiteral("contact_"));
          }),
      // Another load case or study beside this one (mitcad#5178).
      choiceInput(QStringLiteral("beside"), tr("Beside"), {}, QStringLiteral("none"))
          .withChoices([this](const CommandState& state) {
            Choices choices = {{QStringLiteral("none"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Nothing"))}};
            const QString shown = shownSimulationCase(state);
            for (const QJsonValue& value :
                 state.object(QStringLiteral("results")).value(QStringLiteral("cases")).toArray()) {
              const QString name = str(value.toObject(), "name");
              if (!name.isEmpty() && name != shown) {
                choices.append(qMakePair(QStringLiteral("case:") + name, name));
              }
            }
            for (const QJsonValue& value : std::as_const(m_snapshot.simulationStudies)) {
              const QString name = str(value.toObject(), "name");
              if (name != simulationStudy()) {
                choices.append(qMakePair(QStringLiteral("study:") + name, name));
              }
            }
            return choices;
          })
          .withTooltip(tr("Another load case or study shown beside this one, on the same colors"))
          .withVisible([](const CommandState& state) {
            return !isMemberQuantity(state.choice(QStringLiteral("quantity"))) &&
                   !state.checked(QStringLiteral("section"));
          }),
      // A mode shape moving back and forth (mitcad#3276); a static
      // deformed shape from rest to its places and back (mitcad#3352).
      checkInput(QStringLiteral("animate"), tr("Animate"))
          .withTooltip(tr("Moves the shape between its rest and its deformed places"))
          .withVisible([hasCases, hasSteps](const CommandState& state) {
            const QString quantity = state.choice(QStringLiteral("quantity"));
            return state.object(QStringLiteral("results")).contains(QStringLiteral("modes")) ||
                   (hasCases(state) && !hasSteps(state) && !isThermalQuantity(quantity) &&
                    !isMemberQuantity(quantity) && state.choice(QStringLiteral("deformation")) != QStringLiteral("none"));
          }),
      // The lowest and highest values marked in the view (mitcad#3352).
      checkInput(QStringLiteral("markers"), tr("Min and Max"), true)
          .withTooltip(tr("Marks the places of the lowest and highest values with their values")),
      // What is drawn over the colors (mitcad#6728).
      checkInput(QStringLiteral("glyphs"), tr("Supports and Loads"))
          .withTooltip(tr("Draws the study's supports and loads over the results, on the deformed shape")),
      checkInput(QStringLiteral("mesh_edges"), tr("Mesh Edges"))
          .withTooltip(tr("Draws the edges of the mesh's elements over the results"))
          .withVisible([](const CommandState& state) {
            // A member's diagram has no solid elements.
            return !isMemberQuantity(state.choice(QStringLiteral("quantity")));
          }),
      checkInput(QStringLiteral("grid"), tr("Grid"))
          .withTooltip(tr("Draws evenly spaced lines on the bodies that deform with them"))
          .withOnChange([this](CommandState& state, const CommandContext&) {
            // A size that suits the bodies shown, once.
            if (!state.checked(QStringLiteral("grid")) ||
                !state.text(QStringLiteral("grid_size")).trimmed().isEmpty()) {
              return;
            }
            const simulate::QuantityUnit unit = simulate::unitsFor(lengthUnit()).length;
            const double size = simulate::gridSizeFor(m_simulationShown, unit.size);
            if (size > 0.0) {
              state.setText(QStringLiteral("grid_size"),
                            QStringLiteral("%1 %2").arg(QString::number(size, 'g', 6), unit.name));
              state.setValue(QStringLiteral("grid_size"), std::numeric_limits<double>::quiet_NaN());
            }
          }),
      valueInput(QStringLiteral("grid_size"), tr("Grid Size"), ValueKind::Length, QString())
          .withTooltip(tr("How far apart the grid's lines are on the undeformed bodies"))
          .withVisible([](const CommandState& state) { return state.checked(QStringLiteral("grid")); }),
      // A nonlinear study's load steps one after another (mitcad#3279).
      checkInput(QStringLiteral("animate_steps"), tr("Animate Steps"))
          .withTooltip(tr("Shows the load steps one after another"))
          .withVisible(hasSteps),
      // The temperatures from the start to the last time (mitcad#6152).
      checkInput(QStringLiteral("animate_times"), tr("Animate over Time"))
          .withTooltip(tr("Shows the temperatures from the start to the end on one range of colors"))
          .withVisible([overTime](const CommandState& state) {
            return !overTime(state).isEmpty() &&
                   state.choice(QStringLiteral("quantity")) == QStringLiteral("temperature");
          }),
      // Probes picked on the bodies (mitcad#3881): each click adds one,
      // labeled with the shown value; OK keeps them with the study.
      selectionInput(QStringLiteral("probe"), tr("Probes"), SelectKind::Face, 0, 1)
          .withTooltip(tr("Click the bodies where a value is to be read: each click adds a probe"))
          .withActiveWhenShown()
          .withOnPick([this](const SelectionItem& item, CommandState& state, const CommandContext&) {
            const QJsonArray at = simulationProbeAt(item);
            if (at.isEmpty()) {
              return;
            }
            QJsonObject probes = state.object(QStringLiteral("probes"));
            const QString name = simulate::nextProbeName(probes);
            QJsonArray picked = probes.value(QStringLiteral("picked")).toArray();
            picked.append(QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("at"), at}});
            probes.insert(QStringLiteral("picked"), picked);
            state.setObject(QStringLiteral("probes"), probes);
            qInfo().noquote() << QStringLiteral("Simulation probe picked: %1 at %2")
                                     .arg(name, QString::fromUtf8(QJsonDocument(at).toJson(QJsonDocument::Compact)));
          })
          .withItemsText([](const Selection&, const CommandState& state, const CommandContext&) {
            return MainWindow::tr("%n probe(s)", nullptr, static_cast<int>(simulate::shownProbes(state).size()));
          }),
      checkInput(QStringLiteral("clear_probes"), tr("Clear Probes"))
          .withTooltip(tr("Takes the probes the study keeps off it"))
          .withVisible([](const CommandState& state) {
            return !state.object(QStringLiteral("probes")).value(QStringLiteral("kept")).toArray().isEmpty();
          }),
      noteInput(QStringLiteral("probe_values"),
                [this](const CommandState&) {
                  InputNote note;
                  QStringList lines;
                  for (const simulate::ResultsProbe& probe : m_simulationShown.probes) {
                    lines << m_simulationShown.probeLabel(probe);
                  }
                  note.text = lines.join(QLatin1Char('\n'));
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) { return !simulate::shownProbes(state).isEmpty(); }),
      // A chart of the shown result along edges or sketch curves, as External
      // Flow Results has it (mitcad#8145); the study's picture asks for it.
      simulate::pathInput()
          .withEnabled([](const CommandState& state) { return hasPathValues(state.choice(QStringLiteral("quantity"))); })
          .withTooltipFor([tooltip = simulate::pathInput().tooltip](const CommandState& state) {
            const QString quantity = state.choice(QStringLiteral("quantity"));
            if (simulate::isContactQuantity(quantity)) {
              return MainWindow::tr("Contact results are only on the faces between bodies: "
                                    "choose another Result for a path's chart");
            }
            return isMemberQuantity(quantity)
                       ? MainWindow::tr("A member's diagram already shows the values along it: "
                                        "choose another Result for a path's chart")
                       : tooltip;
          }),
      noteInput(QStringLiteral("path_curve"),
                [this](const CommandState&) {
                  return simulate::curveNote(simulationPathChart(m_simulationPath), m_simulationPath);
                },
                nullptr)
          .withHeading(tr("Along the path"))
          .withVisible([](const CommandState& state) {
            return !state.items(QStringLiteral("path")).isEmpty() &&
                   hasPathValues(state.choice(QStringLiteral("quantity")));
          }),
      // A section plane through the results (mitcad#3881): across a
      // global axis at a share of the bodies, the side the normal points
      // to taken away.
      checkInput(QStringLiteral("section"), tr("Section"))
          .withTooltip(tr("Cuts the results with a plane to show their inside"))
          .withVisible([](const CommandState& state) {
            // A member's diagram has no section (mitcad#4809).
            return !isMemberQuantity(state.choice(QStringLiteral("quantity")));
          }),
      choiceInput(QStringLiteral("section_axis"), tr("Across"),
                  {{QStringLiteral("x"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "X"))},
                   {QStringLiteral("y"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Y"))},
                   {QStringLiteral("z"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Z"))}},
                  QStringLiteral("x"))
          .withTooltip(tr("The axis the section plane stands square to"))
          .withVisible([](const CommandState& state) {
            return state.checked(QStringLiteral("section")) && !isMemberQuantity(state.choice(QStringLiteral("quantity")));
          }),
      valueInput(QStringLiteral("section_at"), tr("Position (%)"), ValueKind::Unitless, QStringLiteral("50"))
          .withSlider(0.0, 100.0, 0)
          .withTooltip(tr("Where the plane lies across the bodies along the axis"))
          .withVisible([](const CommandState& state) {
            return state.checked(QStringLiteral("section")) && !isMemberQuantity(state.choice(QStringLiteral("quantity")));
          }),
      flipInput(QStringLiteral("section_flip"), tr("Flip Side"))
          .withTooltip(tr("Takes away the other side of the plane"))
          .withVisible([](const CommandState& state) {
            return state.checked(QStringLiteral("section")) && !isMemberQuantity(state.choice(QStringLiteral("quantity")));
          }),
      noteInput(QStringLiteral("legend"),
                [this](const CommandState&) {
                  InputNote note;
                  if (m_simulationShown.empty()) {
                    note.text = tr("No results shown.");
                    return note;
                  }
                  note.text = simulate::resultsRangeNote(m_simulationShown, m_simulationCurrent);
                  return note;
                },
                nullptr),
      // The lightest shape or print (mitcad#6645): how the search ended, its
      // numbers beside the wanted ones and, on a row of its own that paints
      // the place while the pointer is over it, a thin member that can buckle.
      noteInput(QStringLiteral("lightest"),
                [this](const CommandState& state) {
                  const auto [lightest, share] = lightestResult(state.object(QStringLiteral("results")));
                  InputNote note;
                  note.text = simulate::lightestLines(lightest, share, simulate::unitsFor(lengthUnit()))
                                  .join(QLatin1Char('\n'));
                  note.notice = simulate::lightestSentences(lightest, false, sayModelMessage).join(QLatin1Char('\n'));
                  note.noticeLevel = lightest.value(QStringLiteral("holds")).toBool() ? NoticeLevel::Information
                                                                                     : NoticeLevel::Warning;
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return !lightestResult(state.object(QStringLiteral("results"))).first.isEmpty();
          }),
      noteInput(QStringLiteral("lightest_buckling"),
                [](const CommandState& state) {
                  const QJsonObject lightest = lightestResult(state.object(QStringLiteral("results"))).first;
                  InputNote note;
                  note.notice = simulate::bucklingSentences(lightest, sayModelMessage).join(QLatin1Char('\n'));
                  note.noticeLevel = NoticeLevel::Warning;
                  note.places = simulate::bucklingPlaces(lightest);
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return !simulate::bucklingSentences(lightestResult(state.object(QStringLiteral("results"))).first, {})
                        .isEmpty();
          }),
      // The tensile strength against the shown case's largest stress
      // (mitcad#3354): when a material of its bodies gives one. Read from
      // the inputs (the case the build shows), not from the overlay, which
      // the preview sets only after the panel's rows were refreshed.
      noteInput(QStringLiteral("strength"),
                [this](const CommandState& state) {
                  InputNote note;
                  const QString shown = shownSimulationCase(state);
                  const QJsonArray cases = state.object(QStringLiteral("results")).value(QStringLiteral("cases")).toArray();
                  for (const QJsonValue& value : cases) {
                    const QJsonObject entry = value.toObject();
                    if (shown.isEmpty() || str(entry, "name") == shown) {
                      const bool large = state.object(QStringLiteral("results"))
                                             .value(QStringLiteral("nonlinear"))
                                             .toObject()
                                             .value(QStringLiteral("large_displacements"))
                                             .toBool();
                      note.text = simulate::strengthLines(entry, simulate::unitsFor(lengthUnit()).stress, large)
                                      .join(QLatin1Char('\n'));
                      break;
                    }
                  }
                  return note;
                },
                nullptr),
      // A nonlinear study's rubber: its largest stretch in the shown step
      // (mitcad#6862); past its material's data the warnings below say so.
      noteInput(QStringLiteral("stretch"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = simulate::stretchLine(
                      state.object(QStringLiteral("results")).value(QStringLiteral("nonlinear")).toObject(),
                      shownSimulationCase(state));
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return !simulate::firstRubberQuantity(state.object(QStringLiteral("results"))).isEmpty();
          }),
      // The force over the movement of the supports that move their faces,
      // over every step, drawn under its values (mitcad#6862).
      noteInput(QStringLiteral("squeeze"),
                [this](const CommandState& state) {
                  InputNote note;
                  const QJsonObject nonlinear =
                      state.object(QStringLiteral("results")).value(QStringLiteral("nonlinear")).toObject();
                  const simulate::Units units = simulate::unitsFor(lengthUnit());
                  note.text = tr("Force over the movement");
                  if (const QString support = simulate::squeezeSupport(nonlinear); !support.isEmpty()) {
                    note.text = QCoreApplication::translate("SimulationSteps", "%1: %2").arg(note.text, support);
                  }
                  note.table = simulate::squeezeTable(nonlinear, units.length, units.force);
                  note.chart = simulate::squeezeChart(nonlinear, units.length, units.force);
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return !simulate::squeezeChart(
                        state.object(QStringLiteral("results")).value(QStringLiteral("nonlinear")).toObject(), {}, {})
                        .isEmpty();
          }),
      // What the numbers assume of the materials (wood as stiff across its
      // grain as along it), and what the supports, bolts and thermal
      // conditions leave out of them (mitcad#6634).
      noteInput(QStringLiteral("material_notes"),
                [](const CommandState& state) {
                  InputNote note;
                  QStringList lines;
                  const QJsonObject results = state.object(QStringLiteral("results"));
                  for (const QLatin1String key : {QLatin1String("material_notes"), QLatin1String("method_notes")}) {
                    for (const QJsonValue& line : results.value(key).toArray()) {
                      lines << modelMessage(line.toString());
                    }
                  }
                  note.notice = lines.join(QLatin1Char('\n'));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            const QJsonObject results = state.object(QStringLiteral("results"));
            return !results.value(QStringLiteral("material_notes")).toArray().isEmpty() ||
                   !results.value(QStringLiteral("method_notes")).toArray().isEmpty();
          }),
      // What makes these numbers less sure than they look: the model's
      // warnings.
      noteInput(QStringLiteral("result_warnings"),
                [](const CommandState& state) {
                  InputNote note;
                  QStringList lines;
                  for (const QJsonValue& value :
                       state.object(QStringLiteral("results")).value(QStringLiteral("warnings")).toArray()) {
                    lines << modelMessage(value.toString());
                  }
                  note.notice = lines.join(QLatin1Char('\n'));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return !state.object(QStringLiteral("results")).value(QStringLiteral("warnings")).toArray().isEmpty();
          }),
      // A printed part's lowest safety factors, its mass as printed and
      // the print's estimate of its filament and time (mitcad#5986).
      noteInput(QStringLiteral("printed"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = printedResultsLines(
                                  state.object(QStringLiteral("results")).value(QStringLiteral("printed")).toObject(),
                                  state.object(QStringLiteral("print_estimate")))
                                  .join(QLatin1Char('\n'));
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return state.object(QStringLiteral("results")).value(QStringLiteral("printed")).isObject();
          }),
      // The shown case's reactions beside its loads (mitcad#6149).
      simulationReactionsInput(shownSimulationCase),
      // The history of a solve with mesh convergence (mitcad#3330).
      noteInput(QStringLiteral("convergence"),
                [this](const CommandState& state) {
                  InputNote note;
                  const QJsonObject history =
                      state.object(QStringLiteral("results")).value(QStringLiteral("convergence")).toObject();
                  note.text = simulate::convergenceNote(history, simulate::unitsFor(lengthUnit()));
                  note.notice = simulate::convergenceWarning(history);
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return state.object(QStringLiteral("results")).value(QStringLiteral("convergence")).isObject();
          }),
      // What the mesh makes less sure: too few elements for a curved
      // temperature or a small rounding, a face or volume left out.
      noteInput(QStringLiteral("mesh_warnings"),
                [](const CommandState& state) {
                  InputNote note;
                  note.notice = simulate::meshWarnings(state.object(QStringLiteral("results")));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return !simulate::meshWarnings(state.object(QStringLiteral("results"))).isEmpty();
          }),
      // That the CPU solved it because the GPU's memory was too small
      // (mitcad#7295).
      noteInput(QStringLiteral("solver_fallback"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = simulate::fallbackNote(
                      state.object(QStringLiteral("results")).value(QStringLiteral("solver")).toObject());
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            const QJsonObject results = state.object(QStringLiteral("results"));
            return !simulate::fallbackNote(results.value(QStringLiteral("solver")).toObject()).isEmpty();
          }),
      // What a buckling study's multipliers do not say themselves.
      noteInput(QStringLiteral("buckling"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = simulate::bucklingLines(state.object(QStringLiteral("results"))).join(QLatin1Char('\n'));
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return !simulate::bucklingLines(state.object(QStringLiteral("results"))).isEmpty();
          }),
      // The highest and the lowest temperature of the whole time and how
      // far it is solved (mitcad#6152).
      noteInput(QStringLiteral("whole_time"),
                [this, overTime](const CommandState& state) {
                  InputNote note;
                  note.text = simulate::overTimeLines(overTime(state), simulate::unitsFor(lengthUnit()).temperature)
                                  .join(QLatin1Char('\n'));
                  note.notice = simulate::timeStepWarnings(overTime(state));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr)
          .withVisible([overTime](const CommandState& state) { return !overTime(state).isEmpty(); }),
      // An optimized infill (mitcad#6068): the wall loops and zones, both
      // safety factors beside the uniform infill's and the counts tried.
      noteInput(QStringLiteral("infill"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = simulate::infillNote(state.object(QStringLiteral("results"))
                                                       .value(QStringLiteral("printed"))
                                                       .toObject()
                                                       .value(QStringLiteral("optimised"))
                                                       .toObject());
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return state.object(QStringLiteral("results"))
                .value(QStringLiteral("printed"))
                .toObject()
                .value(QStringLiteral("optimised"))
                .isObject();
          }),
  };
  def.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  def.init = [this, rangeFollows](CommandState& state, const CommandContext&) {
    const QString startsWith = state.choice(QStringLiteral("quantity"));
    QJsonObject results;
    try {
      results = query(withStepsSoFar({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                                      {QStringLiteral("study"), simulationStudy()}}))
                    .toObject();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation results not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
    state.setObject(QStringLiteral("results"), results);
    // The last step kept so far (mitcad#6969).
    const bool soFar = results.value(QStringLiteral("so_far")).isObject();
    if (soFar) {
      state.setText(QStringLiteral("load"), QString::number(100.0 * loadToShow(state), 'g', 6));
    }
    readSimulationSupports(simulationStudy()); // mitcad#6149
    // The probes the study keeps (mitcad#3881).
    state.setObject(QStringLiteral("probes"),
                    {{QStringLiteral("kept"),
                      m_snapshot.simulationStudy(simulationStudy()).value(QStringLiteral("probes")).toArray()},
                     {QStringLiteral("picked"), QJsonArray()}});
    // What the study showed last in the session (mitcad#5924): each study
    // keeps its own quantity, load case, deformation and legend.
    const QJsonObject last = m_simulationDisplays.value(simulationStudy());
    m_simulationPath = QJsonObject(); // until this study's picture asks for its own
    state.setItems(QStringLiteral("path"), simulate::pathPicks(last.value(QStringLiteral("path")).toArray()));
    if (last.contains(QStringLiteral("quantity"))) {
      state.setChoice(QStringLiteral("quantity"), str(last, "quantity"));
      if (last.contains(QStringLiteral("load_case"))) {
        state.setChoice(QStringLiteral("load_case"), str(last, "load_case"));
      }
      state.setChoice(QStringLiteral("averaging"),
                      last.value(QStringLiteral("averaging")).toString(QStringLiteral("averaged")));
      const QJsonValue scale = last.value(QStringLiteral("scale"));
      if (scale.isDouble()) {
        const double times = scale.toDouble();
        state.setChoice(QStringLiteral("deformation"), times == 0.0   ? QStringLiteral("none")
                                                       : times == 1.0 ? QStringLiteral("actual")
                                                                      : QStringLiteral("times"));
        if (times != 0.0 && times != 1.0) {
          state.setText(QStringLiteral("times"), QString::number(times, 'g', 6));
        }
      }
      const QJsonObject view = last.value(QStringLiteral("view")).toObject();
      if (view.value(QStringLiteral("fixed")).toBool()) {
        state.setChoice(QStringLiteral("range"), QStringLiteral("fixed"));
        state.setText(QStringLiteral("range_min"), QString::number(view.value(QStringLiteral("min")).toDouble(), 'g', 6));
        state.setText(QStringLiteral("range_max"), QString::number(view.value(QStringLiteral("max")).toDouble(), 'g', 6));
      }
      state.setText(QStringLiteral("bands"), QString::number(view.value(QStringLiteral("bands")).toInt()));
      state.setChecked(QStringLiteral("markers"), last.value(QStringLiteral("markers")).toBool(true));
      // The colors and what is drawn over them (mitcad#6728).
      state.setChoice(QStringLiteral("colors"), simulate::colorScaleKey(simulate::colorScaleOf(str(view, "colors"))));
      state.setChoice(QStringLiteral("orientation"),
                      simulate::barOrientationKey(simulate::isVerticalBar(str(view, "orientation"))));
      state.setChecked(QStringLiteral("glyphs"), last.value(QStringLiteral("glyphs")).toBool());
      state.setChecked(QStringLiteral("mesh_edges"), last.value(QStringLiteral("mesh_edges")).toBool());
      const double grid = last.value(QStringLiteral("grid")).toDouble();
      state.setChecked(QStringLiteral("grid"), grid > 0.0);
      if (grid > 0.0) {
        const simulate::QuantityUnit unit = simulate::unitsFor(lengthUnit()).length;
        state.setText(QStringLiteral("grid_size"),
                      QStringLiteral("%1 %2").arg(QString::number(simulate::toShown(grid, unit), 'g', 12), unit.name));
      }
    }
    // A study over time (mitcad#6152): the time and the temperature to reach
    // it showed last, else the last time solved and the middle of its range.
    const QJsonObject over =
        results.value(QStringLiteral("thermal")).toObject().value(QStringLiteral("over_time")).toObject();
    if (!over.isEmpty()) {
      const simulate::QuantityUnit temperature = simulate::unitsFor(lengthUnit()).temperature;
      const auto extreme = [&over](const char* key) {
        return over.value(QLatin1String(key)).toObject().value(QStringLiteral("value")).toDouble();
      };
      state.setText(QStringLiteral("time"),
                    simulate::timeNumber(last.value(QStringLiteral("time")).toDouble(simulate::lastTime(over)),
                                         simulate::timeUnitFor(over.value(QStringLiteral("end")).toDouble())));
      const double middle = simulate::toShown((extreme("lowest") + extreme("highest")) / 2.0, temperature);
      const QJsonValue reach = last.value(QStringLiteral("reach"));
      state.setText(QStringLiteral("reach"),
                    number(reach.isDouble() ? simulate::toShown(reach.toDouble(), temperature) : std::round(middle)));
      qInfo().noquote() << simulate::overTimeLog(simulationStudy(), over);
      for (const QString& line : simulate::overTimeLines(over, temperature)) {
        qInfo().noquote() << QStringLiteral("Simulation whole time: %1").arg(simulate::loggedText(line));
      }
    }
    const QJsonArray cases = results.value(QStringLiteral("cases")).toArray();
    if (!cases.isEmpty() && state.choice(QStringLiteral("load_case")).isEmpty()) {
      // A nonlinear study shows its last load step (mitcad#3279).
      const bool steps = results.value(QStringLiteral("nonlinear")).isObject();
      state.setChoice(QStringLiteral("load_case"), str((steps ? cases.last() : cases.first()).toObject(), "name"));
    }
    // A thermal study's results are its temperatures (mitcad#3277).
    if (cases.isEmpty() && results.value(QStringLiteral("thermal")).isObject() &&
        !isThermalQuantity(state.choice(QStringLiteral("quantity")))) {
      state.setChoice(QStringLiteral("quantity"), QStringLiteral("temperature"));
    }
    // A printed part's results are its safety factor, the lower of the
    // material's and the layer adhesion's (mitcad#5986), unless the study
    // showed another quantity last.
    if (results.value(QStringLiteral("printed")).isObject() && !last.contains(QStringLiteral("quantity"))) {
      state.setChoice(QStringLiteral("quantity"), QStringLiteral("print_safety"));
    }
    // Rubber's are its contact pressure, or without contacts its stretch
    // (mitcad#6862).
    const QString rubber = simulate::firstRubberQuantity(results);
    if (!rubber.isEmpty() && !last.contains(QStringLiteral("quantity"))) {
      state.setChoice(QStringLiteral("quantity"), rubber);
    }
    rangeFollows(state, startsWith);
    // The print's estimate of its filament and time (mitcad#5986), for the
    // printed part's note beside its lowest safety factors and mass as printed.
    if (results.value(QStringLiteral("printed")).isObject()) {
      QJsonObject print;
      try {
        print = query({{QStringLiteral("query"), QStringLiteral("simulation_print")},
                       {QStringLiteral("study"), simulationStudy()}})
                    .toObject();
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("Simulation print values not read: %1")
                                    .arg(logname::text(QString::fromUtf8(e.what())));
      }
      const QJsonObject estimate = print.value(QStringLiteral("estimate")).toObject();
      state.setObject(QStringLiteral("print_estimate"), estimate);
      const QJsonObject printed = results.value(QStringLiteral("printed")).toObject();
      const auto lowest = [&printed](const char* key) {
        const QJsonValue value = printed.value(QLatin1String(key)).toObject().value(QStringLiteral("value"));
        return value.isDouble() ? QString::number(value.toDouble(), 'f', 2) : QStringLiteral("none");
      };
      qInfo().noquote() << QStringLiteral("Simulation results printed: %1: material %2, layer adhesion %3, mass %4 g, "
                                          "filament %5, print time %6")
                               .arg(simulationStudy(), lowest("min_material_safety"), lowest("min_layer_safety"),
                                    QString::number(printed.value(QStringLiteral("mass")).toDouble(), 'f', 1),
                                    estimate.value(QStringLiteral("filament_length")).isDouble()
                                        ? QStringLiteral("%1 m").arg(QString::number(
                                              estimate.value(QStringLiteral("filament_length")).toDouble(), 'f', 2))
                                        : QStringLiteral("none"),
                                    estimate.value(QStringLiteral("print_time")).isDouble()
                                        ? QStringLiteral("%1 s").arg(QString::number(
                                              estimate.value(QStringLiteral("print_time")).toDouble(), 'f', 0))
                                        : QStringLiteral("none"));
    }
    qInfo().noquote() << QStringLiteral("Simulation results panel: %1, %2")
                             .arg(simulationStudy(), soFar ? QStringLiteral("being solved")
                                                     : results.value(QStringLiteral("solved")).toBool()
                                                         ? QStringLiteral("solved")
                                                         : QStringLiteral("not solved"));
  };
  def.build = [this, overTime, timeUnit, reaching, byElement](const CommandState& state, const CommandContext&) -> Built {
    if (!state.object(QStringLiteral("results")).value(QStringLiteral("solved")).toBool()) {
      return Built::failure(tr("%1 has no results yet: solve it first.").arg(simulationStudy()));
    }
    const QString deformation = state.choice(QStringLiteral("deformation"));
    QJsonObject field{{QStringLiteral("study"), simulationStudy()},
                      {QStringLiteral("quantity"), state.choice(QStringLiteral("quantity"))}};
    if (byElement(state) && state.choice(QStringLiteral("averaging")) == QLatin1String("unaveraged")) {
      field.insert(QStringLiteral("averaging"), QStringLiteral("unaveraged"));
    }
    if (!state.choice(QStringLiteral("load_case")).isEmpty()) {
      field.insert(QStringLiteral("load_case"), state.choice(QStringLiteral("load_case")));
    }
    // A nonlinear study: the kept step nearest the slider's share of the
    // load (the last one while the share is not a number), mitcad#3279.
    const QJsonArray steps = state.object(QStringLiteral("results"))
                                 .value(QStringLiteral("nonlinear"))
                                 .toObject()
                                 .value(QStringLiteral("steps"))
                                 .toArray();
    if (!steps.isEmpty()) {
      const QString shown = shownSimulationCase(state);
      field.insert(QStringLiteral("load_case"), shown);
      // Of a study that is being solved (mitcad#6969): the last step kept,
      // which gives way to the next one, or a step chosen before it.
      if (state.object(QStringLiteral("results")).value(QStringLiteral("so_far")).isObject()) {
        field.insert(simulate::kStepSoFar, shown == str(steps.last().toObject(), "name") ? simulate::kLastStep
                                                                                         : simulate::kChosenStep);
      }
    }
    // A study over time (mitcad#6152): the time shown, or the temperature to
    // reach. The last time as it is shown may lie a rounding past itself.
    if (reaching(state)) {
      const double reach = state.value(QStringLiteral("reach"));
      if (!std::isfinite(reach)) {
        return Built::failure(tr("Type the temperature to reach."), QStringLiteral("reach"));
      }
      field.insert(QStringLiteral("reach"),
                   simulate::toModel(reach, simulate::unitsFor(lengthUnit()).temperature));
    } else if (!overTime(state).isEmpty()) {
      const simulate::QuantityUnit unit = timeUnit(state);
      const double lastTime = simulate::lastTime(overTime(state));
      const double time = simulate::toModel(state.value(QStringLiteral("time")), unit);
      if (!std::isfinite(time) || time < 0.0 || time > lastTime * 1.001) {
        return Built::failure(tr("Type a time from 0 to %1.").arg(simulate::timeText(lastTime, unit)),
                              QStringLiteral("time"));
      }
      field.insert(QStringLiteral("time"), std::min(time, lastTime));
    }
    if (deformation == QStringLiteral("times")) {
      // N times the actual displacements (mitcad#5178).
      const double times = valueOr(state, QStringLiteral("times"), 1.0);
      if (!(times > 0.0)) {
        return Built::failure(tr("The deformation's factor must be above 0."), QStringLiteral("times"));
      }
      field.insert(QStringLiteral("scale"), times);
    } else if (deformation != QStringLiteral("auto")) {
      field.insert(QStringLiteral("scale"), deformation == QStringLiteral("actual") ? 1.0 : 0.0);
    }
    const QString quantity = state.choice(QStringLiteral("quantity"));
    if (state.checked(QStringLiteral("outline")) && deformation != QStringLiteral("none") &&
        !isMemberQuantity(quantity)) {
      field.insert(QStringLiteral("outline"), true);
    }
    // Iso-surfaces at the typed values, in the design's units (mitcad#5178).
    const QString isoText = state.text(QStringLiteral("iso")).trimmed();
    if (!isoText.isEmpty() && !isMemberQuantity(quantity) && !quantity.startsWith(QStringLiteral("contact_"))) {
      const simulate::Units units = simulate::unitsFor(lengthUnit());
      const simulate::QuantityUnit shownTime = timeUnit(state);
      const simulate::QuantityUnit* unit = quantity.startsWith(QStringLiteral("displacement")) ? &units.length
                                           : quantity == simulate::kTimeToReach               ? &shownTime
                                           : quantity == QStringLiteral("temperature")       ? &units.temperature
                                           : quantity.startsWith(QStringLiteral("heat_flux")) ? &units.heatFlux
                                           : quantity == QLatin1String(kStretch) ||
                                                   quantity.contains(QStringLiteral("strain")) ||
                                                   quantity == QStringLiteral("safety_factor") ||
                                                   quantity.endsWith(QStringLiteral("_safety")) ||
                                                   quantity.startsWith(QStringLiteral("infill_"))
                                               ? nullptr
                                               : &units.stress;
      QJsonArray levels;
      for (const QString& part : isoText.split(QLatin1Char(';'), Qt::SkipEmptyParts)) {
        bool ok = false;
        const double value = QLocale().toDouble(part.trimmed(), &ok);
        const double read = ok ? value : part.trimmed().toDouble(&ok);
        if (!ok || !std::isfinite(read)) {
          return Built::failure(tr("The iso-surfaces' values must be numbers separated by semicolons."),
                                QStringLiteral("iso"));
        }
        levels.append(unit == nullptr ? read : simulate::toModel(read, *unit));
      }
      field.insert(QStringLiteral("iso"), levels);
    }
    // Another load case or study beside (mitcad#5178).
    const QString beside = state.choice(QStringLiteral("beside"));
    if (!state.checked(QStringLiteral("section")) && !isMemberQuantity(quantity)) {
      if (beside.startsWith(QStringLiteral("case:"))) {
        field.insert(QStringLiteral("beside"), QJsonObject{{QStringLiteral("load_case"), beside.mid(5)}});
      } else if (beside.startsWith(QStringLiteral("study:"))) {
        field.insert(QStringLiteral("beside"), QJsonObject{{QStringLiteral("study"), beside.mid(6)}});
      }
    }
    // The legend's range and bands, kept by the view, not asked of the
    // model.
    const bool fixed = state.choice(QStringLiteral("range")) == QStringLiteral("fixed");
    const double low = valueOr(state, QStringLiteral("range_min"), 0.0);
    const double high = valueOr(state, QStringLiteral("range_max"), 0.0);
    if (fixed && !(high > low)) {
      return Built::failure(tr("The highest value must be above the lowest."), QStringLiteral("range_max"));
    }
    if (const QString why = isMemberQuantity(quantity) ? QString() : simulate::bandsProblem(state); !why.isEmpty()) {
      return Built::failure(why, QStringLiteral("bands"));
    }
    field.insert(QStringLiteral("view"),
                 QJsonObject{{QStringLiteral("fixed"), fixed},
                             {QStringLiteral("min"), low},
                             {QStringLiteral("max"), high},
                             {QStringLiteral("bands"), simulate::bandsOf(state)},
                             {QStringLiteral("colors"), state.choice(QStringLiteral("colors"))},
                             {QStringLiteral("orientation"), state.choice(QStringLiteral("orientation"))}});
    // What is drawn over the results (mitcad#6728).
    if (state.checked(QStringLiteral("glyphs"))) {
      field.insert(QStringLiteral("glyphs"), true);
    }
    if (state.checked(QStringLiteral("mesh_edges")) && !isMemberQuantity(quantity)) {
      field.insert(QStringLiteral("mesh_edges"), true);
    }
    if (state.checked(QStringLiteral("grid"))) {
      const double size = valueOr(state, QStringLiteral("grid_size"), 0.0);
      if (!(size > 0.0)) {
        return Built::failure(tr("Give the grid's size, above 0."), QStringLiteral("grid_size"));
      }
      field.insert(QStringLiteral("grid"), size);
    }
    // A mode shape swings; a static shape moves from rest and back
    // (mitcad#3352), not while it is shown undeformed.
    const bool modes = state.object(QStringLiteral("results")).contains(QStringLiteral("modes"));
    // A member's diagram (mitcad#4809): undeformed, no section.
    const bool member = isMemberQuantity(state.choice(QStringLiteral("quantity")));
    if (state.checked(QStringLiteral("animate")) && !member &&
        (modes || (steps.isEmpty() && deformation != QStringLiteral("none") &&
                   !isThermalQuantity(state.choice(QStringLiteral("quantity")))))) {
      field.insert(QStringLiteral("animate"), modes ? QStringLiteral("swing") : QStringLiteral("deform"));
    }
    field.insert(QStringLiteral("markers"), state.checked(QStringLiteral("markers")));
    // The probes labeled, kept and picked, and the section (mitcad#3881).
    field.insert(QStringLiteral("probes"), simulate::shownProbes(state));
    if (const QJsonArray path = simulate::pathItems(state.items(QStringLiteral("path"))); !path.isEmpty()) {
      field.insert(QStringLiteral("path"), path); // simulationFieldMesh asks for it
    }
    if (state.checked(QStringLiteral("section")) && !member) {
      const bool flipped = state.checked(QStringLiteral("section_flip"));
      const double at = std::clamp(valueOr(state, QStringLiteral("section_at"), 50.0), 0.0, 100.0) / 100.0;
      field.insert(QStringLiteral("section"),
                   QJsonObject{{QStringLiteral("normal"), sectionNormal(state.choice(QStringLiteral("section_axis")), flipped)},
                               {QStringLiteral("share"), flipped ? 1.0 - at : at}});
    }
    if (state.checked(QStringLiteral("animate_steps")) &&
        state.object(QStringLiteral("results")).value(QStringLiteral("nonlinear")).isObject()) {
      field.insert(QStringLiteral("animate_steps"), true);
    }
    if (state.checked(QStringLiteral("animate_times")) && !overTime(state).isEmpty() &&
        quantity == QStringLiteral("temperature")) {
      field.insert(QStringLiteral("animate_times"), true);
    }
    return Built::of(field);
  };
  def.acceptPreview = [this](const QJsonObject& field) {
    if (field.isEmpty()) {
      // The panel ended or its inputs are not complete: the results OK kept
      // stay, others go.
      if (!m_simulationKept) {
        clearSimulationShown();
      }
      return QString();
    }
    m_simulationKept = false;
    // What the study shows again when its eye or its tab brings it back
    // (mitcad#5924).
    QJsonObject display = field;
    display.remove(QStringLiteral("animate"));
    display.remove(QStringLiteral("animate_steps"));
    display.remove(QStringLiteral("animate_times"));
    if (str(display, "step_so_far") == simulate::kLastStep) {
      display.remove(simulate::kStepSoFar);
      display.remove(QStringLiteral("load_case")); // whichever is the last
    }
    m_simulationDisplays.insert(str(field, "study"), display);
    QJsonObject shown = field;
    shown.remove(simulate::kStepSoFar);
    shown.remove(QStringLiteral("animate"));
    shown.remove(QStringLiteral("animate_steps"));
    shown.remove(QStringLiteral("animate_times"));
    shown.remove(QStringLiteral("markers"));
    shown.remove(QStringLiteral("view"));
    // The markers of the lowest and highest values (mitcad#3352).
    m_simulationMarkers = field.value(QStringLiteral("markers")).toBool(true);
    // The legend's range and bands (mitcad#5178).
    m_simulationView = field.value(QStringLiteral("view")).toObject();
    const QString animate = field.value(QStringLiteral("animate")).toString();
    const bool steps = field.value(QStringLiteral("animate_steps")).toBool();
    const QString why = showSimulationField(shown, !animate.isEmpty() || steps);
    animateSimulationMode(why.isEmpty() && !animate.isEmpty() ? shown : QJsonObject(),
                          animate != QStringLiteral("deform"));
    animateSimulationSteps(why.isEmpty() && steps ? shown : QJsonObject());
    if (why.isEmpty() && (!animate.isEmpty() || steps) && m_simulationAnimation.empty() && m_simulationSteps.empty()) {
      // Neither had anything to move: the still picture with its marks.
      m_viewer->setSimulationResults(m_simulationShown);
    }
    // After it: it ends an animation over time (mitcad#6152).
    if (why.isEmpty() && field.value(QStringLiteral("animate_times")).toBool()) {
      animateSimulationTimes(shown);
    }
    // The notes that read the shown results (the colors' range, the probes'
    // values) say what is drawn now: the choice's own refresh came before
    // this preview and gave them the results before it (mitcad#7529).
    if (why.isEmpty() && m_session && m_session->def().id == QLatin1String("simulate.results")) {
      m_session->refreshPanel();
    }
    return why;
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    if (m_simulationShown.empty()) {
      return false;
    }
    if (!keepSimulationProbes(state)) {
      return false;
    }
    m_simulationKept = true;
    // Its eye on, and the session's switch (mitcad#5924).
    if (!m_simulationResultsOn) {
      m_simulationResultsOn = true;
      qInfo().noquote() << QStringLiteral("Simulation results switch: on by Results");
    }
    qInfo().noquote() << QStringLiteral("Simulation results kept: %1").arg(m_simulationShown.log());
    return true;
  };
  return def;
}

InputDef MainWindow::simulationColorScaleInput() {
  Choices scales;
  for (const auto& [scale, name] : kColorScales) {
    scales.append(qMakePair(simulate::colorScaleKey(scale), QString::fromLatin1(name)));
  }
  return choiceInput(QStringLiteral("colors"), tr("Palette"), scales,
                     simulate::colorScaleKey(simulate::ColorScale::BlueToViolet))
      .withTooltip(tr("Traffic Palette colors signed values by magnitude; Purple to Yellow Palette is Viridis"));
}

InputDef MainWindow::simulationBarOrientationInput() {
  return choiceInput(QStringLiteral("orientation"), tr("Orientation"),
                     {{simulate::barOrientationKey(false), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Horizontal"))},
                      {simulate::barOrientationKey(true), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Vertical"))}},
                     simulate::barOrientationKey(false))
      .withTooltip(tr("How the color bar stands; Vertical has the highest value at the top and room for more values"));
}

simulate::ResultsMesh MainWindow::simulationFieldMesh(QJsonObject field, QString& why, bool* current) {
  // The path is a query of its own (mitcad#8145).
  const QJsonObject picture = field;
  field.remove(QStringLiteral("path"));
  field.insert(QStringLiteral("query"), QStringLiteral("simulation_field"));
  field.insert(QStringLiteral("elements"), true); // read under the pointer (mitcad#8205)
  QJsonObject answer;
  try {
    answer = query(withStepsSoFar(field)).toObject();
  } catch (const std::exception& e) {
    why = errorText(e);
    return simulate::ResultsMesh();
  }
  simulate::ResultsMesh mesh = simulate::ResultsMesh::of(answer);
  simulate::showInUnits(mesh, simulate::unitsFor(lengthUnit()));
  if (mesh.empty()) {
    why = tr("%1 has no results yet: solve it first.").arg(str(field, "study"));
    return mesh;
  }
  mesh.showMarkers = m_simulationMarkers;
  // The legend's range (in the shown unit) and bands (mitcad#5178).
  mesh.fixedRange = m_simulationView.value(QStringLiteral("fixed")).toBool();
  mesh.rangeMin = m_simulationView.value(QStringLiteral("min")).toDouble();
  mesh.rangeMax = m_simulationView.value(QStringLiteral("max")).toDouble();
  mesh.bands = m_simulationView.value(QStringLiteral("bands")).toInt();
  mesh.colorScale = simulate::colorScaleOf(str(m_simulationView, "colors"));
  mesh.verticalBar = simulate::isVerticalBar(str(m_simulationView, "orientation"));
  mesh.title = mesh.loadCase.isEmpty() ? simulationQuantityName(mesh.quantity)
                                       : tr("%1, %2").arg(simulationQuantityName(mesh.quantity), mesh.loadCase);
  // Under each other in a bar that stands (mitcad#8158); a mode's or a load
  // step's name says what it is.
  mesh.quantityTitle = simulationQuantityName(mesh.quantity);
  if (!mesh.loadCase.isEmpty()) {
    const QString kind = kindOfStudy(m_snapshot.simulationStudy(mesh.study));
    const bool named = kind == QLatin1String("modal") || kind == QLatin1String("buckling") ||
                       kind == QLatin1String("nonlinear");
    //: A load case's name ("Load case: Service").
    mesh.caseTitle = named ? mesh.loadCase : tr("Load case: %1").arg(mesh.loadCase);
  }
  // The time shown, or the temperature to reach (mitcad#6152).
  const QString untimed = mesh.title;
  nameSimulationTime(mesh, answer);
  if (mesh.title != untimed) {
    mesh.quantityTitle = mesh.title; // with its time and all
    mesh.caseTitle.clear();
  }
  m_simulationPath = simulationPathCurve(picture, mesh.scale);
  simulate::markPath(mesh.scene, m_simulationPath);
  if (current != nullptr) {
    *current = answer.value(QStringLiteral("current")).toBool();
  }
  return mesh;
}

QJsonObject MainWindow::simulationPathCurve(const QJsonObject& field, std::optional<double> scale) const {
  const QJsonArray path = field.value(QStringLiteral("path")).toArray();
  const QString quantity = str(field, "quantity");
  if (path.isEmpty() || !hasPathValues(quantity)) {
    return QJsonObject();
  }
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("simulation_path_curve")},
                    {QStringLiteral("study"), str(field, "study")},
                    {QStringLiteral("path"), path},
                    {QStringLiteral("quantity"), quantity}};
  for (const QString& key : {QStringLiteral("load_case"), QStringLiteral("time"), QStringLiteral("reach"),
                             QStringLiteral("averaging")}) {
    if (field.contains(key)) {
      asked.insert(key, field.value(key));
    }
  }
  if (scale) {
    asked.insert(QStringLiteral("scale"), *scale);
  }
  try {
    return queryObject(withStepsSoFar(asked));
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Simulation curve simulation_path_curve refused: %1")
                             .arg(logname::text(modelText(e)));
    return QJsonObject{{QStringLiteral("refused"), errorText(e)}};
  }
}

simulate::ResultCurve MainWindow::simulationPathChart(const QJsonObject& answer) const {
  const QString quantity = str(answer, "quantity");
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  // The legend's unit: a time by how long the study is.
  const simulate::QuantityUnit unit =
      quantity == simulate::kTimeToReach ? simulate::timeUnitFor(answer.value(QStringLiteral("end")).toDouble())
                                         : simulate::legendUnit(quantity, units);
  return simulate::pathCurve(answer, simulationQuantityName(quantity), unit, units.length,
                             tr("The path lies outside the study's bodies."));
}

QString MainWindow::showSimulationField(QJsonObject field, bool moving) {
  QString why;
  bool current = false;
  const simulate::ResultsMesh mesh = simulationFieldMesh(field, why, &current);
  if (mesh.empty()) {
    return why;
  }
  m_simulationCurrent = current;
  setSimulationShown(mesh, !moving);
  m_simulationShownField = field;
  // Mesh Edges and Supports and Loads are for the picture just made.
  if (!m_session) {
    updateActions();
  }
  return QString();
}

bool MainWindow::simulationMeshEdgesOffered() const {
  // A member's diagram has no solid elements.
  return !m_simulationShown.empty() && !m_simulationShownField.isEmpty() &&
         !isMemberQuantity(str(m_simulationShownField, "quantity"));
}

bool MainWindow::simulationMeshEdgesShown() const {
  return m_simulationShownField.value(QStringLiteral("mesh_edges")).toBool();
}

void MainWindow::toggleSimulationOverlay(const QString& what) {
  const bool edges = what == QLatin1String("mesh_edges");
  if (edges ? !simulationMeshEdgesOffered() : m_simulationShownField.isEmpty()) {
    return;
  }
  const bool on = !m_simulationShownField.value(what).toBool();
  const QString study = m_simulationShown.study;
  QJsonObject field = m_simulationShownField;
  if (on) {
    field.insert(what, true);
  } else {
    field.remove(what);
  }
  const QString named = edges ? QStringLiteral("mesh edges") : QStringLiteral("supports and loads");
  // A shape in motion stays in it, with the lines or without them.
  const bool mode = !m_simulationAnimation.empty();
  const bool swings = m_simulationAnimation.swings();
  const bool steps = !m_simulationSteps.empty();
  const bool times = !m_simulationTimeField.isEmpty();
  const QString why = showSimulationField(field, mode || steps);
  if (!why.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Simulation %1 of %2 not changed: %3").arg(named, study, logname::text(why));
    showStatus(why, NoticeLevel::Error);
    syncSimulationResultActions();
    return;
  }
  animateSimulationMode(mode ? field : QJsonObject(), swings);
  animateSimulationSteps(steps ? field : QJsonObject());
  if (times) {
    animateSimulationTimes(field);
  }
  // The Results panel and the study's eye show the same again.
  QJsonObject display = field;
  display.insert(QStringLiteral("markers"), m_simulationMarkers);
  display.insert(QStringLiteral("view"), m_simulationView);
  m_simulationDisplays.insert(study, display);
  syncSimulationResultActions();
  qInfo().noquote() << QStringLiteral("Simulation %1 of %2: %3")
                           .arg(named, study, on ? QStringLiteral("on") : QStringLiteral("off"));
}

void MainWindow::exportSimulationVtk(const QString& study) {
  if (study.isEmpty()) {
    return;
  }
  if (simulationTimeUnfinished(study)) {
    // The file needs the whole time (mitcad#6152).
    showHint(tr("%1 was canceled before its end: solve it to export it.").arg(study));
    return;
  }
  const QString suggested = QDir(dialogFolder(DialogGroup::Export)).filePath(study + QStringLiteral(".vtu"));
  const QString path = dialogSaveFileName(this, tr("Export VTK"), suggested, tr("VTK unstructured grid (*.vtu)"));
  if (path.isEmpty()) {
    return;
  }
  QJsonObject result;
  QJsonObject command = cmdOf("solve_simulation_study", {{QStringLiteral("name"), study},
                                                         {QStringLiteral("cache"), simulationCacheFolder()},
                                                         {QStringLiteral("vtk"), path},
                                                         {QStringLiteral("gpu"), simulate::gpuAllowed()}});
  // A study over time at the time it shows (mitcad#6152).
  const QJsonValue time = m_simulationDisplays.value(study).value(QStringLiteral("time"));
  if (time.isDouble() && m_snapshot.simulationStudy(study).value(QStringLiteral("over_time")).isObject()) {
    command.insert(QStringLiteral("time"), time);
  }
  const bool written = runModelCommand(command, &result);
  simulate::logGpuFault(study);
  if (!written) {
    qInfo().noquote() << QStringLiteral("Simulation VTK refused: %1").arg(logname::text(m_lastError));
    return;
  }
  qInfo().noquote() << QStringLiteral("Simulation VTK written: %1").arg(path);
  if (time.isDouble()) {
    qInfo().noquote() << QStringLiteral("Simulation VTK time: %1 s").arg(time.toDouble());
  }
}

// ---------------------------------------------------------------------------
// The Browser's rows and the tab's actions

void MainWindow::runSimulationAction(const QString& action, const QString& study, const QString& kind,
                                     const QString& item) {
  if (study.isEmpty()) {
    showHint(tr("Add a study first: New Study in the Simulate workspace."));
    return;
  }
  // One this run cannot open (mitcad#7998): why, and nothing else.
  if (m_snapshot.studyUnavailable(study)) {
    showHint(BrowserPanel::unavailableStudyText(study));
    return;
  }
  // The study row's Show eye (mitcad#5924): its results in the view or
  // off it, in every mode.
  if (action == QStringLiteral("eye")) {
    simulationStudyEye(study);
    return;
  }
  // The solve and the meshing (mitcad#6149), said at once (mitcad#6426);
  // from the Browser menu of a study whose range is solved, the range. The
  // tab and the workspace stay as they are.
  if (action == QStringLiteral("cancel")) {
    cancelSimulationWork(study == m_flowRangeStudy ? SimulationWork::Range : SimulationWork::Solve);
    return;
  }
  // Its type's tab in the Simulate workspace (mitcad#5712). Elsewhere no tab
  // changes: what the current study allows is asked here (mitcad#7828, the
  // key of Fixed).
  const bool other = study != simulationStudy();
  setSimulationStudy(study);
  if (other && simulationTabKind().isEmpty()) {
    updateActions();
  }
  // Its glyphs in the view (mitcad#3881).
  followSimulationGlyphs();
  const QJsonObject current = m_snapshot.simulationStudy(study);
  if (action == QStringLiteral("activate")) {
    return;
  }
  if (action == QStringLiteral("check")) {
    const QStringList problems = m_snapshot.simulationProblems.value(study);
    if (problems.isEmpty() && str(m_snapshot.simulationStudy(study), "kind") == QLatin1String("airflow")) {
      checkAirflow(study); // mitcad#6076
      return;
    }
    if (problems.isEmpty() && str(m_snapshot.simulationStudy(study), "kind") == QLatin1String("loudspeaker")) {
      checkLoudspeaker(study); // and how long its radiation takes (mitcad#7998)
      return;
    }
    qInfo().noquote() << QStringLiteral("Simulation check %1: %2")
                             .arg(study, problems.isEmpty() ? QStringLiteral("ready")
                                                            : logname::text(problems.join(QStringLiteral("; "))));
    // What a support or load does on a body placed more than once
    // (mitcad#3896): said with a ready study, not a problem.
    const QStringList notes = m_snapshot.simulationNotes.value(study);
    if (!notes.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Simulation check notes %1: %2").arg(study, notes.join(QStringLiteral("; ")));
    }
    if (problems.isEmpty() && kindOfStudy(m_snapshot.simulationStudy(study)) == QLatin1String("drop")) {
      tellDropEstimate(study, notes); // and how long it takes to solve (mitcad#7011)
      return;
    }
    if (problems.isEmpty() && !notes.isEmpty()) {
      showStatus(tr("%1 is ready to solve. Note: %2").arg(study, notes.join(QStringLiteral("; "))),
                 NoticeLevel::Information);
    } else if (problems.isEmpty()) {
      showStatus(tr("%1 is ready to solve.").arg(study), NoticeLevel::Success);
    } else {
      showStatus(tr("%1 is not ready to solve: %2").arg(study, problems.join(QStringLiteral("; "))),
                 NoticeLevel::Warning);
    }
    return;
  }
  if (action == QStringLiteral("solve")) {
    solveSimulationInBackground(study);
    return;
  }
  if (action == QStringLiteral("find_contacts")) {
    // Bonded contacts found again on the design as it is (mitcad#3283).
    QJsonObject result;
    if (runModelCommand(cmdOf("find_simulation_contacts", {{QStringLiteral("name"), study}}), &result)) {
      const QJsonArray contacts = result.value(QStringLiteral("contacts")).toArray();
      qInfo().noquote() << QStringLiteral("Simulation contacts of %1: %2").arg(study).arg(contacts.size());
      showStatus(tr("%1 has %n contact(s) between its bodies.", nullptr, static_cast<int>(contacts.size())).arg(study),
                 NoticeLevel::Information);
    }
    return;
  }
  if (action == QStringLiteral("find_bolts")) {
    // Library fasteners and modelled threads through two clamped bodies
    // proposed as bolts (mitcad#3355).
    QJsonObject result;
    if (runModelCommand(cmdOf("find_simulation_bolts", {{QStringLiteral("name"), study}}), &result)) {
      const QJsonArray bolts = result.value(QStringLiteral("bolts")).toArray();
      QStringList found;
      for (const QJsonValue& value : bolts) {
        const QJsonObject bolt = value.toObject();
        if (bolt.value(QStringLiteral("automatic")).toBool()) {
          found << QStringLiteral("%1 %2").arg(
                       bolt.value(QStringLiteral("name")).toString(),
                       bolt.value(QStringLiteral("nominal")).toObject().value(QStringLiteral("designation")).toString());
        }
      }
      qInfo().noquote() << QStringLiteral("Simulation bolts of %1: %2 found [%3]")
                               .arg(study)
                               .arg(found.size())
                               .arg(found.join(QStringLiteral(", ")));
      if (found.isEmpty()) {
        showStatus(tr("No library fastener or modeled thread of %1 passes through two of its bodies.").arg(study),
                   NoticeLevel::Information);
      } else {
        showStatus(tr("%1 has %n bolt(s) found on the design.", nullptr, static_cast<int>(found.size())).arg(study),
                   NoticeLevel::Information);
      }
    }
    return;
  }
  if (m_mode != Mode::Idle) {
    return;
  }
  if (action == QStringLiteral("results")) {
    // A flow study's own Results panel (mitcad#6074).
    const simulate::FlowStudyKind* flow = flowStudyKind(study);
    const QString command = flow != nullptr                              ? flow->resultsCommand
                            : simulate::isFlowKind(kindOfStudy(current)) ? QString()
                                                                         : QStringLiteral("simulate.results");
    if (const CommandDef* def = command.isEmpty() ? nullptr : m_registry->find(command)) {
      startFeatureCommand(*def, QString(), QJsonObject());
    }
    return;
  }
  if (action == QStringLiteral("edit") && kind.isEmpty()) {
    if (const CommandDef* def = m_registry->find(QStringLiteral("simulate.new_study"))) {
      startFeatureCommand(*def, QString(), current);
    }
    return;
  }
  // A body's material row (mitcad#5925, `item` the body's uid, its
  // occurrence after a bar): Study Material on the body, or its override
  // removed (the body's own material again).
  if (kind == QStringLiteral("material")) {
    const QString body = item.section(QLatin1Char('|'), 0, 0);
    const QString occurrence = item.section(QLatin1Char('|'), 1);
    if (action == QStringLiteral("edit")) {
      QString name = body;
      for (const QJsonValue& value : current.value(QStringLiteral("body_materials")).toArray()) {
        if (str(value.toObject(), "body") == body) {
          name = str(value.toObject(), "name");
          break;
        }
      }
      if (const CommandDef* def = m_registry->find(QStringLiteral("simulate.material"))) {
        startFeatureCommand(*def, QString(),
                            QJsonObject{{QStringLiteral("study"), study},
                                        {QStringLiteral("body"), body},
                                        {QStringLiteral("occurrence"), occurrence},
                                        {QStringLiteral("name"), name}});
      }
    } else if (action == QStringLiteral("delete")) {
      QJsonArray materials;
      for (const QJsonValue& value : current.value(QStringLiteral("materials")).toArray()) {
        if (str(value.toObject(), "body") != body) {
          materials.append(value);
        }
      }
      if (materials != current.value(QStringLiteral("materials")).toArray() &&
          runModelCommand(cmdOf("edit_simulation_study",
                                {{QStringLiteral("name"), study}, {QStringLiteral("materials"), materials}}))) {
        qInfo().noquote() << QStringLiteral("Simulation material of %1: the body's own for %2").arg(study, body);
      }
    }
    return;
  }
  // A flow study's kept result (mitcad#6123): Compare Results on it, its
  // values into the design, or deleted.
  if (kind == QStringLiteral("kept_result")) {
    if (action == QStringLiteral("use")) {
      useFlowValues(study, item);
    } else if (action == QStringLiteral("delete")) {
      deleteFlowResult(study, item);
    } else if (const CommandDef* def = m_registry->find(QStringLiteral("simulate.compare_results"))) {
      startFeatureCommand(*def, QString(), QJsonObject{{QStringLiteral("result"), item}});
    }
    return;
  }
  // A plastic body's row (mitcad#3354): Plasticity on the body, or the body
  // made elastic again.
  if (kind == QStringLiteral("plastic")) {
    runPlasticBodyAction(action, current, item);
    return;
  }
  // A beam's or a shell's row (mitcad#4809): Beam or Shell on the body, or
  // the body a solid again.
  if (kind == QStringLiteral("member")) {
    runSimulationMemberAction(action, current, item);
    return;
  }
  // An aircraft's surface, control surface, weight or fuselage (mitcad#6073).
  if (kind == QStringLiteral("aircraft")) {
    runAircraftRowAction(action, current, item);
    return;
  }
  // A load case (mitcad#6149): Load Cases on it, or the study without it.
  if (kind == QStringLiteral("load_case")) {
    if (action == QStringLiteral("delete")) {
      if (putSimulationItem(study, QStringLiteral("load_cases"), item, QJsonObject())) {
        qInfo().noquote() << QStringLiteral("Simulation load case deleted from %1: %2").arg(study, item);
      }
    } else if (const CommandDef* def = m_registry->find(QStringLiteral("simulate.load_cases"))) {
      startFeatureCommand(*def, QString(),
                          QJsonObject{{QStringLiteral("study"), study}, {QStringLiteral("name"), item}});
    }
    return;
  }
  // A support, a load, a thermal condition (mitcad#3277), a contact
  // (mitcad#3283) or a bolt (mitcad#3278).
  const QString list = kind == QStringLiteral("support")   ? QStringLiteral("supports")
                       : kind == QStringLiteral("thermal") ? QStringLiteral("thermal")
                       : kind == QStringLiteral("contact") ? QStringLiteral("contacts")
                       : kind == QStringLiteral("bolt")    ? QStringLiteral("bolts")
                                                           : QStringLiteral("loads");
  QJsonObject entry;
  for (const QJsonValue& value : current.value(list).toArray()) {
    if (str(value.toObject(), "name") == item) {
      entry = value.toObject();
    }
  }
  if (entry.isEmpty()) {
    return;
  }
  if (action == QStringLiteral("delete")) {
    if (putSimulationItem(study, list, item, QJsonObject())) {
      qInfo().noquote() << QStringLiteral("Simulation %1 deleted from %2: %3").arg(kind, study, item);
    }
    return;
  }
  if (action == QStringLiteral("suppress") && (kind == QStringLiteral("contact") || kind == QStringLiteral("bolt"))) {
    const bool suppressed = !entry.value(QStringLiteral("suppressed")).toBool();
    if (suppressed) {
      entry.insert(QStringLiteral("suppressed"), true);
    } else {
      entry.remove(QStringLiteral("suppressed"));
    }
    if (putSimulationItem(study, list, item, entry)) {
      qInfo().noquote() << QStringLiteral("Simulation %1 %2 of %3 %4")
                               .arg(kind, item, study, suppressed ? QStringLiteral("suppressed")
                                                                  : QStringLiteral("unsuppressed"));
    }
    return;
  }
  // A thermal condition's panel is simulate.<its type> (MainWindowSimulateThermal.cpp);
  // a contact's and a bolt's, Contact and Bolt Preload (MainWindowSimulateContacts.cpp).
  const QString command = kind == QStringLiteral("thermal")   ? QStringLiteral("simulate.") + str(entry, "type")
                          : kind == QStringLiteral("contact") ? QStringLiteral("simulate.contact")
                          : kind == QStringLiteral("bolt")    ? QStringLiteral("simulate.bolt")
                                                              : commandOfItem(str(entry, "type"));
  const CommandDef* def = command.isEmpty() ? nullptr : m_registry->find(command);
  if (def == nullptr) {
    showStatus(tr("%1 has no panel yet: change it with the model's commands.").arg(item), NoticeLevel::Information);
    return;
  }
  // A Propeller Load names a propeller study of its own (mitcad#6074).
  if (entry.contains(QStringLiteral("study"))) {
    entry.insert(QStringLiteral("propeller_study"), entry.value(QStringLiteral("study")));
    entry.insert(QStringLiteral("aircraft_study"), entry.value(QStringLiteral("study"))); // mitcad#8144
  }
  entry.insert(QStringLiteral("study"), study);
  const QJsonArray bodies = current.value(QStringLiteral("bodies")).toArray();
  if (!bodies.isEmpty()) {
    entry.insert(QStringLiteral("body"), str(bodies.first().toObject(), "body"));
  }
  startFeatureCommand(*def, QString(), entry);
}

} // namespace mitcad

namespace mitcad {

// ---------------------------------------------------------------------------
// Solve on a worker thread

bool MainWindow::cancelSimulationSolve() {
  if (!m_simulationSolve || m_simulationSolveCanceling) {
    return false;
  }
  m_simulationSolveCanceling = true;
  qInfo().noquote() << QStringLiteral("Simulation solve %1 cancelling").arg(m_simulationSolve->study);
  (*m_simulationSolve->prepared)->cancel();
  return true;
}

void MainWindow::solveSimulationInBackground(const QString& study) {
  if (m_simulationSolve) {
    showHint(tr("%1 is being solved: Cancel Solve stops it.")
                 .arg(simulationWorkName(m_simulationSolveStudy, m_simulationSolveOf)));
    return;
  }
  if (m_simulationMeshing) {
    showHint(tr("%1 is being meshed: Cancel Solve stops it.")
                 .arg(simulationWorkName(m_simulationMeshStudy, m_simulationMeshOf)));
    return;
  }
  // One at a time (mitcad#6426): a parameter range that runs first.
  if (m_flowRange) {
    showHint(tr("%1's parameter range is being solved: Cancel Range stops it.")
                 .arg(simulationWorkName(m_flowRangeStudy, m_flowRangeOf)));
    return;
  }
  if (modelBusy()) {
    m_documentSession->whenIdle(this, [this, study] { solveSimulationInBackground(study); });
    return;
  }
  auto run = std::make_shared<SimulationSolveRun>();
  run->study = study;
  // The GPU as the preference allows (mitcad#3282).
  const QJsonObject command =
      cmdOf("solve_simulation_study", {{QStringLiteral("name"), study},
                                       {QStringLiteral("cache"), simulationCacheFolder()},
                                       {QStringLiteral("gpu"), simulate::gpuAllowed()}});
  // The check, the cached results and copies of the bodies' shapes on this
  // thread, against the document as it is; refused in words. The reading of
  // the shapes' surfaces (mitcad#6426), the meshing (each body on its own
  // thread) and the solve run in the job (mitcad#2630).
  try {
    run->prepared.emplace(idleDocument().prepare_simulation_solve(rustStr(compactJson(command))));
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Simulation solve %1 refused: %2").arg(study, logname::text(modelText(e)));
    showStatus(errorText(e), NoticeLevel::Error);
    return;
  }
  m_simulationSolve = run;
  m_simulationSolveStudy = study;
  m_simulationSolveOf = {study, simulationIdentity(study)};
  forgetStepsSoFar(study); // an earlier solve's (mitcad#6969)
  beginNonlinearSolve(study); // Convergence can be opened from now on (mitcad#7002)
  m_simulationSolveCanceling = false;
  m_simulationSolveStage.clear();
  // Solve disabled while the study is solved (mitcad#5947), its button
  // Cancel Solve on the study's tab (mitcad#6426).
  updateActions();
  qInfo().noquote() << QStringLiteral("Simulation solve %1 started").arg(study);
  beginAirflowSolve(study); // its results' switch on (mitcad#6076)
  beginDropSolve(study);    // the same, and its time counted (mitcad#7011)
  showSimulationProgress(tr("Solving %1…").arg(study), SimulationWork::Solve);
  // The stage and its progress in the status line while it runs; the
  // modeling goes on meanwhile.
  auto* timer = new QTimer(this);
  timer->setInterval(250);
  connect(timer, &QTimer::timeout, this, [this, run] {
    if (m_simulationSolve != run) {
      return; // let go with its design (detachSimulationWork)
    }
    if (m_simulationSolveStudy.isEmpty()) {
      // Its study was deleted (mitcad#7414): nothing of it in the view or in
      // a panel, also when another study has its name now.
      showSimulationProgress(tr("Solving %1…").arg(simulationWorkName(m_simulationSolveStudy, m_simulationSolveOf)),
                             SimulationWork::Solve);
      return;
    }
    run->study = m_simulationSolveStudy;
    const QJsonObject progress = parseObject((*run->prepared)->progress());
    // A flow study's own words (mitcad#6074).
    if (flowStudySolving(run->study, progress)) {
      return;
    }
    run->logSystems(progress);
    const QString stage = progress.value(QStringLiteral("stage")).toString();
    if (stage.isEmpty()) {
      return;
    }
    const int percent = qRound(progress.value(QStringLiteral("fraction")).toDouble() * 100.0);
    if (stage != run->shownStage) {
      run->shownStage = stage;
      m_simulationSolveStage = stage; // "Canceling …" names a factorization
      qInfo().noquote() << QStringLiteral("Simulation solve %1 progress: %2").arg(run->study, stage);
    }
    // The lightest shape's or print's rounds (mitcad#6645), for the log.
    const QJsonObject lightest = progress.value(progress.contains(QStringLiteral("topology"))
                                                    ? QStringLiteral("topology")
                                                    : QStringLiteral("infill"))
                                     .toObject()
                                     .value(QStringLiteral("lightest"))
                                     .toObject();
    if (!lightest.isEmpty()) {
      const QString step = QStringLiteral("%1 %2")
                               .arg(lightest.value(QStringLiteral("round")).toInt())
                               .arg(lightest.value(QStringLiteral("step")).toString(QStringLiteral("optimise")));
      if (step != run->lightestStep) {
        run->lightestStep = step;
        qInfo().noquote() << QStringLiteral("Simulation lightest %1 is at round %2").arg(run->study, step);
      }
    }
    // A topology study's design so far (mitcad#3281): its shape in the
    // view after each new iteration, the iteration in the status line.
    const QJsonObject topology = progress.value(QStringLiteral("topology")).toObject();
    const int iteration = topology.value(QStringLiteral("iteration")).toInt();
    if (iteration > run->topologyIteration) {
      run->topologyIteration = iteration;
      qInfo().noquote() << QStringLiteral("Simulation topology %1 iteration %2").arg(run->study).arg(iteration);
      // Only while the study is the current one and results are on
      // (mitcad#5924): a solve in the background never covers another
      // study's results.
      if (m_simulationResultsOn && run->study == simulationStudy()) {
        const rust::String shape = (*run->prepared)->topology_shape();
        showTopologyShape(run->study, parseObject(shape), iteration);
      }
    }
    if (!topology.isEmpty()) {
      showSimulationProgress(topologyProgressText(run->study, topology), SimulationWork::Solve);
      return;
    }
    // An infill optimization's wall loop count and iteration (mitcad#6068).
    const QJsonObject infill = progress.value(QStringLiteral("infill")).toObject();
    if (!infill.isEmpty()) {
      const int loops = infill.value(QStringLiteral("wall_loops")).toInt();
      if (loops != run->infillLoops) {
        run->infillLoops = loops;
        qInfo().noquote() << QStringLiteral("Simulation infill %1 tries %2 wall loops").arg(run->study).arg(loops);
      }
      showSimulationProgress(simulate::infillSolvingText(run->study, infill), SimulationWork::Solve);
      return;
    }
    // A nonlinear study's load step, a contact's or a radiation's iteration
    // (mitcad#6789): the solver runs once in each, so its stages say nothing
    // of how far the solve is.
    const QJsonArray ended = run->logIncrements();
    followSimulationSteps(*run, progress.value(QStringLiteral("nonlinear")).toObject()); // mitcad#6969
    const QString loop = simulate::loopSolvingText(run->study, progress);
    followNonlinearSolve(run->study, ended, loop); // an open Convergence (mitcad#7002)
    if (!loop.isEmpty()) {
      showSimulationProgress(loop, SimulationWork::Solve);
      return;
    }
    // The body being meshed and what is done to it (mitcad#6747).
    if (stage == QStringLiteral("mesh")) {
      showSimulationProgress(
          simulate::solveMeshingText(run->study, progress.value(QStringLiteral("meshing")).toObject()),
          SimulationWork::Solve);
      return;
    }
    // A study over time (mitcad#6152): the time reached.
    const QString reached =
        simulationTimeProgress(run->study, stage, progress.value(QStringLiteral("fraction")).toDouble());
    if (!reached.isEmpty()) {
      showSimulationProgress(reached, SimulationWork::Solve);
      return;
    }
    showSimulationProgress(simulate::stageSolvingText(run->study, stage, percent), SimulationWork::Solve);
  });
  QThread* thread = QThread::create([run] {
    try {
      const rust::String answer = (*run->prepared)->run();
      run->answer = QByteArray(answer.data(), static_cast<qsizetype>(answer.size()));
    } catch (const std::exception& e) {
      run->error = modelText(e);
    }
  });
  thread->setObjectName(QStringLiteral("simulation solve"));
  keepSimulationThread(thread); // waited for when the window closes (mitcad#6426)
  connect(thread, &QThread::finished, this, [this, run, thread, timer] {
    timer->stop();
    timer->deleteLater();
    thread->deleteLater();
    if (m_simulationSolve != run) {
      // Its design was closed before it stopped (detachSimulationWork):
      // nothing of the design shown now is touched.
      qInfo().noquote() << QStringLiteral("Simulation solve %1 ended after its design closed").arg(run->study);
      return;
    }
    const bool gone = m_simulationSolveStudy.isEmpty(); // its study was deleted (mitcad#7414)
    run->study = gone ? m_simulationSolveOf.name : m_simulationSolveStudy;
    run->logSystems(parseObject((*run->prepared)->progress())); // the timer's last look was before the end
    // Those since the timer's last look (mitcad#6789), shown too (mitcad#7002).
    if (const QJsonArray ended = run->logIncrements(); !gone) {
      followNonlinearSolve(run->study, ended, QString());
    }
    m_simulationSolve.reset();
    m_simulationSolveStudy.clear();
    m_simulationSolveCanceling = false; // Cancel Solve is Solve again
    m_simulationSolveStage.clear();
    m_simulationSolvedKnown.clear(); // solved now, or no longer (mitcad#5947)
    m_simulationMeshedKnown.clear();
    updateActions();                 // Solve and the results' buttons follow
    const QString study = run->study;
    const bool cancelled = run->error.endsWith(QStringLiteral("the analysis was canceled"));
    if (gone) {
      // Its results are its own: another study of the name shows nothing of
      // them, and Undo brings them back with it.
      m_airflowSolve = AirflowSolve();
      simulate::logGpuFault(study);
      qInfo().noquote() << QStringLiteral("Simulation solve %1 ended after its study was deleted: %2")
                               .arg(study, run->error.isEmpty() ? QStringLiteral("solved") : logname::text(run->error));
      if (run->error.isEmpty()) {
        showStatus(simulationGoneText(study), NoticeLevel::Information);
      } else if (cancelled) {
        showStatus(tr("Solving %1 was canceled: nothing of it is kept.").arg(study), NoticeLevel::Information);
      } else {
        showStatus(userText(run->error), NoticeLevel::Error);
      }
      return;
    }
    // The design was changed from the flow study meanwhile (mitcad#6123):
    // solved again as it is now.
    const QString again = std::exchange(m_flowSolveAgain, QString());
    if (!again.isEmpty() && !cancelled) {
      TestSync::singleShot(0, this, [this, again] { solveFlowStudyAgain(again); });
    }
    endNonlinearSolve(study, run->error.isEmpty()); // Convergence shows the results (mitcad#7002)
    simulate::logGpuFault(study);                   // the device's own error (mitcad#3882)
    if (!run->error.isEmpty()) {
      refreshFlowPanel();
      qInfo().noquote() << QStringLiteral("Simulation solve %1 stopped: %2").arg(study, logname::text(run->error));
      // What a cancel keeps, in words (mitcad#6426).
      showStatus(cancelled ? simulationCanceledText(study) : userText(run->error),
                 cancelled ? NoticeLevel::Information : NoticeLevel::Error);
      endAirflowSolve(study); // the flow so far goes (mitcad#6076)
      endStepsSoFar(study);   // and the load steps so far (mitcad#6969)
      return;
    }
    const QJsonObject result = QJsonDocument::fromJson(run->answer).object();
    const int cases = static_cast<int>(result.value(QStringLiteral("cases")).toArray().size());
    qInfo().noquote() << QStringLiteral("Simulation solved %1: %2 load case(s), %3")
                             .arg(study)
                             .arg(cases)
                             .arg(result.value(QStringLiteral("from_cache")).toBool() ? QStringLiteral("from the cache")
                                                                                     : QStringLiteral("solved"));
    // The CPU in the GPU's place (mitcad#7295).
    const QJsonObject solver = result.value(QStringLiteral("solver")).toObject();
    const QString fallback = simulate::fallbackNote(solver);
    if (const QString device = str(solver, "device"); !device.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Simulation solver of %1: %2%3")
                               .arg(study, device,
                                    fallback.isEmpty() ? QString() : QStringLiteral(", the GPU's memory was full"));
    }
    // The views chosen for the report showed the results before
    // (mitcad#5179): a new solve drops them.
    if (!result.value(QStringLiteral("from_cache")).toBool() && simulationReportViewCount(study) > 0) {
      m_simulationReportViews.erase(std::remove_if(m_simulationReportViews.begin(), m_simulationReportViews.end(),
                                                   [&study](const SimulationReportView& view) {
                                                     return view.study == study;
                                                   }),
                                    m_simulationReportViews.end());
      qInfo().noquote() << QStringLiteral("Simulation report views dropped: %1 solved again").arg(study);
      updateActions();
    }
    // A study that showed its infill's zones and is solved without any now
    // (mitcad#6068): its print safety factor.
    if (!result.value(QStringLiteral("printed")).toObject().value(QStringLiteral("zoned")).toBool()) {
      const auto shown = m_simulationDisplays.find(study);
      if (shown != m_simulationDisplays.end() && str(*shown, "quantity").startsWith(QStringLiteral("infill_"))) {
        shown->insert(QStringLiteral("quantity"), QStringLiteral("print_safety"));
      }
    }
    // A time or a quantity the new results do not have (mitcad#6152).
    forgetSimulationTime(study, result);
    // A new impact starts with its highest stress (mitcad#7011).
    forgetDropDisplay(study, result);
    // A frequency or a quantity a new vibration does not have (mitcad#6852).
    forgetVibrationDisplay(study, result.value(QStringLiteral("vibration")).toObject());
    // Results on and the solved study the current one (mitcad#5924): its
    // new results shown (a topology study's shape by reportTopologySolve).
    // An open Results panel of a flow study shows them itself (below).
    const bool flowPanelOpen = m_session && flowResultsPanel(m_session->def().id);
    // The mesh looked at before the solve gives way to its results
    // (mitcad#6149).
    if (m_simulationDisplays.value(study).value(QStringLiteral("before_solve")).toBool()) {
      m_simulationDisplays.remove(study);
    }
    // A vibration's first picture after Solve is its largest stress on the
    // bodies (mitcad#6852): the switch goes on, as with an airflow's Solve.
    if (!m_simulationResultsOn && !flowPanelOpen && study == simulationStudy() &&
        str(m_snapshot.simulationStudy(study), "kind") == QStringLiteral("vibration")) {
      m_simulationResultsOn = true;
      qInfo().noquote() << QStringLiteral("Simulation results switch: on by the vibration's Solve");
    }
    if (m_simulationResultsOn && !flowPanelOpen && study == simulationStudy() &&
        str(m_snapshot.simulationStudy(study), "kind") != QStringLiteral("topology")) {
      m_simulationFollowed.clear();
      clearSimulationShown();
      showSimulationStudy(study);
      qInfo().noquote() << QStringLiteral("Simulation results after the solve of %1: %2")
                               .arg(study, m_simulationShown.empty() ? QStringLiteral("none")
                                                                     : QStringLiteral("shown"));
    }
    // An open Results panel of a nonlinear study: the whole load in place of
    // the steps so far (mitcad#6969).
    if (result.value(QStringLiteral("nonlinear")).isObject()) {
      refreshStepsPanel(study);
    }
    // A flow study's numbers and picture in the open panel (mitcad#6074).
    if (flowStudySolved(study, result)) {
      refreshFlowPanel();
      return;
    }
    // A modal or buckling study's modes (mitcad#3276), for the log.
    const QJsonArray modes = result.value(QStringLiteral("modes")).toArray();
    if (!modes.isEmpty()) {
      QStringList labels;
      for (const QJsonValue& mode : modes) {
        labels << simulate::modeLabel(mode.toObject());
      }
      qInfo().noquote() << QStringLiteral("Simulation modes of %1: %2")
                               .arg(study, simulate::loggedText(labels.join(QStringLiteral("; "))));
    }
    // A nonlinear study's steps (mitcad#3279): one that stopped short of
    // its full load says so instead.
    if (reportNonlinearSolve(study, result)) {
      return;
    }
    // A thermal study over time (mitcad#6152): all of it, or as far as it
    // came before Cancel Solve.
    if (reportOverTimeSolve(study, result)) {
      return;
    }
    // A topology study's optimisation and its shape (mitcad#3281).
    if (reportTopologySolve(study, result)) {
      return;
    }
    // An optimized infill (mitcad#6068).
    if (reportInfillSolve(study, result)) {
      return;
    }
    const QString solved = tr("%1 solved: Results shows it on the bodies.").arg(study);
    if (!fallback.isEmpty()) {
      showStatus(solved + QLatin1Char(' ') + fallback, NoticeLevel::Information);
      return;
    }
    showStatus(solved, NoticeLevel::Success);
  });
  timer->start();
  thread->start();
}

// ---------------------------------------------------------------------------
// A nonlinear study's load steps while it is solved (mitcad#6969; what they
// show is in MainWindowSimulateNonlinear.cpp)

int MainWindow::simulationStepsKept(const QString& study) const {
  if (study.isEmpty() || !m_simulationSolve || m_simulationSolveStudy != study) {
    return 0;
  }
  return parseObject((*m_simulationSolve->prepared)->progress())
      .value(QStringLiteral("nonlinear"))
      .toObject()
      .value(QStringLiteral("kept"))
      .toInt();
}

void MainWindow::followSimulationSteps(SimulationSolveRun& run, const QJsonObject& nonlinear) {
  // Drawing the steps takes a small share of the time at most, however fast
  // they come.
  constexpr qint64 kDrawShare = 10;
  const int kept = nonlinear.value(QStringLiteral("kept")).toInt();
  if (kept <= run.stepsShown || modelBusy() ||
      (run.stepsLooked.isValid() && run.stepsLooked.elapsed() < kDrawShare * run.stepsCost)) {
    return;
  }
  if (!run.stepsTold) {
    // There is something to look at: Results works from now on.
    run.stepsTold = true;
    updateActions();
  }
  QElapsedTimer drawing;
  drawing.start();
  if (!showStepsSoFar(run.study)) {
    return; // looked at again when nothing is in its way
  }
  run.stepsShown = kept;
  run.stepsCost = drawing.elapsed();
  run.stepsLooked.restart();
  qInfo().noquote() << QStringLiteral("Simulation load steps so far of %1: %2 kept to %3 %")
                           .arg(run.study)
                           .arg(kept)
                           .arg(QString::number(nonlinear.value(QStringLiteral("kept_load")).toDouble() * 100.0, 'g', 6));
}

} // namespace mitcad
