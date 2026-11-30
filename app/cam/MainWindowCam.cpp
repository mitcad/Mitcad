// SPDX-License-Identifier: MIT
// CAM in the application (mitcad#1013, docs/cam.md "UI", app/COMMANDS.md
// "The CNC group"): the Make tab's CNC group and what it drives.
//
//   - New Setup and the operations' panels (Facing, Contour, Pocket,
//     Adaptive Clearing, Rest Machining, Drill; 3D Roughing, Raster
//     Finishing, Waterline Finishing on the bodies' surfaces): application
//     panels whose
//     inputs are picked and typed as a feature's, OK running the model's
//     cam_setup_add / cam_operation_add (or _edit when a Browser row opened
//     the panel), one undo step each; values with units ("40 in" a feed of
//     40 inches per minute) go to the model as they are typed;
//   - Generate (cam_generate), Simulate (the toolpaths played back with the
//     tool drawn), Post Process… (cam_post written through the save
//     dialog) and Machines and Tools… (cam/CamMachinesDialog.hpp);
//   - the toolpaths in the 3D view (OcctViewer::setCamToolpaths) from
//     cam_toolpaths, in each setup's work frame, hidden with the setup's
//     eye in the Browser's CAM folder, the current operation highlighted;
//   - the Browser's CAM rows' actions (DocumentHost: editCamSetup, …).
//
// Messages a person sees say what is wrong in words; the log lines carry
// the names and numbers UI tests read.
#include "../MainWindow.hpp"
#include "../framework/Json.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <initializer_list>
#include <memory>
#include <optional>
#include <utility>

#include <QComboBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QFormLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QList>
#include <QPalette>
#include <QPushButton>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/BrowserController.hpp"
#include "../commands/CommandSupport.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/UserText.hpp"
#include "CamMachinesDialog.hpp"
#include "CamManualCode.hpp"
#include "CamSimulateDialog.hpp"
#include "CamStock.hpp"
#include "CamToolFit.hpp"
#include "CamToolpaths.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kMainWindowCamChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "None"),
    QT_TRANSLATE_NOOP("Choice", "The machine's controller"),
    QT_TRANSLATE_NOOP("Choice", "Stock top, front left corner"),
    QT_TRANSLATE_NOOP("Choice", "Stock top, front right corner"),
    QT_TRANSLATE_NOOP("Choice", "Stock top, back left corner"),
    QT_TRANSLATE_NOOP("Choice", "Stock top, back right corner"),
    QT_TRANSLATE_NOOP("Choice", "Middle of the stock's top"),
    QT_TRANSLATE_NOOP("Choice", "Stock bottom, front left corner"),
    QT_TRANSLATE_NOOP("Choice", "Middle of the stock's bottom"),
    QT_TRANSLATE_NOOP("Choice", "A point picked"),
    // A lathe's work zero along its spindle axis.
    QT_TRANSLATE_NOOP("Choice", "Front of the part"),
    QT_TRANSLATE_NOOP("Choice", "Front of the stock"),
    QT_TRANSLATE_NOOP("Choice", "Back of the part"),
    QT_TRANSLATE_NOOP("Choice", "A point or face picked"),
    QT_TRANSLATE_NOOP("Choice", "A body"),
    QT_TRANSLATE_NOOP("Choice", "Around the bodies"),
    QT_TRANSLATE_NOOP("Choice", "Inches"),
    QT_TRANSLATE_NOOP("Choice", "Millimeters"),
    QT_TRANSLATE_NOOP("Choice", "On the Face"),
    QT_TRANSLATE_NOOP("Choice", "On the Diameter"),
    QT_TRANSLATE_NOOP("Choice", "On a Plane"),
    QT_TRANSLATE_NOOP("Choice", "Outside"),
    QT_TRANSLATE_NOOP("Choice", "Inside"),
    QT_TRANSLATE_NOOP("Choice", "On the Line"),
    QT_TRANSLATE_NOOP("Choice", "Any bigger tool"),
    QT_TRANSLATE_NOOP("Choice", "Climb"),
    QT_TRANSLATE_NOOP("Choice", "Conventional"),
    QT_TRANSLATE_NOOP("Choice", "Clockwise"),
    QT_TRANSLATE_NOOP("Choice", "Counterclockwise"),
    QT_TRANSLATE_NOOP("Choice", "Off"),
    QT_TRANSLATE_NOOP("Choice", "Flood"),
    QT_TRANSLATE_NOOP("Choice", "Mist"),
    QT_TRANSLATE_NOOP("Choice", "Air Blast"),
    QT_TRANSLATE_NOOP("Choice", "Plunge"),
    QT_TRANSLATE_NOOP("Choice", "Ramp"),
    QT_TRANSLATE_NOOP("Choice", "Helix"),
};

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

// A choice that stands for no machine, and for the machine's controller.
const QString kNoMachine = QStringLiteral("__none");
const QString kMachineDialect = QStringLiteral("__machine");

int idOf(const QJsonObject& object) { return object.value(QStringLiteral("id")).toInt(); }

bool editing(const CommandState& state) { return !state.object(QStringLiteral("edited")).isEmpty(); }

// The operation kinds, by the model's `type`: their commands, names,
// icons and tooltips.
struct OperationKind {
  const char* type;
  const char* icon;
};

constexpr OperationKind kOperationKinds[] = {
    {"facing", "cnc-facing"}, {"contour", "cnc-contour"}, {"pocket", "cnc-pocket"},
    {"adaptive", "cnc-adaptive"}, {"rest", "cnc-rest"},   {"drill", "cnc-drill"},
    // 3-axis machining of the bodies' surfaces (mitcad#1013, phase 3).
    {"roughing_3d", "cnc-roughing-3d"}, {"raster_finish", "cnc-raster"}, {"waterline_finish", "cnc-waterline"},
};

QString operationName(const QString& type) {
  if (type == QStringLiteral("facing")) return MainWindow::tr("Facing");
  if (type == QStringLiteral("contour")) return MainWindow::tr("Contour");
  if (type == QStringLiteral("pocket")) return MainWindow::tr("Pocket");
  if (type == QStringLiteral("adaptive")) return MainWindow::tr("Adaptive Clearing");
  if (type == QStringLiteral("rest")) return MainWindow::tr("Rest Machining");
  if (type == QStringLiteral("roughing_3d")) return MainWindow::tr("3D Roughing");
  if (type == QStringLiteral("raster_finish")) return MainWindow::tr("Raster Finishing");
  if (type == QStringLiteral("waterline_finish")) return MainWindow::tr("Waterline Finishing");
  return MainWindow::tr("Drill");
}

QString operationTooltip(const QString& type) {
  if (type == QStringLiteral("facing")) return MainWindow::tr("Adds rows that face the stock's top flat");
  if (type == QStringLiteral("contour"))
    return MainWindow::tr("Adds a cut along outlines: outside, inside or on the line");
  if (type == QStringLiteral("pocket")) return MainWindow::tr("Adds offset loops that clear an area with its islands");
  if (type == QStringLiteral("adaptive")) return MainWindow::tr("Adds clearing that keeps the tool's engagement even");
  if (type == QStringLiteral("rest")) return MainWindow::tr("Adds clearing of what a bigger tool left in an area");
  if (type == QStringLiteral("roughing_3d"))
    return MainWindow::tr("Adds clearing of the stock round the bodies, level by level");
  if (type == QStringLiteral("raster_finish"))
    return MainWindow::tr("Adds parallel finishing passes over the bodies' surfaces");
  if (type == QStringLiteral("waterline_finish"))
    return MainWindow::tr("Adds finishing passes round the bodies' steep walls, level by level");
  return MainWindow::tr("Adds holes at points, in one go or in pecks");
}

QString commandOf(const QString& type) { return QStringLiteral("make.cam_") + type; }

bool clears(const QString& type) {
  return type == QStringLiteral("pocket") || type == QStringLiteral("adaptive") || type == QStringLiteral("rest");
}

// The 3-axis operations: they machine the bodies' surfaces (the model's
// `body` inputs) within a boundary of faces or profiles.
bool machinesSurfaces(const QString& type) {
  return type == QStringLiteral("roughing_3d") || type == QStringLiteral("raster_finish") ||
         type == QStringLiteral("waterline_finish");
}

// The panels' data on the design (CamPanelData): its setups, machines with
// their tools and the dialects, kept in the state as "cam".
QJsonObject camData(const CommandState& state) { return state.object(QStringLiteral("cam")); }

QJsonObject setupOf(const QJsonObject& data, int id) {
  for (const QJsonValue& value : data.value(QStringLiteral("setups")).toArray()) {
    if (idOf(value.toObject()) == id) {
      return value.toObject();
    }
  }
  return {};
}

QJsonObject machineOf(const QJsonObject& data, const QString& id) {
  for (const QJsonValue& value : data.value(QStringLiteral("machines")).toArray()) {
    if (str(value.toObject(), "id") == id) {
      return value.toObject();
    }
  }
  return {};
}

QJsonArray toolsOf(const QJsonObject& data, int setup) {
  return machineOf(data, str(setupOf(data, setup), "machine"))
      .value(QStringLiteral("tools"))
      .toObject()
      .value(QStringLiteral("tools"))
      .toArray();
}

Choices setupChoices(const QJsonObject& data) {
  Choices choices;
  for (const QJsonValue& value : data.value(QStringLiteral("setups")).toArray()) {
    choices.append(qMakePair(QString::number(idOf(value.toObject())), str(value.toObject(), "name")));
  }
  return choices;
}

QString toolLabel(const QJsonObject& tool) {
  return QStringLiteral("%1: %2").arg(tool.value(QStringLiteral("number")).toInt()).arg(str(tool, "name"));
}

Choices toolChoices(const QJsonObject& data, int setup) {
  Choices choices;
  for (const QJsonValue& value : toolsOf(data, setup)) {
    choices.append(qMakePair(QString::number(value.toObject().value(QStringLiteral("number")).toInt()), toolLabel(value.toObject())));
  }
  return choices;
}

// The tool an operation starts with (cam/CamToolFit.hpp): a drill for
// drilling, a ball end mill for raster and waterline finishing, else a
// flat or bull nose end mill (on a contour's line an engraving cutter or a
// chamfer mill when there is none); empty when none fits (mitcad#2590).
QString defaultTool(const QJsonObject& data, int setup, const QString& type, const QString& side) {
  return cam::defaultTool(toolsOf(data, setup), type, side);
}

// The Tool choices of an operation panel (mitcad#2590): the tools of the
// setup's machine the operation's generator takes, and the one chosen
// when it does not (a saved operation's, flagged to be replaced).
Choices operationToolChoices(const CommandState& state, const QString& type) {
  const QString chosen = state.choice(QStringLiteral("tool"));
  const int current = chosen.isEmpty() ? -1 : chosen.toInt();
  const cam::Cutters cutters = cam::cuttersOf(type, state.choice(QStringLiteral("side")));
  Choices choices;
  const QJsonArray tools = toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
  for (const QJsonValue& value : cam::offeredTools(tools, cutters, current)) {
    choices.append(qMakePair(QString::number(value.toObject().value(QStringLiteral("number")).toInt()),
                             toolLabel(value.toObject())));
  }
  return choices;
}

// Whether an operation panel's chosen tool is one its generator takes on
// the setup's machine.
bool chosenToolFits(const CommandState& state, const QString& type) {
  const QString chosen = state.choice(QStringLiteral("tool"));
  if (chosen.isEmpty()) {
    return false;
  }
  const QJsonObject tool =
      cam::toolOf(toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt()), chosen.toInt());
  return !tool.isEmpty() && cam::toolFits(tool, cam::cuttersOf(type, state.choice(QStringLiteral("side"))));
}

// Why an operation panel's tool cannot be used (mitcad#2590): the machine
// has no tool the operation takes, or the one chosen is not one of them;
// empty when it fits (Drill takes any).
QString toolProblem(const CommandState& state, const QString& type) {
  const QString side = state.choice(QStringLiteral("side"));
  const cam::Cutters cutters = cam::cuttersOf(type, side);
  const QJsonArray tools = toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
  const QString chosen = state.choice(QStringLiteral("tool"));
  if (tools.isEmpty()) {
    return MainWindow::tr("The setup's machine has no tools yet: add them with Machines and Tools….");
  }
  if (cutters == cam::Cutters::Any) {
    return chosen.isEmpty() ? MainWindow::tr("Choose a tool of the setup's machine.") : QString();
  }
  if (cam::defaultTool(tools, type, side).isEmpty()) {
    switch (cutters) {
    case cam::Cutters::EndMillOrVBit:
      return MainWindow::tr("The setup's machine has no flat or bull nose end mill, engraving cutter or chamfer "
                            "mill for this contour: add one with Machines and Tools….");
    case cam::Cutters::Finishing:
      return MainWindow::tr("The setup's machine has no flat, ball or bull nose end mill for this operation: add "
                            "one with Machines and Tools….");
    case cam::Cutters::EndMill:
    case cam::Cutters::Any:
      break;
    }
    return MainWindow::tr("The setup's machine has no flat or bull nose end mill for this operation: add one with "
                          "Machines and Tools….");
  }
  if (chosenToolFits(state, type)) {
    return QString();
  }
  const QJsonObject tool = chosen.isEmpty() ? QJsonObject() : cam::toolOf(tools, chosen.toInt());
  if (tool.isEmpty()) {
    return MainWindow::tr("Choose a tool of the setup's machine.");
  }
  if (type == QStringLiteral("contour") && cam::isVBit(tool)) {
    return MainWindow::tr("An engraving cutter or a chamfer mill cuts a contour only on the line: choose a flat or "
                          "bull nose end mill, or set Side to On the Line.");
  }
  switch (cutters) {
  case cam::Cutters::EndMillOrVBit:
    return MainWindow::tr("On the line, a contour cuts with a flat or bull nose end mill, an engraving cutter or a "
                          "chamfer mill: choose one as the Tool.");
  case cam::Cutters::Finishing:
    return MainWindow::tr("This operation cuts with a flat, ball or bull nose end mill: choose one as the Tool.");
  case cam::Cutters::EndMill:
  case cam::Cutters::Any:
    break;
  }
  return MainWindow::tr("This operation cuts with a flat or bull nose end mill: choose one as the Tool.");
}

// The design's copy of the default machine for new setups (Machines and
// Tools…, mitcad#2805): the first of its machines whose origin is that
// entry of your library, whatever its id in the design; empty when there
// is no default or no copy.
QString defaultMachineIn(const QJsonArray& machines) {
  const QString wanted = CamMachinesDialog::defaultMachine();
  if (wanted.isEmpty()) {
    return {};
  }
  for (const QJsonValue& value : machines) {
    const QJsonObject origin = value.toObject().value(QStringLiteral("origin")).toObject();
    if (str(origin, "library") == QStringLiteral("user") && str(origin, "id") == wanted) {
      return str(value.toObject(), "id");
    }
  }
  return {};
}

Choices machineChoices(const QJsonObject& data) {
  Choices choices{{kNoMachine, QStringLiteral("None")}};
  for (const QJsonValue& value : data.value(QStringLiteral("machines")).toArray()) {
    const QJsonObject machine = value.toObject();
    const QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
    choices.append(qMakePair(str(machine, "id"), QStringLiteral("%1 (%2)").arg(str(body, "name"), str(body, "controller"))));
  }
  return choices;
}

Choices dialectChoices(const QJsonObject& data) {
  Choices choices{{kMachineDialect, QStringLiteral("The machine's controller")}};
  for (const QJsonValue& value : data.value(QStringLiteral("dialects")).toArray()) {
    choices.append(qMakePair(str(value.toObject(), "id"), str(value.toObject(), "label")));
  }
  return choices;
}

// The dialect a setup panel's program is written in: the one chosen, else
// the machine's controller.
QString effectiveDialect(const CommandState& state) {
  const QString dialect = state.choice(QStringLiteral("dialect"));
  if (!dialect.isEmpty() && dialect != kMachineDialect) {
    return dialect;
  }
  const QJsonObject machine = machineOf(camData(state), state.choice(QStringLiteral("machine")));
  return str(machine.value(QStringLiteral("machine")).toObject(), "controller");
}

// Whether a setup panel's machine is a lathe (mitcad#1869).
bool onLatheMachine(const CommandState& state) {
  return machineOf(camData(state), state.choice(QStringLiteral("machine")))
      .value(QStringLiteral("machine"))
      .toObject()
      .contains(QStringLiteral("lathe"));
}

// Whether a lathe setup panel gives its bar's diameter or length (`id`,
// mitcad#2550): the margin it replaces is then hidden.
bool hasBarSize(const CommandState& state, const char* id) {
  return onLatheMachine(state) && !state.expression(QString::fromLatin1(id)).isEmpty();
}

// Whether an operation panel's setup is on a lathe with a C axis and live
// tools (mitcad#2067): its milling operations cut with live tools, on the
// part's face or its diameter.
// The axes of an operation panel's setup's lathe (none on a mill).
QJsonObject setupAxes(const CommandState& state) {
  const QJsonObject data = camData(state);
  return machineOf(data, str(setupOf(data, state.choice(QStringLiteral("setup")).toInt()), "machine"))
      .value(QStringLiteral("machine"))
      .toObject()
      .value(QStringLiteral("lathe"))
      .toObject()
      .value(QStringLiteral("axes"))
      .toObject();
}

bool setupMills(const CommandState& state) {
  const QJsonObject axes = setupAxes(state);
  return axes.value(QStringLiteral("c")).toBool() && axes.value(QStringLiteral("live_tools")).toBool();
}

// Whether an operation panel's setup's lathe mills on planes with a Y axis
// (mitcad#2319).
bool setupHasY(const CommandState& state) {
  return setupMills(state) && setupAxes(state).value(QStringLiteral("y")).toBool();
}

// Whether an operation panel's setup hands the part over to its lathe's
// sub-spindle (mitcad#2375): its live tools may cut the part's back there.
bool setupHandsOver(const CommandState& state) {
  const QJsonObject data = camData(state);
  const QJsonObject setup = setupOf(data, state.choice(QStringLiteral("setup")).toInt());
  return setupAxes(state).value(QStringLiteral("sub_spindle")).toBool() &&
         setup.value(QStringLiteral("lathe")).toObject().contains(QStringLiteral("hand_over"));
}

// Whether a live tool cuts on a plane in an operation panel (mitcad#2319).
bool liveOnPlane(const CommandState& state) {
  return setupHasY(state) && state.choice(QStringLiteral("live")) == QStringLiteral("plane");
}

// Whether a setup panel's machine is a lathe with a sub-spindle
// (mitcad#2319).
bool machineHasSub(const CommandState& state) {
  return machineOf(camData(state), state.choice(QStringLiteral("machine")))
      .value(QStringLiteral("machine"))
      .toObject()
      .value(QStringLiteral("lathe"))
      .toObject()
      .value(QStringLiteral("axes"))
      .toObject()
      .value(QStringLiteral("sub_spindle"))
      .toBool();
}

// Manual G-code in a lathe setup (mitcad#2506, cam/CamManualCode.hpp):
// whether the setup panel shows its blocks' note, and the places a block
// may follow, from the whole panel's state (a row's choice is asked in its
// row's): the program's start, then the edited setup's operations in their
// order (none for a new setup).
bool hasManual(const CommandState& state) {
  return onLatheMachine(state) && state.rows(cam::manualList()) > 0;
}

Choices manualPlacesOf(const CommandState& row) {
  const CommandState state = row.whole();
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  return cam::manualPlaces(edited.isEmpty() ? QJsonObject() : setupOf(camData(state), idOf(edited)));
}

// The operations a live tool cuts on a lathe: facing (on the face), and
// contours, pockets, adaptive clearing and drilling on the face or the
// diameter.
bool cutsLive(const QString& type) {
  return type == QStringLiteral("contour") || type == QStringLiteral("pocket") || type == QStringLiteral("adaptive") ||
         type == QStringLiteral("drill") || type == QStringLiteral("facing");
}

// Whether a live tool cuts the diameter in an operation panel.
bool liveOnDiameter(const CommandState& state) {
  return setupMills(state) && state.choice(QStringLiteral("live")) == QStringLiteral("diameter");
}

// An older Contour or Drill edited with Bottom empty. Offer an explicit
// opt-in while keeping its stock-bottom behavior on an ordinary edit.
bool editingLegacyAutoBottom(const CommandState& state) {
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  return !edited.isEmpty() && !edited.value(QStringLiteral("auto_bottom_from_selection")).toBool() &&
         !setupMills(state) && state.text(QStringLiteral("bottom")).trimmed().isEmpty();
}

// The model resolves Bottom once for Generate, preview and post.
QString autoBottomDescription(const QJsonObject& operation, const CommandContext& context) {
  const QJsonValue bottom = operation.value(QStringLiteral("resolved_bottom"));
  if (!bottom.isDouble()) {
    return {};
  }
  const QString name = str(operation, "name");
  const QString depth = cmd::lengthText(bottom.toDouble(), context);
  const QString source = str(operation, "bottom_source");
  if (source == QStringLiteral("picked_floor")) {
    return MainWindow::tr("%1 reaches the picked floor at %2.").arg(name, depth);
  }
  if (source == QStringLiteral("blind_hole")) {
    return MainWindow::tr("%1 reaches the blind hole bottom at %2.").arg(name, depth);
  }
  if (source == QStringLiteral("stock_cutout")) {
    return MainWindow::tr("%1 cuts out to the stock bottom at %2.").arg(name, depth);
  }
  if (source == QStringLiteral("legacy_stock_bottom")) {
    return MainWindow::tr("%1 keeps using the stock bottom at %2.").arg(name, depth);
  }
  return {};
}

// A value input as the model takes it (a CamValue): an expression with its
// unit as typed ("40 in", "d1 + 2 mm"), a plain number for a unitless one;
// null when left empty. Why not, when it does not evaluate.
QJsonValue camValue(const CommandState& state, const QString& id, ValueKind kind, const QString& label, QString* why) {
  if (state.text(id).trimmed().isEmpty()) {
    return QJsonValue(QJsonValue::Null);
  }
  const double value = state.value(id);
  if (!std::isfinite(value)) {
    *why = MainWindow::tr("%1: check the value.").arg(label);
    return QJsonValue(QJsonValue::Null);
  }
  if (kind == ValueKind::Unitless) {
    return value;
  }
  return state.expression(id);
}

// A value of the model's JSON in a value input: an expression as it is, a
// number (millimetres, degrees) in the design's unit.
void loadCamValue(CommandState& state, const QString& id, const QJsonValue& value, ValueKind kind,
                  const CommandContext& context) {
  if (value.isString()) {
    state.setText(id, value.toString());
  } else if (value.isDouble()) {
    switch (kind) {
    case ValueKind::Length:
      state.setText(id, cmd::lengthText(value.toDouble(), context));
      break;
    case ValueKind::Angle:
      state.setText(id, cam::shortNumber(value.toDouble()) + QStringLiteral(" deg"));
      break;
    case ValueKind::Unitless:
      state.setText(id, cam::shortNumber(value.toDouble()));
      break;
    }
  }
}

// A model input or reference with the occurrence its pick was in (the
// model's `occurrence`, "O1/O4"; left out in the root, mitcad#1013), so
// that a pick inside a placed component is computed where it is placed.
QJsonObject withOccurrence(QJsonObject input, const QString& occurrence, const char* key = "occurrence") {
  if (!occurrence.isEmpty()) {
    input.insert(QLatin1String(key), occurrence);
  }
  return input;
}

// A whole sketch text picked as a sketch curve (the view draws a text as
// one shape, its geometry `text`): no outline an operation can follow
// (mitcad#2588, GitHub mitcad/Mitcad#745). Explode Text turns it into
// sketch curves, which are.
bool isSketchText(const SelectionItem& item) {
  return item.kind == SelectKind::SketchCurve && item.geometry == QStringLiteral("text");
}

// A sketch text's id (`t3`) in a stored operation's curves, which the
// model refuses: loaded as a text, so that the panel says why.
bool isSketchTextId(const QString& name) {
  if (name.size() < 2 || name.at(0) != QLatin1Char('t')) {
    return false;
  }
  return std::all_of(name.begin() + 1, name.end(), [](QChar c) { return c.isDigit(); });
}

// What to do with a sketch text instead: the click's hint, the panel's
// message and the note on a text selected before the command.
QString sketchTextRefusal() {
  return MainWindow::tr("A sketch text cannot be an outline: in its sketch, Explode Text in the text's context menu "
                        "turns it into sketch curves to pick.");
}

// An operation's geometric inputs (the model's `inputs`) from its picks:
// a face, a sketch profile, the edges of each body, the curves of each
// sketch (each in its occurrence: a component placed twice gives two
// inputs); for drilling, each pick a point.
QJsonArray camInputs(const Selection& items, bool points) {
  QJsonArray inputs;
  if (points) {
    for (const SelectionItem& item : items) {
      inputs.append(withOccurrence(
          QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")}, {QStringLiteral("at"), item.reference()}},
          item.occurrence));
    }
    return inputs;
  }
  // The bodies of edges and the sketches of curves, each with its
  // occurrence, in the order first picked.
  QList<std::pair<QString, QString>> edgeBodies;
  QList<std::pair<QString, QString>> curveSketches;
  for (const SelectionItem& item : items) {
    const std::pair<QString, QString> owner{item.owner, item.occurrence};
    if (item.kind == SelectKind::Face) {
      inputs.append(withOccurrence(QJsonObject{{QStringLiteral("kind"), QStringLiteral("face")},
                                               {QStringLiteral("body"), item.owner},
                                               {QStringLiteral("face"), item.name}},
                                   item.occurrence));
    } else if (item.kind == SelectKind::Profile) {
      inputs.append(withOccurrence(QJsonObject{{QStringLiteral("kind"), QStringLiteral("region")},
                                               {QStringLiteral("sketch"), item.owner},
                                               {QStringLiteral("region"), item.name}},
                                   item.occurrence));
    } else if (item.kind == SelectKind::Edge && !edgeBodies.contains(owner)) {
      edgeBodies << owner;
    } else if (item.kind == SelectKind::SketchCurve && !curveSketches.contains(owner)) {
      curveSketches << owner;
    }
  }
  for (const auto& [body, occurrence] : std::as_const(edgeBodies)) {
    QJsonArray edges;
    for (const SelectionItem& item : items) {
      if (item.kind == SelectKind::Edge && item.owner == body && item.occurrence == occurrence) {
        edges.append(item.name);
      }
    }
    inputs.append(withOccurrence(QJsonObject{{QStringLiteral("kind"), QStringLiteral("edges")},
                                             {QStringLiteral("body"), body},
                                             {QStringLiteral("edges"), edges}},
                                 occurrence));
  }
  for (const auto& [sketch, occurrence] : std::as_const(curveSketches)) {
    QJsonArray curves;
    for (const SelectionItem& item : items) {
      if (item.kind == SelectKind::SketchCurve && item.owner == sketch && item.occurrence == occurrence) {
        curves.append(item.name);
      }
    }
    inputs.append(withOccurrence(QJsonObject{{QStringLiteral("kind"), QStringLiteral("curves")},
                                             {QStringLiteral("sketch"), sketch},
                                             {QStringLiteral("curves"), curves}},
                                 occurrence));
  }
  return inputs;
}

// A reference's pick (a point, a plane, an axis) as an item in its
// occurrence; an invalid item when it names nothing.
SelectionItem camItemOf(const QJsonValue& at, const QString& occurrence, const CommandContext& context) {
  SelectionItem item = cmd::itemOf(at, context);
  if (item.isValid()) {
    item.occurrence = occurrence;
  }
  return item;
}

// The picks of an operation's inputs, to edit it (the stock has none),
// each in the occurrence it was picked in.
Selection camItems(const QJsonArray& inputs, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& value : inputs) {
    const QJsonObject input = value.toObject();
    const QString kind = str(input, "kind");
    const QString occurrence = str(input, "occurrence");
    if (kind == QStringLiteral("face")) {
      items.append(SelectionItem{SelectKind::Face, str(input, "body"), str(input, "face"), QStringLiteral("plane"),
                                 occurrence});
    } else if (kind == QStringLiteral("region")) {
      items.append(SelectionItem{SelectKind::Profile, str(input, "sketch"), str(input, "region"),
                                 QStringLiteral("plane"), occurrence});
    } else if (kind == QStringLiteral("edges")) {
      for (const QJsonValue& edge : input.value(QStringLiteral("edges")).toArray()) {
        items.append(SelectionItem{SelectKind::Edge, str(input, "body"), edge.toString(), QString(), occurrence});
      }
    } else if (kind == QStringLiteral("curves")) {
      for (const QJsonValue& curve : input.value(QStringLiteral("curves")).toArray()) {
        const QString name = curve.toString();
        items.append(SelectionItem{SelectKind::SketchCurve, str(input, "sketch"), name,
                                   isSketchTextId(name) ? QStringLiteral("text") : QString(), occurrence});
      }
    } else if (kind == QStringLiteral("point")) {
      const QJsonValue at = input.value(QStringLiteral("at"));
      const QJsonObject ref = at.toObject();
      // A face's or an edge's reference stays a face or an edge (a hole's
      // cylinder, a circular edge's centre); itemOf names the rest.
      if (ref.contains(QStringLiteral("face"))) {
        items.append(SelectionItem{SelectKind::Face, str(ref, "body"), str(ref, "face"), QStringLiteral("cylinder"),
                                   occurrence});
      } else if (ref.contains(QStringLiteral("edge"))) {
        items.append(SelectionItem{SelectKind::Edge, str(ref, "body"), str(ref, "edge"), QStringLiteral("circle"),
                                   occurrence});
      } else {
        const SelectionItem item = camItemOf(at, occurrence, context);
        if (item.isValid()) {
          items.append(item);
        }
      }
    }
  }
  return items;
}

// The fields of cam_setup_add (and cam_setup_edit's changes) from a setup
// panel; empty with `why` (and its input) when they are not complete.
QJsonObject setupFields(const CommandState& state, QString* why, QString* input) {
  const bool edit = editing(state);
  QJsonObject setup;
  const QString name = state.text(QStringLiteral("name")).trimmed();
  if (!name.isEmpty()) {
    setup.insert(QStringLiteral("name"), name);
  }
  // Each body as its occurrence places it: the id alone in the root.
  QJsonArray bodies;
  for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
    if (item.occurrence.isEmpty()) {
      bodies.append(item.owner);
    } else {
      bodies.append(withOccurrence(QJsonObject{{QStringLiteral("body"), item.owner}}, item.occurrence));
    }
  }
  if (!bodies.isEmpty() || edit) {
    setup.insert(QStringLiteral("bodies"), bodies);
  }
  const auto value = [&](const char* id, ValueKind kind, const QString& label) {
    QString problem;
    const QJsonValue v = camValue(state, QString::fromLatin1(id), kind, label, &problem);
    if (!problem.isEmpty() && why->isEmpty()) {
      *why = problem;
      *input = QString::fromLatin1(id);
    }
    return v;
  };
  if (state.choice(QStringLiteral("stock")) == QStringLiteral("body")) {
    const Selection& body = state.items(QStringLiteral("stock_body"));
    if (body.isEmpty()) {
      *why = MainWindow::tr("Pick the body the stock is.");
      *input = QStringLiteral("stock_body");
      return {};
    }
    setup.insert(QStringLiteral("stock"), withOccurrence(QJsonObject{{QStringLiteral("kind"), QStringLiteral("body")},
                                                                     {QStringLiteral("body"), body.first().owner}},
                                                         body.first().occurrence));
  } else {
    QJsonObject stock{{QStringLiteral("kind"), QStringLiteral("around_bodies")}};
    const std::pair<const char*, QString> margins[] = {{"side", MainWindow::tr("Side Margin")},
                                                       {"top", MainWindow::tr("Top Margin")},
                                                       {"bottom", MainWindow::tr("Bottom Margin")}};
    for (const auto& [key, label] : margins) {
      const QJsonValue margin = value(key, ValueKind::Length, label);
      if (!margin.isNull()) {
        stock.insert(QLatin1String(key), margin);
      }
    }
    setup.insert(QStringLiteral("stock"), stock);
  }
  QJsonObject wcs;
  // A lathe's work zero along its axis (its own choices), a mill's a
  // point of the stock or a point picked.
  const bool lathe = onLatheMachine(state);
  const QString origin = state.choice(lathe ? QStringLiteral("lathe_origin") : QStringLiteral("origin"));
  if (origin == QStringLiteral("point")) {
    const Selection& point = state.items(QStringLiteral("origin_point"));
    if (point.isEmpty()) {
      *why = lathe ? MainWindow::tr("Pick the work zero: a vertex, a circular edge's center or a flat face across "
                                    "the spindle axis.")
                   : MainWindow::tr("Pick the work zero: a vertex, a point or a circular edge's center.");
      *input = QStringLiteral("origin_point");
      return {};
    }
    wcs.insert(QStringLiteral("origin"), withOccurrence(QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")},
                                                                    {QStringLiteral("at"), point.first().reference()}},
                                                        point.first().occurrence));
  } else if (lathe) {
    wcs.insert(QStringLiteral("origin"), QJsonObject{{QStringLiteral("kind"), origin}});
  } else {
    wcs.insert(QStringLiteral("origin"), QJsonObject{{QStringLiteral("kind"), QStringLiteral("stock")},
                                                     {QStringLiteral("corner"), origin}});
  }
  // The axes' picks with their occurrences (`z_occurrence`, `x_occurrence`).
  if (!state.items(QStringLiteral("z")).isEmpty()) {
    const SelectionItem& z = state.items(QStringLiteral("z")).first();
    wcs.insert(QStringLiteral("z"), z.reference());
    wcs = withOccurrence(wcs, z.occurrence, "z_occurrence");
  }
  if (!state.items(QStringLiteral("x")).isEmpty()) {
    const SelectionItem& x = state.items(QStringLiteral("x")).first();
    wcs.insert(QStringLiteral("x"), x.reference());
    wcs = withOccurrence(wcs, x.occurrence, "x_occurrence");
  }
  setup.insert(QStringLiteral("wcs"), wcs);
  setup.insert(QStringLiteral("work_offset"), std::clamp(state.choice(QStringLiteral("work_offset")).toInt(), 1, 6));
  const QJsonValue safe = value("safe_height", ValueKind::Length, MainWindow::tr("Safe Height"));
  if (!safe.isNull()) {
    setup.insert(QStringLiteral("safe_height"), safe);
  }
  const QString machine = state.choice(QStringLiteral("machine"));
  if (machine.isEmpty() || machine == kNoMachine) {
    if (edit) {
      setup.insert(QStringLiteral("machine"), QJsonValue(QJsonValue::Null));
    }
  } else {
    setup.insert(QStringLiteral("machine"), machine);
  }
  const QString dialect = state.choice(QStringLiteral("dialect"));
  if (dialect.isEmpty() || dialect == kMachineDialect) {
    if (edit) {
      setup.insert(QStringLiteral("dialect"), QJsonValue(QJsonValue::Null));
    }
  } else {
    setup.insert(QStringLiteral("dialect"), dialect);
  }
  // The post settings as kept (arcs, line numbers, …), the units chosen.
  QJsonObject post = state.object(QStringLiteral("post"));
  post.insert(QStringLiteral("units"), state.choice(QStringLiteral("units")) == QStringLiteral("inches")
                                           ? QStringLiteral("inches")
                                           : QStringLiteral("millimetres"));
  setup.insert(QStringLiteral("post"), post);
  setup.insert(QStringLiteral("probe_work_zero"),
               effectiveDialect(state) == QStringLiteral("millenniumos") && state.checked(QStringLiteral("probe")));
  // A lathe's own values (mitcad#1869): the stock's bore and the program
  // number, kept with the other values of an edited setup's lathe.
  if (onLatheMachine(state)) {
    QJsonObject lathe = state.object(QStringLiteral("edited")).value(QStringLiteral("lathe")).toObject();
    lathe.remove(QStringLiteral("stock_bore"));
    lathe.remove(QStringLiteral("program_number"));
    lathe.remove(QStringLiteral("origin_z"));
    // Origin Z (mitcad#2761), written only when it is not a plain zero ("0",
    // "0 mm"): an expression, even one that is 0 now, is kept.
    static const QRegularExpression plainZero(QStringLiteral(R"(^\s*[+-]?(0+(\.0*)?|\.0+)\s*([A-Za-z]+|")?\s*$)"));
    const QJsonValue originZ = value("origin_z", ValueKind::Length, MainWindow::tr("Origin Z"));
    if (!originZ.isNull() && !plainZero.match(originZ.toString()).hasMatch()) {
      lathe.insert(QStringLiteral("origin_z"), originZ);
    }
    const QJsonValue bore = value("stock_bore", ValueKind::Length, MainWindow::tr("Stock Bore"));
    if (!bore.isNull()) {
      lathe.insert(QStringLiteral("stock_bore"), bore);
    }
    // The bar's size (mitcad#2550), with the stock around the bodies only:
    // a stock body keeps its own size.
    const std::pair<const char*, QString> bar[] = {{"stock_diameter", MainWindow::tr("Bar Diameter")},
                                                   {"stock_length", MainWindow::tr("Bar Length")}};
    for (const auto& [key, label] : bar) {
      lathe.remove(QLatin1String(key));
      if (state.choice(QStringLiteral("stock")) != QStringLiteral("body")) {
        const QJsonValue size = value(key, ValueKind::Length, label);
        if (!size.isNull()) {
          lathe.insert(QLatin1String(key), size);
        }
      }
    }
    const QJsonValue number = value("program_number", ValueKind::Unitless, MainWindow::tr("Program Number"));
    if (!number.isNull()) {
      lathe.insert(QStringLiteral("program_number"), static_cast<int>(std::lround(number.toDouble())));
    }
    // The spun target (mitcad#2629): written only when on.
    if (state.checked(QStringLiteral("spun_target"))) {
      lathe.insert(QStringLiteral("spun_target"), true);
    } else {
      lathe.remove(QStringLiteral("spun_target"));
    }
    // Reverse Z (mitcad#2763): written only when on.
    if (state.checked(QStringLiteral("reverse_z"))) {
      lathe.insert(QStringLiteral("reverse_z"), true);
    } else {
      lathe.remove(QStringLiteral("reverse_z"));
    }
    // The hand-over to the sub-spindle (mitcad#2319), its values kept.
    if (machineHasSub(state) && state.checked(QStringLiteral("hand_over"))) {
      lathe.insert(QStringLiteral("hand_over"), lathe.value(QStringLiteral("hand_over")).toObject());
    } else {
      lathe.remove(QStringLiteral("hand_over"));
    }
    // Manual G-code (mitcad#2506): every block of the panel's list in its
    // order, each with its name, its place and its lines.
    const QJsonArray manual = cam::manualCodeOf(state, why, input);
    if (manual.isEmpty()) {
      lathe.remove(QStringLiteral("manual_code"));
    } else {
      lathe.insert(QStringLiteral("manual_code"), manual);
    }
    setup.insert(QStringLiteral("lathe"), lathe);
  } else if (edit) {
    setup.insert(QStringLiteral("lathe"), QJsonValue(QJsonValue::Null));
  }
  if (!why->isEmpty()) {
    return {};
  }
  return setup;
}

// The fields of cam_operation_add's `operation` (and cam_operation_edit's
// changes) of `type` from its panel; empty with `why` when not complete.
QJsonObject operationFields(const CommandState& state, const QString& type, QString* why, QString* input) {
  const bool edit = editing(state);
  const bool drill = type == QStringLiteral("drill");
  const bool contour = type == QStringLiteral("contour");
  const bool surface = machinesSurfaces(type);
  const bool raster = type == QStringLiteral("raster_finish");
  const bool roughing = type == QStringLiteral("roughing_3d");
  QJsonObject op;
  const QString name = state.text(QStringLiteral("name")).trimmed();
  if (!name.isEmpty()) {
    op.insert(QStringLiteral("name"), name);
  }
  QJsonObject kind{{QStringLiteral("type"), type}};
  if (contour) {
    kind.insert(QStringLiteral("side"), state.choice(QStringLiteral("side")));
  } else if (drill) {
    kind.insert(QStringLiteral("peck"), state.checked(QStringLiteral("peck")));
    kind.insert(QStringLiteral("canned_cycle"), state.checked(QStringLiteral("canned")));
  } else if (type == QStringLiteral("rest")) {
    const QString from = state.choice(QStringLiteral("from_tool"));
    if (!from.isEmpty()) {
      kind.insert(QStringLiteral("from_tool"), from.toInt());
    }
  } else if (roughing && state.checked(QStringLiteral("adaptive"))) {
    kind.insert(QStringLiteral("adaptive"), true);
  }
  op.insert(QStringLiteral("kind"), kind);
  // A tool the operation's generator takes (mitcad#2590).
  const QString toolWhy = toolProblem(state, type);
  if (!toolWhy.isEmpty()) {
    *why = toolWhy;
    *input = QStringLiteral("tool");
    return {};
  }
  op.insert(QStringLiteral("tool"), state.choice(QStringLiteral("tool")).toInt());
  const Selection& picks = state.items(QStringLiteral("geometry"));
  // A sketch text loaded with an operation (mitcad#2588): the panel's
  // message says what to do, as a click on one does.
  if (std::any_of(picks.begin(), picks.end(), isSketchText)) {
    *why = sketchTextRefusal();
    *input = QStringLiteral("geometry");
    return {};
  }
  QJsonArray inputs = camInputs(picks, drill);
  // The bodies a 3-axis operation machines (none: the setup's), each in
  // its occurrence; its picks are its boundary (none: the stock).
  if (surface) {
    for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
      inputs.append(withOccurrence(
          QJsonObject{{QStringLiteral("kind"), QStringLiteral("body")}, {QStringLiteral("body"), item.owner}},
          item.occurrence));
    }
  }
  if (inputs.isEmpty() && !surface) {
    if (type != QStringLiteral("facing")) {
      *why = drill ? MainWindow::tr("Pick the holes: points, vertices, round edges or holes' faces.")
                   : MainWindow::tr("Pick what to cut: faces, sketch profiles, edges or sketch curves.");
      *input = QStringLiteral("geometry");
      return {};
    }
    inputs.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("stock")}});
  }
  op.insert(QStringLiteral("inputs"), inputs);
  const auto value = [&](const char* id, ValueKind valueKind, const QString& label) {
    QString problem;
    const QJsonValue v = camValue(state, QString::fromLatin1(id), valueKind, label, &problem);
    if (!problem.isEmpty() && why->isEmpty()) {
      *why = problem;
      *input = QString::fromLatin1(id);
    }
    return v;
  };
  // An object of the values given; an edit sends it whole (its empty
  // values back to their defaults).
  const auto group = [&](const char* key, std::initializer_list<std::pair<const char*, std::pair<ValueKind, QString>>> fields) {
    QJsonObject out;
    for (const auto& [id, about] : fields) {
      const QJsonValue v = value(id, about.first, about.second);
      if (!v.isNull()) {
        out.insert(QLatin1String(id), v);
      }
    }
    if (!out.isEmpty() || edit) {
      op.insert(QLatin1String(key), out);
    }
  };
  group("depths", {{"top", {ValueKind::Length, MainWindow::tr("Top")}},
                   {"bottom", {ValueKind::Length, MainWindow::tr("Bottom")}},
                   {"step_down", {ValueKind::Length, MainWindow::tr("Step Down")}}});
  if ((contour || drill) && editingLegacyAutoBottom(state) &&
      state.checked(QStringLiteral("auto_bottom_from_selection"))) {
    op.insert(QStringLiteral("auto_bottom_from_selection"), true);
  }
  group("heights", {{"clearance", {ValueKind::Length, MainWindow::tr("Clearance Height")}},
                    {"retract", {ValueKind::Length, MainWindow::tr("Retract Height")}}});
  group("cutting", {{"spindle_rpm", {ValueKind::Unitless, MainWindow::tr("Spindle Speed (rpm)")}},
                    {"feed", {ValueKind::Length, MainWindow::tr("Feed per Minute")}},
                    {"plunge_feed", {ValueKind::Length, MainWindow::tr("Plunge Feed per Minute")}}});
  const auto optional = [&](const char* id, bool used, const QString& label) {
    const QJsonValue v = used ? value(id, ValueKind::Length, label) : QJsonValue(QJsonValue::Null);
    if (!v.isNull() || edit) {
      op.insert(QLatin1String(id), v);
    }
  };
  optional("stepover", type == QStringLiteral("facing") || clears(type) || roughing || raster,
           MainWindow::tr("Stepover"));
  optional("stock_to_leave", contour || clears(type) || surface, MainWindow::tr("Stock to Leave"));
  if (!drill && !raster) {
    op.insert(QStringLiteral("direction"), state.choice(QStringLiteral("direction")));
  }
  // The finishing kinds' angles: the passes' direction and the slope that
  // splits the surfaces between them (left out: every slope).
  if (surface && !roughing) {
    QJsonObject finish = op.value(QStringLiteral("kind")).toObject();
    if (raster) {
      const QJsonValue passAngle = value("angle", ValueKind::Angle, MainWindow::tr("Pass Angle"));
      if (!passAngle.isNull()) {
        finish.insert(QStringLiteral("angle"), passAngle);
      }
    }
    const QJsonValue slope =
        value("slope", ValueKind::Angle, raster ? MainWindow::tr("Steepest Slope") : MainWindow::tr("Shallowest Slope"));
    if (!slope.isNull()) {
      finish.insert(QStringLiteral("slope"), slope);
    }
    op.insert(QStringLiteral("kind"), finish);
  }
  op.insert(QStringLiteral("spindle"), state.choice(QStringLiteral("spindle")));
  op.insert(QStringLiteral("coolant"), state.choice(QStringLiteral("coolant")));
  if (contour || clears(type) || roughing) {
    const QString entry = state.choice(QStringLiteral("entry"));
    QJsonObject out{{QStringLiteral("kind"), entry.isEmpty() ? QStringLiteral("plunge") : entry}};
    if (entry == QStringLiteral("ramp")) {
      out.insert(QStringLiteral("angle"), value("ramp_angle", ValueKind::Angle, MainWindow::tr("Ramp Angle")));
    } else if (entry == QStringLiteral("helix")) {
      out.insert(QStringLiteral("angle"), value("helix_angle", ValueKind::Angle, MainWindow::tr("Helix Angle")));
      const QJsonValue radius = value("helix_radius", ValueKind::Length, MainWindow::tr("Helix Radius"));
      if (!radius.isNull()) {
        out.insert(QStringLiteral("radius"), radius);
      }
    }
    op.insert(QStringLiteral("entry"), out);
  } else if (edit) {
    op.insert(QStringLiteral("entry"), QJsonValue(QJsonValue::Null));
  }
  if (contour && state.checked(QStringLiteral("tabs"))) {
    const QJsonValue count = value("tab_count", ValueKind::Unitless, MainWindow::tr("Tab Count"));
    op.insert(QStringLiteral("tabs"),
              QJsonObject{{QStringLiteral("count"), std::max(1, static_cast<int>(std::lround(count.toDouble(4))))},
                          {QStringLiteral("width"), value("tab_width", ValueKind::Length, MainWindow::tr("Tab Width"))},
                          {QStringLiteral("height"), value("tab_height", ValueKind::Length, MainWindow::tr("Tab Height"))}});
  } else if (edit) {
    op.insert(QStringLiteral("tabs"), QJsonValue(QJsonValue::Null));
  }
  if (contour && state.checked(QStringLiteral("lead"))) {
    op.insert(QStringLiteral("lead"),
              QJsonObject{{QStringLiteral("radius"), value("lead_radius", ValueKind::Length, MainWindow::tr("Lead Radius"))}});
  } else if (edit) {
    op.insert(QStringLiteral("lead"), QJsonValue(QJsonValue::Null));
  }
  // Where a live tool cuts on a lathe with a C axis (mitcad#2067): the
  // face, or the diameter (its top, bottom and heights diameters there).
  if (cutsLive(type) && setupMills(state)) {
    op.insert(QStringLiteral("live"), liveOnDiameter(state) ? QStringLiteral("diameter")
                                      : liveOnPlane(state)  ? QStringLiteral("plane")
                                                            : QStringLiteral("face"));
  } else if (edit) {
    op.insert(QStringLiteral("live"), QJsonValue(QJsonValue::Null));
  }
  // A plane's angles (mitcad#2319); none: from the picks.
  if (cutsLive(type) && liveOnPlane(state)) {
    const QJsonValue c = value("plane_c", ValueKind::Angle, MainWindow::tr("C Angle"));
    const QJsonValue b = value("plane_b", ValueKind::Angle, MainWindow::tr("B Angle"));
    QJsonObject plane;
    if (!c.isNull()) {
      plane.insert(QStringLiteral("c"), c);
    }
    if (!b.isNull()) {
      plane.insert(QStringLiteral("b"), b);
    }
    op.insert(QStringLiteral("plane"), plane.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(plane));
  } else if (edit) {
    op.insert(QStringLiteral("plane"), QJsonValue(QJsonValue::Null));
  }
  // The part's back on the sub-spindle, after the setup's hand-over
  // (mitcad#2375).
  const bool sub = cutsLive(type) && setupMills(state) && setupHandsOver(state) &&
                   state.checked(QStringLiteral("sub_spindle"));
  if (sub || edit) {
    op.insert(QStringLiteral("sub_spindle"), sub);
  }
  if (!why->isEmpty()) {
    return {};
  }
  return op;
}

// The depth an empty Bottom gives the operation the panel defines, as the
// model resolves it for Generate (cam_auto_bottom, mitcad#2792); empty
// when the inputs are not complete or the picks give no depth.
QString autoBottomValue(const CommandState& state, const QString& type, const CommandContext& context) {
  QString why;
  QString input;
  const QJsonObject fields = operationFields(state, type, &why, &input);
  if (!why.isEmpty() || fields.isEmpty()) {
    return {};
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("cam_auto_bottom")},
                      {QStringLiteral("setup"), state.choice(QStringLiteral("setup")).toInt()},
                      {QStringLiteral("operation"), fields}};
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    request.insert(QStringLiteral("edited"), idOf(edited));
  }
  QJsonObject answer;
  try {
    answer = context.queryObject(request);
  } catch (...) {
    return {};
  }
  const QJsonValue bottom = answer.value(QStringLiteral("resolved_bottom"));
  return bottom.isDouble() ? cmd::lengthText(bottom.toDouble(), context) : QString();
}

} // namespace

// ---------------------------------------------------------------------------
// Registration

void MainWindow::registerCamCommands() {
  m_registry->add(camSetupCommand());
  for (const OperationKind& kind : kOperationKinds) {
    m_registry->add(camOperationCommand(QString::fromLatin1(kind.type)));
  }
  // Turning on a lathe (mitcad#1869, cam/MainWindowCamTurning.cpp).
  registerCamTurningCommands();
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
  const auto hasSetups = [this] { return !m_snapshot.camSetups.isEmpty(); };
  CommandDef generate = action("make.cam_generate", tr("Generate"), "cnc-generate",
                               tr("Computes the toolpaths of the setups' operations"),
                               [this] { generateCam(0); });
  generate.enabled = hasSetups;
  generate.keywords = {QStringLiteral("cam"), QStringLiteral("cnc"), QStringLiteral("toolpath"),
                       QStringLiteral("generate"), QStringLiteral("compute")};
  m_registry->add(generate);
  CommandDef simulate = action("make.cam_simulate", tr("Simulate"), "cnc-simulate",
                               tr("Plays a setup's toolpaths back with the tool drawn where it is"),
                               [this] { simulateCam(0); });
  simulate.enabled = hasSetups;
  simulate.keywords = {QStringLiteral("cam"), QStringLiteral("cnc"), QStringLiteral("toolpath"),
                       QStringLiteral("playback"), QStringLiteral("simulation")};
  m_registry->add(simulate);
  CommandDef post = action("make.cam_post", tr("Post Process…"), "cnc-post",
                           tr("Writes a setup's program as G-code for its machine's controller"),
                           [this] { postProcessCam(0); });
  post.enabled = hasSetups;
  post.keywords = {QStringLiteral("cam"),  QStringLiteral("cnc"),   QStringLiteral("g-code"), QStringLiteral("gcode"),
                   QStringLiteral("post"), QStringLiteral("grbl"),  QStringLiteral("nc"),     QStringLiteral("program"),
                   QStringLiteral("export")};
  m_registry->add(post);
  CommandDef machines = action("make.cam_machines", tr("Machines and Tools…"), "cnc-machines",
                               tr("Edits the design's CNC machines and their tool libraries"),
                               [this] { openCamMachines(); });
  machines.keywords = {QStringLiteral("cam"),  QStringLiteral("cnc"),     QStringLiteral("machine"),
                       QStringLiteral("tool"), QStringLiteral("library"), QStringLiteral("end mill"),
                       QStringLiteral("router")};
  m_registry->add(machines);
}

QJsonObject MainWindow::camPanelData() const {
  QJsonArray setups;
  for (const QJsonValue& value : m_snapshot.camSetups) {
    const QJsonObject setup = value.toObject();
    // The lathe's part too: its hand-over shows the panels' On the
    // sub-spindle (mitcad#2319, mitcad#2375). Its operations' order on the
    // spindles, for the panels' note on one on the main spindle after the
    // sub-spindle's (mitcad#2392).
    QJsonArray operations;
    for (const QJsonValue& entry : setup.value(QStringLiteral("operations")).toArray()) {
      const QJsonObject op = entry.toObject();
      // Its name for the setup panel's manual G-code place (mitcad#2506).
      operations.append(QJsonObject{{QStringLiteral("id"), idOf(op)},
                                    {QStringLiteral("name"), str(op, "name")},
                                    {QStringLiteral("sub_spindle"), op.value(QStringLiteral("sub_spindle")).toBool()},
                                    {QStringLiteral("suppressed"), op.value(QStringLiteral("suppressed")).toBool()}});
    }
    setups.append(QJsonObject{{QStringLiteral("id"), idOf(setup)},
                              {QStringLiteral("name"), str(setup, "name")},
                              {QStringLiteral("machine"), str(setup, "machine")},
                              {QStringLiteral("lathe"), setup.value(QStringLiteral("lathe"))},
                              {QStringLiteral("operations"), operations}});
  }
  QJsonArray machines;
  QJsonArray dialects;
  try {
    machines = query({{QStringLiteral("query"), QStringLiteral("cam_machines")}})
                   .toObject()
                   .value(QStringLiteral("machines"))
                   .toArray();
    dialects = query({{QStringLiteral("query"), QStringLiteral("cam_dialects")}})
                   .toObject()
                   .value(QStringLiteral("dialects"))
                   .toArray();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM machines not read: %1").arg(QString::fromUtf8(e.what()));
  }
  return {{QStringLiteral("setups"), setups},
          {QStringLiteral("machines"), machines},
          {QStringLiteral("dialects"), dialects},
          {QStringLiteral("current"), camDefaultSetup()}};
}

int MainWindow::camDefaultSetup() const {
  if (m_camCurrentSetup > 0 && !m_snapshot.camSetup(m_camCurrentSetup).isEmpty()) {
    return m_camCurrentSetup;
  }
  return m_snapshot.camSetups.isEmpty() ? 0 : idOf(m_snapshot.camSetups.last().toObject());
}

// ---------------------------------------------------------------------------
// New Setup

CommandDef MainWindow::camSetupCommand() {
  CommandDef def;
  def.id = QStringLiteral("make.cam_setup");
  def.name = tr("New Setup");
  def.icon = QStringLiteral("cnc-setup");
  def.tooltip = tr("Adds a CNC setup: the bodies, the stock, the work zero and the machine");
  def.keywords = {QStringLiteral("cam"),   QStringLiteral("cnc"),       QStringLiteral("setup"),
                  QStringLiteral("stock"), QStringLiteral("work zero"), QStringLiteral("wcs"),
                  QStringLiteral("mill"),  QStringLiteral("router"),    QStringLiteral("g54")};
  // An edit logs "Editing CAM setup Setup 1 with New Setup".
  def.editedKind = QStringLiteral("CAM setup");
  // The default machine for new setups (mitcad#2805): copied into a design
  // without a copy of it before the panel opens (runsAtOnce runs for New
  // Setup only, never for an edit), then the panel opens; what could not be
  // done goes to the panel's note.
  const auto defaultMachineNotice = std::make_shared<QString>();
  def.runsAtOnce = [this, defaultMachineNotice] {
    *defaultMachineNotice = addDefaultCamMachine();
    return false;
  };
  const auto around =[](const CommandState& state) { return state.choice(QStringLiteral("stock")) != QStringLiteral("body"); };
  const auto onBody = [](const CommandState& state) { return state.choice(QStringLiteral("stock")) == QStringLiteral("body"); };
  const auto atPoint = [](const CommandState& state) {
    return state.choice(onLatheMachine(state) ? QStringLiteral("lathe_origin") : QStringLiteral("origin")) ==
           QStringLiteral("point");
  };
  const auto onLathe = [](const CommandState& state) { return onLatheMachine(state); };
  const auto onMill = [](const CommandState& state) { return !onLatheMachine(state); };
  // A lathe's work zero along its spindle axis.
  const Choices latheOrigins = {
      {QStringLiteral("part_front"), QStringLiteral("Front of the part")},
      {QStringLiteral("stock_front"), QStringLiteral("Front of the stock")},
      {QStringLiteral("part_back"), QStringLiteral("Back of the part")},
      {QStringLiteral("point"), QStringLiteral("A point or face picked")},
  };
  const Choices origins = {
      {QStringLiteral("top_front_left"), QStringLiteral("Stock top, front left corner")},
      {QStringLiteral("top_front_right"), QStringLiteral("Stock top, front right corner")},
      {QStringLiteral("top_back_left"), QStringLiteral("Stock top, back left corner")},
      {QStringLiteral("top_back_right"), QStringLiteral("Stock top, back right corner")},
      {QStringLiteral("top_center"), QStringLiteral("Middle of the stock's top")},
      {QStringLiteral("bottom_front_left"), QStringLiteral("Stock bottom, front left corner")},
      {QStringLiteral("bottom_center"), QStringLiteral("Middle of the stock's bottom")},
      {QStringLiteral("point"), QStringLiteral("A point picked")},
  };
  // The work offsets by their codes, the same in every language; listed
  // for the catalogues as the other fixed choices are (CommandPanel's
  // choiceLabel looks them up in the "Choice" context).
  static const char* const kWorkOffsets[] = {
      QT_TRANSLATE_NOOP("Choice", "G54"), QT_TRANSLATE_NOOP("Choice", "G55"), QT_TRANSLATE_NOOP("Choice", "G56"),
      QT_TRANSLATE_NOOP("Choice", "G57"), QT_TRANSLATE_NOOP("Choice", "G58"), QT_TRANSLATE_NOOP("Choice", "G59"),
  };
  Choices offsets;
  for (int g = 1; g <= 6; ++g) {
    offsets.append(qMakePair(QString::number(g), QString::fromLatin1(kWorkOffsets[g - 1])));
  }
  def.inputs = {
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: Setup and a number")),
      selectionInput(QStringLiteral("bodies"), tr("Bodies"), SelectKind::Body, 0, 0)
          .withTooltip(tr("The bodies it machines; none: every body")),
      choiceInput(QStringLiteral("stock"), tr("Stock"),
                  {{QStringLiteral("around"), QStringLiteral("Around the bodies")}, {QStringLiteral("body"), QStringLiteral("A body")}},
                  QStringLiteral("around"))
          .withHeading(tr("Stock")),
      valueInput(QStringLiteral("side"), tr("Side Margin"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("Stock added on the four sides of the bodies; on a lathe, on the radius"))
          .withVisible([around](const CommandState& state) { return around(state) && !hasBarSize(state, "stock_diameter"); }),
      valueInput(QStringLiteral("top"), tr("Top Margin"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("Stock added above the bodies; on a lathe, in front of the part's face"))
          .withVisible(around),
      valueInput(QStringLiteral("bottom"), tr("Bottom Margin"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("Stock added below the bodies; on a lathe, behind the part towards the chuck"))
          .withVisible([around](const CommandState& state) { return around(state) && !hasBarSize(state, "stock_length"); }),
      // A lathe's bar of a given size (mitcad#2550), with the stock around
      // the bodies: its diameter and length in place of the side and
      // bottom margins.
      valueInput(QStringLiteral("stock_diameter"), tr("Bar Diameter"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Part + side margin"); })
          .withTooltip(tr("The stock bar's diameter, in place of the side margin"))
          .withVisible([around](const CommandState& state) { return around(state) && onLatheMachine(state); }),
      valueInput(QStringLiteral("stock_length"), tr("Bar Length"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Part + margins"); })
          .withTooltip(tr("The stock bar's length from its face towards the chuck, in place of the bottom margin"))
          .withVisible([around](const CommandState& state) { return around(state) && onLatheMachine(state); }),
      selectionInput(QStringLiteral("stock_body"), tr("Stock Body"), SelectKind::Body, 0, 1)
          .withTooltip(tr("A body of the design that is the stock"))
          .withVisible(onBody),
      // A lathe's stock bore (mitcad#1869), a tube or a drilled hole in
      // either kind of stock.
      valueInput(QStringLiteral("stock_bore"), tr("Stock Bore"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Solid bar"); })
          .withTooltip(tr("The diameter of the stock's hole: a tube or a drilled hole"))
          .withVisible(onLathe),
      choiceInput(QStringLiteral("origin"), tr("Work Zero"), origins, QStringLiteral("top_front_left"))
          .withHeading(tr("Work Zero"))
          .withTooltip(tr("Where X, Y and Z are zero for the machine"))
          .withVisible(onMill),
      choiceInput(QStringLiteral("lathe_origin"), tr("Work Zero"), latheOrigins, QStringLiteral("part_front"))
          .withHeading(tr("Work Zero"))
          .withTooltip(tr("Where Z is zero along the spindle axis; X is zero on the axis"))
          .withVisible(onLathe),
      selectionInput(QStringLiteral("origin_point"), tr("Zero Point"),
                     SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Point | SelectKind::Edge |
                         SelectKind::Face | SelectKind::Plane,
                     0, 1)
          .withAccepts([](const SelectionItem& item) {
            return item.kind != SelectKind::Face || item.geometry == QStringLiteral("plane");
          })
          .withTooltip(tr("A vertex, a point or a circular edge's center; on a lathe also a flat face across the axis"))
          .withVisible(atPoint),
      valueInput(QStringLiteral("origin_z"), tr("Origin Z"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("The Z the work zero's place has: 0 makes it Z 0; -50 puts Z 0 50 mm in front of it"))
          .withVisible(onLathe),
      selectionInput(QStringLiteral("z"), tr("Z Axis"),
                     SelectKind::Face | SelectKind::Plane | SelectKind::Axis | SelectKind::Edge, 0, 1)
          .withAccepts([](const SelectionItem& item) {
            return item.kind != SelectKind::Face || item.geometry == QStringLiteral("plane") ||
                   item.geometry == QStringLiteral("cylinder");
          })
          .withTooltip(tr("A planar face, a plane or an axis the tool points along; none: the design's Z")),
      // A lathe's Z the other way along the spindle axis (mitcad#2763): a
      // second operation from the part's other end.
      checkInput(QStringLiteral("reverse_z"), tr("Reverse Z"))
          .withTooltip(tr("Turns the part from its other end, as after turning it round in the chuck"))
          .withVisible(onLathe),
      selectionInput(QStringLiteral("x"), tr("X Axis"), SelectKind::Edge | SelectKind::Axis, 0, 1)
          .withTooltip(tr("A straight edge or an axis along X; none: the plane's own")),
      choiceInput(QStringLiteral("work_offset"), tr("Work Offset"), offsets, QStringLiteral("1"))
          .withTooltip(tr("The controller's work coordinate system the program uses")),
      valueInput(QStringLiteral("safe_height"), tr("Safe Height"), ValueKind::Length, QStringLiteral("15 mm"))
          .withTooltip(tr("How far above the stock the tool travels and changes")),
      choiceInput(QStringLiteral("machine"), tr("Machine"), {}, kNoMachine)
          .withChoices([](const CommandState& state) { return machineChoices(camData(state)); })
          .withHeading(tr("Machine"))
          .withTooltip(tr("The machine with the tools; Machines and Tools… adds one")),
      // Why the default machine for new setups is not chosen (mitcad#2805):
      // gone from your library, or the copy refused; a warning.
      noteInput(
          QStringLiteral("default_machine_note"),
          [](const CommandState& state) {
            InputNote note;
            note.notice = state.text(QStringLiteral("default_machine_notice"));
            note.noticeLevel = NoticeLevel::Warning;
            return note;
          },
          [](int, const CommandState&, const CommandContext&) {})
          .withVisible([](const CommandState& state) {
            return !state.text(QStringLiteral("default_machine_notice")).isEmpty();
          }),
      choiceInput(QStringLiteral("dialect"), tr("Controller"), {}, kMachineDialect)
          .withChoices([](const CommandState& state) { return dialectChoices(camData(state)); })
          .withTooltip(tr("The G-code the program is written in")),
      choiceInput(QStringLiteral("units"), tr("Program Units"),
                  {{QStringLiteral("millimetres"), QStringLiteral("Millimeters")}, {QStringLiteral("inches"), QStringLiteral("Inches")}},
                  QStringLiteral("millimetres"))
          .withTooltip(tr("The units of the written program")),
      checkInput(QStringLiteral("probe"), tr("Probe the work zero first"))
          .withTooltip(tr("The program starts by probing the work zero on the stock"))
          .withVisible([](const CommandState& state) { return effectiveDialect(state) == QStringLiteral("millenniumos"); }),
      // A lathe's own values (mitcad#1869).
      valueInput(QStringLiteral("program_number"), tr("Program Number"), ValueKind::Unitless, QString())
          .withHeading(tr("Lathe"))
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("1000"); })
          .withTooltip(tr("The number the lathe's control keeps the program under"))
          .withVisible(onLathe),
      // The bodies spun about the spindle axis as the turned profile
      // (mitcad#2629): the material live tools mill afterwards is left.
      checkInput(QStringLiteral("spun_target"), tr("Spun target"))
          .withTooltip(tr("Turns to the bodies spun about the axis, leaving features at any angle for milling"))
          .withVisible(onLathe),
      // The sub-spindle taking the part over (mitcad#2319).
      checkInput(QStringLiteral("hand_over"), tr("Hand over to the sub-spindle"))
          .withTooltip(tr("The sub-spindle grips the part before it is parted off and turns its back"))
          .withVisible([](const CommandState& state) { return machineHasSub(state); }),
      // Manual G-code between the operations (mitcad#2506): blocks in their
      // order, each with its name, the operation it follows and its lines.
      listInput(cam::manualList(), tr("Manual G-code"),
                {textInput(cam::manualName(), tr("Name"))
                     .withTooltip(tr("Written in the comment before the block; empty: Manual G-code")),
                 choiceInput(cam::manualAfter(), tr("After"), {}, cam::programStart())
                     .withChoices([](const CommandState& row) { return manualPlacesOf(row); })
                     .withTooltip(tr("The operation the block follows in the program")),
                 textInput(cam::manualText(), tr("G-code"))
                     .withMultiLine()
                     .withTooltip(tr("Written line by line as it is, neither simulated nor read back"))},
                tr("Add Manual G-code"), tr("Block %1"), 0)
          .withOrderedRows()
          .withTooltip(tr("G-code of your own between the operations, such as pulling the bar after parting off"))
          .withVisible(onLathe),
      noteInput(
          QStringLiteral("manual_note"),
          [](const CommandState&) {
            InputNote note;
            note.text = MainWindow::tr(
                "Manual code: not simulated, not read back. Before it the program stops the coolant and the "
                "spindle and takes the tool to its change position; after it the program sets the modes, the "
                "work offset, the next tool and its spindle again.");
            return note;
          },
          [](int, const CommandState&, const CommandContext&) {})
          .withVisible([](const CommandState& state) { return hasManual(state); }),
  };
  def.init = [this, defaultMachineNotice](CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("cam"), camPanelData());
    m_camPanelSetup = 0; // a new setup
    m_camPanelOpen = true;
    state.setText(QStringLiteral("default_machine_notice"), std::exchange(*defaultMachineNotice, QString()));
    // The design's copy of the default machine for new setups (mitcad#2805),
    // else its first machine, its only one usually (an edit's load then sets
    // the setup's own).
    const Choices machinesNow = machineChoices(camData(state));
    const QString preferred = defaultMachineIn(camData(state).value(QStringLiteral("machines")).toArray());
    state.setChoice(QStringLiteral("machine"), !preferred.isEmpty()      ? preferred
                                               : machinesNow.size() > 1 ? machinesNow.at(1).first
                                                                        : kNoMachine);
    qInfo().noquote() << QStringLiteral("CAM setup panel: machine %1").arg(state.choice(QStringLiteral("machine")));
  };
  def.modelChanged = [this](CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("cam"), camPanelData());
  };
  def.load = [this](const QJsonObject& setup, CommandState& state, const CommandContext& context) {
    state.setObject(QStringLiteral("edited"), setup);
    m_camPanelSetup = idOf(setup); // an edit: load without init
    m_camPanelOpen = true;
    state.setObject(QStringLiteral("cam"), camPanelData());
    state.setObject(QStringLiteral("post"), setup.value(QStringLiteral("post")).toObject());
    state.setText(QStringLiteral("name"), str(setup, "name"));
    // Each body in its occurrence: the id alone, or {body, occurrence}.
    Selection bodies;
    for (const QJsonValue& body : setup.value(QStringLiteral("bodies")).toArray()) {
      const QJsonObject placed = body.toObject();
      bodies.append(body.isString() ? SelectionItem{SelectKind::Body, body.toString(), QString(), QString()}
                                    : SelectionItem{SelectKind::Body, str(placed, "body"), QString(), QString(),
                                                    str(placed, "occurrence")});
    }
    state.setItems(QStringLiteral("bodies"), bodies);
    const QJsonObject stock = setup.value(QStringLiteral("stock")).toObject();
    if (str(stock, "kind") == QStringLiteral("body")) {
      state.setChoice(QStringLiteral("stock"), QStringLiteral("body"));
      state.setItems(QStringLiteral("stock_body"), {SelectionItem{SelectKind::Body, str(stock, "body"), QString(),
                                                                  QString(), str(stock, "occurrence")}});
    } else {
      state.setChoice(QStringLiteral("stock"), QStringLiteral("around"));
      for (const char* key : {"side", "top", "bottom"}) {
        loadCamValue(state, QString::fromLatin1(key), stock.value(QLatin1String(key)), ValueKind::Length, context);
      }
    }
    const QJsonObject wcs = setup.value(QStringLiteral("wcs")).toObject();
    const QJsonObject origin = wcs.value(QStringLiteral("origin")).toObject();
    // A lathe's choice: its own kind, the point, else the part's front (what
    // a stock point gives on a lathe).
    const QString kind = str(origin, "kind");
    const bool latheKind = kind == QStringLiteral("part_front") || kind == QStringLiteral("stock_front") ||
                           kind == QStringLiteral("part_back") || kind == QStringLiteral("point");
    state.setChoice(QStringLiteral("lathe_origin"), latheKind ? kind : QStringLiteral("part_front"));
    if (kind == QStringLiteral("point")) {
      state.setChoice(QStringLiteral("origin"), QStringLiteral("point"));
      const SelectionItem point =
          camItemOf(origin.value(QStringLiteral("at")), str(origin, "occurrence"), context);
      if (point.isValid()) {
        state.setItems(QStringLiteral("origin_point"), {point});
      }
    } else {
      const QString corner = str(origin, "corner");
      state.setChoice(QStringLiteral("origin"), corner.isEmpty() ? QStringLiteral("top_front_left") : corner);
    }
    for (const char* axis : {"z", "x"}) {
      const QString occurrenceKey = QString::fromLatin1(axis) + QStringLiteral("_occurrence");
      const SelectionItem item = camItemOf(wcs.value(QLatin1String(axis)),
                                           wcs.value(occurrenceKey).toString(), context);
      if (item.isValid()) {
        state.setItems(QString::fromLatin1(axis), {item});
      }
    }
    state.setChoice(QStringLiteral("work_offset"), QString::number(setup.value(QStringLiteral("work_offset")).toInt(1)));
    loadCamValue(state, QStringLiteral("safe_height"), setup.value(QStringLiteral("safe_height")), ValueKind::Length,
                 context);
    const QString machine = str(setup, "machine");
    state.setChoice(QStringLiteral("machine"), machine.isEmpty() ? kNoMachine : machine);
    // The setup's own machine, never the default for new setups (mitcad#2805).
    qInfo().noquote() << QStringLiteral("CAM setup panel: editing on machine %1")
                             .arg(state.choice(QStringLiteral("machine")));
    const QString dialect = str(setup, "dialect");
    state.setChoice(QStringLiteral("dialect"), dialect.isEmpty() ? kMachineDialect : dialect);
    state.setChoice(QStringLiteral("units"),
                    str(setup.value(QStringLiteral("post")).toObject(), "units") == QStringLiteral("inches")
                        ? QStringLiteral("inches")
                        : QStringLiteral("millimetres"));
    state.setChecked(QStringLiteral("probe"), setup.value(QStringLiteral("probe_work_zero")).toBool());
    const QJsonObject lathe = setup.value(QStringLiteral("lathe")).toObject();
    loadCamValue(state, QStringLiteral("stock_bore"), lathe.value(QStringLiteral("stock_bore")), ValueKind::Length, context);
    // The bar's size (mitcad#2550); empty where the margin is used.
    for (const char* key : {"stock_diameter", "stock_length"}) {
      loadCamValue(state, QString::fromLatin1(key), lathe.value(QLatin1String(key)), ValueKind::Length, context);
    }
    if (lathe.contains(QStringLiteral("origin_z"))) {
      loadCamValue(state, QStringLiteral("origin_z"), lathe.value(QStringLiteral("origin_z")), ValueKind::Length,
                   context);
    }
    loadCamValue(state, QStringLiteral("program_number"), lathe.value(QStringLiteral("program_number")),
                 ValueKind::Unitless, context);
    state.setChecked(QStringLiteral("hand_over"), lathe.contains(QStringLiteral("hand_over")));
    state.setChecked(QStringLiteral("spun_target"), lathe.value(QStringLiteral("spun_target")).toBool());
    state.setChecked(QStringLiteral("reverse_z"), lathe.value(QStringLiteral("reverse_z")).toBool());
    // Every block of manual G-code as a row, in order (mitcad#2506).
    cam::loadManualCode(state, lathe.value(QStringLiteral("manual_code")).toArray());
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    QString why;
    QString input;
    const QJsonObject fields = setupFields(state, &why, &input);
    if (!why.isEmpty()) {
      return Built::failure(why, input);
    }
    return Built::of(fields);
  };
  def.accept = [this](const CommandState& state, const CommandContext&) { return acceptCamSetup(state); };
  // Its work zero drawn while it is open, moving with its inputs; none
  // while the inputs are incomplete or refused (an empty definition, or
  // `cam_setup_work`'s error: OK says why).
  def.acceptPreview = [this](const QJsonObject& fields) {
    previewCamSetupWorkZero(fields);
    return QString();
  };
  // Closed (OK, Cancel): the edited setup's own work zero again, as the
  // design now has it.
  def.ended = [this](bool) {
    m_camPanelOpen = false;
    m_camPanelSetup = 0;
    m_camPanelWorkZero.reset();
    showCamWorkZeros();
  };
  return def;
}

QString MainWindow::addDefaultCamMachine() {
  const QString wanted = CamMachinesDialog::defaultMachine();
  // Only where the panel then opens on the design as it is: not over an
  // open command or sketch, not in a read-only window.
  if (wanted.isEmpty() || m_mode != Mode::Idle || windowReadOnly()) {
    return {};
  }
  QJsonArray machines;
  QJsonArray library;
  try {
    machines = query({{QStringLiteral("query"), QStringLiteral("cam_machines")}})
                   .toObject()
                   .value(QStringLiteral("machines"))
                   .toArray();
    library = query({{QStringLiteral("query"), QStringLiteral("cam_library")}})
                  .toObject()
                  .value(QStringLiteral("machines"))
                  .toArray();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM default machine not read: %1").arg(QString::fromUtf8(e.what()));
    return {};
  }
  // A copy in the design already: the panel chooses it, nothing is added.
  if (!defaultMachineIn(machines).isEmpty()) {
    return {};
  }
  const bool inLibrary = std::any_of(library.begin(), library.end(), [&wanted](const QJsonValue& value) {
    const QJsonObject entry = value.toObject();
    return str(entry, "library") == QStringLiteral("user") && str(entry, "id") == wanted;
  });
  if (!inLibrary) {
    qInfo().noquote() << QStringLiteral("CAM default machine missing from your library: %1").arg(wanted);
    return tr("Your default machine for new setups is no longer in your library, so none was added. Machines and "
              "Tools… sets another.");
  }
  // Never over a machine of the design by that id (its own, or a copy from
  // another library): the copy takes a free id, lathe-2, lathe-3, …
  const auto taken = [&machines](const QString& id) {
    return std::any_of(machines.begin(), machines.end(),
                       [&id](const QJsonValue& value) { return str(value.toObject(), "id") == id; });
  };
  QString id = wanted;
  for (int n = 2; taken(id); ++n) {
    id = QStringLiteral("%1-%2").arg(wanted.left(56)).arg(n);
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_from_library")},
                      {QStringLiteral("library"), QStringLiteral("user")},
                      {QStringLiteral("id"), wanted}};
  if (id != wanted) {
    command.insert(QStringLiteral("as_id"), id);
  }
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    qInfo().noquote() << QStringLiteral("CAM default machine not added: %1: %2").arg(wanted, m_lastError);
    return tr("Could not copy your default machine for new setups into the design: %1")
        .arg(modelMessage(userText(m_lastError)));
  }
  qInfo().noquote() << QStringLiteral("CAM default machine added: %1 from your library as %2")
                           .arg(wanted, result.value(QStringLiteral("machine")).toString(id));
  return {};
}

bool MainWindow::acceptCamSetup(const CommandState& state) {
  QString why;
  QString input;
  const QJsonObject fields = setupFields(state, &why, &input);
  if (!why.isEmpty()) {
    showHint(why);
    return false;
  }
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  const QJsonObject command =
      edited.isEmpty()
          ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("cam_setup_add")}, {QStringLiteral("setup"), fields}}
          : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("cam_setup_edit")},
                        {QStringLiteral("setup"), idOf(edited)},
                        {QStringLiteral("changes"), fields}};
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    qInfo().noquote() << QStringLiteral("CAM setup refused: %1").arg(m_lastError);
    return false;
  }
  const int id = edited.isEmpty() ? result.value(QStringLiteral("setup")).toInt() : idOf(edited);
  m_camCurrentSetup = id;
  const QString name = str(m_snapshot.camSetup(id), "name");
  qInfo().noquote() << (edited.isEmpty() ? QStringLiteral("CAM setup added: %1") : QStringLiteral("CAM setup edited: %1"))
                           .arg(name);
  return true;
}

// ---------------------------------------------------------------------------
// The operations' panels

CommandDef MainWindow::camOperationCommand(const QString& type) {
  const bool drill = type == QStringLiteral("drill");
  const bool contour = type == QStringLiteral("contour");
  const bool facing = type == QStringLiteral("facing");
  const bool clearing = clears(type);
  const bool surface = machinesSurfaces(type);
  const bool roughing = type == QStringLiteral("roughing_3d");
  const bool raster = type == QStringLiteral("raster_finish");
  CommandDef def;
  def.id = commandOf(type);
  def.name = operationName(type);
  for (const OperationKind& kind : kOperationKinds) {
    if (type == QLatin1String(kind.type)) {
      def.icon = QString::fromLatin1(kind.icon);
    }
  }
  def.tooltip = operationTooltip(type);
  def.keywords = {QStringLiteral("cam"), QStringLiteral("cnc"), QStringLiteral("toolpath"), QStringLiteral("operation"),
                  QStringLiteral("mill"), type};
  if (drill) {
    def.keywords << QStringLiteral("hole") << QStringLiteral("peck");
  } else if (contour) {
    def.keywords << QStringLiteral("profile") << QStringLiteral("outline") << QStringLiteral("cut out");
  } else if (facing) {
    def.keywords << QStringLiteral("face") << QStringLiteral("surface");
  } else if (surface) {
    def.keywords << QStringLiteral("3d") << QStringLiteral("3-axis") << QStringLiteral("surface")
                 << QStringLiteral("z-level");
    if (roughing) {
      def.keywords << QStringLiteral("rough") << QStringLiteral("clear");
    } else {
      def.keywords << QStringLiteral("finish") << QStringLiteral("ball") << (raster ? QStringLiteral("parallel")
                                                                                 : QStringLiteral("steep"));
    }
  } else {
    def.keywords << QStringLiteral("clear") << QStringLiteral("rough") << QStringLiteral("pocket");
  }
  // An edit logs "Editing CAM operation Contour 1 with Contour".
  def.editedKind = QStringLiteral("CAM operation");
  def.enabled = [this] { return !m_snapshot.camSetups.isEmpty(); };

  // What is picked: faces and sketch profiles (areas), outlines for a
  // contour, points for drilling.
  SelectFilter picks = SelectKind::Face | SelectKind::Profile;
  QString pickLabel = tr("Areas");
  QString pickTip = tr("Planar faces or sketch profiles whose areas are cleared");
  int least = 1;
  if (facing) {
    pickLabel = tr("Area");
    pickTip = tr("Planar faces or sketch profiles to face; none: the stock's top");
    least = 0;
  } else if (contour) {
    picks = picks | SelectKind::Edge | SelectKind::SketchCurve;
    pickLabel = tr("Outlines");
    pickTip = tr("Faces, sketch profiles, edges or sketch curves the tool goes along");
  } else if (drill) {
    picks = SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Point | SelectKind::Face | SelectKind::Edge;
    pickLabel = tr("Holes");
    pickTip = tr("Points, vertices, round edges or holes' faces");
  } else if (surface) {
    pickLabel = tr("Boundary");
    pickTip = tr("Planar faces or sketch profiles the tool's center stays within; none: the stock");
    least = 0;
  }
  // Planar faces, and on a lathe's diameter the faces round the spindle
  // axis (cylinders) a live tool mills there (mitcad#2067, the pick rule
  // below takes the ones of the place chosen).
  const auto accepts = [drill](const SelectionItem& item) {
    // A whole sketch text is no outline (mitcad#2588): the hint below.
    if (isSketchText(item)) {
      return false;
    }
    if (item.kind == SelectKind::Face) {
      return drill ? item.geometry == QStringLiteral("cylinder")
                   : item.geometry == QStringLiteral("plane") || item.geometry == QStringLiteral("cylinder");
    }
    if (drill && item.kind == SelectKind::Edge) {
      return item.geometry == QStringLiteral("circle") || item.geometry == QStringLiteral("arc");
    }
    return true;
  };
  // Another setup's machine (its own tools) or another side of a contour:
  // the tool of the number chosen stays when the operation takes that
  // cutter, else the default (mitcad#2590).
  const auto recheckTool = [type](CommandState& state, const CommandContext&) {
    if (!chosenToolFits(state, type)) {
      state.setChoice(QStringLiteral("tool"), defaultTool(camData(state), state.choice(QStringLiteral("setup")).toInt(),
                                                          type, state.choice(QStringLiteral("side"))));
    }
  };
  const auto entryIs = [](const char* kind) {
    return [kind](const CommandState& state) { return state.choice(QStringLiteral("entry")) == QLatin1String(kind); };
  };
  const auto none = [](const CommandState&, const CommandContext&) { return MainWindow::tr("Auto"); };
  const auto fromTool = [](const CommandState&, const CommandContext&) { return MainWindow::tr("From the tool"); };

  def.inputs = {
      choiceInput(QStringLiteral("setup"), tr("Setup"), {}, QString())
          .withChoices([](const CommandState& state) { return setupChoices(camData(state)); })
          .withOnChange(recheckTool)
          .withTooltip(tr("The setup the operation belongs to")),
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: the kind and a number")),
  };
  if (surface) {
    def.inputs.append(selectionInput(QStringLiteral("bodies"), tr("Bodies"), SelectKind::Body, 0, 0)
                          .withTooltip(tr("The bodies whose surfaces are machined; none: the setup's bodies")));
  }
  // A live tool on a lathe with a C axis (mitcad#2067): on the part's face
  // or its diameter, shown when the setup's lathe has them.
  const bool live = cutsLive(type) && !facing;
  if (live) {
    def.inputs.append(choiceInput(QStringLiteral("live"), tr("Live Tool"),
                                  {{QStringLiteral("face"), QStringLiteral("On the Face")},
                                   {QStringLiteral("diameter"), QStringLiteral("On the Diameter")}},
                                  QStringLiteral("face"))
                          // On a plane with a Y axis (mitcad#2319).
                          .withChoices([](const CommandState& state) {
                            Choices choices{{QStringLiteral("face"), QStringLiteral("On the Face")},
                                            {QStringLiteral("diameter"), QStringLiteral("On the Diameter")}};
                            if (setupHasY(state)) {
                              choices.append(qMakePair(QStringLiteral("plane"), QStringLiteral("On a Plane")));
                            }
                            return choices;
                          })
                          .withVisible([](const CommandState& state) { return setupMills(state); })
                          .withTooltip(tr("Where the lathe's live tool cuts: the part's face, its diameter, or a "
                                          "plane with the Y axis")));
    // The plane's angles (mitcad#2319): from the picked face or hole when
    // left empty.
    const auto fromPicks = [](const CommandState&, const CommandContext&) { return MainWindow::tr("From the picks"); };
    def.inputs.append(valueInput(QStringLiteral("plane_c"), tr("C Angle"), ValueKind::Angle, QString())
                          .withAuto(fromPicks)
                          .withVisible([](const CommandState& state) { return liveOnPlane(state); })
                          .withTooltip(tr("Where the C axis turns the part for the plane, from the work X")));
    def.inputs.append(valueInput(QStringLiteral("plane_b"), tr("B Angle"), ValueKind::Angle, QString())
                          .withAuto(fromPicks)
                          .withVisible([](const CommandState& state) { return liveOnPlane(state); })
                          .withTooltip(tr("The tool's tilt from the spindle axis: 0 on the face, 90 across it, "
                                          "between them with a B head")));
  }
  // The part's back on the sub-spindle, after the setup's hand-over
  // (mitcad#2375): the live tool cuts it with the sub-spindle's C axis.
  if (cutsLive(type)) {
    def.inputs.append(checkInput(QStringLiteral("sub_spindle"), tr("On the sub-spindle"))
                          .withTooltip(tr("Cuts the part's back after the sub-spindle has taken it over"))
                          .withVisible([](const CommandState& state) {
                            return setupMills(state) && setupHandsOver(state);
                          }));
  }
  // On the main spindle after the sub-spindle's operations (mitcad#2392):
  // Generate refuses it there; the panel says so as a warning.
  def.inputs.append(noteInput(
      QStringLiteral("spindle_order"),
      [type](const CommandState& state) {
        InputNote note;
        const QJsonObject setup = setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
        const bool sub = cutsLive(type) && setupMills(state) && setupHandsOver(state) &&
                         state.checked(QStringLiteral("sub_spindle"));
        const QJsonObject edited = state.object(QStringLiteral("edited"));
        const int editedId = edited.value(QStringLiteral("setup_id")).toInt() == idOf(setup) ? idOf(edited) : 0;
        if (cam::mainAfterSub(setup, editedId, sub)) {
          note.notice = MainWindow::tr("On the main spindle after the sub-spindle's operations: Generate refuses it.");
          note.noticeLevel = NoticeLevel::Warning;
        }
        return note;
      },
      [](int, const CommandState&, const CommandContext&) {}));
  // On the diameter a contour or a pocket takes the faces round the
  // spindle axis it mills (their floors), a drilling its holes.
  InputDef geometry = selectionInput(QStringLiteral("geometry"), pickLabel, picks, least, 0)
                          .withAccepts(accepts)
                          // Sketch profiles and curves too, wrapped onto the
                          // diameter (mitcad#2319).
                          .withPickRule(
                              [picks](const CommandState&) -> SelectFilter { return picks; },
                              [drill](const SelectionItem& item, const CommandState& state) {
                                if (drill || item.kind != SelectKind::Face) {
                                  return true;
                                }
                                return item.geometry == (liveOnDiameter(state) ? QStringLiteral("cylinder")
                                                                               : QStringLiteral("plane"));
                              })
                          .withTooltip(pickTip);
  if (contour) {
    // A click on a sketch text in Outlines: what to pick instead
    // (mitcad#2588), on the face, the diameter or a plane alike.
    geometry.withRefusedHint([](const SelectionItem& item, const CommandState&) {
      return isSketchText(item) ? sketchTextRefusal() : QString();
    });
  }
  def.inputs.append(geometry);
  // A sketch text selected before Contour (mitcad#2588) is left out of the
  // picks, the rest taken: this note says so and what to do instead.
  if (contour) {
    def.inputs.append(noteInput(
        QStringLiteral("text_left_out"),
        [](const CommandState& state) {
          InputNote note;
          if (state.checked(QStringLiteral("text_left_out"))) {
            note.notice = MainWindow::tr("The selected sketch text was left out. %1").arg(sketchTextRefusal());
            note.noticeLevel = NoticeLevel::Warning;
          }
          return note;
        },
        [](int, const CommandState&, const CommandContext&) {}));
    def.preselected = [](const Selection& before, CommandState& state, const CommandContext&) {
      const auto found = std::find_if(before.begin(), before.end(), isSketchText);
      if (found != before.end()) {
        state.setChecked(QStringLiteral("text_left_out"), true);
        qDebug().noquote() << QStringLiteral("Contour: %1 left out: a sketch text").arg(found->logDescription());
      }
    };
  }
  if (contour) {
    def.inputs.append(choiceInput(QStringLiteral("side"), tr("Side"),
                                  {{QStringLiteral("outside"), QStringLiteral("Outside")},
                                   {QStringLiteral("inside"), QStringLiteral("Inside")},
                                   {QStringLiteral("on"), QStringLiteral("On the Line")}},
                                  QStringLiteral("outside"))
                          .withOnChange(recheckTool)
                          .withTooltip(tr("Which side of the outline the tool runs on")));
  }
  // The tools the operation's generator takes (mitcad#2590); Drill any.
  def.inputs.append(choiceInput(QStringLiteral("tool"), tr("Tool"), {}, QString())
                        .withChoices([type](const CommandState& state) { return operationToolChoices(state, type); })
                        .withTooltip(drill ? tr("A tool of the setup's machine")
                                           : tr("A tool of the setup's machine that this operation cuts with")));
  if (type == QStringLiteral("rest")) {
    def.inputs.append(choiceInput(QStringLiteral("from_tool"), tr("Bigger Tool"), {}, QString())
                          .withChoices([](const CommandState& state) {
                            Choices choices{{QString(), QStringLiteral("Any bigger tool")}};
                            choices += toolChoices(camData(state), state.choice(QStringLiteral("setup")).toInt());
                            return choices;
                          })
                          .withTooltip(tr("The tool that cleared the area before")));
  }
  if (roughing) {
    def.inputs.append(checkInput(QStringLiteral("adaptive"), tr("Adaptive clearing"))
                          .withTooltip(tr("Clears each level keeping the tool's engagement even")));
  } else if (surface) {
    const auto everySlope = [](const CommandState&, const CommandContext&) { return MainWindow::tr("Every slope"); };
    if (raster) {
      def.inputs.append(valueInput(QStringLiteral("angle"), tr("Pass Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
                            .withHeading(tr("Surfaces"))
                            .withTooltip(tr("The passes' direction from the work's X axis")));
      def.inputs.append(valueInput(QStringLiteral("slope"), tr("Steepest Slope"), ValueKind::Angle, QString())
                            .withAuto(everySlope)
                            .withTooltip(tr("Cuts only where the surface is at most this steep; empty: every slope")));
    } else {
      def.inputs.append(valueInput(QStringLiteral("slope"), tr("Shallowest Slope"), ValueKind::Angle, QString())
                            .withHeading(tr("Surfaces"))
                            .withAuto(everySlope)
                            .withTooltip(tr("Cuts only where the surface is at least this steep; empty: every slope")));
    }
  }
  def.inputs.append(valueInput(QStringLiteral("top"), tr("Top"), ValueKind::Length, QString())
                        .withHeading(tr("Depths"))
                        .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Stock top"); })
                        .withTooltip(tr("Where the cut starts, in the work's Z (a diameter on the diameter); empty: the stock's top")));
  QString bottomTip = tr("Cut depth in work Z or on the live-tool diameter, with Auto from the picks");
  if (contour) {
    bottomTip = tr("On a mill, Auto uses the picked floor or the stock bottom for an outside cutout");
  } else if (drill) {
    bottomTip = tr("On a mill, Auto needs a blind hole with a clear depth");
  }
  // Empty: "Auto (-4 mm)", the depth the model resolves from the picks, or
  // the stock bottom a saved operation keeps (mitcad#2792); "Auto" alone
  // while there is none. The panel reads it after each preview
  // (InputDef::autoFromModel).
  InputDef bottom = valueInput(QStringLiteral("bottom"), tr("Bottom"), ValueKind::Length, QString()).withTooltip(bottomTip);
  if (contour || drill) {
    bottom.withAutoFromModel([type](const CommandState& state, const CommandContext& context) {
      return autoBottomValue(state, type, context);
    });
  } else {
    bottom.withAuto(none);
  }
  def.inputs.append(bottom);
  if (contour || drill) {
    def.inputs.append(checkInput(QStringLiteral("auto_bottom_from_selection"), tr("Use picks to resolve Bottom"))
                          .withVisible(editingLegacyAutoBottom)
                          .withTooltip(tr("Lets Auto find the depth from the selected geometry")));
    def.inputs.append(noteInput(
        QStringLiteral("legacy_auto_bottom"),
        [](const CommandState& state) {
          InputNote note;
          if (editingLegacyAutoBottom(state) && !state.checked(QStringLiteral("auto_bottom_from_selection"))) {
            note.notice = MainWindow::tr("This saved operation uses the stock bottom while Bottom is empty.");
            note.noticeLevel = NoticeLevel::Warning;
          }
          return note;
        },
        [](int, const CommandState&, const CommandContext&) {}));
  }
  // Raster finishing has no levels.
  if (!raster) {
    QString stepTip = tr("The deepest pass; empty: the flutes or the diameter");
    if (drill) {
      stepTip = tr("The depth of each peck; empty: from the tool");
    } else if (type == QStringLiteral("waterline_finish")) {
      stepTip = tr("The height between levels; empty: a tenth of the diameter");
    }
    def.inputs.append(valueInput(QStringLiteral("step_down"), tr("Step Down"), ValueKind::Length, QString())
                          .withAuto(fromTool)
                          .withTooltip(stepTip));
  }
  def.inputs.append(valueInput(QStringLiteral("clearance"), tr("Clearance Height"), ValueKind::Length, QString())
                        .withHeading(tr("Heights"))
                        .withAuto(none)
                        .withTooltip(tr("Where the tool travels between cuts; empty: the setup's safe height")));
  def.inputs.append(valueInput(QStringLiteral("retract"), tr("Retract Height"), ValueKind::Length, QString())
                        .withAuto(none)
                        .withTooltip(tr("Where rapids end before a cut; empty: a little above the top")));
  def.inputs.append(valueInput(QStringLiteral("spindle_rpm"), tr("Spindle Speed (rpm)"), ValueKind::Unitless, QString())
                        .withHeading(tr("Feeds and Speeds"))
                        .withAuto(fromTool)
                        .withTooltip(tr("Revolutions per minute; empty: the tool's")));
  def.inputs.append(valueInput(QStringLiteral("feed"), tr("Feed per Minute"), ValueKind::Length, QString())
                        .withAuto(fromTool)
                        .withTooltip(tr("A length per minute: 1200 mm or 40 in; empty: the tool's")));
  def.inputs.append(valueInput(QStringLiteral("plunge_feed"), tr("Plunge Feed per Minute"), ValueKind::Length, QString())
                        .withAuto(fromTool)
                        .withTooltip(tr("A length per minute for going down; empty: the tool's")));
  if (facing || clearing || roughing || raster) {
    def.inputs.append(valueInput(QStringLiteral("stepover"), tr("Stepover"), ValueKind::Length, QString())
                          .withAuto(none)
                          .withTooltip(tr("The distance between rows or loops; empty: a share of the diameter")));
  }
  if (contour || clearing || surface) {
    def.inputs.append(valueInput(QStringLiteral("stock_to_leave"), tr("Stock to Leave"), ValueKind::Length, QString())
                          .withAuto(none)
                          .withTooltip(tr("Material left on the walls for a finishing pass")));
  }
  if (!drill && !raster) {
    def.inputs.append(choiceInput(QStringLiteral("direction"), tr("Direction"),
                                  {{QStringLiteral("climb"), QStringLiteral("Climb")},
                                   {QStringLiteral("conventional"), QStringLiteral("Conventional")}},
                                  QStringLiteral("climb"))
                          .withTooltip(tr("Climb or conventional milling")));
  }
  def.inputs.append(choiceInput(QStringLiteral("spindle"), tr("Spindle"),
                                {{QStringLiteral("cw"), QStringLiteral("Clockwise")}, {QStringLiteral("ccw"), QStringLiteral("Counterclockwise")}},
                                QStringLiteral("cw")));
  def.inputs.append(choiceInput(QStringLiteral("coolant"), tr("Coolant"),
                                {{QStringLiteral("off"), QStringLiteral("Off")},
                                 {QStringLiteral("flood"), QStringLiteral("Flood")},
                                 {QStringLiteral("mist"), QStringLiteral("Mist")},
                                 {QStringLiteral("air"), QStringLiteral("Air Blast")}},
                                QStringLiteral("off")));
  if (contour || clearing || roughing) {
    def.inputs.append(choiceInput(QStringLiteral("entry"), tr("Entry"),
                                  {{QStringLiteral("plunge"), QStringLiteral("Plunge")},
                                   {QStringLiteral("ramp"), QStringLiteral("Ramp")},
                                   {QStringLiteral("helix"), QStringLiteral("Helix")}},
                                  QStringLiteral("plunge"))
                          .withHeading(tr("Entry"))
                          .withTooltip(tr("How the tool goes down into the material")));
    def.inputs.append(valueInput(QStringLiteral("ramp_angle"), tr("Ramp Angle"), ValueKind::Angle, QStringLiteral("3 deg"))
                          .withVisible(entryIs("ramp")));
    def.inputs.append(valueInput(QStringLiteral("helix_radius"), tr("Helix Radius"), ValueKind::Length, QString())
                          .withAuto(none)
                          .withTooltip(tr("Empty: a quarter of the tool's diameter"))
                          .withVisible(entryIs("helix")));
    def.inputs.append(valueInput(QStringLiteral("helix_angle"), tr("Helix Angle"), ValueKind::Angle, QStringLiteral("3 deg"))
                          .withVisible(entryIs("helix")));
  }
  if (contour) {
    const auto checked = [](const char* id) {
      return [id](const CommandState& state) { return state.checked(QLatin1String(id)); };
    };
    def.inputs.append(checkInput(QStringLiteral("lead"), tr("Lead in and out"))
                          .withTooltip(tr("Arcs into and out of the wall")));
    def.inputs.append(valueInput(QStringLiteral("lead_radius"), tr("Lead Radius"), ValueKind::Length, QStringLiteral("2 mm"))
                          .withVisible(checked("lead")));
    def.inputs.append(checkInput(QStringLiteral("tabs"), tr("Holding tabs"))
                          .withHeading(tr("Tabs"))
                          .withTooltip(tr("Leaves bridges that hold the part in the stock")));
    def.inputs.append(valueInput(QStringLiteral("tab_count"), tr("Tab Count"), ValueKind::Unitless, QStringLiteral("4"))
                          .withVisible(checked("tabs")));
    def.inputs.append(valueInput(QStringLiteral("tab_width"), tr("Tab Width"), ValueKind::Length, QStringLiteral("6 mm"))
                          .withVisible(checked("tabs")));
    def.inputs.append(valueInput(QStringLiteral("tab_height"), tr("Tab Height"), ValueKind::Length, QStringLiteral("2 mm"))
                          .withVisible(checked("tabs")));
  }
  if (drill) {
    def.inputs.append(checkInput(QStringLiteral("peck"), tr("Peck drilling"))
                          .withHeading(tr("Drilling"))
                          .withTooltip(tr("Back out to clear the chips after each step down")));
    def.inputs.append(checkInput(QStringLiteral("canned"), tr("Canned cycle"))
                          .withTooltip(tr("Writes the controller's drilling cycle where its G-code has one")));
  }

  def.init = [this, type](CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("cam"), camPanelData());
    const int setup = camDefaultSetup();
    state.setChoice(QStringLiteral("setup"), QString::number(setup));
    state.setChoice(QStringLiteral("tool"),
                    defaultTool(camData(state), setup, type, state.choice(QStringLiteral("side"))));
    qInfo().noquote() << QStringLiteral("CAM operation panel %1: setup %2, tool %3")
                             .arg(type, str(setupOf(camData(state), setup), "name"), state.choice(QStringLiteral("tool")));
    // A live tool on a lathe with a C axis (mitcad#2067).
    if (setupMills(state)) {
      qInfo().noquote() << QStringLiteral("CAM operation panel %1: a live tool on the %2")
                               .arg(type, liveOnDiameter(state) ? QStringLiteral("diameter") : QStringLiteral("face"));
    }
  };
  def.modelChanged = [this](CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("cam"), camPanelData());
  };
  def.load = [this](const QJsonObject& op, CommandState& state, const CommandContext& context) {
    state.setObject(QStringLiteral("edited"), op);
    state.setObject(QStringLiteral("cam"), camPanelData());
    state.setChoice(QStringLiteral("setup"), QString::number(op.value(QStringLiteral("setup_id")).toInt()));
    const QString place = str(op, "live");
    state.setChoice(QStringLiteral("live"), place == QStringLiteral("diameter") || place == QStringLiteral("plane")
                                                ? place
                                                : QStringLiteral("face"));
    // A plane's angles (mitcad#2319).
    const QJsonObject plane = op.value(QStringLiteral("plane")).toObject();
    loadCamValue(state, QStringLiteral("plane_c"), plane.value(QStringLiteral("c")), ValueKind::Angle, context);
    loadCamValue(state, QStringLiteral("plane_b"), plane.value(QStringLiteral("b")), ValueKind::Angle, context);
    // On the sub-spindle (mitcad#2375).
    state.setChecked(QStringLiteral("sub_spindle"), op.value(QStringLiteral("sub_spindle")).toBool());
    state.setText(QStringLiteral("name"), str(op, "name"));
    state.setItems(QStringLiteral("geometry"), camItems(op.value(QStringLiteral("inputs")).toArray(), context));
    // The bodies of a 3-axis operation, each in its occurrence.
    Selection bodies;
    for (const QJsonValue& input : op.value(QStringLiteral("inputs")).toArray()) {
      const QJsonObject picked = input.toObject();
      if (str(picked, "kind") == QStringLiteral("body")) {
        bodies.append(
            SelectionItem{SelectKind::Body, str(picked, "body"), QString(), QString(), str(picked, "occurrence")});
      }
    }
    state.setItems(QStringLiteral("bodies"), bodies);
    const QJsonObject kind = op.value(QStringLiteral("kind")).toObject();
    state.setChecked(QStringLiteral("adaptive"), kind.value(QStringLiteral("adaptive")).toBool());
    loadCamValue(state, QStringLiteral("angle"), kind.value(QStringLiteral("angle")), ValueKind::Angle, context);
    loadCamValue(state, QStringLiteral("slope"), kind.value(QStringLiteral("slope")), ValueKind::Angle, context);
    if (kind.contains(QStringLiteral("side"))) {
      state.setChoice(QStringLiteral("side"), str(kind, "side"));
    }
    state.setChecked(QStringLiteral("peck"), kind.value(QStringLiteral("peck")).toBool());
    state.setChecked(QStringLiteral("canned"), kind.value(QStringLiteral("canned_cycle")).toBool());
    if (kind.contains(QStringLiteral("from_tool"))) {
      state.setChoice(QStringLiteral("from_tool"), QString::number(kind.value(QStringLiteral("from_tool")).toInt()));
    }
    state.setChoice(QStringLiteral("tool"), QString::number(op.value(QStringLiteral("tool")).toInt()));
    const QJsonObject depths = op.value(QStringLiteral("depths")).toObject();
    const QJsonObject heights = op.value(QStringLiteral("heights")).toObject();
    const QJsonObject cutting = op.value(QStringLiteral("cutting")).toObject();
    loadCamValue(state, QStringLiteral("top"), depths.value(QStringLiteral("top")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("bottom"), depths.value(QStringLiteral("bottom")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("step_down"), depths.value(QStringLiteral("step_down")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("clearance"), heights.value(QStringLiteral("clearance")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("retract"), heights.value(QStringLiteral("retract")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("spindle_rpm"), cutting.value(QStringLiteral("spindle_rpm")), ValueKind::Unitless,
                 context);
    loadCamValue(state, QStringLiteral("feed"), cutting.value(QStringLiteral("feed")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("plunge_feed"), cutting.value(QStringLiteral("plunge_feed")), ValueKind::Length,
                 context);
    loadCamValue(state, QStringLiteral("stepover"), op.value(QStringLiteral("stepover")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("stock_to_leave"), op.value(QStringLiteral("stock_to_leave")), ValueKind::Length,
                 context);
    for (const char* key : {"direction", "spindle", "coolant"}) {
      const QString chosen = str(op, key);
      if (!chosen.isEmpty()) {
        state.setChoice(QString::fromLatin1(key), chosen);
      }
    }
    const QJsonObject entry = op.value(QStringLiteral("entry")).toObject();
    if (!entry.isEmpty()) {
      state.setChoice(QStringLiteral("entry"), str(entry, "kind"));
      const QString angleKey = str(entry, "kind") == QStringLiteral("ramp") ? QStringLiteral("ramp_angle")
                                                                             : QStringLiteral("helix_angle");
      loadCamValue(state, angleKey, entry.value(QStringLiteral("angle")), ValueKind::Angle, context);
      loadCamValue(state, QStringLiteral("helix_radius"), entry.value(QStringLiteral("radius")), ValueKind::Length, context);
    }
    const QJsonObject tabs = op.value(QStringLiteral("tabs")).toObject();
    state.setChecked(QStringLiteral("tabs"), !tabs.isEmpty());
    if (!tabs.isEmpty()) {
      loadCamValue(state, QStringLiteral("tab_count"), tabs.value(QStringLiteral("count")), ValueKind::Unitless, context);
      loadCamValue(state, QStringLiteral("tab_width"), tabs.value(QStringLiteral("width")), ValueKind::Length, context);
      loadCamValue(state, QStringLiteral("tab_height"), tabs.value(QStringLiteral("height")), ValueKind::Length, context);
    }
    const QJsonObject lead = op.value(QStringLiteral("lead")).toObject();
    state.setChecked(QStringLiteral("lead"), !lead.isEmpty());
    if (!lead.isEmpty()) {
      loadCamValue(state, QStringLiteral("lead_radius"), lead.value(QStringLiteral("radius")), ValueKind::Length, context);
    }
  };
  def.build = [type](const CommandState& state, const CommandContext&) -> Built {
    if (setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()).isEmpty()) {
      return Built::failure(MainWindow::tr("Add a setup first: New Setup."), QStringLiteral("setup"));
    }
    QString why;
    QString input;
    const QJsonObject fields = operationFields(state, type, &why, &input);
    if (!why.isEmpty()) {
      return Built::failure(why, input);
    }
    return Built::of(fields);
  };
  def.accept = [this, type](const CommandState& state, const CommandContext&) {
    return acceptCamOperation(state, type);
  };
  def.ended = [this](bool) {
    m_camEditedOperation = 0;
    drawCamScene();
  };
  return def;
}

bool MainWindow::acceptCamOperation(const CommandState& state, const QString& type) {
  QString why;
  QString input;
  const QJsonObject fields = operationFields(state, type, &why, &input);
  if (!why.isEmpty()) {
    showHint(why);
    return false;
  }
  const int setup = state.choice(QStringLiteral("setup")).toInt();
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    // Its changes, and into another setup (last there) when one was chosen:
    // one undo step.
    const int id = idOf(edited);
    QJsonArray commands;
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("cam_operation_edit")},
                                {QStringLiteral("operation"), id},
                                {QStringLiteral("changes"), fields}});
    if (setup != edited.value(QStringLiteral("setup_id")).toInt()) {
      commands.append(QJsonObject{
          {QStringLiteral("cmd"), QStringLiteral("cam_operation_move")},
          {QStringLiteral("operation"), id},
          {QStringLiteral("setup"), setup},
          {QStringLiteral("index"),
           static_cast<int>(m_snapshot.camSetup(setup).value(QStringLiteral("operations")).toArray().size())}});
    }
    if (!runModelCommands(commands, tr("Edit CAM Operation"))) {
      qInfo().noquote() << QStringLiteral("CAM operation refused: %1").arg(m_lastError);
      return false;
    }
    m_camCurrentSetup = setup;
    qInfo().noquote() << QStringLiteral("CAM operation edited: %1 in %2")
                             .arg(str(m_snapshot.camOperation(id), "name"), str(m_snapshot.camSetup(setup), "name"));
    return true;
  }
  QJsonObject result;
  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("cam_operation_add")},
                        {QStringLiteral("setup"), setup},
                        {QStringLiteral("operation"), fields}},
                       &result)) {
    qInfo().noquote() << QStringLiteral("CAM operation refused: %1").arg(m_lastError);
    return false;
  }
  m_camCurrentSetup = setup;
  const int id = result.value(QStringLiteral("operation")).toInt();
  qInfo().noquote() << QStringLiteral("CAM operation added: %1 to %2")
                           .arg(str(m_snapshot.camOperation(id), "name"), str(m_snapshot.camSetup(setup), "name"));
  return true;
}

// ---------------------------------------------------------------------------
// The Browser's CAM rows

void MainWindow::editCamSetup(int setup) {
  if (m_mode != Mode::Idle) {
    return;
  }
  const QJsonObject json = m_snapshot.camSetup(setup);
  const CommandDef* def = m_registry->find(QStringLiteral("make.cam_setup"));
  if (json.isEmpty() || def == nullptr) {
    return;
  }
  m_camCurrentSetup = setup;
  startFeatureCommand(*def, QString(), json);
}

void MainWindow::editCamOperation(int operation) {
  if (m_mode != Mode::Idle) {
    return;
  }
  QJsonObject setup;
  QJsonObject json = m_snapshot.camOperation(operation, &setup);
  const QString type = str(json.value(QStringLiteral("kind")).toObject(), "type");
  const CommandDef* def = m_registry->find(commandOf(type));
  if (json.isEmpty() || def == nullptr) {
    return;
  }
  json.insert(QStringLiteral("setup_id"), idOf(setup));
  // Its toolpath is the current one while the panel is open.
  m_camEditedOperation = operation;
  drawCamScene();
  startFeatureCommand(*def, QString(), json);
}

void MainWindow::runCamAction(const QString& action, int setup) {
  if (action == QStringLiteral("generate")) {
    generateCam(setup);
  } else if (action == QStringLiteral("simulate")) {
    simulateCam(setup);
  } else if (action == QStringLiteral("post")) {
    postProcessCam(setup);
  }
}

void MainWindow::setCurrentCamOperation(int operation) {
  if (operation == m_camCurrentOperation) {
    return;
  }
  m_camCurrentOperation = operation;
  qDebug().noquote() << QStringLiteral("CAM current operation: %1")
                            .arg(operation > 0 ? str(m_snapshot.camOperation(operation), "name") : QStringLiteral("none"));
  drawCamScene();
}

// ---------------------------------------------------------------------------
// Generate

void MainWindow::generateCam(int setup) {
  if (m_snapshot.camSetups.isEmpty()) {
    showHint(tr("Add a setup first: New Setup."));
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_generate")}};
  if (setup > 0) {
    command.insert(QStringLiteral("setup"), setup);
  }
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    qInfo().noquote() << QStringLiteral("CAM generate refused: %1").arg(m_lastError);
    return;
  }
  int done = 0;
  int failed = 0;
  QString firstFailure;
  QString firstFinding;
  QStringList bottomDetails;
  bool usedLegacyBottom = false;
  for (const QJsonValue& value : result.value(QStringLiteral("setups")).toArray()) {
    const QJsonObject generated = value.toObject();
    const QString setupName = str(generated, "name");
    QStringList parts;
    for (const QJsonValue& entry : generated.value(QStringLiteral("operations")).toArray()) {
      const QJsonObject op = entry.toObject();
      const QString state = str(op, "state");
      if (state == QStringLiteral("up_to_date")) {
        ++done;
        const QString bottom = autoBottomDescription(op, *this);
        if (!bottom.isEmpty()) {
          bottomDetails << bottom;
          usedLegacyBottom = usedLegacyBottom || str(op, "bottom_source") == QStringLiteral("legacy_stock_bottom");
        }
        parts << QStringLiteral("%1 up_to_date, %2 moves, %3 mm, %4 min")
                     .arg(str(op, "name"))
                     .arg(op.value(QStringLiteral("moves")).toInt())
                     .arg(cam::shortNumber(op.value(QStringLiteral("cut_length")).toDouble()),
                          cam::shortNumber(op.value(QStringLiteral("duration")).toDouble()));
      } else if (state == QStringLiteral("failed")) {
        ++failed;
        parts << QStringLiteral("%1 failed: %2").arg(str(op, "name"), str(op, "error"));
        if (firstFailure.isEmpty()) {
          firstFailure = QStringLiteral("%1: %2").arg(str(op, "name"), modelMessage(userText(str(op, "error"))));
        }
      } else {
        parts << QStringLiteral("%1 %2").arg(str(op, "name"), state);
      }
    }
    qInfo().noquote() << QStringLiteral("CAM generate %1: %2")
                             .arg(setupName, parts.isEmpty() ? QStringLiteral("no operations")
                                                             : parts.join(QStringLiteral("; ")));
    if (generated.contains(QStringLiteral("error"))) {
      ++failed;
      qInfo().noquote() << QStringLiteral("CAM generate %1 failed: %2").arg(setupName, str(generated, "error"));
      if (firstFailure.isEmpty()) {
        firstFailure = QStringLiteral("%1: %2").arg(setupName, modelMessage(userText(str(generated, "error"))));
      }
    }
    // The machine check's findings: what the machine cannot do, in words
    // (their places go to the log only).
    for (const QJsonValue& finding : generated.value(QStringLiteral("findings")).toArray()) {
      const QString message = str(finding.toObject(), "message");
      qInfo().noquote() << QStringLiteral("CAM finding %1: %2").arg(setupName, message);
      if (firstFinding.isEmpty()) {
        firstFinding = modelMessage(message);
      }
    }
  }
  QString message;
  if (failed > 0) {
    message = tr("Could not generate every toolpath. %1").arg(firstFailure);
  } else if (!firstFinding.isEmpty()) {
    message = tr("The machine check found a problem. %1").arg(firstFinding);
  } else {
    message = tr("Generated %n toolpath(s).", nullptr, done);
  }
  if (!bottomDetails.isEmpty()) {
    message += QLatin1Char(' ') + bottomDetails.join(QLatin1Char(' '));
  }
  showStatus(message, failed > 0 || !firstFinding.isEmpty() || usedLegacyBottom ? NoticeLevel::Warning
                                                                              : NoticeLevel::Information);
}

// ---------------------------------------------------------------------------
// The toolpaths in the view

void MainWindow::followCam() {
  // The operations' states, for UI tests.
  QStringList setups;
  for (const QJsonValue& value : std::as_const(m_snapshot.camSetups)) {
    const QJsonObject setup = value.toObject();
    QStringList operations;
    for (const QJsonValue& entry : setup.value(QStringLiteral("operations")).toArray()) {
      operations << QStringLiteral("%1 %2").arg(str(entry.toObject(), "name"), str(entry.toObject(), "state"));
    }
    setups << QStringLiteral("%1: %2").arg(str(setup, "name"), operations.isEmpty() ? QStringLiteral("no operations")
                                                                                    : operations.join(QStringLiteral(", ")));
  }
  const QString line = QStringLiteral("CAM states: %1").arg(setups.isEmpty() ? QStringLiteral("none")
                                                                            : setups.join(QStringLiteral("; ")));
  if (line != m_loggedCamStates) {
    m_loggedCamStates = line;
    qInfo().noquote() << line;
  }
  // The toolpaths again when the setups, their states or their eyes (each
  // setup's `visible`) changed.
  const QByteArray key = QJsonDocument(m_snapshot.camSetups).toJson(QJsonDocument::Compact);
  if (key != m_camDrawnKey) {
    m_camDrawnKey = key;
    updateCamToolpaths();
  }
}

void MainWindow::updateCamToolpaths() {
  m_camLines.clear();
  m_camProfileLines.clear();
  int operations = 0;
  int moves = 0;
  m_camWorkZeros.clear();
  int profilesShown = 0;
  for (const QJsonValue& value : std::as_const(m_snapshot.camSetups)) {
    const QJsonObject setup = value.toObject();
    const int id = idOf(setup);
    // Its eye off: its work zero, toolpaths and points profiles are not drawn.
    if (!setup.value(QStringLiteral("visible")).toBool(true)) {
      continue;
    }
    // Its work zero.
    if (const std::optional<cam::WorkZero> zero = cam::workZeroOf(setup.value(QStringLiteral("work")).toObject(), id)) {
      m_camWorkZeros.push_back(*zero);
    }
    // Its points profiles with their eyes on (mitcad#2767), in its work
    // frame, before and after any toolpath is generated.
    for (const QJsonValue& entry :
         setup.value(QStringLiteral("lathe")).toObject().value(QStringLiteral("profiles")).toArray()) {
      const QJsonObject profile = entry.toObject();
      const QJsonArray rows = profile.value(QStringLiteral("points")).toArray();
      if (!profile.value(QStringLiteral("visible")).toBool(true) || rows.size() < 2) {
        continue;
      }
      try {
        const QJsonObject answer = query({{QStringLiteral("query"), QStringLiteral("cam_points_path")},
                                          {QStringLiteral("setup"), id},
                                          {QStringLiteral("points"), rows}})
                                       .toObject();
        const cam::WorkFrame frame = cam::WorkFrame::of(answer.value(QStringLiteral("work")).toObject());
        if (answer.contains(QStringLiteral("error")) || !frame.valid) {
          continue;
        }
        // The contour only: the rapid to its start is not part of it.
        std::optional<cam::Point3> at;
        const cam::PathLines lines = cam::pathLines(
            answer.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves")).toArray(), frame, at);
        m_camProfileLines.insert(m_camProfileLines.end(), lines.feeds.begin(), lines.feeds.end());
        m_camProfileLines.insert(m_camProfileLines.end(), lines.entries.begin(), lines.entries.end());
        ++profilesShown;
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("CAM points profile %1 not drawn: %2")
                                    .arg(str(profile, "name"), QString::fromUtf8(e.what()));
      }
    }
    // The operations generated: up to date, or out of date (drawn muted).
    QJsonArray ids;
    QList<int> stale;
    for (const QJsonValue& entry : setup.value(QStringLiteral("operations")).toArray()) {
      const QString state = str(entry.toObject(), "state");
      if (state == QStringLiteral("up_to_date") || state == QStringLiteral("out_of_date")) {
        ids.append(idOf(entry.toObject()));
        if (state == QStringLiteral("out_of_date")) {
          stale << idOf(entry.toObject());
        }
      }
    }
    if (ids.isEmpty()) {
      continue;
    }
    QJsonObject answer;
    try {
      answer = query({{QStringLiteral("query"), QStringLiteral("cam_toolpaths")},
                      {QStringLiteral("setup"), id},
                      {QStringLiteral("operations"), ids}})
                   .toObject();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM toolpaths of %1 not read: %2")
                                  .arg(str(setup, "name"), QString::fromUtf8(e.what()));
      continue;
    }
    const cam::WorkFrame frame = cam::WorkFrame::of(answer.value(QStringLiteral("work")).toObject());
    if (!frame.valid) {
      continue;
    }
    std::optional<cam::Point3> at;
    for (const QJsonValue& entry : answer.value(QStringLiteral("operations")).toArray()) {
      const QJsonObject op = entry.toObject();
      const QJsonArray path = op.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves")).toArray();
      if (path.isEmpty()) {
        continue;
      }
      CamLines lines;
      lines.setup = id;
      lines.operation = idOf(op);
      lines.stale = stale.contains(lines.operation);
      lines.lines = cam::pathLines(path, frame, at);
      ++operations;
      moves += lines.lines.moves;
      qDebug().noquote() << QStringLiteral("CAM toolpath %1").arg(cam::pathLinesLog(str(op, "name"), lines.lines));
      m_camLines.push_back(std::move(lines));
    }
  }
  qInfo().noquote() << QStringLiteral("CAM toolpaths drawn: %1 operation(s), %2 moves").arg(operations).arg(moves);
  qInfo().noquote() << QStringLiteral("CAM points profiles drawn: %1").arg(profilesShown);
  // The shown setups' stock before any cut, with or without toolpaths,
  // from the stock CAM computes with (mitcad#2552): it follows the
  // margins, the stock, the work frame and the eyes as the setups change.
  m_viewer->setCamUncutStock(cam::uncutStockOfSetups(m_snapshot.camSetups));
  showCamWorkZeros();
  drawCamScene();
}

void MainWindow::showCamWorkZeros() {
  std::vector<cam::WorkZero> zeros;
  for (const cam::WorkZero& zero : m_camWorkZeros) {
    // The setup the panel edits: its work zero as the panel has it, none
    // while the panel's inputs give none (not the saved one, which is not
    // where OK puts it).
    if (!m_camPanelOpen || m_camPanelSetup <= 0 || zero.setup != m_camPanelSetup) {
      zeros.push_back(zero);
    }
  }
  if (m_camPanelWorkZero) {
    zeros.push_back(*m_camPanelWorkZero);
  }
  m_viewer->setCamWorkZeros(zeros);
}

void MainWindow::previewCamSetupWorkZero(const QJsonObject& fields) {
  m_camPanelWorkZero.reset();
  if (!fields.isEmpty()) {
    QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_setup_work")},
                      {QStringLiteral("changes"), fields}};
    if (m_camPanelSetup > 0) {
      asked.insert(QStringLiteral("setup"), m_camPanelSetup);
    }
    try {
      const QJsonObject work = query(asked).toObject().value(QStringLiteral("work")).toObject();
      m_camPanelWorkZero = cam::workZeroOf(work, m_camPanelSetup);
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM setup work zero not read: %1").arg(QString::fromUtf8(e.what()));
    }
  }
  showCamWorkZeros();
}

void MainWindow::drawCamScene() {
  using Look = cam::ToolpathScene::Look;
  cam::ToolpathScene scene;
  for (const Look look :
       {Look::Rapid, Look::Feed, Look::Entry, Look::Stale, Look::Current, Look::CurrentRapid, Look::Profile}) {
    scene.groups.push_back({look, {}});
  }
  const auto group = [&scene](Look look) -> std::vector<float>& {
    return scene.groups.at(static_cast<std::size_t>(look)).segments;
  };
  const auto append = [](std::vector<float>& to, const std::vector<float>& from) {
    to.insert(to.end(), from.begin(), from.end());
  };
  for (const CamLines& entry : m_camLines) {
    const bool current = entry.operation > 0 &&
                         (entry.operation == m_camCurrentOperation || entry.operation == m_camEditedOperation);
    if (current) {
      append(group(Look::CurrentRapid), entry.lines.rapids);
      append(group(Look::Current), entry.lines.feeds);
      append(group(Look::Current), entry.lines.entries);
    } else if (entry.stale) {
      append(group(Look::Stale), entry.lines.rapids);
      append(group(Look::Stale), entry.lines.feeds);
      append(group(Look::Stale), entry.lines.entries);
    } else {
      append(group(Look::Rapid), entry.lines.rapids);
      append(group(Look::Feed), entry.lines.feeds);
      append(group(Look::Entry), entry.lines.entries);
    }
  }
  // The shown points profiles, faint (mitcad#2767).
  append(group(Look::Profile), m_camProfileLines);
  // The Points Profile panel's contour, as the current operation's.
  append(group(Look::Current), m_camPointsPreview.feeds);
  append(group(Look::Current), m_camPointsPreview.entries);
  scene.tool = m_camTool;
  // A lathe's sub-spindle where Simulate has it (mitcad#2405).
  scene.machine = m_camMachineLines;
  m_viewer->setCamToolpaths(scene);
}

// ---------------------------------------------------------------------------
// Simulate

void MainWindow::simulateCam(int setup) {
  const int id = setup > 0 ? setup : camDefaultSetup();
  const QJsonObject json = m_snapshot.camSetup(id);
  if (json.isEmpty()) {
    showHint(tr("Add a setup first: New Setup."));
    return;
  }
  QJsonObject answer;
  try {
    answer = query({{QStringLiteral("query"), QStringLiteral("cam_toolpaths")}, {QStringLiteral("setup"), id}}).toObject();
  } catch (const std::exception& e) {
    showWarning(tr("Could not simulate %1: %2").arg(str(json, "name"), modelMessage(userText(QString::fromUtf8(e.what())))));
    return;
  }
  const cam::WorkFrame frame = cam::WorkFrame::of(answer.value(QStringLiteral("work")).toObject());
  m_camPlayback.clear();
  m_camPlaybackOperations.clear();
  std::optional<cam::Point3> at;
  QString firstFailure;
  for (const QJsonValue& entry : answer.value(QStringLiteral("operations")).toArray()) {
    const QJsonObject op = entry.toObject();
    const QString error = str(op, "error");
    if (!error.isEmpty() && firstFailure.isEmpty()) {
      firstFailure = QStringLiteral("%1: %2").arg(str(op, "name"), modelMessage(userText(error)));
    }
    const QJsonArray moves = op.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves")).toArray();
    if (moves.isEmpty() || !frame.valid) {
      continue;
    }
    CamPlaybackOperation played;
    played.id = idOf(op);
    played.name = str(op, "name");
    played.bottomDescription = autoBottomDescription(op, *this);
    played.diameter = op.value(QStringLiteral("tool")).toObject().value(QStringLiteral("diameter")).toDouble(6.0);
    played.moves = static_cast<int>(moves.size());
    cam::appendPlayback(moves, frame, static_cast<int>(m_camPlaybackOperations.size()), at, m_camPlayback);
    m_camPlaybackOperations.push_back(played);
  }
  if (m_camPlayback.empty()) {
    if (firstFailure.isEmpty()) {
      showHint(tr("No toolpath to play back: Generate computes them."));
    } else {
      showWarning(tr("Could not simulate any toolpaths. %1").arg(firstFailure));
    }
    qInfo().noquote() << QStringLiteral("CAM simulate %1: no toolpaths").arg(str(json, "name"));
    return;
  }
  if (!firstFailure.isEmpty()) {
    showWarning(tr("Could not simulate every toolpath. %1").arg(firstFailure));
  }
  m_camPlaybackAxis = frame.z;
  if (m_camSimulate == nullptr) {
    m_camSimulate = new CamSimulateDialog(this);
    connect(m_camSimulate.data(), &CamSimulateDialog::positionChanged, this, [this](int index) { camSimulateAt(index); });
    connect(m_camSimulate.data(), &QDialog::finished, this, [this] {
      m_camTool.reset();
      m_camCurrentOperation = 0;
      clearCamStock();
      qDebug().noquote() << QStringLiteral("CAM simulate closed");
      drawCamScene();
    });
  }
  // The stock as cut along the playback (cam/MainWindowCamStock.cpp).
  loadCamStock(id, str(json, "name"), frame);
  qInfo().noquote() << QStringLiteral("CAM simulate: %1, %2 operations, %3 points")
                           .arg(str(json, "name"))
                           .arg(m_camPlaybackOperations.size())
                           .arg(m_camPlayback.size());
  m_camSimulate->setPlayback(static_cast<int>(m_camPlayback.size()));
  showDialog(m_camSimulate);
  m_camSimulate->raise();
}

void MainWindow::camSimulateAt(int index) {
  if (index < 0 || static_cast<std::size_t>(index) >= m_camPlayback.size()) {
    return;
  }
  const cam::PlaybackPoint& point = m_camPlayback.at(static_cast<std::size_t>(index));
  const CamPlaybackOperation& op = m_camPlaybackOperations.at(static_cast<std::size_t>(point.operation));
  cam::ToolpathScene::Tool tool;
  tool.tip = point.at;
  tool.axis = m_camPlaybackAxis;
  tool.diameter = op.diameter;
  tool.length = std::max(10.0, op.diameter * 3.0);
  m_camTool = tool;
  m_camCurrentOperation = op.id;
  if (m_camSimulate != nullptr) {
    QString position = tr("%1, move %2 of %3").arg(op.name).arg(point.move + 1).arg(op.moves);
    if (!op.bottomDescription.isEmpty()) {
      position += QLatin1Char('\n') + op.bottomDescription;
    }
    m_camSimulate->setPositionText(position);
  }
  qDebug().noquote() << QStringLiteral("CAM simulate at %1 of %2: %3, move %4")
                            .arg(index + 1)
                            .arg(m_camPlayback.size())
                            .arg(op.name)
                            .arg(point.move + 1);
  showCamStock(index);
  showCamSubSpindle(op.id, op.name);
  // The zones and the turret's body round the tool (mitcad#2412).
  showCamMachineParts(op.id, op.name, point.work);
  drawCamScene();
}

// ---------------------------------------------------------------------------
// Post Process…

void MainWindow::postProcessCam(int setup) {
  if (m_snapshot.camSetups.isEmpty()) {
    showHint(tr("Add a setup first: New Setup."));
    return;
  }
  QJsonArray dialects;
  try {
    dialects = query({{QStringLiteral("query"), QStringLiteral("cam_dialects")}})
                   .toObject()
                   .value(QStringLiteral("dialects"))
                   .toArray();
  } catch (const std::exception&) {
  }
  // The setup, its controller and the units, its own by default.
  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("camPostDialog"));
  dialog.setWindowTitle(tr("Post Process"));
  auto* form = new QFormLayout;
  auto* setups = new QComboBox;
  setups->setObjectName(QStringLiteral("camPostSetup"));
  for (const QJsonValue& value : std::as_const(m_snapshot.camSetups)) {
    setups->addItem(str(value.toObject(), "name"), idOf(value.toObject()));
  }
  setups->setCurrentIndex(std::max(0, setups->findData(setup > 0 ? setup : camDefaultSetup())));
  form->addRow(tr("Setup"), setups);
  auto* dialect = new QComboBox;
  dialect->setObjectName(QStringLiteral("camPostDialect"));
  for (const QJsonValue& value : std::as_const(dialects)) {
    dialect->addItem(str(value.toObject(), "label"), str(value.toObject(), "id"));
  }
  dialect->setToolTip(tr("The controller the G-code is written for"));
  form->addRow(tr("Controller"), dialect);
  auto* units = new QComboBox;
  units->setObjectName(QStringLiteral("camPostUnits"));
  units->addItem(tr("Millimeters"), QStringLiteral("millimetres"));
  units->addItem(tr("Inches"), QStringLiteral("inches"));
  form->addRow(tr("Units"), units);
  const auto defaults = [this, setups, dialect, units] {
    const QJsonObject json = m_snapshot.camSetup(setups->currentData().toInt());
    dialect->setCurrentIndex(std::max(0, dialect->findData(str(json, "effective_dialect"))));
    units->setCurrentIndex(
        std::max(0, units->findData(str(json.value(QStringLiteral("post")).toObject(), "units"))));
  };
  defaults();
  connect(setups, &QComboBox::currentIndexChanged, &dialog, defaults);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  buttons->button(QDialogButtonBox::Ok)->setText(tr("Post…"));
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  // The owner's order of 13.11.2026 (mitcad#1013): the machine code is
  // written only after this notice (the program starts with it too), a
  // warning in its highlight box (docs/ui-conventions.md, "One
  // presentation per level").
  auto* notice = new QLabel(noticeLevelText(
      NoticeLevel::Warning, tr("MitCad CAM is highly experimental: treat the machine code with caution. "
                               "Check every toolpath in a simulator, then run it first without stock, at a "
                               "low feed, with a hand on the emergency stop, before cutting.")));
  notice->setObjectName(QStringLiteral("camPostNotice"));
  notice->setWordWrap(true);
  notice->setMargin(8);
  notice->setAutoFillBackground(true);
  QPalette noticePalette = notice->palette();
  noticePalette.setColor(QPalette::Window, noticeFill(NoticeLevel::Warning, noticePalette));
  notice->setPalette(noticePalette);
  auto* layout = new QVBoxLayout(&dialog);
  layout->addLayout(form);
  layout->addWidget(notice);
  layout->addWidget(buttons);
  qInfo().noquote() << QStringLiteral("CAM post dialog: the notice that CAM is highly experimental is shown");
  qInfo().noquote() << QStringLiteral("CAM post dialog: setup %1, %2, %3")
                           .arg(setups->currentText(), dialect->currentData().toString(), units->currentData().toString());
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const int id = setups->currentData().toInt();
  const QString setupName = setups->currentText();
  QJsonObject posted;
  try {
    posted = query({{QStringLiteral("query"), QStringLiteral("cam_post")},
                    {QStringLiteral("setup"), id},
                    {QStringLiteral("dialect"), dialect->currentData().toString()},
                    {QStringLiteral("units"), units->currentData().toString()}})
                 .toObject();
  } catch (const std::exception& e) {
    const QString error = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM post refused: %1").arg(error);
    sheetWarning(this, tr("Post Process"),
                 tr("Could not write the program of %1:\n%2").arg(setupName, modelMessage(userText(error))));
    return;
  }
  const QString extension = str(posted, "extension");
  const QString base = m_filePath.isEmpty() ? setupName : QFileInfo(m_filePath).completeBaseName() + QLatin1Char('-') + setupName;
  const QString suggested = QDir(dialogFolder(DialogGroup::Export)).filePath(base + QLatin1Char('.') + extension);
  const QString filter = tr("G-code for %1 (*.%2)").arg(str(posted, "label"), extension);
  QString path = dialogSaveFileName(this, tr("Save G-code"), suggested, filter);
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  if (QFileInfo(path).suffix().isEmpty()) {
    path += QLatin1Char('.') + extension;
  }
  const QString text = str(posted, "text");
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly | QIODevice::Text) || file.write(text.toUtf8()) < 0 || !file.commit()) {
    qInfo().noquote() << QStringLiteral("CAM post not written: %1: %2").arg(path, file.errorString());
    sheetCritical(this, tr("Post Process"),
                  tr("Could not write %1:\n%2").arg(QDir::toNativeSeparators(path), file.errorString()));
    return;
  }
  const int lines = static_cast<int>(text.count(QLatin1Char('\n')));
  qInfo().noquote() << QStringLiteral("CAM post written: %1: %2, %3, %4 lines")
                           .arg(path, str(posted, "dialect"), str(posted, "units"))
                           .arg(lines);
  // Manual G-code in it (mitcad#2506): the status says it was not checked.
  const int manual = static_cast<int>(posted.value(QStringLiteral("manual")).toArray().size());
  if (manual > 0) {
    qInfo().noquote() << QStringLiteral("CAM post: %1 manual G-code block(s), not simulated or read back").arg(manual);
    showStatus(tr("Wrote the program of %1 to %2. Its manual G-code is neither simulated nor read back.")
                   .arg(setupName, QDir::toNativeSeparators(path)),
               NoticeLevel::Information);
    return;
  }
  showStatus(tr("Wrote the program of %1 to %2.").arg(setupName, QDir::toNativeSeparators(path)), NoticeLevel::Information);
}

// ---------------------------------------------------------------------------
// Machines and Tools…

void MainWindow::openCamMachines() {
  CamMachinesDialog::Host host;
  host.query = [this](const QJsonObject& asked) { return query(asked); };
  host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
  host.lastError = [this] { return m_lastError; };
  host.lengthText = [this](double millimetres) { return cmd::lengthText(millimetres, *this); };
  host.projectFolder = projectFolder();
  CamMachinesDialog dialog(std::move(host), this);
  qInfo().noquote() << QStringLiteral("CAM machines dialog opened");
  prepareModal(&dialog);
  execDialog(&dialog);
  qInfo().noquote() << QStringLiteral("CAM machines dialog closed");
}

} // namespace mitcad
